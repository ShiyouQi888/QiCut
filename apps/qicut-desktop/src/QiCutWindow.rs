#[path = "QiCutAgentWorkspace.rs"]
mod qicut_agent_workspace;
#[path = "QiCutAssetMediaInfoDialog.rs"]
mod qicut_asset_media_info_dialog;
#[path = "QiCutAssetMetadataDialog.rs"]
mod qicut_asset_metadata_dialog;
#[path = "QiCutAudioOutput.rs"]
mod qicut_audio_output;
#[path = "QiCutCanvasHistoryDialog.rs"]
mod qicut_canvas_history_dialog;
#[path = "QiCutCanvasMaterialLibraryDialog.rs"]
mod qicut_canvas_material_library_dialog;
#[path = "QiCutCanvasMaterialPreviewAssets.rs"]
mod qicut_canvas_material_preview_assets;
#[path = "QiCutCanvasViewport.rs"]
mod qicut_canvas_viewport;
#[path = "QiCutCaptionBrowser.rs"]
mod qicut_caption_browser;
#[path = "QiCutCaptionTranslationDialog.rs"]
mod qicut_caption_translation_dialog;
#[path = "QiCutClipMotionInspector.rs"]
mod qicut_clip_motion_inspector;
#[path = "QiCutColorBalanceView.rs"]
mod qicut_color_balance_view;
#[path = "QiCutColorMatchView.rs"]
mod qicut_color_match_view;
#[path = "QiCutColorScopesView.rs"]
mod qicut_color_scopes_view;
#[path = "QiCutColorShotScrub.rs"]
mod qicut_color_shot_scrub;
#[path = "QiCutColorWhiteBalanceView.rs"]
mod qicut_color_white_balance_view;
#[path = "QiCutCommunityLibraryDialog.rs"]
mod qicut_community_library_dialog;
#[path = "QiCutCompositionWorkspace.rs"]
mod qicut_composition_workspace;
#[path = "QiCutCustomMaskCssDialog.rs"]
mod qicut_custom_mask_css_dialog;
#[path = "QiCutD2D.rs"]
mod qicut_d2d;
#[path = "QiCutEditor.rs"]
mod qicut_editor;
#[path = "QiCutFontPicker.rs"]
mod qicut_font_picker;
#[path = "QiCutLibraryPreview.rs"]
mod qicut_library_preview;
#[path = "QiCutLocalization.rs"]
mod qicut_localization;
#[path = "QiCutMediaLocationManager.rs"]
mod qicut_media_location_manager;
#[path = "QiCutNativeDialogTheme.rs"]
mod qicut_native_dialog_theme;
#[path = "QiCutOpenFilmGenerationDialog.rs"]
mod qicut_openfilm_generation_dialog;
#[path = "QiCutOpenFilmProjectImport.rs"]
mod qicut_openfilm_project_import;
#[path = "QiCutPaint.rs"]
mod qicut_paint;
#[path = "QiCutProjectHub.rs"]
mod qicut_project_hub;
#[path = "QiCutProjectPresence.rs"]
mod qicut_project_presence;
#[path = "QiCutProjectVersionHistoryDialog.rs"]
mod qicut_project_version_history_dialog;
#[path = "QiCutSavedMediaNameDialog.rs"]
mod qicut_saved_media_name_dialog;
#[path = "QiCutServiceSettings.rs"]
mod qicut_service_settings;
#[path = "QiCutShellFileDrop.rs"]
mod qicut_shell_file_drop;
#[path = "QiCutSourceBar.rs"]
mod qicut_source_bar;
#[path = "QiCutStillMomentDialog.rs"]
mod qicut_still_moment_dialog;
#[path = "QiCutStockMediaDialog.rs"]
mod qicut_stock_media_dialog;
#[path = "QiCutTimeline.rs"]
mod qicut_timeline;
#[path = "QiCutTimelineAudioGain.rs"]
mod qicut_timeline_audio_gain;
#[path = "QiCutTimelineMarkerDialog.rs"]
mod qicut_timeline_marker_dialog;
#[path = "QiCutTimelineNavigation.rs"]
mod qicut_timeline_navigation;
#[path = "QiCutTimelineSelection.rs"]
mod qicut_timeline_selection;
#[path = "QiCutTimelineWaveform.rs"]
mod qicut_timeline_waveform;
#[path = "QiCutToolbar.rs"]
mod qicut_toolbar;
#[path = "QiCutTranscriptDialog.rs"]
mod qicut_transcript_dialog;
#[path = "QiCutTransformInspector.rs"]
mod qicut_transform_inspector;
#[path = "QiCutVideoExportDialog.rs"]
mod qicut_video_export_dialog;
#[path = "QiCutVisionTools.rs"]
pub(super) mod qicut_vision_tools;
#[path = "QiCutWindowChrome.rs"]
mod qicut_window_chrome;
#[path = "QiCutWorkspaceLayout.rs"]
mod qicut_workspace_layout;
#[path = "QiCutWorkspaceSplitters.rs"]
mod qicut_workspace_splitters;

use std::{
    ffi::{OsString, c_void},
    mem::size_of,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    process::Command,
    ptr::{null, null_mut},
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use qicut_project::qicut_timeline_marker_position_us;

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        BeginPaint, BitBlt, ClientToScreen, CreateCompatibleBitmap, CreateCompatibleDC,
        CreateSolidBrush, DeleteDC, DeleteObject, EndPaint, HDC, InvalidateRect, PAINTSTRUCT,
        SRCCOPY, ScreenToClient, SelectObject, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
        UpdateWindow,
    },
    System::{Com::CoTaskMemFree, LibraryLoader::GetModuleHandleW},
    UI::{
        Controls::{
            DRAWITEMSTRUCT,
            Dialogs::{
                CC_RGBINIT, CHOOSECOLORW, ChooseColorW, GetOpenFileNameW, GetSaveFileNameW,
                OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
                OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
            },
            WM_MOUSELEAVE,
        },
        Input::KeyboardAndMouse::{
            EnableWindow, GetKeyState, ReleaseCapture, SetCapture, SetFocus, TME_LEAVE,
            TRACKMOUSEEVENT, TrackMouseEvent, VK_BACK, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END,
            VK_ESCAPE, VK_HOME, VK_LBUTTON, VK_LEFT, VK_MENU, VK_OEM_MINUS, VK_OEM_PLUS, VK_RETURN,
            VK_RIGHT, VK_SHIFT, VK_SPACE, VK_UP,
        },
        Shell::{
            BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, DragAcceptFiles, HDROP,
            SHBrowseForFolderW, SHGetPathFromIDListW,
        },
        WindowsAndMessaging::{
            AppendMenuW, BS_OWNERDRAW, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL,
            CBN_SELCHANGE, CBN_SELENDCANCEL, CBN_SELENDOK, CBS_DROPDOWNLIST, CBS_HASSTRINGS,
            CS_DBLCLKS, CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreatePopupMenu, CreateWindowExW,
            DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW, EN_CHANGE, EN_KILLFOCUS,
            EN_SETFOCUS, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_WANTRETURN,
            EnumChildWindows, GetClientRect, GetCursorPos, GetDlgCtrlID, GetDlgItem, GetMessageW,
            GetWindowTextLengthW, GetWindowTextW, HMENU, HTCAPTION, HTCLIENT, IDC_ARROW, IDC_HAND,
            IDC_SIZEWE, IDYES, IsDialogMessageW, IsZoomed, KillTimer, LoadCursorW, MB_ICONWARNING,
            MB_YESNO, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING, MSG, MessageBoxW,
            MoveWindow, PostMessageW, PostQuitMessage, RegisterClassW, SW_HIDE, SW_MAXIMIZE,
            SW_MINIMIZE, SW_RESTORE, SW_SHOW, SW_SHOWMAXIMIZED, SendMessageW, SetCursor, SetTimer,
            SetWindowTextW, ShowWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
            TranslateMessage, WM_CAPTURECHANGED, WM_CHAR, WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT,
            WM_CTLCOLORSTATIC, WM_DESTROY, WM_DRAWITEM, WM_DROPFILES, WM_KEYDOWN, WM_LBUTTONDBLCLK,
            WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL,
            WM_NCCALCSIZE, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_PAINT, WM_RBUTTONDOWN, WM_SETCURSOR,
            WM_SIZE, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSW, WS_BORDER, WS_CAPTION, WS_CHILD,
            WS_CLIPCHILDREN, WS_EX_CLIENTEDGE, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE,
            WS_VSCROLL,
        },
    },
};

use qicut_editor::{QICUT_CANVAS_ORIGIN_X, QICUT_STATE};
use qicut_media::{
    QiCutAudioInputDevice, qicut_browse_openfilm_library, qicut_list_openfilm_library_categories,
    qicut_openfilm_filter_catalog, qicut_openfilm_filter_effect,
};
use qicut_project::{
    QiCutAssetKind, QiCutAudioRole, QiCutClipMotionSlot, QiCutEffect, QiCutTimelineMovePreset,
    QiCutTimelineTransitionEdge, QiCutTimelineTransitionKind, QiCutTrackHeightPreset,
    QiCutTrackKind, qicut_builtin_input_transform_catalog, qicut_builtin_output_transform_catalog,
    qicut_clip_motion_preset_catalog,
};

const QICUT_CLASS_NAME: &[u16] = &[
    81, 105, 67, 117, 116, 68, 101, 115, 107, 116, 111, 112, 87, 105, 110, 100, 111, 119, 0,
];
const QICUT_MOUSE_BUTTON_MASK: usize = 0x0013;
const QICUT_MENU_TOGGLE_TIMELINE_SKIMMING: u32 = 0xD501;
const QICUT_MENU_FILL_SELECTED_GAPS: u32 = 0xD502;
const QICUT_MENU_CLOSE_GAP: u32 = 0xD503;
const QICUT_MENU_SPLIT_CLIP: u32 = 0xD504;
const QICUT_MENU_DELETE_CLIPS: u32 = 0xD505;
const QICUT_MENU_RIPPLE_DELETE_CLIPS: u32 = 0xD506;
const QICUT_MENU_DUPLICATE_CLIPS: u32 = 0xD507;
const QICUT_MENU_COPY_CLIPS: u32 = 0xD508;
const QICUT_MENU_RIPPLE_TRIM_START: u32 = 0xD509;
const QICUT_MENU_RIPPLE_TRIM_END: u32 = 0xD50A;
const QICUT_MENU_LINK_CLIPS: u32 = 0xD50B;
const QICUT_MENU_UNLINK_CLIPS: u32 = 0xD50C;
const QICUT_MENU_COMPOUND_CLIPS: u32 = 0xD50D;
const QICUT_MENU_PASTE_AT_POINT: u32 = 0xD50E;
const QICUT_MENU_TOGGLE_SPEED_MODE: u32 = 0xD50F;
const QICUT_MENU_REPLACE_CLIP_ASSET: u32 = 0xD510;
const QICUT_MENU_REMOVE_TIMELINE_TRANSITION: u32 = 0xD511;
const QICUT_MENU_ROLL_START_EARLIER: u32 = 0xD512;
const QICUT_MENU_ROLL_START_LATER: u32 = 0xD513;
const QICUT_MENU_ROLL_END_EARLIER: u32 = 0xD514;
const QICUT_MENU_ROLL_END_LATER: u32 = 0xD515;
const QICUT_MENU_TOGGLE_CLIPS_ENABLED: u32 = 0xD516;
const QICUT_MENU_COPY_ATTRIBUTES: u32 = 0xD520;
const QICUT_MENU_PASTE_ATTRIBUTES: u32 = 0xD521;
const QICUT_MENU_PASTE_ATTRIBUTE_PLACE: u32 = 0xD530;
const QICUT_MENU_PASTE_ATTRIBUTE_BLEND: u32 = 0xD531;
const QICUT_MENU_PASTE_ATTRIBUTE_MASK: u32 = 0xD532;
const QICUT_MENU_PASTE_ATTRIBUTE_VOLUME: u32 = 0xD533;
const QICUT_MENU_PASTE_ATTRIBUTE_FADE: u32 = 0xD534;
const QICUT_MENU_PASTE_ATTRIBUTE_APPLY: u32 = 0xD53F;
const QICUT_MENU_AUDIO_INPUT_DEVICE_BASE: u32 = 28_000;
const QICUT_MENU_RECORD_VOICE_OVER: u32 = 28_100;
static QICUT_MOUSE_LEAVE_TRACKED: AtomicBool = AtomicBool::new(false);
static QICUT_MEDIA_SEARCH_PLACEHOLDER: AtomicBool = AtomicBool::new(false);
static QICUT_EDIT_BACKGROUND_BRUSH: OnceLock<isize> = OnceLock::new();
static QICUT_STATIC_BACKGROUND_BRUSH: OnceLock<isize> = OnceLock::new();
static QICUT_PREVIEW_FULLSCREEN_RESTORE_MAXIMIZED: AtomicBool = AtomicBool::new(false);
pub(super) const QICUT_WM_REFRESH: u32 = 0x8000 + 41;
pub(super) const QICUT_WM_CAPTION_BATCH_SELECTION: u32 = 0x8000 + 48;
pub(super) const QICUT_WM_CAPTION_EDIT_SELECTION: u32 = 0x8000 + 50;
const QICUT_WM_CANVAS_GENERATION_FINISHED: u32 = 0x8000 + 42;
pub(super) const QICUT_WM_OPENFILM_IMPORT_FINISHED: u32 = 0x8000 + 49;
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
const QICUT_BUTTON_TOGGLE_MAGNET: u16 = 4127;
const QICUT_BUTTON_TOGGLE_LINKAGE: u16 = 4128;
const QICUT_BUTTON_OPENFILM_GENERATION: u16 = 4901;
const QICUT_BUTTON_PLAY_PAUSE: u16 = 4119;
const QICUT_BUTTON_REVIEW: u16 = 4120;
const QICUT_BUTTON_CANVAS: u16 = 4121;
const QICUT_BUTTON_LIBRARY: u16 = 4122;
const QICUT_BUTTON_TRANSITIONS: u16 = 4123;
const QICUT_BUTTON_LINKS: u16 = 4124;
const QICUT_BUTTON_AI_WORKSPACE: u16 = 4125;
const QICUT_BUTTON_PROJECT_PACKAGE: u16 = 4126;
const QICUT_BUTTON_IMPORT_OPENFILM: u16 = 4902;
const QICUT_BUTTON_PROJECT_VERSION_HISTORY: u16 = 4903;
const QICUT_BUTTON_MORE_COMMANDS: u16 = 4129;
const QICUT_MENU_BUTTON_BASE: u16 = 4130;
const QICUT_BUTTON_SHARE: u16 = 4137;
const QICUT_BUTTON_CLOSE_PROJECT: u16 = 4138;
const QICUT_MENU_BUTTON_LABELS: [&str; 7] =
    ["File", "Edit", "Clip", "Sequence", "View", "Window", "Help"];
const QICUT_BUTTON_UNDO: u16 = 4140;
const QICUT_BUTTON_REDO: u16 = 4141;
const QICUT_BUTTON_TIMELINE_SELECT: u16 = 4180;
const QICUT_BUTTON_TIMELINE_HAND: u16 = 4181;
const QICUT_BUTTON_TIMELINE_TEXT: u16 = 4182;
const QICUT_BUTTON_WINDOW_CLOSE: u16 = 4170;
const QICUT_BUTTON_WINDOW_MINIMIZE: u16 = 4171;
const QICUT_BUTTON_WINDOW_MAXIMIZE: u16 = 4172;
const QICUT_MENU_LUT_IMPORT: u32 = 1;
const QICUT_MENU_LUT_EXPORT: u32 = 19;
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
const QICUT_MENU_EXPORT_AUDIO_WAV: u32 = 14_300;
const QICUT_MENU_EXPORT_AUDIO_M4A: u32 = 14_301;
const QICUT_MENU_EXPORT_AUDIO_MP3: u32 = 14_302;
const QICUT_MENU_EXPORT_AUDIO_STEMS: u32 = 14_303;
const QICUT_MENU_EXPORT_AUDIO_TRACK_STEMS: u32 = 14_312;
const QICUT_MENU_EXPORT_GIF: u32 = 14_304;
const QICUT_MENU_EXPORT_STILL: u32 = 14_305;
const QICUT_MENU_EXPORT_STILLS: u32 = 14_306;
const QICUT_MENU_EXPORT_STILLS_PDF: u32 = 14_307;
const QICUT_MENU_EXPORT_STILLS_PPTX: u32 = 14_308;
const QICUT_MENU_SELECT_STILL_MOMENTS: u32 = 14_309;
const QICUT_MENU_EXPORT_EDL: u32 = 14_310;
const QICUT_MENU_EXPORT_EDL_BUNDLE: u32 = 14_313;
const QICUT_MENU_EXPORT_OPENFILM_PACKAGE: u32 = 14_314;
const QICUT_MENU_CONFIGURE_VIDEO_EXPORT: u32 = 14_311;
const QICUT_MENU_PROJECT_PACKAGE_EXPORT: u32 = 14_500;
const QICUT_MENU_PROJECT_PACKAGE_IMPORT: u32 = 14_501;
const QICUT_MENU_PROJECT_PLUGIN_INSTALL: u32 = 14_502;
const QICUT_MENU_PROJECT_PLUGIN_BASE: u32 = 14_520;
const QICUT_MENU_PROJECT_PLUGIN_UNINSTALL_BASE: u32 = 14_600;
const QICUT_MENU_PROJECT_PLUGIN_WORKBENCH_BASE: u32 = 0x6200_0000;
const QICUT_MENU_PLUGIN_ACTION_BASE: u32 = 0x6400_0000;
const QICUT_MENU_BUILTIN_WORKBENCH_BASE: u32 = 0x6300_0000;
const QICUT_MENU_ADD_CSS_DROP_SHADOW: u32 = 17;
const QICUT_MENU_COLOR_BALANCE: u32 = 18;
const QICUT_MENU_LAYER_FILTER_BASE: u32 = 30;
const QICUT_MENU_OPENFILM_FILTER_BASE: u32 = 12_000;
const QICUT_OPENFILM_FILTER_COUNT: u32 = 66;
const QICUT_MENU_LUT_APPLY_BASE: u32 = 1_000;
const QICUT_MENU_LUT_BUILTIN_INPUT_BASE: u32 = 0x0800_0000;
const QICUT_MENU_LUT_BUILTIN_OUTPUT_BASE: u32 = 0x0800_0010;
const QICUT_MENU_LUT_INPUT_BASE: u32 = 0x1000_0000;
const QICUT_MENU_LUT_OUTPUT_BASE: u32 = 0x2000_0000;
const QICUT_MENU_LUT_CLIP_OUTPUT_BASE: u32 = 0x3000_0000;
const QICUT_MENU_LUT_CLEAR_INPUT: u32 = 0x3800_0000;
const QICUT_MENU_LUT_CLEAR_OUTPUT: u32 = 0x3800_0001;
const QICUT_MENU_LUT_CLEAR_CLIP_OUTPUT: u32 = 0x3800_0002;
const QICUT_MENU_LUT_REMOVE_BASE: u32 = 0x4000_0000;
const QICUT_MENU_SOUND_BASE: u32 = 3_000;
const QICUT_MENU_CANVAS_TEMPLATE_BASE: u32 = 12_200;
const QICUT_MENU_CANVAS_TEMPLATE_INSTALL: u32 = 12_290;
const QICUT_MENU_CANVAS_TEMPLATE_EXPORT: u32 = 12_291;
const QICUT_MENU_CANVAS_COPY: u32 = 12_300;
const QICUT_MENU_CANVAS_CUT: u32 = 12_301;
const QICUT_MENU_CANVAS_DUPLICATE: u32 = 12_302;
const QICUT_MENU_CANVAS_PASTE: u32 = 12_303;
const QICUT_MENU_CANVAS_DELETE: u32 = 12_304;
const QICUT_MENU_CANVAS_ADD_SELECTED_ASSET: u32 = 12_305;
const QICUT_MENU_CANVAS_OUTPUT_BASE: u32 = 12_310;
const QICUT_MENU_CANVAS_OUTPUT_COUNT: u32 = 50;
const QICUT_MENU_CANVAS_HISTORY_BASE: u32 = 0x6000_0000;
const QICUT_MENU_CANVAS_HISTORY_COUNT: usize = 100;
const QICUT_MENU_CANVAS_UPLOAD_BASE: u32 = 0x6100_0000;
const QICUT_MENU_CANVAS_UPLOAD_COUNT: usize = 50;
const QICUT_MENU_CANVAS_NOTE_RESTORE_BASE: u32 = 0x7000_0000;
const QICUT_MENU_CANVAS_NOTE_REMOVE_BASE: u32 = 0x7001_0000;
const QICUT_MENU_CANVAS_NOTE_VERSION_COUNT: u32 = 50;
const QICUT_MENU_CANVAS_GENERATION_BASE: u32 = 12_400;
const QICUT_MENU_CANVAS_RUN_SELECTED_GENERATION: u32 = 12_405;
const QICUT_MENU_CANVAS_PROVIDER_BASE: u32 = 12_600;
const QICUT_MENU_TRANSITION_BASE: u32 = 14_000;
const QICUT_MENU_CLIP_MOTION_BASE: u32 = 16_000;
const QICUT_MENU_LINK_BASE: u32 = 14_100;
const QICUT_MENU_FREEZE_INSERT: u32 = 14_200;
const QICUT_MENU_FREEZE_OVERWRITE: u32 = 14_201;
const QICUT_MENU_TRANSCRIPT_CUT: u32 = 14_202;
const QICUT_MENU_VISION_CUTOUT_IMAGE: u32 = 14_203;
const QICUT_MENU_VISION_CUTOUT_VIDEO_PORTRAIT: u32 = 14_204;
const QICUT_MENU_VISION_CUTOUT_VIDEO_SUBJECT: u32 = 14_205;
const QICUT_MENU_VISION_CUTOUT_VIDEO_CHROMA: u32 = 14_206;
const QICUT_MENU_VISION_CUTOUT_VIDEO_VITMATTE: u32 = 14_207;
const QICUT_MENU_VISION_CUTOUT_VIDEO_FAST: u32 = 14_208;
const QICUT_MENU_VISION_PREVIEW_VIDEO_FAST: u32 = 14_209;
const QICUT_MENU_ADD_VIDEO_CUTOUT: u32 = 14_210;
const QICUT_MENU_VISION_PREVIEW_VIDEO_PORTRAIT: u32 = 14_210;
const QICUT_MENU_VISION_PREVIEW_VIDEO_SUBJECT: u32 = 14_211;
const QICUT_MENU_VISION_PREVIEW_VIDEO_CHROMA: u32 = 14_212;
const QICUT_MENU_VISION_PREVIEW_VIDEO_VITMATTE: u32 = 14_213;
const QICUT_MENU_ADD_FACE_RETOUCH: u32 = 14_214;
const QICUT_MENU_FACE_RETOUCH_COLORS: u32 = 14_215;
const QICUT_MENU_CAPTION_ANIMATION_BASE: u32 = 14_300;
const QICUT_MENU_CAPTION_LOOK_BASE: u32 = 14_324;
const QICUT_MENU_CAPTION_SAVED_LOOK_BASE: u32 = 14_344;
const QICUT_MENU_CAPTION_SAVE_LOOK: u32 = 14_368;
const QICUT_MENU_CAPTION_DELETE_LOOK_BASE: u32 = 14_369;
const QICUT_MENU_CAPTION_SAVED_LOOK_LIMIT: u32 = 24;
const QICUT_MENU_CAPTION_CUE_PLACEMENT_BASE: u32 = 14_404;
const QICUT_MENU_CAPTION_TRACK_PLACEMENT_BASE: u32 = 14_414;
const QICUT_MENU_OPENFILM_BASE: u32 = 5_000;
const QICUT_MENU_OPENFILM_CATEGORY_BASE: u32 = 6_000;
const QICUT_MENU_OPENFILM_GROUP_BASE: u32 = 6_100;
const QICUT_MENU_OPENFILM_PAGE_PREVIOUS: u32 = 6_200;
const QICUT_MENU_OPENFILM_PAGE_NEXT: u32 = 6_201;
const QICUT_MENU_OPENFILM_PREVIEW_BASE: u32 = 7_000;
const QICUT_MENU_OPENFILM_STOP_PREVIEW: u32 = 6_202;
const QICUT_MENU_OPENFILM_COMMUNITY: u32 = 6_208;
const QICUT_MENU_STOCK_MEDIA: u32 = 6_210;
const QICUT_MENU_LOCAL_INDEX_BUILD: u32 = 6_203;
const QICUT_MENU_LOCAL_INDEX_BROWSE: u32 = 6_204;
const QICUT_MENU_LOCAL_INDEX_PREVIOUS: u32 = 6_205;
const QICUT_MENU_LOCAL_INDEX_NEXT: u32 = 6_206;
const QICUT_MENU_LOCAL_INDEX_HIDE_GRID: u32 = 6_207;
const QICUT_MENU_OPEN_SAVED_MEDIA: u32 = 6_209;
const QICUT_MENU_LOCAL_INDEX_PREVIEW_BASE: u32 = 8_000;
const QICUT_MENU_LOCAL_INDEX_ITEM_BASE: u32 = 9_000;
const QICUT_LOCAL_INDEX_PAGE_SIZE: usize = 30;
pub(super) const QICUT_LOCAL_MEDIA_GRID_COLUMNS: usize = 3;
pub(super) const QICUT_LOCAL_MEDIA_GRID_TILE_WIDTH: i32 = 64;
pub(super) const QICUT_LOCAL_MEDIA_GRID_TILE_HEIGHT: i32 = 78;
pub(super) const QICUT_LOCAL_MEDIA_GRID_GAP: i32 = 3;
const QICUT_PLAYBACK_TIMER: usize = 1;
const QICUT_INSPECTOR_PREVIEW_TIMER: usize = 2;
const QICUT_AUDIO_RECORDING_TIMER: usize = 3;
const QICUT_PROJECT_PRESENCE_TIMER: usize = 4;
const QICUT_CONTROL_CAPTION_TEXT: u16 = 14201;
const QICUT_CONTROL_CAPTION_START: u16 = 14202;
const QICUT_CONTROL_CAPTION_END: u16 = 14203;
const QICUT_CONTROL_CAPTION_SAVE: u16 = 14204;
const QICUT_CONTROL_CAPTION_NEW: u16 = 14205;
const QICUT_CONTROL_CAPTION_STYLES_TEXT: u16 = 14206;
const QICUT_CONTROL_CAPTION_STYLES_TOGGLE: u16 = 14207;
const QICUT_CONTROL_CAPTION_STYLES_APPLY: u16 = 14208;
const QICUT_CONTROL_CAPTION_ANIMATION: u16 = 14209;
const QICUT_CONTROL_CAPTION_PLACEMENT: u16 = 14210;
const QICUT_CONTROL_CAPTION_STYLE_SCOPE: u16 = 14211;
const QICUT_CONTROL_CAPTION_VISUAL_FONT: u16 = 14290;
const QICUT_CONTROL_CAPTION_VISUAL_SIZE: u16 = 14291;
const QICUT_CONTROL_CAPTION_VISUAL_COLOR: u16 = 14292;
const QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND: u16 = 14293;
const QICUT_CONTROL_CAPTION_VISUAL_APPLY: u16 = 14294;
const QICUT_CONTROL_CAPTION_VISUAL_FONT_LABEL: u16 = 14295;
const QICUT_CONTROL_CAPTION_VISUAL_SIZE_LABEL: u16 = 14296;
const QICUT_CONTROL_CAPTION_VISUAL_COLOR_LABEL: u16 = 14297;
const QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_LABEL: u16 = 14298;
const QICUT_CONTROL_CAPTION_VISUAL_WEIGHT: u16 = 14400;
const QICUT_CONTROL_CAPTION_VISUAL_FONT_STYLE: u16 = 14401;
const QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE: u16 = 14402;
const QICUT_CONTROL_CAPTION_VISUAL_STRIKE: u16 = 14403;
const QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH: u16 = 14404;
const QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR: u16 = 14405;
const QICUT_CONTROL_CAPTION_VISUAL_WEIGHT_LABEL: u16 = 14406;
const QICUT_CONTROL_CAPTION_VISUAL_FONT_STYLE_LABEL: u16 = 14407;
const QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE_LABEL: u16 = 14408;
const QICUT_CONTROL_CAPTION_VISUAL_STRIKE_LABEL: u16 = 14409;
const QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH_LABEL: u16 = 14410;
const QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR_LABEL: u16 = 14411;
const QICUT_CONTROL_CAPTION_VISUAL_OPACITY: u16 = 14420;
const QICUT_CONTROL_CAPTION_VISUAL_LETTER_SPACING: u16 = 14421;
const QICUT_CONTROL_CAPTION_VISUAL_OPACITY_LABEL: u16 = 14422;
const QICUT_CONTROL_CAPTION_VISUAL_LETTER_SPACING_LABEL: u16 = 14423;
const QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET: u16 = 14430;
const QICUT_CONTROL_CAPTION_VISUAL_SHADOW_BLUR: u16 = 14431;
const QICUT_CONTROL_CAPTION_VISUAL_SHADOW_COLOR: u16 = 14432;
const QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET_LABEL: u16 = 14433;
const QICUT_CONTROL_CAPTION_VISUAL_SHADOW_BLUR_LABEL: u16 = 14434;
const QICUT_CONTROL_CAPTION_VISUAL_SHADOW_COLOR_LABEL: u16 = 14435;
const QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET_Y: u16 = 14436;
const QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET_Y_LABEL: u16 = 14437;
const QICUT_CONTROL_CAPTION_VISUAL_LINE_HEIGHT: u16 = 14442;
const QICUT_CONTROL_CAPTION_VISUAL_LINE_HEIGHT_LABEL: u16 = 14443;
const QICUT_CONTROL_CAPTION_VISUAL_FONT_STRETCH: u16 = 14444;
const QICUT_CONTROL_CAPTION_VISUAL_FONT_STRETCH_LABEL: u16 = 14445;
const QICUT_CONTROL_CAPTION_VISUAL_SMALL_CAPS: u16 = 14446;
const QICUT_CONTROL_CAPTION_VISUAL_SMALL_CAPS_LABEL: u16 = 14447;
const QICUT_CONTROL_CAPTION_VISUAL_TEXT_TRANSFORM: u16 = 14448;
const QICUT_CONTROL_CAPTION_VISUAL_TEXT_TRANSFORM_LABEL: u16 = 14449;
const QICUT_CONTROL_CAPTION_SETTINGS: u16 = 14440;
const QICUT_CONTROL_CAPTION_BROWSER: u16 = 14450;
const QICUT_CONTROL_CAPTION_SETTINGS_LABEL: u16 = 14441;
const QICUT_CONTROL_CAPTION_VISUAL_SHADOW_LAYERS: u16 = 14452;
const QICUT_CONTROL_CAPTION_VISUAL_SHADOW_LAYERS_LABEL: u16 = 14453;
const QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_RADIUS: u16 = 14454;
const QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_RADIUS_LABEL: u16 = 14455;
const QICUT_CONTROL_CAPTION_VISUAL_TEXT_ALIGN: u16 = 14456;
const QICUT_CONTROL_CAPTION_VISUAL_TEXT_ALIGN_LABEL: u16 = 14457;
const QICUT_CONTROL_CAPTION_VISUAL_TOGGLE: u16 = 14495;
const QICUT_OWNER_DRAW_CAPTION_BUTTONS: [u16; 10] = [
    QICUT_CONTROL_CAPTION_SAVE,
    QICUT_CONTROL_CAPTION_BROWSER,
    QICUT_CONTROL_CAPTION_NEW,
    QICUT_CONTROL_CAPTION_STYLES_TOGGLE,
    QICUT_CONTROL_CAPTION_VISUAL_TOGGLE,
    QICUT_CONTROL_CAPTION_STYLES_APPLY,
    QICUT_CONTROL_CAPTION_ANIMATION,
    QICUT_CONTROL_CAPTION_PLACEMENT,
    QICUT_CONTROL_CAPTION_VISUAL_APPLY,
    QICUT_CONTROL_CAPTION_STYLE_SCOPE,
];
const QICUT_EM_SETLIMITTEXT: u32 = 0x00c5;
const QICUT_CAPTION_STYLES_TEXT_LIMIT: usize = 65_536;
const QICUT_CAPTION_SHADOW_LAYERS_TEXT_LIMIT: usize = 8_192;
const QICUT_CONTROL_KEYFRAME_PROPERTY: u16 = 4210;
const QICUT_CONTROL_KEYFRAME_VALUE: u16 = 4211;
const QICUT_CONTROL_KEYFRAME_SET: u16 = 4212;
const QICUT_CONTROL_KEYFRAME_REMOVE: u16 = 4213;
const QICUT_CONTROL_STATIC_TRANSFORM_VALUE: u16 = 4214;
const QICUT_CONTROL_STATIC_TRANSFORM_APPLY: u16 = 4215;
const QICUT_CONTROL_KEYFRAME_EASING: u16 = 4216;
const QICUT_CONTROL_KEYFRAME_CURVE_MODE: u16 = 4217;
const QICUT_CONTROL_KEYFRAME_AUTO: u16 = 4218;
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
const QICUT_CONTROL_LAYER_MOVE_BACK: u16 = 4280;
const QICUT_CONTROL_LAYER_MOVE_FORWARD: u16 = 4281;
const QICUT_CONTROL_MEDIA_SEARCH: u16 = 4220;
const QICUT_CONTROL_MEDIA_PLACE: u16 = 4221;
const QICUT_CONTROL_MEDIA_RELINK: u16 = 4223;
const QICUT_CONTROL_MEDIA_LINK: u16 = 4224;
const QICUT_CONTROL_MEDIA_RELINK_LINK: u16 = 4225;
const QICUT_CONTROL_MEDIA_PROXY: u16 = 4226;
const QICUT_CONTROL_MEDIA_PREVIEW_STOP: u16 = 4227;
const QICUT_CONTROL_MEDIA_PREVIEW_PAUSE: u16 = 4228;
const QICUT_CONTROL_MEDIA_REMOVE: u16 = 4229;
const QICUT_CONTROL_SEQUENCE_SELECT: u16 = 4222;
const QICUT_CONTROL_SEQUENCE_NAME: u16 = 4230;
const QICUT_CONTROL_SEQUENCE_WIDTH: u16 = 4231;
const QICUT_CONTROL_SEQUENCE_HEIGHT: u16 = 4232;
const QICUT_CONTROL_SEQUENCE_FPS_NUMERATOR: u16 = 4233;
const QICUT_CONTROL_SEQUENCE_FPS_DENOMINATOR: u16 = 4234;
const QICUT_CONTROL_SEQUENCE_AUDIO_RATE: u16 = 4235;
const QICUT_CONTROL_SEQUENCE_SETTINGS_SAVE: u16 = 4236;
const QICUT_CONTROL_SEQUENCE_SETTINGS_CANCEL: u16 = 4237;
const QICUT_CONTROL_SEQUENCE_SETTINGS_REFRAME: u16 = 4282;
const QICUT_CONTROL_SEQUENCE_FRAME_PRESETS: u16 = 4283;
const QICUT_CONTROL_MEDIA_NAME: u16 = 4238;
const QICUT_CONTROL_MEDIA_NAME_APPLY: u16 = 4239;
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
const QICUT_CONTROL_PREVIEW_FIT: u16 = 4460;
const QICUT_CONTROL_PREVIEW_QUALITY: u16 = 4461;
const QICUT_CONTROL_PREVIEW_FULLSCREEN: u16 = 4462;
const QICUT_MENU_PREVIEW_ZOOM_BASE: u16 = 4470;
const QICUT_MENU_PREVIEW_QUALITY_BASE: u16 = 4480;
const QICUT_CONTROL_CANVAS_BOARD: u16 = 4250;
const QICUT_CONTROL_CANVAS_NEW_BOARD: u16 = 4251;
const QICUT_CONTROL_CANVAS_NEW_NOTE: u16 = 4252;
const QICUT_CONTROL_CANVAS_NEW_CUT: u16 = 4253;
const QICUT_CONTROL_CANVAS_LINK: u16 = 4254;
const QICUT_CONTROL_CANVAS_TO_TIMELINE: u16 = 4255;
const QICUT_CONTROL_CANVAS_DELETE_BOARD: u16 = 4256;
const QICUT_CONTROL_CANVAS_GROUP: u16 = 4257;
const QICUT_CONTROL_CANVAS_NEW_GENERATION: u16 = 4258;
const QICUT_CONTROL_CANVAS_TEMPLATE: u16 = 4259;
const QICUT_CONTROL_CANVAS_GRID_SNAP: u16 = 4265;
const QICUT_CONTROL_CANVAS_MODEL: u16 = 4263;
const QICUT_CONTROL_CANVAS_SERVICE_PICKER: u16 = 4264;
const QICUT_CONTROL_CANVAS_HISTORY: u16 = 4266;
const QICUT_CONTROL_CANVAS_MATERIAL_LIBRARY: u16 = 4267;
const QICUT_TRACK_CONTROL_BASE: u16 = 4300;
const QICUT_TRACK_CONTROL_COUNT: u16 = 25;
pub(super) fn qicut_media_panel_width() -> i32 {
    QICUT_MEDIA_PANEL_WIDTH.load(Ordering::Relaxed)
}
static QICUT_MEDIA_PANEL_WIDTH: std::sync::atomic::AtomicI32 =
    std::sync::atomic::AtomicI32::new(360);
static QICUT_WORKSPACE_LAYOUT_ERROR_REPORTED: AtomicBool = AtomicBool::new(false);

fn qicut_update_workspace_width(hwnd: HWND) {
    let mut client = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut client) } != 0 {
        if let Err(error) = qicut_workspace_splitters::qicut_workspace_splitter_initialize()
            && !QICUT_WORKSPACE_LAYOUT_ERROR_REPORTED.swap(true, Ordering::Relaxed)
        {
            qicut_set_status(format!(
                "Workspace layout preferences unavailable; using defaults: {error}"
            ));
        }
        let width = client.right.max(0);
        qicut_timeline::qicut_resize_timeline_for_window(client.bottom);
        qicut_editor::qicut_clamp_timeline_track_scroll_for_window();
        let inspector = qicut_editor::qicut_inspector_panel_width(width);
        let preferred = (width
            * qicut_workspace_splitters::qicut_workspace_media_panel_percent_tenths()
            / 1_000)
            .clamp(300, 760);
        let available = (width - inspector - 220).max(0);
        QICUT_MEDIA_PANEL_WIDTH.store(preferred.min(available), Ordering::Relaxed);
    }
}

fn qicut_relayout_workspace_children(hwnd: HWND) {
    unsafe {
        qicut_update_workspace_width(hwnd);
        qicut_editor::qicut_clear_timeline_skim_preview();
        qicut_layout_toolbar(hwnd);
        qicut_layout_preview_controls(hwnd);
        qicut_layout_media_controls(hwnd);
        qicut_transform_inspector::qicut_layout_controls(hwnd);
        qicut_layout_sequence_controls(hwnd);
        qicut_layout_sequence_settings_controls(hwnd);
        qicut_layout_track_state_controls(hwnd);
        qicut_layout_caption_controls(hwnd);
        qicut_layout_review_controls(hwnd);
        qicut_layout_canvas_controls(hwnd);
        qicut_layout_keyframe_controls(hwnd);
        qicut_layout_text_animation_controls(hwnd);
        qicut_apply_preview_fullscreen_child_visibility(hwnd);
    }
}

unsafe fn qicut_workspace_panel_splitter_at(
    hwnd: HWND,
    x: i32,
    y: i32,
) -> Option<qicut_workspace_splitters::QiCutWorkspaceSplitter> {
    let mut client = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut client) } == 0 {
        return None;
    }
    let inspector_width = qicut_editor::qicut_inspector_panel_width(client.right);
    qicut_workspace_splitters::qicut_workspace_splitter_hit_test(
        x,
        y,
        48,
        qicut_timeline::qicut_timeline_top(client.bottom).saturating_sub(8),
        qicut_media_panel_width(),
        client.right.saturating_sub(inspector_width),
    )
}
pub(super) const QICUT_TIMELINE_CONTENT_LEFT: i32 = 168;
const QICUT_MEDIA_LIST_TOP: i32 = 164;
const QICUT_MEDIA_PREVIEW_LIST_TOP: i32 = 230;
pub(super) fn qicut_media_list_top(preview_card_visible: bool) -> i32 {
    if preview_card_visible {
        QICUT_MEDIA_PREVIEW_LIST_TOP
    } else {
        QICUT_MEDIA_LIST_TOP
    }
}
pub(super) fn qicut_local_media_grid_top(media_list_top: i32) -> i32 {
    media_list_top + 36
}
pub(super) fn qicut_media_grid_column_divider(panel_width: i32) -> i32 {
    14 + (panel_width - 16).max(0) / QICUT_MEDIA_GRID_COLUMNS as i32
}
pub(super) fn qicut_media_image_height(panel_width: i32) -> i32 {
    (((panel_width - 20) / QICUT_MEDIA_GRID_COLUMNS as i32 - 7).max(1) / 2).max(48)
}
pub(super) fn qicut_media_row_height() -> i32 {
    qicut_media_image_height(qicut_media_panel_width()) + 29
}
pub(super) const QICUT_MEDIA_GRID_COLUMNS: usize = 2;
pub(super) const QICUT_MEDIA_BOTTOM_RESERVE: i32 =
    qicut_workspace_layout::QICUT_MEDIA_BOTTOM_RESERVE;
static QICUT_KEYFRAME_CURVE_MODE: AtomicBool = AtomicBool::new(false);
static QICUT_KEYFRAME_AUTO: AtomicBool = AtomicBool::new(false);
static QICUT_LIBRARY_PREVIEW_SEEKING: AtomicBool = AtomicBool::new(false);
static QICUT_CAPTION_STYLE_EDITOR_OPEN: AtomicBool = AtomicBool::new(false);
static QICUT_CAPTION_VISUAL_EDITOR_OPEN: AtomicBool = AtomicBool::new(false);

pub(super) fn qicut_run(manifest_path: Option<PathBuf>) -> Result<(), String> {
    let state = qicut_editor::qicut_initial_state();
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
            style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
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
            (WS_OVERLAPPEDWINDOW & !WS_CAPTION) | WS_CLIPCHILDREN,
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
        if std::env::var_os("QICUT_DESKTOP_BACKGROUND").as_deref()
            != Some(std::ffi::OsStr::new("1"))
        {
            ShowWindow(window, SW_SHOWMAXIMIZED);
        }
        if let Some(path) = manifest_path {
            qicut_editor::qicut_open_project(path)?;
        }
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
            if let Some(dialog) = qicut_custom_mask_css_dialog::qicut_dialog_window()
                && IsDialogMessageW(dialog, &message) != 0
            {
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

static QICUT_ZOOM_DRAG: AtomicBool = AtomicBool::new(false);

fn qicut_zoom_bar_input(hwnd: HWND, point: LPARAM, dragging: bool) -> bool {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let top = qicut_timeline::qicut_timeline_top(client.bottom);
    let Some(bar) = qicut_workspace_layout::QiCutZoomBar::new(client.right, top) else {
        return dragging;
    };
    let x = i32::from(point as i16);
    let y = i32::from((point >> 16) as i16);
    if !dragging && !(bar.top..bar.top + 28).contains(&y) {
        return false;
    }
    let Some(current) = qicut_editor::qicut_lock_state()
        .filter(|s| !s.canvas_panel_open && s.selected_sequence_id.is_some())
        .map(|s| s.timeline_zoom.max(1.0))
    else {
        return dragging;
    };
    match x - bar.left {
        _ if dragging => qicut_timeline::qicut_adjust_timeline_zoom_factor(bar.zoom(x) / current),
        0..24 => qicut_timeline::qicut_adjust_timeline_zoom_factor(1.0 / 1.6),
        24..144 => {
            unsafe { SetCapture(hwnd) };
            QICUT_ZOOM_DRAG.store(true, Ordering::Relaxed);
            qicut_timeline::qicut_adjust_timeline_zoom_factor(bar.zoom(x) / current);
        }
        144..168 => qicut_timeline::qicut_adjust_timeline_zoom_factor(1.6),
        172..204 => qicut_timeline::qicut_fit_timeline(),
        _ => return false,
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
    true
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
                qicut_update_workspace_width(hwnd);
                DragAcceptFiles(hwnd, 1);
                SetTimer(hwnd, QICUT_PLAYBACK_TIMER, 33, None);
                SetTimer(hwnd, QICUT_PROJECT_PRESENCE_TIMER, 3_000, None);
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
                qicut_composition_workspace::qicut_create_controls(hwnd);
                qicut_create_media_controls(hwnd);
                qicut_transform_inspector::qicut_create_controls(hwnd);
                qicut_create_track_state_controls(hwnd);
                qicut_layout_media_controls(hwnd);
                qicut_sync_media_name_control(hwnd);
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
            WM_DROPFILES => {
                match qicut_shell_file_drop::qicut_take_dropped_paths(wparam as HDROP) {
                    Ok(drop) => {
                        let paths = drop.paths;
                        let folder_target = drop
                            .client_point
                            .and_then(|(x, y)| qicut_media_folder_card_id_at(hwnd, x, y));
                        let result = if let Some(folder_id) = folder_target {
                            qicut_editor::qicut_spawn_import_files_into_folder(
                                hwnd, paths, folder_id,
                            )
                        } else {
                            let timeline_target = drop.client_point.and_then(|(x, y)| {
                                let mut client = RECT::default();
                                GetClientRect(hwnd, &mut client);
                                qicut_editor::qicut_shell_drop_timeline_target(
                                    x,
                                    y,
                                    client.right,
                                    client.bottom,
                                )
                            });
                            if let Some((track_id, start_us, snap_tolerance_us)) = timeline_target {
                                qicut_editor::qicut_spawn_import_files_at_timeline(
                                    hwnd,
                                    paths,
                                    track_id,
                                    start_us,
                                    snap_tolerance_us,
                                )
                            } else {
                                qicut_editor::qicut_spawn_import_files(hwnd, paths)
                            }
                        };
                        if let Err(error) = result {
                            qicut_set_status(format!("Explorer media import failed: {error}"));
                        }
                    }
                    Err(error) => qicut_set_status(format!("Explorer file drop failed: {error}")),
                }
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_SIZE => {
                qicut_relayout_workspace_children(hwnd);
                0
            }
            WM_NCCALCSIZE => 0,
            WM_NCHITTEST => {
                if qicut_editor::qicut_preview_fullscreen_active() {
                    return HTCLIENT as LRESULT;
                }
                let mut point = POINT {
                    x: lparam as i16 as i32,
                    y: (lparam >> 16) as i16 as i32,
                };
                ScreenToClient(hwnd, &mut point);
                let mut client = RECT::default();
                GetClientRect(hwnd, &mut client);
                qicut_window_chrome::qicut_resize_hit_test(
                    point.x,
                    point.y,
                    client.right,
                    client.bottom,
                    IsZoomed(hwnd) != 0,
                )
                .unwrap_or(HTCLIENT as LRESULT)
            }
            WM_SETCURSOR if lparam as u16 == HTCLIENT as u16 => {
                let mut point = POINT::default();
                if GetCursorPos(&mut point) != 0 {
                    ScreenToClient(hwnd, &mut point);
                    if qicut_workspace_splitters::qicut_workspace_splitter_active()
                        || qicut_workspace_panel_splitter_at(hwnd, point.x, point.y).is_some()
                    {
                        SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
                        return 1;
                    }
                    let hovered_tab = if GetKeyState(VK_LBUTTON as i32) >= 0 {
                        qicut_library_tab_hover_at(point.x, point.y)
                    } else {
                        None
                    };
                    if qicut_set_library_tab_hover(hovered_tab) {
                        InvalidateRect(hwnd, null(), 0);
                    }
                    if hovered_tab.is_some() {
                        SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                        return 1;
                    }
                }
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            WM_TIMER if wparam == QICUT_INSPECTOR_PREVIEW_TIMER => {
                KillTimer(hwnd, QICUT_INSPECTOR_PREVIEW_TIMER);
                let playback_active = qicut_editor::qicut_playback_active();
                let preview_needed = qicut_editor::qicut_lock_state().is_some_and(|state| {
                    !state.busy
                        && !playback_active
                        && state.preview.is_none()
                        && state.project.is_some()
                        && state.selected_sequence_id.is_some()
                });
                if preview_needed && let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                    qicut_set_status(format!("Preview unavailable: {error}"));
                }
                0
            }
            WM_TIMER if wparam == QICUT_AUDIO_RECORDING_TIMER => {
                if !qicut_editor::qicut_voice_over_recording_active() {
                    KillTimer(hwnd, QICUT_AUDIO_RECORDING_TIMER);
                }
                let area = RECT {
                    left: 0,
                    top: 128,
                    right: qicut_media_panel_width(),
                    bottom: 206,
                };
                InvalidateRect(hwnd, &area, 0);
                0
            }
            WM_TIMER if wparam == QICUT_PROJECT_PRESENCE_TIMER => {
                if qicut_editor::qicut_refresh_project_presence() {
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_TIMER if wparam == QICUT_PLAYBACK_TIMER => {
                if let Some(result) = qicut_editor::qicut_poll_open_project() {
                    match result {
                        Ok(()) => {
                            qicut_layout_toolbar(hwnd);
                            qicut_sync_canvas_button(hwnd);
                            qicut_sync_review_button(hwnd);
                            qicut_sync_playback_button(hwnd);
                            qicut_sync_text_animation_controls(hwnd);
                            qicut_layout_text_animation_controls(hwnd);
                            if qicut_editor::qicut_lock_state()
                                .is_some_and(|s| s.selected_sequence_id.is_some())
                                && let Err(error) = qicut_editor::qicut_spawn_preview(hwnd)
                            {
                                qicut_set_status(format!("Preview unavailable: {error}"));
                            }
                        }
                        Err(error) => qicut_set_status(format!("Could not open project: {error}")),
                    }
                    PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0);
                    return 0;
                }
                let external_project_changed = qicut_editor::qicut_poll_external_project();
                qicut_editor::qicut_refresh_external_preview(hwnd);
                qicut_editor::qicut_publish_desktop_context();
                let was_playing = qicut_editor::qicut_playback_active();
                let changed = qicut_editor::qicut_playback_tick();
                let shuttle_changed = qicut_timeline_navigation::qicut_shuttle_tick(hwnd);
                let library_preview_changed = qicut_editor::qicut_library_preview_tick();
                qicut_color_scopes_view::qicut_request_color_scopes(hwnd);
                let is_playing = qicut_editor::qicut_playback_active();
                if was_playing != is_playing {
                    qicut_sync_playback_button(hwnd);
                }
                if changed || shuttle_changed || external_project_changed || library_preview_changed
                {
                    InvalidateRect(hwnd, null(), 0);
                }
                if library_preview_changed {
                    qicut_layout_media_controls(hwnd);
                }
                if external_project_changed {
                    qicut_layout_preview_controls(hwnd);
                    qicut_sync_review_button(hwnd);
                    qicut_sync_canvas_button(hwnd);
                    qicut_layout_track_state_controls(hwnd);
                    qicut_layout_sequence_controls(hwnd);
                    qicut_layout_sequence_settings_controls(hwnd);
                    qicut_layout_caption_controls(hwnd);
                    qicut_layout_review_controls(hwnd);
                    qicut_layout_canvas_controls(hwnd);
                    qicut_sync_caption_controls(hwnd);
                    if QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed)
                        || QICUT_CAPTION_VISUAL_EDITOR_OPEN.load(Ordering::Relaxed)
                    {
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
                let inspector_revision_before = qicut_active_project_revision();
                if qicut_transform_inspector::qicut_handle_notification(hwnd, command, notification)
                {
                    qicut_schedule_inspector_preview(hwnd, inspector_revision_before);
                    return 0;
                }
                if notification == 0 {
                    match command {
                        QICUT_BUTTON_WINDOW_CLOSE => {
                            DestroyWindow(hwnd);
                            return 0;
                        }
                        QICUT_BUTTON_WINDOW_MINIMIZE => {
                            ShowWindow(hwnd, SW_MINIMIZE);
                            return 0;
                        }
                        QICUT_BUTTON_WINDOW_MAXIMIZE => {
                            ShowWindow(
                                hwnd,
                                if IsZoomed(hwnd) != 0 {
                                    SW_RESTORE
                                } else {
                                    SW_MAXIMIZE
                                },
                            );
                            return 0;
                        }
                        _ => {}
                    }
                }
                if command == QICUT_CONTROL_MEDIA_PREVIEW_STOP && notification == 0 {
                    qicut_editor::qicut_stop_library_preview();
                    qicut_layout_media_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if command == QICUT_CONTROL_MEDIA_PREVIEW_PAUSE && notification == 0 {
                    if let Err(error) = qicut_editor::qicut_toggle_library_preview_pause() {
                        qicut_set_status(format!("Audio preview could not change state: {error}"));
                    }
                    qicut_layout_media_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if command == QICUT_CONTROL_MEDIA_SEARCH && notification == EN_SETFOCUS as u16 {
                    if QICUT_MEDIA_SEARCH_PLACEHOLDER.swap(false, Ordering::Relaxed) {
                        SetWindowTextW(
                            GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_SEARCH)),
                            qicut_wide("").as_ptr(),
                        );
                    }
                    return 0;
                }
                if command == QICUT_CONTROL_MEDIA_SEARCH && notification == EN_KILLFOCUS as u16 {
                    let search_is_empty = qicut_read_control_text(hwnd, QICUT_CONTROL_MEDIA_SEARCH)
                        .is_ok_and(|search| search.is_empty());
                    if search_is_empty {
                        QICUT_MEDIA_SEARCH_PLACEHOLDER.store(true, Ordering::Relaxed);
                        let library_tab =
                            qicut_editor::qicut_lock_state().map_or(0, |state| state.library_tab);
                        SetWindowTextW(
                            GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_SEARCH)),
                            qicut_wide(qicut_library_search_placeholder(library_tab)).as_ptr(),
                        );
                    }
                    return 0;
                }
                if command == QICUT_CONTROL_MEDIA_SEARCH && notification == EN_CHANGE as u16 {
                    if !QICUT_MEDIA_SEARCH_PLACEHOLDER.load(Ordering::Relaxed)
                        && let Ok(search) = qicut_read_control_text(hwnd, command)
                    {
                        let library_tab =
                            qicut_editor::qicut_lock_state().map_or(0, |state| state.library_tab);
                        if library_tab == 0 {
                            qicut_editor::qicut_update_media_search(search);
                        } else {
                            qicut_editor::qicut_update_library_search(search);
                        }
                    }
                    qicut_layout_media_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if command == QICUT_CONTROL_MEDIA_NAME && notification == EN_CHANGE as u16 {
                    return 0;
                }
                if command == QICUT_CONTROL_KEYFRAME_PROPERTY
                    && notification == CBN_SELCHANGE as u16
                {
                    if qicut_editor::qicut_selected_clip_is_composition()
                        && matches!(
                            qicut_selected_keyframe_property(hwnd),
                            qicut_project::QiCutAnimatedProperty::AudioGain
                                | qicut_project::QiCutAnimatedProperty::AudioPan
                        )
                    {
                        qicut_set_keyframe_property(
                            hwnd,
                            qicut_project::QiCutAnimatedProperty::Position,
                        );
                    }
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
                    if index >= 0 {
                        let is_layer_effects =
                            qicut_editor::qicut_lock_state().is_some_and(|state| {
                                state.inspector_mode
                                    == qicut_editor::QiCutDesktopInspectorMode::LayerEffects
                            });
                        let is_composition_animation =
                            qicut_editor::qicut_lock_state().is_some_and(|state| {
                                state.inspector_mode
                                    == qicut_editor::QiCutDesktopInspectorMode::Animation
                            }) && qicut_editor::qicut_selected_clip_is_composition();
                        let selection = if is_layer_effects {
                            qicut_editor::qicut_select_composition_layer(index as usize)
                        } else if is_composition_animation {
                            if index == 0 {
                                qicut_editor::qicut_set_composition_layer_animation_target(false)
                            } else {
                                qicut_editor::qicut_set_composition_layer_animation_target(true)
                                    .and_then(|()| {
                                        qicut_editor::qicut_select_composition_layer(
                                            index as usize - 1,
                                        )
                                    })
                            }
                        } else {
                            qicut_editor::qicut_select_composition_text_layer(index as usize)
                        };
                        if let Err(error) = selection {
                            qicut_set_status(format!(
                                "Could not select composition layer: {error}"
                            ));
                        }
                    }
                    qicut_sync_text_animation_controls(hwnd);
                    qicut_sync_keyframe_controls(hwnd);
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
                    if index >= 0 {
                        match qicut_editor::qicut_switch_canvas_board(index as usize) {
                            Ok(()) => qicut_fit_canvas_in_window(hwnd),
                            Err(error) => {
                                qicut_set_status(format!("Could not switch Canvas board: {error}"));
                            }
                        }
                    }
                    qicut_sync_review_controls(hwnd);
                    qicut_layout_canvas_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_composition_workspace::qicut_handle_notification(
                    hwnd,
                    command,
                    notification,
                ) {
                    return 0;
                }
                if qicut_handle_caption_font_notification(hwnd, command, notification) {
                    return 0;
                }
                if command == QICUT_CONTROL_CAPTION_STYLES_TEXT
                    && notification == EN_CHANGE as u16
                    && QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed)
                {
                    let preview_result = qicut_read_control_text(hwnd, command)
                        .and_then(|css| qicut_editor::qicut_preview_caption_styles(hwnd, &css));
                    if let Err(error) = preview_result {
                        qicut_editor::qicut_cancel_font_preview(hwnd);
                        qicut_set_status(format!("Caption CSS preview: {error}"));
                    }
                    return 0;
                }
                if notification != 0 {
                    return 0;
                }
                if qicut_composition_workspace::qicut_handle_command(hwnd, command) {
                    return 0;
                }
                qicut_handle_command(hwnd, command);
                qicut_layout_toolbar(hwnd);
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
                qicut_apply_preview_fullscreen_child_visibility(hwnd);
                qicut_sync_playback_button(hwnd);
                qicut_sync_review_button(hwnd);
                qicut_sync_canvas_button(hwnd);
                if command == QICUT_BUTTON_SEQUENCE_SETTINGS {
                    qicut_sync_sequence_settings_controls(hwnd);
                    SetFocus(GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_NAME)));
                } else if command != QICUT_BUTTON_AI_WORKSPACE {
                    SetFocus(hwnd);
                }
                if QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed)
                    || QICUT_CAPTION_VISUAL_EDITOR_OPEN.load(Ordering::Relaxed)
                {
                    qicut_sync_caption_style_controls(hwnd);
                }
                0
            }
            WM_CTLCOLOREDIT => {
                let dc = wparam as HDC;
                let is_placeholder = lparam as HWND
                    == GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_SEARCH))
                    && QICUT_MEDIA_SEARCH_PLACEHOLDER.load(Ordering::Relaxed);
                SetTextColor(
                    dc,
                    if is_placeholder {
                        qicut_workspace_layout::QICUT_TEXT_MUTED
                    } else {
                        qicut_workspace_layout::QICUT_TEXT
                    },
                );
                SetBkColor(dc, qicut_workspace_layout::QICUT_CANVAS);
                *QICUT_EDIT_BACKGROUND_BRUSH
                    .get_or_init(|| CreateSolidBrush(qicut_workspace_layout::QICUT_CANVAS) as isize)
            }
            WM_CTLCOLORSTATIC => {
                let dc = wparam as HDC;
                SetTextColor(dc, qicut_workspace_layout::QICUT_TEXT_MUTED);
                SetBkMode(dc, TRANSPARENT as i32);
                *QICUT_STATIC_BACKGROUND_BRUSH
                    .get_or_init(|| CreateSolidBrush(qicut_workspace_layout::QICUT_PANEL) as isize)
            }
            WM_DRAWITEM => {
                if qicut_toolbar::qicut_draw_item(wparam as u16, lparam as *const DRAWITEMSTRUCT)
                    || qicut_font_picker::qicut_draw_item(
                        wparam as u16,
                        lparam as *const DRAWITEMSTRUCT,
                    )
                {
                    1
                } else {
                    DefWindowProcW(hwnd, message, wparam, lparam)
                }
            }
            WM_LBUTTONDOWN => {
                if qicut_editor::qicut_preview_fullscreen_active() {
                    if GetKeyState(VK_SHIFT as i32) < 0 && qicut_begin_preview_pan_at(hwnd, lparam)
                    {
                        SetCapture(hwnd);
                        InvalidateRect(hwnd, null(), 0);
                    }
                    return 0;
                }
                let y = (lparam >> 16) as i16 as i32;
                let x = lparam as i16 as i32;
                let mut client = RECT::default();
                GetClientRect(hwnd, &mut client);
                if (client.right - 338..client.right - 230).contains(&x)
                    && (4..44).contains(&y)
                    && let Some(summary) = qicut_editor::qicut_project_presence_summary()
                {
                    qicut_set_status(summary);
                    return 0;
                }
                if qicut_window_chrome::qicut_is_chrome_drag_point(y) {
                    ReleaseCapture();
                    SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION as WPARAM, 0);
                    return 0;
                }
                if qicut_handle_project_hub_click(hwnd, lparam) {
                    return 0;
                }
                if let Some(splitter) =
                    qicut_workspace_panel_splitter_at(hwnd, (lparam as i16) as i32, y)
                    && qicut_workspace_splitters::qicut_workspace_splitter_begin(
                        splitter,
                        qicut_editor::qicut_inspector_is_wide(),
                    )
                {
                    SetCapture(hwnd);
                    return 0;
                }
                if qicut_zoom_bar_input(hwnd, lparam, false) {
                    return 0;
                }
                if qicut_begin_timeline_hand_pan_at(hwnd, lparam) {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if GetKeyState(VK_SHIFT as i32) < 0 && qicut_begin_preview_pan_at(hwnd, lparam) {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_clear_timeline_skim_preview() {
                    InvalidateRect(hwnd, null(), 0);
                }
                let click_x = (lparam as i16) as i32;
                let click_y = ((lparam >> 16) as i16) as i32;
                if (16..48).contains(&click_x) && (94..126).contains(&click_y) {
                    SetFocus(GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_SEARCH)));
                    return 0;
                }
                SetFocus(hwnd);
                if qicut_color_white_balance_view::qicut_handle_preview_point_click(
                    hwnd,
                    (lparam as i16) as i32,
                    ((lparam >> 16) as i16) as i32,
                ) {
                    return 0;
                }
                let mut scope_client = RECT::default();
                GetClientRect(hwnd, &mut scope_client);
                let scope_view = qicut_editor::qicut_lock_state().and_then(|state| {
                    qicut_paint::qicut_color_scope_sidecar_bounds(
                        &state,
                        scope_client.right,
                        scope_client.bottom,
                    )
                    .and_then(|bounds| {
                        qicut_color_scopes_view::qicut_scope_sidecar_view_from_click(
                            (lparam as i16) as i32,
                            ((lparam >> 16) as i16) as i32,
                            bounds,
                        )
                    })
                });
                if let Some(view) = scope_view {
                    qicut_color_scopes_view::qicut_set_color_scope_view(view);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_color_match_value_entry_active()
                    && let Err(error) = qicut_editor::qicut_commit_color_match_value_entry()
                {
                    qicut_editor::qicut_cancel_color_match_value_entry();
                    qicut_set_status(format!("Color match value edit cancelled: {error}"));
                }
                if qicut_begin_timeline_panel_resize(hwnd, lparam) {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if let Some(position_us) = qicut_library_preview_seek_from_point(
                    hwnd,
                    (lparam as i16) as i32,
                    ((lparam >> 16) as i16) as i32,
                ) && qicut_editor::qicut_begin_library_preview_seek()
                {
                    QICUT_LIBRARY_PREVIEW_SEEKING.store(true, Ordering::Relaxed);
                    qicut_editor::qicut_update_library_preview_seek(position_us);
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_handle_library_tabs(hwnd, lparam) {
                    return 0;
                }
                if qicut_handle_media_click(hwnd, lparam) {
                    if qicut_editor::qicut_timeline_asset_drop_active() {
                        SetCapture(hwnd);
                    }
                    qicut_layout_media_controls(hwnd);
                    qicut_sync_media_name_control(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                let canvas_x = (lparam as i16) as i32;
                let canvas_y = ((lparam >> 16) as i16) as i32;
                let canvas_content = RECT {
                    left: qicut_media_panel_width(),
                    top: 46,
                    right: (scope_client.right - 280).max(400),
                    bottom: (scope_client.bottom - 24).max(100),
                };
                if qicut_canvas_viewport::qicut_handle_canvas_outline_click(
                    canvas_x,
                    canvas_y,
                    canvas_content,
                    scope_client.right,
                    scope_client.bottom,
                ) {
                    qicut_layout_canvas_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_canvas_viewport::qicut_handle_canvas_view_control_click(
                    canvas_x,
                    canvas_y,
                    scope_client.right,
                    scope_client.bottom,
                ) {
                    qicut_layout_canvas_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_canvas_viewport::qicut_begin_canvas_minimap_drag(
                    canvas_x,
                    canvas_y,
                    scope_client.right,
                    scope_client.bottom,
                ) {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_begin_canvas_node_resize(canvas_x, canvas_y) {
                    SetCapture(hwnd);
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
                if qicut_handle_color_shot_pick_click(hwnd, lparam) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_color_shot_scrub::qicut_begin(hwnd, lparam) {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                let screen_x = (lparam as i16) as i32;
                let screen_y = ((lparam >> 16) as i16) as i32;
                if qicut_preview_viewport_contains(hwnd, screen_x, screen_y)
                    && let Some(image_rect) = qicut_review_image_rect(hwnd)
                {
                    match qicut_editor::qicut_begin_selected_clip_crop_drag(
                        image_rect, screen_x, screen_y,
                    ) {
                        Ok(true) => {
                            SetCapture(hwnd);
                            InvalidateRect(hwnd, null(), 0);
                            return 0;
                        }
                        Ok(false) => {}
                        Err(error) => {
                            qicut_set_status(format!("Clip crop drag unavailable: {error}"));
                        }
                    }
                    match qicut_editor::qicut_begin_selected_clip_mask_drag(
                        image_rect,
                        screen_x,
                        screen_y,
                        QICUT_KEYFRAME_AUTO.load(Ordering::Relaxed),
                    ) {
                        Ok(true) => {
                            SetCapture(hwnd);
                            InvalidateRect(hwnd, null(), 0);
                            return 0;
                        }
                        Ok(false) => {}
                        Err(error) => {
                            qicut_set_status(format!("Clip mask transform unavailable: {error}"));
                        }
                    }
                    match qicut_editor::qicut_begin_selected_clip_transform_drag(
                        image_rect,
                        screen_x,
                        screen_y,
                        QICUT_KEYFRAME_AUTO.load(Ordering::Relaxed),
                    ) {
                        Ok(true) => {
                            SetCapture(hwnd);
                            InvalidateRect(hwnd, null(), 0);
                            return 0;
                        }
                        Ok(false) => {}
                        Err(error) => {
                            qicut_set_status(format!("Clip transform unavailable: {error}"));
                        }
                    }
                    match qicut_editor::qicut_begin_selected_clip_position_drag(
                        image_rect,
                        screen_x,
                        screen_y,
                        QICUT_KEYFRAME_AUTO.load(Ordering::Relaxed),
                    ) {
                        Ok(true) => {
                            SetCapture(hwnd);
                            InvalidateRect(hwnd, null(), 0);
                            return 0;
                        }
                        Ok(false) => {}
                        Err(error) => {
                            qicut_set_status(format!("Clip position drag unavailable: {error}"));
                        }
                    }
                    match qicut_editor::qicut_begin_selected_composition_layer_transform_drag(
                        image_rect,
                        screen_x,
                        screen_y,
                        QICUT_KEYFRAME_AUTO.load(Ordering::Relaxed),
                    ) {
                        Ok(true) => {
                            SetCapture(hwnd);
                            InvalidateRect(hwnd, null(), 0);
                            return 0;
                        }
                        Ok(false) => {}
                        Err(error) => {
                            qicut_set_status(format!("Layer transform unavailable: {error}"));
                        }
                    }
                    if let Some(layer_index) =
                        qicut_editor::qicut_hit_test_selected_composition_layer(
                            image_rect, screen_x, screen_y,
                        )
                    {
                        if qicut_editor::qicut_selected_composition_layer_index()
                            != Some(layer_index)
                        {
                            if let Err(error) =
                                qicut_editor::qicut_select_composition_layer(layer_index)
                            {
                                qicut_set_status(format!("Layer selection failed: {error}"));
                                InvalidateRect(hwnd, null(), 0);
                                return 0;
                            }
                            qicut_sync_text_animation_controls(hwnd);
                        }
                        match qicut_editor::qicut_begin_selected_composition_layer_drag(
                            image_rect,
                            screen_x,
                            screen_y,
                            QICUT_KEYFRAME_AUTO.load(Ordering::Relaxed),
                        ) {
                            Ok(true) => {
                                SetCapture(hwnd);
                                InvalidateRect(hwnd, null(), 0);
                                return 0;
                            }
                            Ok(false) => {}
                            Err(error) => {
                                qicut_set_status(format!("Layer movement unavailable: {error}"));
                            }
                        }
                    }
                }
                if qicut_preview_viewport_contains(hwnd, screen_x, screen_y)
                    && qicut_begin_review_region_drag(hwnd, lparam)
                {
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
                let inspector_revision_before = qicut_active_project_revision();
                if qicut_handle_inspector_click(hwnd, lparam) {
                    qicut_transform_inspector::qicut_layout_controls(hwnd);
                    qicut_sync_playback_button(hwnd);
                    qicut_sync_keyframe_controls(hwnd);
                    qicut_sync_text_animation_controls(hwnd);
                    qicut_schedule_inspector_preview(hwnd, inspector_revision_before);
                    return 0;
                }
                if qicut_source_bar::qicut_begin(hwnd, lparam) {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_begin_track_height_resize(hwnd, lparam) {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_begin_track_reorder(hwnd, lparam) {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_handle_timeline_transition_click(hwnd, lparam) {
                    if qicut_editor::qicut_timeline_transition_drag_active() {
                        SetCapture(hwnd);
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_begin_timeline_audio_gain_drag(hwnd, lparam) {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_begin_timeline_fade_drag(hwnd, lparam) {
                    SetCapture(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                let caption_preview_context_before =
                    qicut_editor::qicut_lock_state().map(|state| {
                        (
                            state.selected_sequence_id.clone(),
                            state.selected_track_id.clone(),
                            state.selected_caption_id.clone(),
                            state.playhead_us,
                        )
                    });
                let caption_style_track_before =
                    qicut_editor::qicut_selected_caption_styles().map(|(track_id, _, _)| track_id);
                if qicut_handle_timeline_click(hwnd, lparam) {
                    SetCapture(hwnd);
                    qicut_transform_inspector::qicut_layout_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                }
                let caption_preview_context_after = qicut_editor::qicut_lock_state().map(|state| {
                    (
                        state.selected_sequence_id.clone(),
                        state.selected_track_id.clone(),
                        state.selected_caption_id.clone(),
                        state.playhead_us,
                    )
                });
                if caption_preview_context_before != caption_preview_context_after {
                    qicut_editor::qicut_cancel_font_preview(hwnd);
                }
                qicut_sync_playback_button(hwnd);
                qicut_layout_track_state_controls(hwnd);
                qicut_layout_caption_controls(hwnd);
                qicut_sync_caption_controls(hwnd);
                if QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed)
                    || QICUT_CAPTION_VISUAL_EDITOR_OPEN.load(Ordering::Relaxed)
                {
                    let caption_style_track_after = qicut_editor::qicut_selected_caption_styles()
                        .map(|(track_id, _, _)| track_id);
                    let sequence_before = caption_preview_context_before
                        .as_ref()
                        .and_then(|context| context.0.as_ref());
                    let sequence_after = caption_preview_context_after
                        .as_ref()
                        .and_then(|context| context.0.as_ref());
                    let caption_before = caption_preview_context_before
                        .as_ref()
                        .and_then(|context| context.2.as_ref());
                    let caption_after = caption_preview_context_after
                        .as_ref()
                        .and_then(|context| context.2.as_ref());
                    if sequence_before != sequence_after
                        || caption_style_track_before != caption_style_track_after
                    {
                        qicut_sync_caption_style_controls(hwnd);
                    } else if caption_before != caption_after {
                        qicut_sync_caption_visual_controls(hwnd);
                    }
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
                if qicut_editor::qicut_preview_fullscreen_active() {
                    if qicut_editor::qicut_preview_pan_active() {
                        qicut_editor::qicut_update_preview_pan(
                            (lparam as i16) as i32,
                            ((lparam >> 16) as i16) as i32,
                        );
                        InvalidateRect(hwnd, null(), 0);
                    }
                    return 0;
                }
                if QICUT_ZOOM_DRAG.load(Ordering::Relaxed) {
                    qicut_zoom_bar_input(hwnd, lparam, true);
                    return 0;
                }
                qicut_track_mouse_leave(hwnd);
                let mut client = RECT::default();
                GetClientRect(hwnd, &mut client);
                let library_tab_hover = if GetKeyState(VK_LBUTTON as i32) >= 0 {
                    qicut_library_tab_hover_at(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    )
                } else {
                    None
                };
                if qicut_set_library_tab_hover(library_tab_hover) {
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_workspace_splitters::qicut_workspace_splitter_update(
                    (lparam as i16) as i32,
                    client.right,
                    qicut_media_panel_width(),
                    qicut_editor::qicut_inspector_panel_width(client.right),
                ) {
                    qicut_relayout_workspace_children(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_preview_pan_active() {
                    qicut_editor::qicut_update_preview_pan(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_hand_pan_active() {
                    qicut_editor::qicut_update_timeline_hand_pan((lparam as i16) as i32);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_canvas_viewport::qicut_canvas_minimap_drag_active() {
                    qicut_canvas_viewport::qicut_update_canvas_minimap_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                        client.right,
                        client.bottom,
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_canvas_node_resize_active() {
                    qicut_editor::qicut_update_canvas_node_resize(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_canvas_marquee_active() {
                    qicut_editor::qicut_update_canvas_marquee(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_color_style_strength_drag_active() {
                    if let Err(error) = qicut_editor::qicut_update_color_style_strength_drag(
                        hwnd,
                        (lparam as i16) as i32,
                    ) {
                        qicut_editor::qicut_cancel_color_style_strength_drag();
                        ReleaseCapture();
                        qicut_set_status(format!("Style strength adjustment cancelled: {error}"));
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_handle_color_styles_inspector_hover(
                    hwnd,
                    (lparam as i16) as i32,
                    ((lparam >> 16) as i16) as i32,
                    client.right,
                    client.bottom,
                ) {
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_color_shot_scrub::qicut_update(hwnd, (lparam as i16) as i32) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_source_bar::qicut_update(hwnd, (lparam as i16) as i32) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                let timeline_hover_changed =
                    qicut_editor::qicut_update_timeline_hover_track_pointer(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                        client.right,
                        client.bottom,
                    );
                if timeline_hover_changed {
                    InvalidateRect(hwnd, null(), 0);
                }
                if QICUT_LIBRARY_PREVIEW_SEEKING.load(Ordering::Relaxed) {
                    if let Some(position_us) =
                        qicut_library_preview_seek_position(hwnd, (lparam as i16) as i32)
                    {
                        qicut_editor::qicut_update_library_preview_seek(position_us);
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_marker_drag_active() {
                    qicut_editor::qicut_update_timeline_marker_drag((lparam as i16) as i32);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_color_match_value_drag_active() {
                    if let Err(error) =
                        qicut_editor::qicut_update_color_match_value_drag((lparam as i16) as i32)
                    {
                        qicut_set_status(format!("Color match adjustment failed: {error}"));
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_keyframe_bezier_graph_drag_active() {
                    qicut_editor::qicut_update_keyframe_bezier_graph_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_motion_graph_drag_active() {
                    qicut_editor::qicut_update_motion_graph_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_panel_resize_active() {
                    let mut client = RECT::default();
                    GetClientRect(hwnd, &mut client);
                    qicut_editor::qicut_update_timeline_panel_resize(
                        ((lparam >> 16) as i16) as i32,
                        client.bottom,
                    );
                    qicut_layout_timeline_dependent_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_track_resize_active() {
                    qicut_editor::qicut_update_timeline_track_resize(
                        ((lparam >> 16) as i16) as i32,
                    );
                    qicut_layout_track_state_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_track_reorder_active() {
                    qicut_editor::qicut_update_timeline_track_reorder(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                        qicut_timeline::qicut_timeline_top(client.bottom)
                            + qicut_timeline::QICUT_TIMELINE_TRACK_AREA_TOP_PX,
                        client.right,
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_asset_drop_active() {
                    qicut_editor::qicut_update_timeline_asset_drop(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                        client.right,
                        client.bottom,
                    );
                    let folder_target = qicut_media_folder_card_id_at(
                        hwnd,
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    qicut_editor::qicut_set_media_folder_drop_target(folder_target);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_curve_graph_drag_active() {
                    let mut client = RECT::default();
                    GetClientRect(hwnd, &mut client);
                    qicut_editor::qicut_update_curve_graph_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                        qicut_active_curve_graph_plot_rect(client.right, client.bottom),
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_clip_crop_drag_active() {
                    qicut_editor::qicut_update_clip_crop_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_clip_transform_drag_active() {
                    qicut_editor::qicut_update_clip_transform_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_clip_position_drag_active() {
                    qicut_editor::qicut_update_clip_position_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_composition_layer_drag_active() {
                    qicut_editor::qicut_update_composition_layer_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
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
                if qicut_editor::qicut_timeline_audio_gain_drag_active() {
                    qicut_editor::qicut_update_timeline_audio_gain_drag(
                        ((lparam >> 16) as i16) as i32,
                    );
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_fade_drag_active() {
                    qicut_editor::qicut_update_timeline_fade_drag((lparam as i16) as i32);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_transition_drag_active() {
                    qicut_editor::qicut_update_timeline_transition_drag((lparam as i16) as i32);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_keyframe_drag_active() {
                    qicut_editor::qicut_update_timeline_keyframe_drag((lparam as i16) as i32);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_caption_timeline_drag_active() {
                    qicut_editor::qicut_update_caption_timeline_drag((lparam as i16) as i32);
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
                let hovered_media_path = qicut_local_media_grid_item_at(hwnd, lparam)
                    .filter(|item| !item.stale)
                    .map(|item| item.path);
                qicut_editor::qicut_set_local_media_grid_hovered_path(hwnd, hovered_media_path);
                let x = (lparam as i16) as i32;
                let y = ((lparam >> 16) as i16) as i32;
                let can_skim = qicut_editor::qicut_timeline_skim_preview_enabled()
                    && wparam & QICUT_MOUSE_BUTTON_MASK == 0
                    && GetKeyState(VK_CONTROL as i32) >= 0
                    && GetKeyState(VK_SHIFT as i32) >= 0
                    && GetKeyState(VK_MENU as i32) >= 0;
                let skim_updated = if can_skim {
                    qicut_timeline_skim_time_at_client(hwnd, x, y).is_some_and(|time_us| {
                        qicut_editor::qicut_update_timeline_skim_preview(hwnd, time_us)
                    })
                } else {
                    false
                };
                if skim_updated || qicut_editor::qicut_clear_timeline_skim_preview() {
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_MOUSELEAVE => {
                QICUT_MOUSE_LEAVE_TRACKED.store(false, Ordering::Release);
                if qicut_set_library_tab_hover(None) {
                    InvalidateRect(hwnd, null(), 0);
                }
                qicut_editor::qicut_set_local_media_grid_hovered_path(hwnd, None);
                if qicut_editor::qicut_clear_timeline_hover_pointer() {
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_clear_timeline_skim_preview() {
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_clear_color_style_hover_preview() {
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                if qicut_handle_project_hub_wheel(hwnd, message, wparam, lparam) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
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
                    qicut_editor::qicut_clear_timeline_skim_preview();
                    qicut_editor::qicut_clear_timeline_hover_pointer();
                    qicut_layout_track_state_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            WM_CAPTURECHANGED => {
                QICUT_ZOOM_DRAG.store(false, Ordering::Relaxed);
                if qicut_workspace_splitters::qicut_workspace_splitter_active() {
                    let result = qicut_workspace_splitters::qicut_workspace_splitter_finish();
                    qicut_relayout_workspace_children(hwnd);
                    if let Err(error) = result {
                        qicut_set_status(format!("Workspace panel sizes were not saved: {error}"));
                    }
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_timeline_hand_pan_active() {
                    qicut_editor::qicut_cancel_timeline_hand_pan();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_preview_pan_active() {
                    qicut_editor::qicut_cancel_preview_pan();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_canvas_viewport::qicut_cancel_canvas_minimap_drag() {
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_cancel_canvas_node_resize() {
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_cancel_canvas_marquee() {
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_color_shot_scrub::qicut_capture_lost(hwnd) {
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_source_bar::qicut_capture_lost() {
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_caption_timeline_drag_active() {
                    qicut_editor::qicut_cancel_caption_timeline_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_clip_drag_active() {
                    qicut_editor::qicut_cancel_clip_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_cancel_color_style_strength_drag() {
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_color_match_value_drag_active() {
                    qicut_editor::qicut_cancel_color_match_value_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if QICUT_LIBRARY_PREVIEW_SEEKING.swap(false, Ordering::Relaxed) {
                    if let Err(error) = qicut_editor::qicut_finish_library_preview_seek() {
                        qicut_set_status(format!("Audio preview seek failed: {error}"));
                    }
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_timeline_track_resize_active() {
                    qicut_editor::qicut_cancel_timeline_track_resize();
                    qicut_layout_track_state_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_timeline_track_reorder_active() {
                    qicut_editor::qicut_cancel_timeline_track_reorder();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_timeline_asset_drop_active() {
                    qicut_editor::qicut_cancel_timeline_asset_drop();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_timeline_panel_resize_active() {
                    qicut_editor::qicut_cancel_timeline_panel_resize();
                    qicut_layout_timeline_dependent_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_curve_graph_drag_active() {
                    qicut_editor::qicut_cancel_curve_graph_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_keyframe_bezier_graph_drag_active() {
                    qicut_editor::qicut_cancel_keyframe_bezier_graph_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_motion_graph_drag_active() {
                    qicut_editor::qicut_cancel_motion_graph_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_clip_crop_drag_active() {
                    qicut_editor::qicut_cancel_clip_crop_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_clip_transform_drag_active() {
                    qicut_editor::qicut_cancel_clip_transform_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_clip_position_drag_active() {
                    qicut_editor::qicut_cancel_clip_position_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_composition_layer_drag_active() {
                    qicut_editor::qicut_cancel_composition_layer_drag();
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
                if qicut_editor::qicut_timeline_keyframe_drag_active() {
                    qicut_editor::qicut_cancel_timeline_keyframe_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_timeline_fade_drag_active() {
                    qicut_editor::qicut_cancel_timeline_fade_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_timeline_transition_drag_active() {
                    qicut_editor::qicut_cancel_timeline_transition_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_timeline_audio_gain_drag_active() {
                    qicut_editor::qicut_cancel_timeline_audio_gain_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_editor::qicut_timeline_marker_drag_active() {
                    qicut_editor::qicut_cancel_timeline_marker_drag();
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_LBUTTONUP => {
                if qicut_editor::qicut_preview_fullscreen_active() {
                    if qicut_editor::qicut_preview_pan_active() {
                        qicut_editor::qicut_finish_preview_pan(
                            (lparam as i16) as i32,
                            ((lparam >> 16) as i16) as i32,
                        );
                        ReleaseCapture();
                        InvalidateRect(hwnd, null(), 0);
                    }
                    return 0;
                }
                if QICUT_ZOOM_DRAG.swap(false, Ordering::Relaxed) {
                    qicut_zoom_bar_input(hwnd, lparam, true);
                    ReleaseCapture();
                    return 0;
                }
                if qicut_workspace_splitters::qicut_workspace_splitter_active() {
                    let mut client = RECT::default();
                    GetClientRect(hwnd, &mut client);
                    qicut_workspace_splitters::qicut_workspace_splitter_update(
                        (lparam as i16) as i32,
                        client.right,
                        qicut_media_panel_width(),
                        qicut_editor::qicut_inspector_panel_width(client.right),
                    );
                    let result = qicut_workspace_splitters::qicut_workspace_splitter_finish();
                    ReleaseCapture();
                    qicut_relayout_workspace_children(hwnd);
                    if let Err(error) = result {
                        qicut_set_status(format!("Workspace panel sizes were not saved: {error}"));
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_preview_pan_active() {
                    qicut_editor::qicut_finish_preview_pan(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_hand_pan_active() {
                    qicut_editor::qicut_finish_timeline_hand_pan((lparam as i16) as i32);
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_canvas_viewport::qicut_canvas_minimap_drag_active() {
                    let mut client = RECT::default();
                    GetClientRect(hwnd, &mut client);
                    qicut_canvas_viewport::qicut_finish_canvas_minimap_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                        client.right,
                        client.bottom,
                    );
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_canvas_node_resize_active() {
                    qicut_editor::qicut_update_canvas_node_resize(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    let result = qicut_editor::qicut_finish_canvas_node_resize();
                    ReleaseCapture();
                    if let Err(error) = result {
                        qicut_set_status(format!("Canvas node resize failed: {error}"));
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_canvas_marquee_active() {
                    qicut_editor::qicut_update_canvas_marquee(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    let place_selected_asset = qicut_editor::qicut_finish_canvas_marquee();
                    if place_selected_asset {
                        qicut_canvas_place_selected_asset_at(
                            hwnd,
                            (lparam as i16) as i32,
                            ((lparam >> 16) as i16) as i32,
                        );
                    }
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_color_shot_scrub::qicut_finish(hwnd, (lparam as i16) as i32) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_source_bar::qicut_finish(hwnd, (lparam as i16) as i32) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_color_style_strength_drag_active() {
                    let result = qicut_editor::qicut_update_color_style_strength_drag(
                        hwnd,
                        (lparam as i16) as i32,
                    )
                    .and_then(|_| qicut_editor::qicut_finish_color_style_strength_drag());
                    if result.is_err() {
                        qicut_editor::qicut_cancel_color_style_strength_drag();
                    }
                    ReleaseCapture();
                    match result {
                        Ok(true) => {
                            if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                                qicut_set_status(format!(
                                    "Style strength applied; preview failed: {error}"
                                ));
                            }
                        }
                        Ok(false) => {}
                        Err(error) => {
                            qicut_set_status(format!("Style strength adjustment failed: {error}"));
                        }
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_keyframe_bezier_graph_drag_active() {
                    qicut_editor::qicut_update_keyframe_bezier_graph_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    let result = qicut_editor::qicut_finish_keyframe_bezier_graph_drag();
                    ReleaseCapture();
                    if let Err(error) = result {
                        qicut_set_status(format!("Bezier curve edit failed: {error}"));
                    }
                    qicut_sync_keyframe_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_motion_graph_drag_active() {
                    qicut_editor::qicut_update_motion_graph_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    let result = qicut_editor::qicut_finish_motion_graph_drag();
                    ReleaseCapture();
                    if let Err(error) = result {
                        qicut_set_status(format!("Motion graph edit failed: {error}"));
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_color_match_value_drag_active() {
                    if let Err(error) =
                        qicut_editor::qicut_update_color_match_value_drag((lparam as i16) as i32)
                    {
                        qicut_set_status(format!("Color match adjustment failed: {error}"));
                    }
                    if let Err(error) = qicut_editor::qicut_finish_color_match_value_drag() {
                        qicut_set_status(format!("Color match adjustment failed: {error}"));
                    }
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if QICUT_LIBRARY_PREVIEW_SEEKING.swap(false, Ordering::Relaxed) {
                    if let Some(position_us) =
                        qicut_library_preview_seek_position(hwnd, (lparam as i16) as i32)
                    {
                        qicut_editor::qicut_update_library_preview_seek(position_us);
                    }
                    let result = qicut_editor::qicut_finish_library_preview_seek();
                    ReleaseCapture();
                    if let Err(error) = result {
                        qicut_set_status(format!("Audio preview seek failed: {error}"));
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_panel_resize_active() {
                    let mut client = RECT::default();
                    GetClientRect(hwnd, &mut client);
                    let result = qicut_editor::qicut_finish_timeline_panel_resize(
                        ((lparam >> 16) as i16) as i32,
                        client.bottom,
                    );
                    ReleaseCapture();
                    if let Err(error) = result {
                        qicut_set_status(format!(
                            "Timeline panel size changed but could not be saved: {error}"
                        ));
                    }
                    qicut_layout_timeline_dependent_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_curve_graph_drag_active() {
                    let mut client = RECT::default();
                    GetClientRect(hwnd, &mut client);
                    qicut_editor::qicut_update_curve_graph_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                        qicut_active_curve_graph_plot_rect(client.right, client.bottom),
                    );
                    if let Err(error) = qicut_editor::qicut_finish_curve_graph_drag() {
                        qicut_set_status(format!("Curve edit failed: {error}"));
                    }
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_clip_crop_drag_active() {
                    qicut_editor::qicut_update_clip_crop_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    let result = qicut_editor::qicut_finish_clip_crop_drag();
                    ReleaseCapture();
                    match result {
                        Ok(true) => {
                            if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                                qicut_set_status(format!(
                                    "Clip crop updated; preview refresh failed: {error}"
                                ));
                            }
                        }
                        Ok(false) => {}
                        Err(error) => qicut_set_status(format!("Clip crop failed: {error}")),
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_clip_transform_drag_active() {
                    qicut_editor::qicut_update_clip_transform_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    let result = qicut_editor::qicut_finish_clip_transform_drag();
                    ReleaseCapture();
                    match result {
                        Ok(true) => {
                            if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                                qicut_set_status(format!(
                                    "Clip transform updated; preview refresh failed: {error}"
                                ));
                            }
                            qicut_sync_keyframe_controls(hwnd);
                        }
                        Ok(false) => {}
                        Err(error) => qicut_set_status(format!("Clip transform failed: {error}")),
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_clip_position_drag_active() {
                    qicut_editor::qicut_update_clip_position_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    let result = qicut_editor::qicut_finish_clip_position_drag();
                    ReleaseCapture();
                    match result {
                        Ok(true) => {
                            if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                                qicut_set_status(format!(
                                    "Clip position updated; preview refresh failed: {error}"
                                ));
                            }
                            qicut_sync_keyframe_controls(hwnd);
                        }
                        Ok(false) => {}
                        Err(error) => {
                            qicut_set_status(format!("Clip position edit failed: {error}"))
                        }
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_composition_layer_drag_active() {
                    qicut_editor::qicut_update_composition_layer_drag(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                    );
                    let result = qicut_editor::qicut_finish_composition_layer_drag();
                    ReleaseCapture();
                    match result {
                        Ok(true) => {
                            if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                                qicut_set_status(format!(
                                    "Layer transform updated; preview refresh failed: {error}"
                                ));
                            }
                            qicut_sync_keyframe_controls(hwnd);
                        }
                        Ok(false) => {}
                        Err(error) => qicut_set_status(format!("Layer transform failed: {error}")),
                    }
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
                if qicut_editor::qicut_timeline_track_resize_active() {
                    let result = qicut_editor::qicut_finish_timeline_track_resize(
                        ((lparam >> 16) as i16) as i32,
                    );
                    ReleaseCapture();
                    if let Err(error) = result {
                        qicut_set_status(format!("Track resize failed: {error}"));
                    }
                    qicut_layout_track_state_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_asset_drop_active() {
                    if qicut_editor::qicut_timeline_asset_drop_was_dragged()
                        && let Some(folder_id) = qicut_media_folder_card_id_at(
                            hwnd,
                            (lparam as i16) as i32,
                            ((lparam >> 16) as i16) as i32,
                        )
                    {
                        match qicut_editor::qicut_finish_media_folder_asset_drop(folder_id) {
                            Ok(count) if count > 0 => {
                                qicut_set_status(format!(
                                    "Moved {count} media asset(s) into the folder"
                                ));
                            }
                            Ok(_) => {}
                            Err(error) => {
                                qicut_set_status(format!(
                                    "Could not move media into folder: {error}"
                                ));
                            }
                        }
                        ReleaseCapture();
                        InvalidateRect(hwnd, null(), 0);
                        return 0;
                    }
                    let mut client = RECT::default();
                    GetClientRect(hwnd, &mut client);
                    let result = qicut_editor::qicut_finish_timeline_asset_drop(
                        (lparam as i16) as i32,
                        ((lparam >> 16) as i16) as i32,
                        client.right,
                        client.bottom,
                    );
                    ReleaseCapture();
                    match result {
                        Ok(true) => {
                            qicut_layout_track_state_controls(hwnd);
                            qicut_layout_keyframe_controls(hwnd);
                            qicut_sync_keyframe_controls(hwnd);
                            qicut_layout_text_animation_controls(hwnd);
                            qicut_sync_text_animation_controls(hwnd);
                            if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                                qicut_set_status(format!(
                                    "Media added to the timeline; preview failed: {error}"
                                ));
                            }
                        }
                        Ok(false) => {}
                        Err(error) => qicut_set_status(format!("Media drop failed: {error}")),
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_track_reorder_active() {
                    let result = qicut_editor::qicut_finish_timeline_track_reorder();
                    ReleaseCapture();
                    match result {
                        Ok(true) => qicut_layout_track_state_controls(hwnd),
                        Ok(false) => {}
                        Err(error) => qicut_set_status(format!("Track reorder failed: {error}")),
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
                if qicut_editor::qicut_timeline_keyframe_drag_active() {
                    qicut_editor::qicut_update_timeline_keyframe_drag((lparam as i16) as i32);
                    if let Err(error) = qicut_editor::qicut_finish_timeline_keyframe_drag() {
                        qicut_set_status(format!("Keyframe move failed: {error}"));
                    }
                    ReleaseCapture();
                    qicut_sync_keyframe_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_marker_drag_active() {
                    qicut_editor::qicut_update_timeline_marker_drag((lparam as i16) as i32);
                    let result =
                        qicut_editor::qicut_finish_timeline_marker_drag((lparam as i16) as i32);
                    ReleaseCapture();
                    match result {
                        Ok(false) => {
                            if let Err(error) = qicut_timeline_marker_dialog::qicut_open(hwnd) {
                                qicut_set_status(error);
                            }
                        }
                        Ok(true) => {}
                        Err(error) => qicut_set_status(format!("Marker move failed: {error}")),
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_audio_gain_drag_active() {
                    qicut_editor::qicut_update_timeline_audio_gain_drag(
                        ((lparam >> 16) as i16) as i32,
                    );
                    if let Err(error) = qicut_editor::qicut_finish_timeline_audio_gain_drag() {
                        qicut_set_status(format!("Audio gain adjustment failed: {error}"));
                    }
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_fade_drag_active() {
                    qicut_editor::qicut_update_timeline_fade_drag((lparam as i16) as i32);
                    if let Err(error) = qicut_editor::qicut_finish_timeline_fade_drag() {
                        qicut_set_status(format!("Fade adjustment failed: {error}"));
                    }
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_timeline_transition_drag_active() {
                    qicut_editor::qicut_update_timeline_transition_drag((lparam as i16) as i32);
                    if let Err(error) = qicut_editor::qicut_finish_timeline_transition_drag() {
                        qicut_set_status(format!("Transition adjustment failed: {error}"));
                    }
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_editor::qicut_caption_timeline_drag_active() {
                    qicut_editor::qicut_update_caption_timeline_drag((lparam as i16) as i32);
                    if let Err(error) =
                        qicut_editor::qicut_finish_caption_timeline_drag((lparam as i16) as i32)
                    {
                        qicut_set_status(format!("Caption edit failed: {error}"));
                    }
                    ReleaseCapture();
                    qicut_sync_caption_controls(hwnd);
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
                    if is_clip_drag {
                        let mut client = RECT::default();
                        GetClientRect(hwnd, &mut client);
                        qicut_editor::qicut_update_timeline_hover_track_pointer(
                            (lparam as i16) as i32,
                            ((lparam >> 16) as i16) as i32,
                            client.right,
                            client.bottom,
                        );
                        qicut_editor::qicut_update_clip_drag((lparam as i16) as i32);
                        if let Err(error) =
                            qicut_editor::qicut_finish_clip_drag((lparam as i16) as i32)
                        {
                            qicut_set_status(format!("Move failed: {error}"));
                        }
                    } else {
                        qicut_editor::qicut_finish_timeline_scrub();
                    }
                    ReleaseCapture();
                    qicut_sync_keyframe_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                }
                qicut_sync_playback_button(hwnd);
                0
            }
            WM_RBUTTONDOWN => {
                if qicut_editor::qicut_preview_fullscreen_active() {
                    return 0;
                }
                if qicut_editor::qicut_clear_timeline_skim_preview() {
                    InvalidateRect(hwnd, null(), 0);
                }
                if qicut_handle_canvas_context_click(hwnd, lparam) {
                    return 0;
                }
                if qicut_handle_track_context_click(hwnd, lparam) {
                    return 0;
                }
                if qicut_handle_timeline_context_click(hwnd, lparam) {
                    return 0;
                }
                if qicut_editor::qicut_color_match_value_entry_active()
                    && let Err(error) = qicut_editor::qicut_commit_color_match_value_entry()
                {
                    qicut_editor::qicut_cancel_color_match_value_entry();
                    qicut_set_status(format!("Color match value edit cancelled: {error}"));
                }
                if qicut_handle_color_match_value_context_click(hwnd, lparam) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_handle_curve_graph_context_click(hwnd, lparam) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_handle_media_context_click(hwnd, lparam) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            WM_LBUTTONDBLCLK => {
                let y = (lparam >> 16) as i16 as i32;
                if qicut_window_chrome::qicut_is_chrome_drag_point(y) {
                    ShowWindow(
                        hwnd,
                        if IsZoomed(hwnd) != 0 {
                            SW_RESTORE
                        } else {
                            SW_MAXIMIZE
                        },
                    );
                    return 0;
                }
                if let Some(item) = qicut_local_media_grid_item_at(hwnd, lparam) {
                    if item.stale {
                        qicut_set_status(
                            "This indexed file changed or disappeared; rebuild the local media index first."
                                .to_owned(),
                        );
                    } else {
                        qicut_editor::qicut_stop_library_preview();
                        if let Err(error) = qicut_editor::qicut_spawn_import(hwnd, item.path) {
                            qicut_set_status(format!("Could not import local media: {error}"));
                        }
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_reset_track_height_at_boundary(hwnd, lparam) {
                    qicut_layout_track_state_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            WM_CHAR if qicut_editor::qicut_color_match_value_entry_active() => {
                match char::from_u32(wparam as u32) {
                    Some('\r') => {
                        if let Err(error) = qicut_editor::qicut_commit_color_match_value_entry() {
                            qicut_set_status(format!("Color match value not applied: {error}"));
                        }
                        InvalidateRect(hwnd, null(), 0);
                    }
                    Some(character) => {
                        qicut_editor::qicut_update_color_match_value_entry(character);
                        InvalidateRect(hwnd, null(), 0);
                    }
                    None => {}
                }
                0
            }
            WM_SYSKEYDOWN if qicut_editor::qicut_color_match_value_entry_active() => 0,
            WM_SYSKEYDOWN
                if wparam as u32 == u32::from(b'X')
                    && GetKeyState(VK_CONTROL as i32) >= 0
                    && GetKeyState(VK_SHIFT as i32) >= 0
                    && !qicut_editor::qicut_lock_state()
                        .is_some_and(|state| state.canvas_panel_open) =>
            {
                qicut_editor::qicut_clear_active_marked_timeline_range();
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_SYSKEYDOWN
                if wparam as u32 == u32::from(b'G')
                    && GetKeyState(VK_CONTROL as i32) >= 0
                    && !qicut_editor::qicut_lock_state()
                        .is_some_and(|state| state.canvas_panel_open) =>
            {
                if lparam & (1 << 30) == 0 {
                    let result = if GetKeyState(VK_SHIFT as i32) < 0 {
                        qicut_editor::qicut_dissolve_selected_compound_clip()
                    } else {
                        qicut_editor::qicut_compound_selected_clips()
                    };
                    if let Err(error) = result {
                        qicut_set_status(error);
                    }
                }
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_SYSKEYDOWN
                if wparam as u32 == 0x08
                    && GetKeyState(VK_CONTROL as i32) < 0
                    && GetKeyState(VK_SHIFT as i32) < 0 =>
            {
                if let Err(error) = qicut_editor::qicut_close_main_track_gaps() {
                    qicut_set_status(error);
                }
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_SYSKEYDOWN if wparam as u32 == 0x08 => {
                let result = if GetKeyState(VK_SHIFT as i32) < 0 {
                    qicut_editor::qicut_close_selected_track_gaps()
                } else {
                    qicut_editor::qicut_close_gap_at_playhead()
                };
                if let Err(error) = result {
                    qicut_set_status(error);
                }
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_SYSKEYDOWN
                if wparam as u32 == u32::from(b'M') && GetKeyState(VK_CONTROL as i32) >= 0 =>
            {
                if let Err(error) = qicut_editor::qicut_navigate_timeline_marker(-1) {
                    qicut_set_status(error);
                }
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_SYSKEYDOWN
                if (wparam as u32 == u32::from(VK_LEFT)
                    || wparam as u32 == u32::from(VK_RIGHT))
                    && GetKeyState(VK_SHIFT as i32) < 0
                    && GetKeyState(VK_CONTROL as i32) >= 0 =>
            {
                let direction = if wparam as u32 == u32::from(VK_LEFT) {
                    -1
                } else {
                    1
                };
                if let Err(error) =
                    qicut_editor::qicut_ripple_trim_selected_clip_end_one_frame(direction)
                {
                    qicut_set_status(error);
                }
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_SYSKEYDOWN
                if (wparam as u32 == u32::from(VK_LEFT)
                    || wparam as u32 == u32::from(VK_RIGHT))
                    && GetKeyState(VK_CONTROL as i32) < 0
                    && GetKeyState(VK_SHIFT as i32) >= 0 =>
            {
                let direction = if wparam as u32 == u32::from(VK_LEFT) {
                    -1
                } else {
                    1
                };
                if let Err(error) = qicut_editor::qicut_slip_selected_clips_one_frame(direction) {
                    qicut_set_status(error);
                }
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_SYSKEYDOWN
                if (wparam as u32 == u32::from(VK_LEFT)
                    || wparam as u32 == u32::from(VK_RIGHT))
                    && GetKeyState(VK_CONTROL as i32) >= 0
                    && GetKeyState(VK_SHIFT as i32) >= 0 =>
            {
                let direction = if wparam as u32 == u32::from(VK_LEFT) {
                    -1
                } else {
                    1
                };
                if let Err(error) =
                    qicut_editor::qicut_nudge_selected_timeline_clips_one_frame(direction)
                {
                    qicut_set_status(error);
                }
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_KEYDOWN if qicut_editor::qicut_color_match_value_entry_active() => {
                match wparam as u32 {
                    key if key == u32::from(VK_ESCAPE) => {
                        qicut_editor::qicut_cancel_color_match_value_entry();
                        InvalidateRect(hwnd, null(), 0);
                    }
                    key if key == u32::from(VK_RETURN) => {
                        if let Err(error) = qicut_editor::qicut_commit_color_match_value_entry() {
                            qicut_set_status(format!("Color match value not applied: {error}"));
                        }
                        InvalidateRect(hwnd, null(), 0);
                    }
                    _ => {}
                }
                0
            }
            WM_KEYDOWN => {
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_preview_fullscreen_active()
                {
                    qicut_toggle_preview_fullscreen(hwnd);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_cancel_canvas_node_resize()
                {
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(b'F')
                    && GetKeyState(VK_CONTROL as i32) < 0
                    && qicut_canvas_viewport::qicut_toggle_canvas_outline()
                {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_canvas_viewport::qicut_canvas_outline_stop_search()
                {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if qicut_canvas_viewport::qicut_canvas_outline_search_focused() {
                    if wparam as u32 == u32::from(b'A') && GetKeyState(VK_CONTROL as i32) < 0 {
                        qicut_canvas_viewport::qicut_canvas_outline_clear_search();
                        InvalidateRect(hwnd, null(), 0);
                    } else if wparam as u32 == u32::from(VK_RETURN) {
                        qicut_canvas_viewport::qicut_canvas_outline_stop_search();
                        InvalidateRect(hwnd, null(), 0);
                    }
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE) && qicut_source_bar::qicut_capture_lost() {
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_color_white_balance_view::qicut_cancel_white_balance_picker()
                {
                    qicut_set_status("White-balance point picking cancelled".to_owned());
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_color_style_strength_drag_active()
                {
                    qicut_editor::qicut_cancel_color_style_strength_drag();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_timeline_audio_gain_drag_active()
                {
                    qicut_editor::qicut_cancel_timeline_audio_gain_drag();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_keyframe_bezier_graph_drag_active()
                {
                    qicut_editor::qicut_cancel_keyframe_bezier_graph_drag();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_motion_graph_drag_active()
                {
                    qicut_editor::qicut_cancel_motion_graph_drag();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_clip_position_drag_active()
                {
                    qicut_editor::qicut_cancel_clip_position_drag();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_clip_crop_drag_active()
                {
                    qicut_editor::qicut_cancel_clip_crop_drag();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_clip_transform_drag_active()
                {
                    qicut_editor::qicut_cancel_clip_transform_drag();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE) && qicut_editor::qicut_clip_drag_active() {
                    qicut_editor::qicut_cancel_clip_drag();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_caption_timeline_drag_active()
                {
                    qicut_editor::qicut_cancel_caption_timeline_drag();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_timeline_marker_drag_active()
                {
                    qicut_editor::qicut_cancel_timeline_marker_drag();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_timeline_transition_drag_active()
                {
                    qicut_editor::qicut_cancel_timeline_transition_drag();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_timeline_panel_resize_active()
                {
                    qicut_editor::qicut_cancel_timeline_panel_resize();
                    ReleaseCapture();
                    qicut_layout_timeline_dependent_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_timeline_track_resize_active()
                {
                    qicut_editor::qicut_cancel_timeline_track_resize();
                    ReleaseCapture();
                    qicut_layout_track_state_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_timeline_track_reorder_active()
                {
                    qicut_editor::qicut_cancel_timeline_track_reorder();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_ESCAPE)
                    && qicut_editor::qicut_timeline_asset_drop_active()
                {
                    qicut_editor::qicut_cancel_timeline_asset_drop();
                    ReleaseCapture();
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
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
                    && qicut_editor::qicut_clear_active_marked_timeline_range()
                {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                if wparam as u32 == u32::from(VK_SPACE) {
                    if GetKeyState(VK_SHIFT as i32) < 0 {
                        let has_marked_range =
                            qicut_editor::qicut_marked_timeline_range().is_some();
                        let result = if has_marked_range {
                            qicut_editor::qicut_play_marked_timeline_range().map(|_| ())
                        } else {
                            qicut_editor::qicut_toggle_playback().map(|_| ())
                        };
                        match result {
                            Ok(()) => qicut_sync_playback_button(hwnd),
                            Err(error) if has_marked_range => {
                                qicut_set_status(format!("Could not play marked range: {error}"));
                            }
                            Err(error) => qicut_set_status(format!("Playback failed: {error}")),
                        }
                    } else {
                        match qicut_editor::qicut_toggle_playback() {
                            Ok(_) => qicut_sync_playback_button(hwnd),
                            Err(error) => qicut_set_status(format!("Playback failed: {error}")),
                        }
                    }
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                qicut_handle_key(hwnd, wparam as u32, lparam & (1 << 30) != 0);
                qicut_sync_playback_button(hwnd);
                qicut_layout_caption_controls(hwnd);
                qicut_sync_caption_controls(hwnd);
                if QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed)
                    || QICUT_CAPTION_VISUAL_EDITOR_OPEN.load(Ordering::Relaxed)
                {
                    qicut_sync_caption_style_controls(hwnd);
                }
                qicut_layout_review_controls(hwnd);
                qicut_sync_review_controls(hwnd);
                qicut_layout_keyframe_controls(hwnd);
                qicut_sync_keyframe_controls(hwnd);
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_CHAR => {
                if qicut_canvas_viewport::qicut_canvas_outline_search_char(wparam as u32) {
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                DefWindowProcW(hwnd, message, wparam, lparam)
            }
            WM_PAINT => {
                qicut_editor::qicut_request_media_thumbnails(hwnd);
                qicut_editor::qicut_request_color_shot_thumbnails(hwnd);
                qicut_editor::qicut_request_local_media_grid_thumbnails(hwnd);
                qicut_paint_window(hwnd);
                0
            }
            QICUT_WM_REFRESH => {
                qicut_transform_inspector::qicut_layout_controls(hwnd);
                if qicut_editor::qicut_voice_over_recording_active() {
                    SetTimer(hwnd, QICUT_AUDIO_RECORDING_TIMER, 100, None);
                }
                if let Some(result) = qicut_editor::qicut_take_audio_input_scan_result() {
                    match result {
                        Ok(devices) => {
                            if qicut_editor::qicut_lock_state()
                                .is_some_and(|state| state.library_tab == 4)
                            {
                                if let Err(error) =
                                    qicut_show_audio_input_device_menu(hwnd, devices)
                                {
                                    qicut_set_status(format!(
                                        "Could not choose a microphone input: {error}"
                                    ));
                                }
                            } else {
                                qicut_set_status(
                                    "Microphone scan finished; open the Audio tab to choose an input"
                                        .to_owned(),
                                );
                            }
                        }
                        Err(error) => {
                            qicut_set_status(format!("Could not find a microphone input: {error}"))
                        }
                    }
                }
                qicut_layout_toolbar(hwnd);
                qicut_layout_media_controls(hwnd);
                qicut_sync_media_name_control(hwnd);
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
            QICUT_WM_CAPTION_BATCH_SELECTION => {
                QICUT_CAPTION_STYLE_EDITOR_OPEN.store(true, Ordering::Relaxed);
                QICUT_CAPTION_VISUAL_EDITOR_OPEN.store(false, Ordering::Relaxed);
                qicut_layout_caption_controls(hwnd);
                qicut_sync_caption_controls(hwnd);
                qicut_sync_caption_style_controls(hwnd);
                InvalidateRect(hwnd, null(), 0);
                0
            }
            QICUT_WM_CAPTION_EDIT_SELECTION => {
                QICUT_CAPTION_STYLE_EDITOR_OPEN.store(false, Ordering::Relaxed);
                QICUT_CAPTION_VISUAL_EDITOR_OPEN.store(false, Ordering::Relaxed);
                qicut_layout_caption_controls(hwnd);
                qicut_sync_caption_controls(hwnd);
                qicut_apply_preview_fullscreen_child_visibility(hwnd);
                InvalidateRect(hwnd, null(), 0);
                0
            }
            QICUT_WM_CANVAS_GENERATION_FINISHED => {
                if let Some((node_id, result)) = qicut_editor::qicut_take_canvas_generation_result()
                {
                    qicut_editor::qicut_sync_external_project();
                    qicut_editor::qicut_finish_canvas_generation(&node_id, result);
                }
                qicut_layout_canvas_controls(hwnd);
                qicut_layout_review_controls(hwnd);
                qicut_sync_review_controls(hwnd);
                InvalidateRect(hwnd, null(), 0);
                0
            }
            QICUT_WM_OPENFILM_IMPORT_FINISHED => {
                qicut_editor::qicut_take_openfilm_import_result(hwnd);
                qicut_layout_toolbar(hwnd);
                qicut_layout_media_controls(hwnd);
                qicut_sync_media_name_control(hwnd);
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
                qicut_editor::qicut_cancel_font_preview(hwnd);
                qicut_editor::qicut_cancel_voice_over_recording_on_shutdown();
                qicut_timeline_navigation::qicut_cancel_shuttle();
                qicut_editor::qicut_stop_playback();
                qicut_editor::qicut_stop_library_preview();
                KillTimer(hwnd, QICUT_PLAYBACK_TIMER);
                KillTimer(hwnd, QICUT_INSPECTOR_PREVIEW_TIMER);
                KillTimer(hwnd, QICUT_AUDIO_RECORDING_TIMER);
                KillTimer(hwnd, QICUT_PROJECT_PRESENCE_TIMER);
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

fn qicut_active_project_revision() -> Option<u64> {
    qicut_editor::qicut_lock_state().and_then(|state| state.project.as_ref().map(|p| p.revision))
}

unsafe fn qicut_schedule_inspector_preview(hwnd: HWND, previous_revision: Option<u64>) {
    let Some(previous_revision) = previous_revision else {
        return;
    };
    let playback_active = qicut_editor::qicut_playback_active();
    let changed = qicut_editor::qicut_lock_state().is_some_and(|state| {
        !state.busy
            && !playback_active
            && state.preview.is_none()
            && state
                .project
                .as_ref()
                .is_some_and(|project| project.revision != previous_revision)
    });
    if changed {
        unsafe { SetTimer(hwnd, QICUT_INSPECTOR_PREVIEW_TIMER, 120, None) };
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
            WS_CHILD | WS_TABSTOP | 11,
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
            WS_CHILD | WS_TABSTOP | 11,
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
            WS_CHILD | WS_TABSTOP | 11,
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
            WS_CHILD | WS_TABSTOP | 11,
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
    let label = qicut_wide("Magnet: On");
    unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            label.as_ptr(),
            WS_CHILD | WS_TABSTOP | 11,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_BUTTON_TOGGLE_MAGNET as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let label = qicut_wide("Linkage: On");
    unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            label.as_ptr(),
            WS_CHILD | WS_TABSTOP | 11,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_BUTTON_TOGGLE_LINKAGE as usize as *mut _,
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
        (QICUT_CONTROL_PREVIEW_FIT, "Fit"),
        (QICUT_CONTROL_PREVIEW_QUALITY, "Full"),
        (QICUT_CONTROL_PREVIEW_FULLSCREEN, "⛶"),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                qicut_ui_wide(label).as_ptr(),
                WS_CHILD | WS_TABSTOP | 11,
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
        (QICUT_CONTROL_SEQUENCE_FRAME_PRESETS, "Frame…"),
        (QICUT_CONTROL_SEQUENCE_SETTINGS_REFRAME, "Resize & Fit"),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                qicut_ui_wide(label).as_ptr(),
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
        (QICUT_BUTTON_PROJECT_PACKAGE, "Package…"),
        (QICUT_BUTTON_IMPORT, "Import"),
        (QICUT_BUTTON_LIBRARY, "Library"),
        (QICUT_BUTTON_PREVIEW, "Preview Frame"),
        (QICUT_BUTTON_AI_WORKSPACE, "AI Workspace"),
        (QICUT_BUTTON_SHARE, "Share"),
        (QICUT_BUTTON_EXPORT, "Export"),
        (QICUT_BUTTON_TIMELINE_SELECT, "Select"),
        (QICUT_BUTTON_UNDO, "Undo"),
        (QICUT_BUTTON_TIMELINE_HAND, "Hand"),
        (QICUT_BUTTON_TIMELINE_TEXT, "Text"),
        (QICUT_BUTTON_TRANSITIONS, "Transitions"),
        (QICUT_BUTTON_LINKS, "Clip Tools"),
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
        let button_label = qicut_ui_wide(label);
        // CreateWindowExW copies the class and label during this call.
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                button_label.as_ptr(),
                WS_CHILD | WS_VISIBLE | 11,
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
    for (index, label) in QICUT_MENU_BUTTON_LABELS.iter().enumerate() {
        unsafe {
            CreateWindowExW(
                0,
                qicut_wide("BUTTON").as_ptr(),
                qicut_ui_wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | 11,
                0,
                0,
                0,
                0,
                hwnd,
                (usize::from(QICUT_MENU_BUTTON_BASE) + index) as *mut _,
                GetModuleHandleW(null()),
                null(),
            );
        }
    }
    for (id, label) in [
        (QICUT_BUTTON_WINDOW_CLOSE, "Close window"),
        (QICUT_BUTTON_WINDOW_MINIMIZE, "Minimize window"),
        (QICUT_BUTTON_WINDOW_MAXIMIZE, "Maximize or restore window"),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                qicut_wide("BUTTON").as_ptr(),
                qicut_ui_wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | 11,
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
    unsafe {
        CreateWindowExW(
            0,
            qicut_wide("BUTTON").as_ptr(),
            qicut_wide("More…").as_ptr(),
            WS_CHILD | WS_VISIBLE | 11,
            8,
            8,
            76,
            30,
            hwnd,
            QICUT_BUTTON_MORE_COMMANDS as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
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
    unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            text_class.as_ptr(),
            text.as_ptr(),
            WS_CHILD | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_CAPTION_SETTINGS as usize as *mut _,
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
        QICUT_CONTROL_CAPTION_VISUAL_SIZE,
        QICUT_CONTROL_CAPTION_VISUAL_COLOR,
        QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND,
        QICUT_CONTROL_CAPTION_VISUAL_WEIGHT,
        QICUT_CONTROL_CAPTION_VISUAL_FONT_STYLE,
        QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE,
        QICUT_CONTROL_CAPTION_VISUAL_STRIKE,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR,
        QICUT_CONTROL_CAPTION_VISUAL_OPACITY,
        QICUT_CONTROL_CAPTION_VISUAL_LETTER_SPACING,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET_Y,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_BLUR,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_COLOR,
        QICUT_CONTROL_CAPTION_VISUAL_LINE_HEIGHT,
        QICUT_CONTROL_CAPTION_VISUAL_FONT_STRETCH,
        QICUT_CONTROL_CAPTION_VISUAL_SMALL_CAPS,
        QICUT_CONTROL_CAPTION_VISUAL_TEXT_TRANSFORM,
        QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_RADIUS,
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
    let text_align_class = qicut_wide("COMBOBOX");
    let text_align_control = unsafe {
        CreateWindowExW(
            0,
            text_align_class.as_ptr(),
            null(),
            WS_CHILD | WS_TABSTOP | WS_VSCROLL | (CBS_DROPDOWNLIST | CBS_HASSTRINGS) as u32,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_CAPTION_VISUAL_TEXT_ALIGN as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        )
    };
    for alignment in ["Default", "Left", "Center", "Right"] {
        let alignment = qicut_wide(alignment);
        unsafe {
            SendMessageW(
                text_align_control,
                CB_ADDSTRING,
                0,
                alignment.as_ptr() as LPARAM,
            );
        }
    }
    unsafe { SendMessageW(text_align_control, CB_SETCURSEL, 0, 0) };
    let shadow_layers = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            text_class.as_ptr(),
            text.as_ptr(),
            WS_CHILD | WS_BORDER | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_CAPTION_VISUAL_SHADOW_LAYERS as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        )
    };
    if !shadow_layers.is_null() {
        unsafe {
            SendMessageW(
                shadow_layers,
                QICUT_EM_SETLIMITTEXT,
                QICUT_CAPTION_SHADOW_LAYERS_TEXT_LIMIT,
                0,
            );
        }
    }
    unsafe { qicut_font_picker::qicut_create_font_picker(hwnd, QICUT_CONTROL_CAPTION_VISUAL_FONT) };
    for (id, label) in [
        (QICUT_CONTROL_CAPTION_SETTINGS_LABEL, "Cue placement"),
        (QICUT_CONTROL_CAPTION_VISUAL_FONT_LABEL, "Font family"),
        (QICUT_CONTROL_CAPTION_VISUAL_SIZE_LABEL, "Size px"),
        (QICUT_CONTROL_CAPTION_VISUAL_COLOR_LABEL, "Text color"),
        (QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_LABEL, "Background"),
        (QICUT_CONTROL_CAPTION_VISUAL_WEIGHT_LABEL, "Weight"),
        (QICUT_CONTROL_CAPTION_VISUAL_FONT_STYLE_LABEL, "Style"),
        (QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE_LABEL, "Underline"),
        (QICUT_CONTROL_CAPTION_VISUAL_STRIKE_LABEL, "Strike"),
        (QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH_LABEL, "Outline"),
        (
            QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR_LABEL,
            "Edge color",
        ),
        (QICUT_CONTROL_CAPTION_VISUAL_OPACITY_LABEL, "Opacity %"),
        (QICUT_CONTROL_CAPTION_VISUAL_LETTER_SPACING_LABEL, "Track"),
        (QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET_LABEL, "Shadow X"),
        (
            QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET_Y_LABEL,
            "Shadow Y",
        ),
        (QICUT_CONTROL_CAPTION_VISUAL_SHADOW_BLUR_LABEL, "Blur"),
        (
            QICUT_CONTROL_CAPTION_VISUAL_SHADOW_COLOR_LABEL,
            "Shadow color",
        ),
        (QICUT_CONTROL_CAPTION_VISUAL_LINE_HEIGHT_LABEL, "Leading"),
        (QICUT_CONTROL_CAPTION_VISUAL_FONT_STRETCH_LABEL, "Stretch"),
        (QICUT_CONTROL_CAPTION_VISUAL_SMALL_CAPS_LABEL, "Small caps"),
        (
            QICUT_CONTROL_CAPTION_VISUAL_TEXT_TRANSFORM_LABEL,
            "Text case",
        ),
        (
            QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_RADIUS_LABEL,
            "Radius",
        ),
        (QICUT_CONTROL_CAPTION_VISUAL_TEXT_ALIGN_LABEL, "Text align"),
        (
            QICUT_CONTROL_CAPTION_VISUAL_SHADOW_LAYERS_LABEL,
            "Shadow layers",
        ),
    ] {
        let class = qicut_wide("STATIC");
        let caption = qicut_ui_wide(label);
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
        (QICUT_CONTROL_CAPTION_BROWSER, "Browse Cues…"),
        (QICUT_CONTROL_CAPTION_NEW, "New Cue"),
        (QICUT_CONTROL_CAPTION_STYLES_TOGGLE, "Edit CSS"),
        (QICUT_CONTROL_CAPTION_VISUAL_TOGGLE, "Visual"),
        (QICUT_CONTROL_CAPTION_STYLES_APPLY, "Apply CSS"),
        (QICUT_CONTROL_CAPTION_ANIMATION, "Look / FX"),
        (QICUT_CONTROL_CAPTION_PLACEMENT, "Align / Place"),
        (QICUT_CONTROL_CAPTION_VISUAL_APPLY, "Apply Visual"),
        (QICUT_CONTROL_CAPTION_STYLE_SCOPE, "Visual: All Cues"),
    ] {
        let class = qicut_wide("BUTTON");
        let caption = qicut_ui_wide(label);
        unsafe {
            CreateWindowExW(
                0,
                class.as_ptr(),
                caption.as_ptr(),
                WS_CHILD | WS_TABSTOP | BS_OWNERDRAW as u32,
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
        QICUT_CONTROL_CANVAS_MODEL,
        QICUT_CONTROL_CANVAS_SERVICE_PICKER,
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
        (QICUT_CONTROL_CANVAS_SERVICE_PICKER, "Choose…"),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                qicut_ui_wide(label).as_ptr(),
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
        (QICUT_CONTROL_CANVAS_TEMPLATE, "Templates"),
        (QICUT_CONTROL_CANVAS_GRID_SNAP, "Grid: Off"),
        (QICUT_CONTROL_CANVAS_HISTORY, "History"),
        (QICUT_CONTROL_CANVAS_MATERIAL_LIBRARY, "Library"),
    ] {
        unsafe {
            CreateWindowExW(
                0,
                button_class.as_ptr(),
                qicut_ui_wide(label).as_ptr(),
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
        "Depth Z (px)",
        "Rotation X (degrees)",
        "Rotation Y (degrees)",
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
        "Mask corner radii (8 percentages)",
        "CSS border radius (8 percentages)",
        "CSS drop shadow (x,y,blur,spread,R,G,B,alpha)",
        "Custom CSS mask (JSON object or null)",
    ];
    for label in properties {
        let value = qicut_ui_wide(label);
        unsafe {
            SendMessageW(combo, CB_ADDSTRING, 0, value.as_ptr() as LPARAM);
        }
    }
    for index in 1..=15 {
        let label = qicut_wide(&format!(
            "CSS drop shadow {} (x,y,blur,spread,R,G,B,alpha)",
            index + 1
        ));
        unsafe {
            SendMessageW(combo, CB_ADDSTRING, 0, label.as_ptr() as LPARAM);
        }
    }
    let sepia_label = qicut_wide("Sepia filter (0–1)");
    unsafe {
        SendMessageW(combo, CB_ADDSTRING, 0, sepia_label.as_ptr() as LPARAM);
    }
    for label in ["Anchor X offset (px)", "Anchor Y offset (px)"] {
        let value = qicut_ui_wide(label);
        unsafe { SendMessageW(combo, CB_ADDSTRING, 0, value.as_ptr() as LPARAM) };
    }
    let trim_label = qicut_wide("Stroke trim (0–100%)");
    unsafe { SendMessageW(combo, CB_ADDSTRING, 0, trim_label.as_ptr() as LPARAM) };
    for label in [
        "Face retouch smooth (0–1)",
        "Face retouch light (0–1)",
        "Face retouch warmth (-1–1)",
        "Face retouch rosy (0–1)",
        "Face retouch detail (0–1)",
        "Face retouch evenness (0–1)",
        "Face retouch blemish (0–1)",
        "Face retouch highlights (0–1)",
        "Face retouch dark circles (0–1)",
        "Face retouch eye brightness (0–1)",
        "Face retouch teeth (0–1)",
        "Face retouch slim (0–1)",
        "Face retouch jaw (0–1)",
        "Face retouch chin (-1–1)",
        "Face retouch eyes (0–1)",
        "Face retouch nose (0–1)",
        "Face retouch lip (0–1)",
        "Face retouch blush (0–1)",
        "Face retouch shadow (0–1)",
        "Face retouch quality (0–1)",
        "Protect glasses (0–1)",
        "Texture retention (0–1)",
    ] {
        let value = qicut_ui_wide(label);
        unsafe { SendMessageW(combo, CB_ADDSTRING, 0, value.as_ptr() as LPARAM) };
    }
    for label in [
        "Face lip pigment (#RRGGBB)",
        "Face blush pigment (#RRGGBB)",
        "Face shadow pigment (#RRGGBB)",
    ] {
        let value = qicut_ui_wide(label);
        unsafe { SendMessageW(combo, CB_ADDSTRING, 0, value.as_ptr() as LPARAM) };
    }
    for label in [
        "Text gradient position (%, x,y)",
        "Text gradient size (%, x,y)",
        "Background gradient position (%, x,y)",
        "Background gradient size (%, x,y)",
        "Text color (#RRGGBB or CSS color)",
        "Background image position (%, x,y)",
        "Background image size (%, x,y)",
        "Shape/background color (#RRGGBB or CSS color)",
    ] {
        let value = qicut_ui_wide(label);
        unsafe { SendMessageW(combo, CB_ADDSTRING, 0, value.as_ptr() as LPARAM) };
    }
    for stop_index in 0..16 {
        let value = qicut_wide(&format!(
            "Background gradient stop {} color (#RRGGBB or CSS color)",
            stop_index + 1
        ));
        unsafe { SendMessageW(combo, CB_ADDSTRING, 0, value.as_ptr() as LPARAM) };
    }
    for stop_index in 0..16 {
        let value = qicut_wide(&format!(
            "Text gradient stop {} color (#RRGGBB or CSS color)",
            stop_index + 1
        ));
        unsafe { SendMessageW(combo, CB_ADDSTRING, 0, value.as_ptr() as LPARAM) };
    }
    let audio_gain_label = qicut_wide("Audio gain (0–100×)");
    unsafe { SendMessageW(combo, CB_ADDSTRING, 0, audio_gain_label.as_ptr() as LPARAM) };
    let audio_pan_label = qicut_wide("Audio pan (L −1 / C 0 / R +1)");
    unsafe { SendMessageW(combo, CB_ADDSTRING, 0, audio_pan_label.as_ptr() as LPARAM) };
    let text_letter_spacing_label = qicut_wide("Text letter spacing (px, −256 to 256)");
    unsafe {
        SendMessageW(
            combo,
            CB_ADDSTRING,
            0,
            text_letter_spacing_label.as_ptr() as LPARAM,
        )
    };
    let perspective_strength_label = qicut_wide("Perspective strength (1/px, 0–1)");
    unsafe {
        SendMessageW(
            combo,
            CB_ADDSTRING,
            0,
            perspective_strength_label.as_ptr() as LPARAM,
        )
    };
    for index in 16..=71 {
        let label = qicut_wide(&format!(
            "OpenFilm box shadow track {} (x,y,blur,spread,R,G,B,alpha)",
            index - 15
        ));
        unsafe {
            SendMessageW(combo, CB_ADDSTRING, 0, label.as_ptr() as LPARAM);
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
        let value = qicut_ui_wide(label);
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
        (QICUT_CONTROL_KEYFRAME_AUTO, "Auto Key: Off"),
    ] {
        let class = qicut_wide("BUTTON");
        let caption = qicut_ui_wide(label);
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
        (QICUT_CONTROL_LAYER_MOVE_BACK, "Send back one"),
        (QICUT_CONTROL_LAYER_MOVE_FORWARD, "Bring forward one"),
    ] {
        let caption = qicut_ui_wide(label);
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
            0,
            edit_class.as_ptr(),
            empty.as_ptr(),
            WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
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
    let search = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_SEARCH)) };
    let search_placeholder = qicut_ui_wide("Search clips, folders...");
    QICUT_MEDIA_SEARCH_PLACEHOLDER.store(true, Ordering::Relaxed);
    unsafe {
        SetWindowTextW(search, search_placeholder.as_ptr());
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
            QICUT_CONTROL_MEDIA_NAME as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let set_name = qicut_wide("Set Asset Name");
    unsafe {
        CreateWindowExW(
            0,
            qicut_wide("BUTTON").as_ptr(),
            set_name.as_ptr(),
            WS_CHILD | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_MEDIA_NAME_APPLY as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let stop_preview_label = qicut_wide("Stop");
    unsafe {
        CreateWindowExW(
            0,
            qicut_wide("BUTTON").as_ptr(),
            stop_preview_label.as_ptr(),
            WS_CHILD | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_MEDIA_PREVIEW_STOP as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let pause_preview_label = qicut_wide("Pause");
    unsafe {
        CreateWindowExW(
            0,
            qicut_wide("BUTTON").as_ptr(),
            pause_preview_label.as_ptr(),
            WS_CHILD | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_MEDIA_PREVIEW_PAUSE as usize as *mut _,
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
    let link_label = qicut_wide("Link File (No Copy)");
    unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            link_label.as_ptr(),
            WS_CHILD | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_MEDIA_LINK as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let relink_link_label = qicut_wide("Relink as Link");
    unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            relink_link_label.as_ptr(),
            WS_CHILD | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_MEDIA_RELINK_LINK as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let proxy_label = qicut_wide("Generate Preview Proxy");
    unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            proxy_label.as_ptr(),
            WS_CHILD | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_MEDIA_PROXY as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
    let remove_label = qicut_wide("Remove Selected Asset(s)");
    unsafe {
        CreateWindowExW(
            0,
            button_class.as_ptr(),
            remove_label.as_ptr(),
            WS_CHILD | WS_TABSTOP,
            0,
            0,
            0,
            0,
            hwnd,
            QICUT_CONTROL_MEDIA_REMOVE as usize as *mut _,
            GetModuleHandleW(null()),
            null(),
        );
    }
}

unsafe fn qicut_create_track_state_controls(hwnd: HWND) {
    let button_class = qicut_wide("BUTTON");
    for row in 0..5_u16 {
        for column in 0..5_u16 {
            let id = QICUT_TRACK_CONTROL_BASE + row * 5 + column;
            let label = qicut_wide("—");
            unsafe {
                CreateWindowExW(
                    0,
                    button_class.as_ptr(),
                    label.as_ptr(),
                    WS_CHILD | WS_TABSTOP | 11,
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

unsafe fn qicut_show_track_menu(hwnd: HWND, visible_row: usize) -> Result<(), String> {
    let (track_kind, active_role) =
        qicut_editor::qicut_visible_track_audio_role_state(visible_row)?;
    let can_delete_track = qicut_editor::qicut_visible_track_can_delete(visible_row)?;
    let can_close_track_gaps = qicut_editor::qicut_visible_track_has_gaps(visible_row)?;
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the track menu".to_owned());
    }
    let collapse_label = qicut_wide("Collapse / expand track");
    let labels = ["Small", "Medium", "Large", "Reset to default"].map(qicut_wide);
    let role_header = qicut_wide(if track_kind == QiCutTrackKind::Captions {
        "Audio stem role (not available on caption tracks)"
    } else {
        "Audio stem role"
    });
    let role_labels = [
        ("Automatic", None),
        ("Voice", Some(QiCutAudioRole::Voice)),
        ("Music", Some(QiCutAudioRole::Music)),
        ("Sound effects", Some(QiCutAudioRole::Sfx)),
        ("Footage", Some(QiCutAudioRole::Footage)),
    ]
    .map(|(label, role)| (qicut_ui_wide(label), role));
    let result = (|| {
        if unsafe { AppendMenuW(menu, MF_STRING, 1, collapse_label.as_ptr()) } == 0
            || unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
        {
            return Err("Windows could not populate the track layout menu".to_owned());
        }
        let quick_state_labels = [
            (19, "Toggle mute"),
            (20, "Toggle solo"),
            (21, "Toggle track enabled"),
        ]
        .map(|(id, label)| (id, qicut_ui_wide(label)));
        for (id, label) in &quick_state_labels {
            if unsafe { AppendMenuW(menu, MF_STRING, *id, label.as_ptr()) } == 0 {
                return Err("Windows could not populate the track state menu".to_owned());
            }
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not populate the track layout menu".to_owned());
        }
        for (index, label) in labels.iter().enumerate() {
            if unsafe { AppendMenuW(menu, MF_STRING, index + 2, label.as_ptr()) } == 0 {
                return Err("Windows could not populate the track height menu".to_owned());
            }
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            || unsafe { AppendMenuW(menu, MF_STRING | MF_GRAYED, 6, role_header.as_ptr()) } == 0
        {
            return Err("Windows could not populate the track role menu".to_owned());
        }
        if track_kind != QiCutTrackKind::Captions {
            for (index, (label, role)) in role_labels.iter().enumerate() {
                let flags = MF_STRING | if *role == active_role { MF_CHECKED } else { 0 };
                if unsafe { AppendMenuW(menu, flags, index + 7, label.as_ptr()) } == 0 {
                    return Err("Windows could not populate the track role menu".to_owned());
                }
            }
        }
        let close_gaps_label = qicut_wide("Close all gaps on this track");
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING | if can_close_track_gaps { 0 } else { MF_GRAYED },
                    17,
                    close_gaps_label.as_ptr(),
                )
            } == 0
        {
            return Err("Windows could not populate the track editing menu".to_owned());
        }
        let track_actions = [
            (12, "Add video track above"),
            (13, "Add audio track above"),
            (14, "Add overlay track above"),
            (15, "Add captions track above"),
        ]
        .map(|(id, label)| (id, qicut_ui_wide(label)));
        let delete_label = qicut_wide("Delete track");
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not populate the track management menu".to_owned());
        }
        for (id, label) in &track_actions {
            if unsafe { AppendMenuW(menu, MF_STRING, *id, label.as_ptr()) } == 0 {
                return Err("Windows could not populate the track management menu".to_owned());
            }
        }
        let delete_flags = MF_STRING | if can_delete_track { 0 } else { MF_GRAYED };
        if unsafe { AppendMenuW(menu, delete_flags, 16, delete_label.as_ptr()) } == 0 {
            return Err("Windows could not populate the track management menu".to_owned());
        }
        let organize_label = qicut_wide("Organize compatible tracks");
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            || unsafe { AppendMenuW(menu, MF_STRING, 18, organize_label.as_ptr()) } == 0
        {
            return Err("Windows could not populate the track organization menu".to_owned());
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not read the track height menu position".to_owned());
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
        0 => Ok(()),
        1 => qicut_editor::qicut_toggle_visible_track_state(
            visible_row,
            qicut_editor::QiCutDesktopTrackState::Collapsed,
        ),
        2 => qicut_editor::qicut_set_visible_track_height_preset(
            visible_row,
            QiCutTrackHeightPreset::Small,
        ),
        3 => qicut_editor::qicut_set_visible_track_height_preset(
            visible_row,
            QiCutTrackHeightPreset::Medium,
        ),
        4 => qicut_editor::qicut_set_visible_track_height_preset(
            visible_row,
            QiCutTrackHeightPreset::Large,
        ),
        5 => qicut_editor::qicut_set_visible_track_height(visible_row, None),
        7 if track_kind != QiCutTrackKind::Captions => {
            qicut_editor::qicut_set_visible_track_audio_role(visible_row, None)
        }
        8 if track_kind != QiCutTrackKind::Captions => {
            qicut_editor::qicut_set_visible_track_audio_role(
                visible_row,
                Some(QiCutAudioRole::Voice),
            )
        }
        9 if track_kind != QiCutTrackKind::Captions => {
            qicut_editor::qicut_set_visible_track_audio_role(
                visible_row,
                Some(QiCutAudioRole::Music),
            )
        }
        10 if track_kind != QiCutTrackKind::Captions => {
            qicut_editor::qicut_set_visible_track_audio_role(visible_row, Some(QiCutAudioRole::Sfx))
        }
        11 if track_kind != QiCutTrackKind::Captions => {
            qicut_editor::qicut_set_visible_track_audio_role(
                visible_row,
                Some(QiCutAudioRole::Footage),
            )
        }
        12 => qicut_editor::qicut_add_track_above_visible_row(visible_row, QiCutTrackKind::Video),
        13 => qicut_editor::qicut_add_track_above_visible_row(visible_row, QiCutTrackKind::Audio),
        14 => qicut_editor::qicut_add_track_above_visible_row(visible_row, QiCutTrackKind::Overlay),
        15 => {
            qicut_editor::qicut_add_track_above_visible_row(visible_row, QiCutTrackKind::Captions)
        }
        16 if can_delete_track => qicut_editor::qicut_delete_visible_track(visible_row),
        16 => {
            Err("The selected track is locked or the sequence must retain another track".to_owned())
        }
        17 => qicut_editor::qicut_close_visible_track_gaps(visible_row),
        18 => qicut_editor::qicut_organize_timeline_tracks(),
        19 => qicut_editor::qicut_toggle_visible_track_state(
            visible_row,
            qicut_editor::QiCutDesktopTrackState::Muted,
        ),
        20 => qicut_editor::qicut_toggle_solo_track(visible_row, false),
        21 => qicut_editor::qicut_toggle_visible_track_state(
            visible_row,
            qicut_editor::QiCutDesktopTrackState::Enabled,
        ),
        _ => Err("Windows returned an unknown track menu command".to_owned()),
    }
}

unsafe fn qicut_layout_track_state_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let visible_tracks = qicut_editor::qicut_lock_state().and_then(|state| {
        if state.canvas_panel_open {
            return None;
        }
        let project = state.project.as_ref()?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
        let mut controls = Vec::new();
        let height_override = state
            .timeline_track_resize
            .as_ref()
            .map(|drag| (drag.track_id.as_str(), drag.current_height_px));
        for row in qicut_timeline::qicut_visible_track_rows_for_state(
            sequence,
            state.timeline_track_scroll,
            &state,
            height_override,
        ) {
            let Some(track) = sequence.tracks.get(row.track_index) else {
                continue;
            };
            controls.push((
                track.enabled,
                track.muted,
                track.locked,
                state.playback_solo_track_ids.contains(&track.id),
                track.kind != QiCutTrackKind::Captions,
                track.kind == QiCutTrackKind::Audio,
                row.y_offset,
                row.base_height_px.min(row.visible_height_px),
            ));
        }
        Some(controls)
    });
    let lefts = [117, 0, 137, 0, 0];
    for row in 0..5_usize {
        let track_state = visible_tracks.as_ref().and_then(|tracks| tracks.get(row));
        let (row_offset, row_height) = visible_tracks
            .as_ref()
            .and_then(|tracks| tracks.get(row))
            .map(|track| (track.6, track.7))
            .unwrap_or((0, 0));
        for (column, left) in lefts.into_iter().enumerate() {
            let id = QICUT_TRACK_CONTROL_BASE + row as u16 * 5 + column as u16;
            let button = unsafe { GetDlgItem(hwnd, i32::from(id)) };
            let top = timeline_top
                + qicut_timeline::QICUT_TIMELINE_TRACK_AREA_TOP_PX
                + row_offset
                + ((row_height - 24).max(0) / 2);
            let label = match (column, track_state) {
                (0, Some(track)) if track.5 => Some(if track.1 {
                    "Track muted"
                } else {
                    "Track audio enabled"
                }),
                (0, Some(track)) if track.0 => Some("Track visible"),
                (0, Some(_)) => Some("Track hidden"),
                (1, Some(track)) if track.1 => Some("Track muted"),
                (1, Some(_)) => Some("Track audio enabled"),
                (2, Some(track)) if track.2 => Some("Track locked"),
                (2, Some(_)) => Some("Track unlocked"),
                (3, Some(track)) if track.3 && track.4 => Some("S*"),
                (3, Some(track)) if track.4 => Some("S"),
                (4, Some(_)) => Some("Track options"),
                _ => None,
            };
            unsafe {
                MoveWindow(button, left, top, 20, 24, 1);
                if let Some(label) = label.filter(|_| left > 0) {
                    SetWindowTextW(button, qicut_ui_wide(label).as_ptr());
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
    let controls_width = (client.right.min(qicut_media_panel_width()) - 16).max(1);
    let (has_project, selected_asset_count, library_tab, canvas_open) =
        qicut_editor::qicut_lock_state().map_or((false, 0, 0, false), |state| {
            (
                state.project.is_some(),
                if state.selected_asset_ids.is_empty() {
                    usize::from(state.selected_asset_id.is_some())
                } else {
                    state.selected_asset_ids.len()
                },
                state.library_tab,
                state.canvas_panel_open,
            )
        });
    let search = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_SEARCH)) };
    let media_name = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_NAME)) };
    let media_name_apply = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_NAME_APPLY)) };
    let place = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_PLACE)) };
    let relink = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_RELINK)) };
    let link = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_LINK)) };
    let relink_link = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_RELINK_LINK)) };
    let proxy = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_PROXY)) };
    let remove = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_REMOVE)) };
    let stop_preview = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_PREVIEW_STOP)) };
    let pause_preview = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_PREVIEW_PAUSE)) };
    let import = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_IMPORT)) };
    let library_preview_active = qicut_editor::qicut_library_preview_active();
    let library_preview_transport = qicut_editor::qicut_library_preview_has_transport();
    let library_preview_paused = qicut_editor::qicut_library_preview_is_paused();
    unsafe {
        SetWindowTextW(
            relink_link,
            qicut_wide(if selected_asset_count > 1 {
                "Relink Selected as Links"
            } else {
                "Relink as Link"
            })
            .as_ptr(),
        );
        let search_top = qicut_workspace_layout::QICUT_LIBRARY_SEARCH_TOP;
        let search_height = qicut_workspace_layout::QICUT_LIBRARY_SEARCH_HEIGHT;
        let panel_right = qicut_media_panel_width() - 8;
        let import_width = 78;
        let search_right = if library_tab == 0 {
            panel_right - import_width - 8
        } else {
            panel_right
        };
        let search_edit_x = 46;
        let search_edit_h = 22;
        let search_edit_y = search_top + (search_height - search_edit_h) / 2;
        let search_width = (search_right - search_edit_x - 8).max(1);
        MoveWindow(search, search_edit_x, search_edit_y, search_width, search_edit_h, 1);
        MoveWindow(
            import,
            panel_right - import_width,
            search_top,
            import_width,
            search_height,
            1,
        );
        SetWindowTextW(import, qicut_wide("+ Import").as_ptr());
        ShowWindow(
            import,
            if has_project && library_tab == 0 && !canvas_open {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        MoveWindow(stop_preview, 8 + controls_width - 44, 184, 40, 24, 1);
        MoveWindow(pause_preview, 8 + controls_width - 92, 184, 44, 24, 1);
        SetWindowTextW(
            pause_preview,
            qicut_wide(if library_preview_paused {
                "Resume"
            } else {
                "Pause"
            })
            .as_ptr(),
        );
        ShowWindow(
            stop_preview,
            if library_preview_active {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            pause_preview,
            if library_preview_active && library_preview_transport {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            search,
            if (has_project && matches!(library_tab, 0..=4)) || library_tab == 4 {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        for control in [
            media_name,
            media_name_apply,
            place,
            proxy,
            relink,
            link,
            relink_link,
            remove,
        ] {
            ShowWindow(control, SW_HIDE);
        }
    }
}

fn qicut_library_search_placeholder(tab: usize) -> &'static str {
    match tab {
        1 => "Search effects, looks, tags...",
        2 => "Search transitions...",
        3 => "Search title styles and animations...",
        4 => "Search sound effects, tags...",
        _ => "Search clips, folders...",
    }
}

unsafe fn qicut_library_preview_seek_position(hwnd: HWND, x: i32) -> Option<u64> {
    if !qicut_editor::qicut_library_preview_has_transport() {
        return None;
    }
    let state = qicut_editor::qicut_lock_state()?;
    let duration_us = state.library_preview_duration_us;
    if duration_us == 0 {
        return None;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let left = 62;
    let right = (client.right.min(qicut_media_panel_width()) - 16).max(left + 1);
    let position = x.clamp(left, right) - left;
    let width = right - left;
    Some((u128::from(position as u32) * u128::from(duration_us) / u128::from(width as u32)) as u64)
}

unsafe fn qicut_library_preview_seek_from_point(hwnd: HWND, x: i32, y: i32) -> Option<u64> {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let left = 62;
    let right = (client.right.min(qicut_media_panel_width()) - 16).max(left + 1);
    if !(left..=right).contains(&x) || !(213..=224).contains(&y) {
        return None;
    }
    unsafe { qicut_library_preview_seek_position(hwnd, x) }
}

unsafe fn qicut_layout_sequence_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_SELECT)) };
    let add = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_ADD_SEQUENCE)) };
    let delete = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_DELETE_SEQUENCE)) };
    let settings = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_SEQUENCE_SETTINGS)) };
    let snap = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_TOGGLE_SNAP)) };
    let magnet = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_TOGGLE_MAGNET)) };
    let linkage = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_TOGGLE_LINKAGE)) };
    let sequence_data = qicut_editor::qicut_lock_state().map(|state| {
        let project = state.project.as_ref();
        let labels = project.map_or_else(Vec::new, |project| {
            project
                .sequences
                .iter()
                .map(|sequence| sequence.name.clone())
                .collect::<Vec<_>>()
        });
        let selected_index = project
            .and_then(|project| {
                project
                    .sequences
                    .iter()
                    .position(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
            })
            .unwrap_or(0);
        let sequence_count = labels.len();
        (
            !state.canvas_panel_open && project.is_some(),
            labels,
            selected_index,
            state.timeline_snap_enabled,
            sequence_count,
        )
    });
    unsafe {
        SendMessageW(combo, CB_RESETCONTENT, 0, 0);
        let (has_timeline, has_multiple_sequences) =
            if let Some((has_timeline, labels, selected_index, snap_enabled, sequence_count)) =
                sequence_data
            {
                for label in labels {
                    let wide = qicut_wide(&label);
                    SendMessageW(combo, CB_ADDSTRING, 0, wide.as_ptr() as LPARAM);
                }
                SendMessageW(combo, CB_SETCURSEL, selected_index, 0);
                SetWindowTextW(
                    snap,
                    qicut_wide(if snap_enabled {
                        "Snap: On"
                    } else {
                        "Snap: Off"
                    })
                    .as_ptr(),
                );
                (has_timeline, sequence_count > 1)
            } else {
                (false, false)
            };
        MoveWindow(
            combo,
            316,
            qicut_timeline::qicut_timeline_top(client.bottom) + 8,
            (client.right - 332).clamp(120, 240),
            28,
            1,
        );
        ShowWindow(
            combo,
            if has_timeline && has_multiple_sequences && client.right >= 520 {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        for control in [add, delete, settings, magnet, linkage] {
            ShowWindow(control, SW_HIDE);
        }
        ShowWindow(
            snap,
            if has_timeline && client.right >= 800 {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
    }
}

unsafe fn qicut_sync_timeline_switch_controls(hwnd: HWND) {
    let Some((snap_enabled, magnet_enabled, linkage_enabled)) = qicut_editor::qicut_lock_state()
        .map(|state| {
            (
                state.timeline_snap_enabled,
                state.timeline_magnet_enabled,
                state.timeline_linkage_enabled,
            )
        })
    else {
        return;
    };
    let snap = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_TOGGLE_SNAP)) };
    let magnet = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_TOGGLE_MAGNET)) };
    let linkage = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_TOGGLE_LINKAGE)) };
    unsafe {
        SetWindowTextW(
            snap,
            qicut_wide(if snap_enabled {
                "Snap: On"
            } else {
                "Snap: Off"
            })
            .as_ptr(),
        );
        SetWindowTextW(
            magnet,
            qicut_wide(if magnet_enabled {
                "Magnet: On"
            } else {
                "Magnet: Off"
            })
            .as_ptr(),
        );
        SetWindowTextW(
            linkage,
            qicut_wide(if linkage_enabled {
                "Linkage: On"
            } else {
                "Linkage: Off"
            })
            .as_ptr(),
        );
    }
}

unsafe fn qicut_layout_sequence_settings_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let left = (client.right - qicut_editor::qicut_inspector_panel_width(client.right)).max(390);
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
    let settings = settings_open && timeline_top >= 480 && available_width >= 248;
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
    let reframe = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_SETTINGS_REFRAME)) };
    let frame_presets =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_SEQUENCE_FRAME_PRESETS)) };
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
        MoveWindow(frame_presets, left + 16, 382, 100, 28, 1);
        MoveWindow(reframe, left + 124, 382, 140, 28, 1);
        for control in [
            name,
            width,
            height,
            fps_numerator,
            fps_denominator,
            audio_rate,
            save,
            cancel,
            reframe,
            frame_presets,
        ] {
            ShowWindow(control, visible);
        }
    }
}

unsafe fn qicut_layout_caption_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let style_editor_requested = QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed);
    let visual_editor_requested = QICUT_CAPTION_VISUAL_EDITOR_OPEN.load(Ordering::Relaxed);
    let panel_width = qicut_editor::qicut_inspector_panel_width(client.right);
    let left = (client.right - panel_width).max(390);
    let available_width = (client.right - left - 32).max(1);
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let controls_fit = timeline_top >= 350 && available_width >= 180;
    let caption_style_selection_count = qicut_editor::qicut_caption_style_selection_count();
    let selected = qicut_editor::qicut_lock_state().map(|state| {
        (
            state.project.is_some(),
            state.selected_clip_id.is_some(),
            state.selected_caption_id.is_some() || caption_style_selection_count > 0,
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
    let style_editor_open = style_editor_requested && has_caption_track;
    let visual_editor_open = visual_editor_requested && has_caption_track;
    if !has_caption_track {
        QICUT_CAPTION_STYLE_EDITOR_OPEN.store(false, Ordering::Relaxed);
        QICUT_CAPTION_VISUAL_EDITOR_OPEN.store(false, Ordering::Relaxed);
    }
    let show_caption = panel_visible && has_caption && !style_editor_open && !visual_editor_open;
    let show_new =
        panel_visible && !has_clip && !has_caption && !style_editor_open && !visual_editor_open;
    let show_styles_toggle = panel_visible && has_caption_track;
    let show_visual_toggle = show_styles_toggle
        && timeline_top >= 500
        && available_width >= 220
        && (has_caption || visual_editor_requested);
    let show_styles_editor = show_styles_toggle && style_editor_open;
    let show_visual_editor = show_visual_toggle && visual_editor_open;
    let show_caption_animation = available_width >= 220 && (show_caption || show_visual_editor);
    let caption_style_apply_all = qicut_editor::qicut_caption_style_apply_all();
    let show_caption_style_scope =
        (show_styles_editor || show_visual_editor) && timeline_top >= 350 && available_width >= 330;
    let show_visual_style_controls = show_visual_editor && (caption_style_apply_all || has_caption);
    let text = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_TEXT)) };
    let settings = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_SETTINGS)) };
    let settings_label =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_SETTINGS_LABEL)) };
    let placement = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_PLACEMENT)) };
    let styles_text = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_STYLES_TEXT)) };
    let start = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_START)) };
    let end = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_END)) };
    let save = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_SAVE)) };
    let caption_browser = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_BROWSER)) };
    let new_cue = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_NEW)) };
    let styles_toggle = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_STYLES_TOGGLE)) };
    let styles_apply = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_STYLES_APPLY)) };
    let visual_toggle = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_VISUAL_TOGGLE)) };
    let animation = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_ANIMATION)) };
    let style_scope = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_STYLE_SCOPE)) };
    let visual_fields = [
        QICUT_CONTROL_CAPTION_VISUAL_FONT,
        QICUT_CONTROL_CAPTION_VISUAL_SIZE,
        QICUT_CONTROL_CAPTION_VISUAL_COLOR,
        QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND,
        QICUT_CONTROL_CAPTION_VISUAL_WEIGHT,
        QICUT_CONTROL_CAPTION_VISUAL_FONT_STYLE,
        QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE,
        QICUT_CONTROL_CAPTION_VISUAL_STRIKE,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR,
        QICUT_CONTROL_CAPTION_VISUAL_OPACITY,
        QICUT_CONTROL_CAPTION_VISUAL_LETTER_SPACING,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET_Y,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_BLUR,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_COLOR,
        QICUT_CONTROL_CAPTION_VISUAL_LINE_HEIGHT,
        QICUT_CONTROL_CAPTION_VISUAL_FONT_STRETCH,
        QICUT_CONTROL_CAPTION_VISUAL_SMALL_CAPS,
        QICUT_CONTROL_CAPTION_VISUAL_TEXT_TRANSFORM,
        QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_RADIUS,
        QICUT_CONTROL_CAPTION_VISUAL_TEXT_ALIGN,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_LAYERS,
    ]
    .map(|id| unsafe { GetDlgItem(hwnd, i32::from(id)) });
    let visual_labels = [
        QICUT_CONTROL_CAPTION_VISUAL_FONT_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_SIZE_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_COLOR_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_WEIGHT_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_FONT_STYLE_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_STRIKE_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_OPACITY_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_LETTER_SPACING_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET_Y_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_BLUR_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_COLOR_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_LINE_HEIGHT_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_FONT_STRETCH_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_SMALL_CAPS_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_TEXT_TRANSFORM_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_RADIUS_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_TEXT_ALIGN_LABEL,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_LAYERS_LABEL,
    ]
    .map(|id| unsafe { GetDlgItem(hwnd, i32::from(id)) });
    let visual_apply = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_VISUAL_APPLY)) };
    let field_width = ((available_width - 38) / 2).max(1);
    let styles_text_top = 136;
    let styles_height = if show_styles_editor {
        (timeline_top - 250).max(100)
    } else {
        0
    };
    let styles_button_y = if style_editor_open {
        timeline_top - 74
    } else if visual_editor_open {
        (timeline_top - 74).max(458)
    } else if has_caption {
        304
    } else {
        136
    };
    let styles_toggle_label = qicut_wide(if style_editor_open {
        "Close CSS"
    } else {
        "CSS"
    });
    let visual_toggle_label = qicut_wide(if visual_editor_open {
        "Close Visual"
    } else {
        "Visual"
    });
    let show_caption_placement = panel_visible
        && has_caption_track
        && !style_editor_open
        && !visual_editor_open
        && available_width >= 300;
    let settings_width = if show_caption_placement {
        available_width - 182
    } else {
        (available_width - 88).max(1)
    };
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
        MoveWindow(settings_label, left + 16, 239, 84, 20, 1);
        MoveWindow(settings, left + 104, 236, settings_width, 24, 1);
        MoveWindow(placement, left + 16 + available_width - 88, 236, 88, 24, 1);
        MoveWindow(start, left + 16, 264, field_width, 24, 1);
        MoveWindow(end, left + 22 + field_width, 264, field_width, 24, 1);
        if show_caption {
            let gap = 6;
            if show_caption_animation {
                let save_width = (available_width * 22 / 100).max(54);
                let animation_width = (available_width * 22 / 100).max(54);
                let toggle_width =
                    (available_width - save_width - animation_width - gap * 3).max(1) / 2;
                MoveWindow(save, left + 16, 304, save_width, 28, 1);
                MoveWindow(
                    animation,
                    left + 16 + save_width + gap,
                    304,
                    animation_width,
                    28,
                    1,
                );
                MoveWindow(
                    styles_toggle,
                    left + 16 + save_width + animation_width + gap * 2,
                    304,
                    toggle_width,
                    28,
                    1,
                );
                MoveWindow(
                    visual_toggle,
                    left + 16 + save_width + animation_width + gap * 3 + toggle_width,
                    304,
                    toggle_width,
                    28,
                    1,
                );
            } else {
                let button_width = ((available_width - gap * 2) / 3).max(1);
                MoveWindow(save, left + 16, 304, button_width, 28, 1);
                MoveWindow(
                    styles_toggle,
                    left + 16 + button_width + gap,
                    304,
                    button_width,
                    28,
                    1,
                );
                MoveWindow(
                    visual_toggle,
                    left + 16 + (button_width + gap) * 2,
                    304,
                    button_width,
                    28,
                    1,
                );
            }
        } else if show_visual_editor {
            let gap = 6;
            let button_width = ((available_width - gap * 3) / 4).max(1);
            let action_x = left + 16;
            let action_y = styles_button_y;
            MoveWindow(visual_apply, action_x, action_y, button_width, 28, 1);
            MoveWindow(
                animation,
                action_x + button_width + gap,
                action_y,
                button_width,
                28,
                1,
            );
            MoveWindow(
                styles_toggle,
                action_x + (button_width + gap) * 2,
                action_y,
                button_width,
                28,
                1,
            );
            MoveWindow(
                visual_toggle,
                action_x + (button_width + gap) * 3,
                action_y,
                button_width,
                28,
                1,
            );
        } else if show_styles_editor {
            let gap = 6;
            let button_width = ((available_width - gap * 2) / 3).max(1);
            let action_x = left + 16;
            let action_y = styles_button_y;
            MoveWindow(styles_apply, action_x, action_y, button_width, 28, 1);
            MoveWindow(
                styles_toggle,
                action_x + button_width + gap,
                action_y,
                button_width,
                28,
                1,
            );
            MoveWindow(
                visual_toggle,
                action_x + (button_width + gap) * 2,
                action_y,
                button_width,
                28,
                1,
            );
        } else {
            MoveWindow(save, left + 16, 304, 108, 28, 1);
            MoveWindow(styles_toggle, left + 132, styles_button_y, 108, 28, 1);
        }
        MoveWindow(new_cue, left + 16, 136, 120, 28, 1);
        MoveWindow(
            style_scope,
            if visual_editor_open {
                left + 16
            } else {
                left + 132
            },
            112,
            if visual_editor_open {
                available_width
            } else {
                (available_width - 116).max(1)
            },
            24,
            1,
        );
        let shadow_count = qicut_editor::qicut_selected_caption_shadow_layer_count();
        for id in [
            QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET,
            QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET_Y,
            QICUT_CONTROL_CAPTION_VISUAL_SHADOW_BLUR,
            QICUT_CONTROL_CAPTION_VISUAL_SHADOW_COLOR,
        ] {
            let control = GetDlgItem(hwnd, i32::from(id));
            EnableWindow(control, i32::from(shadow_count <= 1));
        }
        MoveWindow(caption_browser, left + 16, 340, available_width, 28, 1);
        for index in 0..visual_fields.len() {
            let row_y = if visual_editor_open { 142 } else { 136 } + (index / 2) as i32 * 26;
            let column = (index % 2) as i32;
            let cell_width = ((available_width - 8) / 2).max(1);
            let spans_columns = index + 1 == visual_fields.len();
            let cell_left = if spans_columns {
                left + 16
            } else {
                left + 16 + column * (cell_width + 8)
            };
            let control_width = if spans_columns {
                (available_width - 78).max(1)
            } else {
                (cell_width - 78).max(1)
            };
            MoveWindow(visual_labels[index], cell_left, row_y + 4, 74, 22, 1);
            MoveWindow(
                visual_fields[index],
                cell_left + 76,
                row_y,
                control_width,
                if index == 0 { 160 } else { 24 },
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
        SetWindowTextW(visual_toggle, visual_toggle_label.as_ptr());
        SetWindowTextW(
            save,
            qicut_wide(if available_width < 300 {
                "Save"
            } else {
                "Save Cue"
            })
            .as_ptr(),
        );
        SetWindowTextW(
            animation,
            qicut_wide(if available_width < 300 {
                "FX"
            } else {
                "Look / FX"
            })
            .as_ptr(),
        );
        let style_scope_text = if caption_style_apply_all {
            "Visual: All Cues".to_owned()
        } else if caption_style_selection_count > 1 {
            format!("Visual: {} Selected Cues", caption_style_selection_count)
        } else if has_caption {
            "Visual: Selected Cue".to_owned()
        } else {
            "Visual: Select a Cue".to_owned()
        };
        let style_scope_label = qicut_wide(&style_scope_text);
        SetWindowTextW(style_scope, style_scope_label.as_ptr());
        ShowWindow(text, if show_caption { SW_SHOW } else { SW_HIDE });
        ShowWindow(settings_label, if show_caption { SW_SHOW } else { SW_HIDE });
        ShowWindow(settings, if show_caption { SW_SHOW } else { SW_HIDE });
        ShowWindow(
            placement,
            if show_caption_placement {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            styles_text,
            if show_styles_editor { SW_SHOW } else { SW_HIDE },
        );
        ShowWindow(start, if show_caption { SW_SHOW } else { SW_HIDE });
        ShowWindow(end, if show_caption { SW_SHOW } else { SW_HIDE });
        ShowWindow(save, if show_caption { SW_SHOW } else { SW_HIDE });
        ShowWindow(
            caption_browser,
            if show_styles_toggle
                && !style_editor_open
                && !visual_editor_open
                && timeline_top >= 376
            {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            animation,
            if show_caption_animation {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(new_cue, if show_new { SW_SHOW } else { SW_HIDE });
        ShowWindow(
            styles_toggle,
            if show_styles_toggle { SW_SHOW } else { SW_HIDE },
        );
        ShowWindow(
            visual_toggle,
            if show_visual_toggle { SW_SHOW } else { SW_HIDE },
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
        ShowWindow(
            style_scope,
            if show_caption_style_scope {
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
    let left = (client.right - qicut_editor::qicut_inspector_panel_width(client.right)).max(390);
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
    let model = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CANVAS_MODEL)) };
    let service_picker =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CANVAS_SERVICE_PICKER)) };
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
            if has_canvas_generation {
                let service_button_width = 72;
                let service_edit_width = (available_width - service_button_width - 8).max(48);
                MoveWindow(body, left + 16, 146, available_width, 108, 1);
                MoveWindow(start, left + 16, 282, available_width, 24, 1);
                MoveWindow(end, left + 16, 330, service_edit_width, 24, 1);
                MoveWindow(
                    service_picker,
                    left + 24 + service_edit_width,
                    330,
                    service_button_width,
                    24,
                    1,
                );
                MoveWindow(model, left + 16, 378, available_width, 24, 1);
                MoveWindow(new_note, left + 16, 420, button_width, 28, 1);
                MoveWindow(save, left + 24 + button_width, 420, button_width, 28, 1);
                MoveWindow(resolve, left + 16, 456, button_width, 28, 1);
                MoveWindow(delete, left + 24 + button_width, 456, button_width, 28, 1);
            } else {
                MoveWindow(body, left + 16, 146, available_width, 132, 1);
                MoveWindow(start, left + 16, 302, available_width, 24, 1);
                MoveWindow(end, left + 16, 0, 0, 0, 1);
                MoveWindow(model, left + 16, 0, 0, 0, 1);
                MoveWindow(service_picker, left + 16, 0, 0, 0, 1);
                MoveWindow(new_note, left + 16, 342, button_width, 28, 1);
                MoveWindow(save, left + 24 + button_width, 342, button_width, 28, 1);
                MoveWindow(resolve, left + 16, 378, button_width, 28, 1);
                MoveWindow(delete, left + 24 + button_width, 378, button_width, 28, 1);
            }
            MoveWindow(reply_body, left + 16, 0, 0, 0, 1);
            MoveWindow(add_reply, left + 16, 0, 0, 0, 1);
            MoveWindow(delete_reply, left + 16, 0, 0, 0, 1);
        } else {
            MoveWindow(body, left + 16, 280, available_width, 68, 1);
            MoveWindow(start, left + 16, 374, field_width, 24, 1);
            MoveWindow(end, left + 22 + field_width, 374, field_width, 24, 1);
            MoveWindow(model, left + 16, 0, 0, 0, 1);
            MoveWindow(service_picker, left + 16, 0, 0, 0, 1);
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
            if (has_canvas_generation || !canvas_open) && show_content_editor {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            model,
            if canvas_open && show_content_editor && has_canvas_generation {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            service_picker,
            if canvas_open && show_content_editor && has_canvas_generation {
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
                    String::new(),
                )),
                Some(qicut_project::QiCutCanvasNodeKind::Generation { task }) => Some((
                    task.prompt.clone(),
                    task.title.clone().unwrap_or_default(),
                    task.provider_id.clone().unwrap_or_default(),
                    task.model_id.clone().unwrap_or_default(),
                )),
                _ => Some((String::new(), String::new(), String::new(), String::new())),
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
                    String::new(),
                )
            })
    });
    let Some((body, start, end, model)) = selected else {
        return;
    };
    for (id, value) in [
        (QICUT_CONTROL_REVIEW_BODY, body),
        (QICUT_CONTROL_REVIEW_START, start),
        (QICUT_CONTROL_REVIEW_END, end),
        (QICUT_CONTROL_CANVAS_MODEL, model),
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
    let left = (client.right - qicut_editor::qicut_inspector_panel_width(client.right)).max(390);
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
        && (qicut_editor::qicut_selected_clip_supports_visual_properties()
            || qicut_editor::qicut_selected_clip_supports_audio_animation());
    let combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_PROPERTY)) };
    let layer_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_LAYER)) };
    let easing_combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_EASING)) };
    let value = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_VALUE)) };
    let set = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_SET)) };
    let remove = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_REMOVE)) };
    let curve_mode = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_CURVE_MODE)) };
    let auto_keyframe = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_AUTO)) };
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
    qicut_editor::qicut_set_inspector_keyframe_curve_editing(curve_editing);
    let composition_layer_target = qicut_editor::qicut_selected_clip_is_composition();
    let value_width = (available_width - 164).max(1);
    let set_left = left + 16 + value_width + 6;
    let remove_left = set_left + 72 + 6;
    let remove_width = (available_width - (remove_left - (left + 16))).max(1);
    let static_value_width = (available_width - 80).max(1);
    let static_apply_left = left + 16 + static_value_width + 6;
    let auto_width = ((available_width - 6) * 45 / 100).max(1);
    let curve_left = left + 16 + auto_width + 6;
    let curve_width = (available_width - auto_width - 6).max(1);
    unsafe {
        MoveWindow(layer_control, left + 16, 430, available_width, 23, 1);
        MoveWindow(combo, left + 16, 458, available_width, 25, 1);
        MoveWindow(easing_combo, left + 16, 488, available_width, 24, 1);
        MoveWindow(auto_keyframe, left + 16, 516, auto_width, 22, 1);
        MoveWindow(curve_mode, curve_left, 516, curve_width, 22, 1);
        MoveWindow(value, left + 16, 542, value_width, 24, 1);
        MoveWindow(set, set_left, 542, 72, 24, 1);
        MoveWindow(remove, remove_left, 542, remove_width, 24, 1);
        MoveWindow(static_value, left + 16, 586, static_value_width, 24, 1);
        MoveWindow(apply_static, static_apply_left, 586, 74, 24, 1);
        ShowWindow(
            layer_control,
            if show && composition_layer_target {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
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
        ShowWindow(auto_keyframe, if show { SW_SHOW } else { SW_HIDE });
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
    let left = (client.right - qicut_editor::qicut_inspector_panel_width(client.right)).max(390);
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
    let composition_animation_selector = timeline_top >= 612
        && !qicut_editor::qicut_lock_state().is_some_and(|state| {
            state.sequence_settings_open || state.review_panel_open || state.canvas_panel_open
        })
        && qicut_editor::qicut_lock_state().is_some_and(|state| {
            state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Animation
        })
        && qicut_editor::qicut_selected_clip_is_composition();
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
        MoveWindow(
            layer_control,
            left + 16,
            if composition_animation_selector {
                430
            } else {
                458
            },
            available_width,
            23,
            1,
        );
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
        ShowWindow(
            layer_control,
            if show_controls || composition_animation_selector {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
    }
    unsafe { qicut_layout_composition_layer_effects_controls(hwnd) };
}

unsafe fn qicut_layout_composition_layer_effects_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let left = (client.right - qicut_editor::qicut_inspector_panel_width(client.right)).max(390);
    let available_width = (client.right - left - 32).max(1);
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let panel_available = timeline_top >= 548
        && !qicut_editor::qicut_lock_state().is_some_and(|state| {
            state.sequence_settings_open || state.review_panel_open || state.canvas_panel_open
        })
        && qicut_editor::qicut_lock_state().is_some_and(|state| {
            state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::LayerEffects
        })
        && qicut_editor::qicut_selected_clip_supports_visual_properties();
    let layer_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_LAYER)) };
    let move_back = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_LAYER_MOVE_BACK)) };
    let move_forward = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_LAYER_MOVE_FORWARD)) };
    let layers = qicut_editor::qicut_selected_composition_layers();
    let selected_layer_id = qicut_editor::qicut_lock_state()
        .and_then(|state| state.selected_composition_layer_id.clone());
    let selected_index = layers
        .iter()
        .position(|(layer_id, _)| Some(layer_id) == selected_layer_id.as_ref());
    let show_order_controls = panel_available
        && !layers.is_empty()
        && !qicut_composition_workspace::qicut_text_editor_open();
    let animation_target_selector = timeline_top >= 612
        && qicut_editor::qicut_lock_state().is_some_and(|state| {
            !state.sequence_settings_open
                && !state.review_panel_open
                && !state.canvas_panel_open
                && state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Animation
        })
        && qicut_editor::qicut_selected_clip_is_composition();
    let button_width = ((available_width - 6) / 2).max(1);
    unsafe {
        SetWindowTextW(
            move_back,
            qicut_wide(if selected_index.is_some_and(|index| index > 0) {
                "Send back one"
            } else {
                "At back"
            })
            .as_ptr(),
        );
        SetWindowTextW(
            move_forward,
            qicut_wide(
                if selected_index.is_some_and(|index| index + 1 < layers.len()) {
                    "Bring forward one"
                } else {
                    "At front"
                },
            )
            .as_ptr(),
        );
        MoveWindow(move_back, left + 16, 430, button_width, 23, 1);
        MoveWindow(
            move_forward,
            left + 16 + button_width + 6,
            430,
            button_width,
            23,
            1,
        );
        MoveWindow(
            layer_control,
            left + 16,
            if animation_target_selector { 430 } else { 458 },
            available_width,
            23,
            1,
        );
        ShowWindow(
            move_back,
            if show_order_controls {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            move_forward,
            if show_order_controls {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        ShowWindow(
            layer_control,
            if show_order_controls || animation_target_selector {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
    }
    unsafe { qicut_composition_workspace::qicut_layout_controls(hwnd) };
}

unsafe fn qicut_sync_text_animation_controls(hwnd: HWND) {
    if qicut_editor::qicut_lock_state().is_some_and(|state| {
        state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::LayerEffects
    }) {
        unsafe { qicut_sync_composition_layer_controls(hwnd) };
        unsafe { qicut_composition_workspace::qicut_sync_controls(hwnd) };
        unsafe { qicut_layout_composition_layer_effects_controls(hwnd) };
        return;
    }
    if qicut_editor::qicut_lock_state().is_some_and(|state| {
        state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Animation
    }) && qicut_editor::qicut_selected_clip_is_composition()
    {
        unsafe { qicut_sync_composition_animation_target_controls(hwnd) };
        unsafe { qicut_sync_keyframe_controls(hwnd) };
        unsafe { qicut_layout_keyframe_controls(hwnd) };
        return;
    }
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

unsafe fn qicut_sync_composition_layer_controls(hwnd: HWND) {
    let layer_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_LAYER)) };
    let layers = qicut_editor::qicut_selected_composition_layers();
    let selected_layer_id = qicut_editor::qicut_lock_state()
        .and_then(|state| state.selected_composition_layer_id.clone());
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
        let _ = qicut_editor::qicut_select_composition_layer(selected_index);
    }
}

unsafe fn qicut_sync_composition_animation_target_controls(hwnd: HWND) {
    let layer_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_TEXT_ANIMATION_LAYER)) };
    let layers = qicut_editor::qicut_selected_composition_layers();
    unsafe { SendMessageW(layer_control, CB_RESETCONTENT, 0, 0) };
    let clip_label = qicut_wide("Clip · outer transform");
    unsafe {
        SendMessageW(
            layer_control,
            CB_ADDSTRING,
            0,
            clip_label.as_ptr() as LPARAM,
        )
    };
    for (_, layer_name) in &layers {
        let label = qicut_wide(&format!("Layer · {layer_name}"));
        unsafe { SendMessageW(layer_control, CB_ADDSTRING, 0, label.as_ptr() as LPARAM) };
    }
    let layer_target = qicut_editor::qicut_selected_composition_layer_animation_target();
    let selected_layer_id = qicut_editor::qicut_lock_state()
        .and_then(|state| state.selected_composition_layer_id.clone());
    let selected_index = if layer_target {
        layers
            .iter()
            .position(|(layer_id, _)| Some(layer_id) == selected_layer_id.as_ref())
            .map_or(usize::from(!layers.is_empty()), |index| index + 1)
    } else {
        0
    };
    unsafe { SendMessageW(layer_control, CB_SETCURSEL, selected_index as WPARAM, 0) };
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
                    cue.settings.clone(),
                    cue.start_us as f64 / 1_000_000.0,
                    cue.end_us as f64 / 1_000_000.0,
                )
            })
    });
    let Some((text, settings, start, end)) = selected else {
        return;
    };
    let text_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_TEXT)) };
    let settings_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_SETTINGS)) };
    let start_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_START)) };
    let end_control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_END)) };
    unsafe {
        SetWindowTextW(text_control, qicut_wide(&text).as_ptr());
        SetWindowTextW(settings_control, qicut_wide(&settings).as_ptr());
        SetWindowTextW(start_control, qicut_wide(&format!("{start:.6}")).as_ptr());
        SetWindowTextW(end_control, qicut_wide(&format!("{end:.6}")).as_ptr());
    }
}

unsafe fn qicut_handle_caption_font_notification(
    hwnd: HWND,
    command: u16,
    notification: u16,
) -> bool {
    if command != QICUT_CONTROL_CAPTION_VISUAL_FONT {
        return false;
    }
    if notification == CBN_SELCHANGE as u16 {
        if let Some(family) = qicut_font_picker::qicut_selected_font_picker_family(
            hwnd,
            QICUT_CONTROL_CAPTION_VISUAL_FONT,
        ) && let Err(error) = qicut_editor::qicut_preview_caption_font_family(hwnd, &family)
        {
            qicut_set_status(format!("Caption font preview: {error}"));
        }
        return true;
    }
    if notification == CBN_SELENDCANCEL as u16 {
        qicut_editor::qicut_cancel_font_preview(hwnd);
        if let Some(values) = qicut_editor::qicut_selected_caption_visual_values() {
            qicut_font_picker::qicut_select_font_picker_family(
                hwnd,
                QICUT_CONTROL_CAPTION_VISUAL_FONT,
                &values[0],
            );
        }
        return true;
    }
    if notification != CBN_SELENDOK as u16 {
        return false;
    }
    qicut_editor::qicut_cancel_font_preview(hwnd);
    let Some(family) = qicut_font_picker::qicut_selected_font_picker_family(
        hwnd,
        QICUT_CONTROL_CAPTION_VISUAL_FONT,
    ) else {
        if let Some(values) = qicut_editor::qicut_selected_caption_visual_values() {
            qicut_font_picker::qicut_select_font_picker_family(
                hwnd,
                QICUT_CONTROL_CAPTION_VISUAL_FONT,
                &values[0],
            );
        }
        return true;
    };
    let Some(mut values) = qicut_editor::qicut_selected_caption_visual_values() else {
        return true;
    };
    let original_family = values[0].clone();
    if original_family.eq_ignore_ascii_case(&family) {
        return true;
    }
    values[0] = family.clone();
    if let Err(error) = qicut_editor::qicut_apply_selected_caption_visual_style(values) {
        qicut_set_status(format!("Caption font: {error}"));
        let control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_VISUAL_FONT)) };
        let original_family = qicut_wide(&original_family);
        unsafe { SetWindowTextW(control, original_family.as_ptr()) };
        return true;
    }
    if let Err(error) = qicut_font_picker::qicut_record_recent_font(&family) {
        qicut_set_status(format!(
            "Caption font was applied, but recent history could not be saved: {error}"
        ));
    }
    if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
        qicut_set_status(format!(
            "Caption font was applied, but preview could not update: {error}"
        ));
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
    true
}

unsafe fn qicut_sync_caption_style_controls(hwnd: HWND) {
    let css = qicut_editor::qicut_selected_caption_styles()
        .map(|(_, styles, _)| styles.join("\n\n"))
        .unwrap_or_default();
    let control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_STYLES_TEXT)) };
    unsafe { SetWindowTextW(control, qicut_wide(&css).as_ptr()) };
    unsafe { qicut_sync_caption_visual_controls(hwnd) };
}

unsafe fn qicut_sync_caption_visual_controls(hwnd: HWND) {
    qicut_font_picker::qicut_populate_font_picker(hwnd, QICUT_CONTROL_CAPTION_VISUAL_FONT, None);
    let values = qicut_editor::qicut_selected_caption_visual_values().unwrap_or_default();
    for (id, value) in [
        QICUT_CONTROL_CAPTION_VISUAL_FONT,
        QICUT_CONTROL_CAPTION_VISUAL_SIZE,
        QICUT_CONTROL_CAPTION_VISUAL_COLOR,
        QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND,
        QICUT_CONTROL_CAPTION_VISUAL_WEIGHT,
        QICUT_CONTROL_CAPTION_VISUAL_FONT_STYLE,
        QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE,
        QICUT_CONTROL_CAPTION_VISUAL_STRIKE,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH,
        QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR,
        QICUT_CONTROL_CAPTION_VISUAL_OPACITY,
        QICUT_CONTROL_CAPTION_VISUAL_LETTER_SPACING,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET_Y,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_BLUR,
        QICUT_CONTROL_CAPTION_VISUAL_SHADOW_COLOR,
        QICUT_CONTROL_CAPTION_VISUAL_LINE_HEIGHT,
        QICUT_CONTROL_CAPTION_VISUAL_FONT_STRETCH,
        QICUT_CONTROL_CAPTION_VISUAL_SMALL_CAPS,
        QICUT_CONTROL_CAPTION_VISUAL_TEXT_TRANSFORM,
        QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_RADIUS,
    ]
    .into_iter()
    .zip(values.iter())
    {
        let control = unsafe { GetDlgItem(hwnd, i32::from(id)) };
        unsafe { SetWindowTextW(control, qicut_wide(value).as_ptr()) };
    }
    let text_align_index = match values[21].as_str() {
        "left" => 1,
        "center" => 2,
        "right" => 3,
        _ => 0,
    };
    let text_align =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_VISUAL_TEXT_ALIGN)) };
    unsafe { SendMessageW(text_align, CB_SETCURSEL, text_align_index as usize, 0) };
    let shadow_layers =
        unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_VISUAL_SHADOW_LAYERS)) };
    unsafe { SetWindowTextW(shadow_layers, qicut_wide(&values[22]).as_ptr()) };
}

unsafe fn qicut_save_caption_styles_from_controls(hwnd: HWND) -> Result<(), String> {
    let css = unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_CAPTION_STYLES_TEXT)? };
    qicut_editor::qicut_save_selected_caption_styles(css)
}

unsafe fn qicut_save_caption_visual_from_controls(hwnd: HWND) -> Result<(), String> {
    let read = |control_id| unsafe { qicut_read_control_text(hwnd, control_id) };
    let values = [
        read(QICUT_CONTROL_CAPTION_VISUAL_FONT)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_SIZE)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_COLOR)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_WEIGHT)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_FONT_STYLE)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_UNDERLINE)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_STRIKE)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_WIDTH)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_OUTLINE_COLOR)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_OPACITY)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_LETTER_SPACING)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_SHADOW_OFFSET_Y)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_SHADOW_BLUR)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_SHADOW_COLOR)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_LINE_HEIGHT)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_FONT_STRETCH)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_SMALL_CAPS)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_TEXT_TRANSFORM)?,
        read(QICUT_CONTROL_CAPTION_VISUAL_BACKGROUND_RADIUS)?,
        {
            let text_align =
                unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_CAPTION_VISUAL_TEXT_ALIGN)) };
            match unsafe { SendMessageW(text_align, CB_GETCURSEL, 0, 0) } {
                1 => "left".to_owned(),
                2 => "center".to_owned(),
                3 => "right".to_owned(),
                _ => String::new(),
            }
        },
        read(QICUT_CONTROL_CAPTION_VISUAL_SHADOW_LAYERS)?,
    ];
    let family = values[0].clone();
    qicut_editor::qicut_apply_selected_caption_visual_style(values)?;
    if let Err(error) = qicut_font_picker::qicut_record_recent_font(&family) {
        qicut_set_status(format!(
            "Caption style was applied, but recent font history could not be saved: {error}"
        ));
    }
    Ok(())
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

unsafe fn qicut_show_sequence_frame_preset_menu(hwnd: HWND) -> Result<(), String> {
    const FRAMES: [(u32, u32, &str); 11] = [
        (16, 9, "16:9   Landscape"),
        (21, 9, "21:9   Cinema"),
        (4, 3, "4:3   Classic"),
        (47, 20, "2.35:1   CinemaScope"),
        (2, 1, "2:1"),
        (37, 20, "1.85:1"),
        (9, 16, "9:16   Portrait"),
        (3, 4, "3:4"),
        (6, 13, "9:19.5   Phone"),
        (1, 1, "1:1   Square"),
        (1, 2, "1:2"),
    ];
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the sequence frame menu".to_owned());
    }
    let result = (|| {
        for (index, (_, _, label)) in FRAMES.iter().enumerate() {
            let label = qicut_ui_wide(label);
            if unsafe { AppendMenuW(menu, MF_STRING, index + 1, label.as_ptr()) } == 0 {
                return Err("Windows could not populate the sequence frame menu".to_owned());
            }
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not separate the Original frame choice".to_owned());
        }
        let original_available =
            qicut_editor::qicut_selected_sequence_original_dimensions().is_some();
        let original_label = qicut_wide("Original   First picture shape");
        let original_flags = MF_STRING | if original_available { 0 } else { MF_GRAYED };
        if unsafe { AppendMenuW(menu, original_flags, 12, original_label.as_ptr()) } == 0 {
            return Err("Windows could not populate the Original frame choice".to_owned());
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not read the sequence frame menu position".to_owned());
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
    let choice = result?;
    if choice == 0 {
        return Ok(());
    }
    let dimensions = if choice == 12 {
        qicut_editor::qicut_selected_sequence_original_dimensions()
    } else {
        FRAMES
            .get(choice.saturating_sub(1) as usize)
            .and_then(|(ratio_width, ratio_height, _)| {
                qicut_editor::qicut_selected_sequence_frame_dimensions(*ratio_width, *ratio_height)
            })
    }
    .ok_or_else(|| "The selected sequence frame could not be resolved".to_owned())?;
    for (control_id, dimension) in [
        (QICUT_CONTROL_SEQUENCE_WIDTH, dimensions.0),
        (QICUT_CONTROL_SEQUENCE_HEIGHT, dimensions.1),
    ] {
        let control = unsafe { GetDlgItem(hwnd, i32::from(control_id)) };
        unsafe { SetWindowTextW(control, qicut_wide(&dimension.to_string()).as_ptr()) };
    }
    Ok(())
}

unsafe fn qicut_reframe_sequence_canvas_from_controls(hwnd: HWND) -> Result<(), String> {
    let parse_dimension = |control_id: u16, field_name: &str| -> Result<u32, String> {
        let value = unsafe { qicut_read_control_text(hwnd, control_id)? };
        let dimension = value
            .trim()
            .parse::<u32>()
            .map_err(|_| format!("{field_name} must be a whole number"))?;
        if !(1..=16_384).contains(&dimension) {
            return Err(format!("{field_name} must be between 1 and 16384"));
        }
        Ok(dimension)
    };
    let width = parse_dimension(QICUT_CONTROL_SEQUENCE_WIDTH, "Width")?;
    let height = parse_dimension(QICUT_CONTROL_SEQUENCE_HEIGHT, "Height")?;
    qicut_editor::qicut_reframe_selected_sequence_canvas(width, height)
}

unsafe fn qicut_sync_keyframe_controls(hwnd: HWND) {
    let property = unsafe { qicut_selected_keyframe_property(hwnd) };
    qicut_editor::qicut_set_inspector_keyframe_property(property);
    let easing = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_EASING)) };
    let value = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_VALUE)) };
    let set = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_SET)) };
    let apply_static = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_STATIC_TRANSFORM_APPLY)) };
    let curve_mode = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_CURVE_MODE)) };
    let auto_keyframe = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_AUTO)) };
    let static_value = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_STATIC_TRANSFORM_VALUE)) };
    let curve_editing = QICUT_KEYFRAME_CURVE_MODE.load(Ordering::Relaxed);
    qicut_editor::qicut_set_inspector_keyframe_curve_editing(curve_editing);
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
            apply_static,
            qicut_wide(if QICUT_KEYFRAME_AUTO.load(Ordering::Relaxed) {
                "Keyframe"
            } else {
                "Apply"
            })
            .as_ptr(),
        );
        SetWindowTextW(
            curve_mode,
            qicut_wide(if curve_editing {
                "Keyframe value"
            } else {
                "Edit curve"
            })
            .as_ptr(),
        );
        SetWindowTextW(
            auto_keyframe,
            qicut_wide(if QICUT_KEYFRAME_AUTO.load(Ordering::Relaxed) {
                "Auto Key: On"
            } else {
                "Auto Key: Off"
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
        4 => qicut_project::QiCutAnimatedProperty::DepthPx,
        5 => qicut_project::QiCutAnimatedProperty::RotationXDeg,
        6 => qicut_project::QiCutAnimatedProperty::RotationYDeg,
        7 => qicut_project::QiCutAnimatedProperty::Opacity,
        8 => qicut_project::QiCutAnimatedProperty::FilterBrightness,
        9 => qicut_project::QiCutAnimatedProperty::FilterContrast,
        10 => qicut_project::QiCutAnimatedProperty::FilterSaturation,
        11 => qicut_project::QiCutAnimatedProperty::FilterHueDeg,
        12 => qicut_project::QiCutAnimatedProperty::FilterGrayscale,
        13 => qicut_project::QiCutAnimatedProperty::FilterInvert,
        40 => qicut_project::QiCutAnimatedProperty::FilterSepia,
        41 => qicut_project::QiCutAnimatedProperty::AnchorX,
        42 => qicut_project::QiCutAnimatedProperty::AnchorY,
        43 => qicut_project::QiCutAnimatedProperty::StrokeTrimPercent,
        14 => qicut_project::QiCutAnimatedProperty::FilterGlowPx,
        15 => qicut_project::QiCutAnimatedProperty::FilterBlurPx,
        16 => qicut_project::QiCutAnimatedProperty::MaskPosition,
        17 => qicut_project::QiCutAnimatedProperty::MaskSize,
        18 => qicut_project::QiCutAnimatedProperty::MaskRotationDeg,
        19 => qicut_project::QiCutAnimatedProperty::MaskFeatherPercent,
        20 => qicut_project::QiCutAnimatedProperty::MaskRadiusPercent,
        21 => qicut_project::QiCutAnimatedProperty::MaskCornerRadiiPercent,
        22 => qicut_project::QiCutAnimatedProperty::BorderRadiusPercent,
        23 => qicut_project::QiCutAnimatedProperty::FilterDropShadow,
        24 => qicut_project::QiCutAnimatedProperty::CustomMaskCss,
        index @ 25..=39 => qicut_project::QiCutAnimatedProperty::FilterDropShadowAt {
            index: (index - 24) as u8,
        },
        index @ 44..=65 => qicut_project::QiCutAnimatedProperty::FaceRetouch {
            parameter: qicut_project::QiCutFaceRetouchParameter::ALL
                [usize::try_from(index - 44).unwrap_or_default()],
        },
        index @ 66..=68 => qicut_project::QiCutAnimatedProperty::FaceRetouchColor {
            pigment: qicut_project::QiCutFaceRetouchPigment::ALL
                [usize::try_from(index - 66).unwrap_or_default()],
        },
        69 => qicut_project::QiCutAnimatedProperty::TextGradientPosition,
        70 => qicut_project::QiCutAnimatedProperty::TextGradientSize,
        71 => qicut_project::QiCutAnimatedProperty::BackgroundGradientPosition,
        72 => qicut_project::QiCutAnimatedProperty::BackgroundGradientSize,
        73 => qicut_project::QiCutAnimatedProperty::TextColor,
        74 => qicut_project::QiCutAnimatedProperty::BackgroundImagePosition,
        75 => qicut_project::QiCutAnimatedProperty::BackgroundImageSize,
        76 => qicut_project::QiCutAnimatedProperty::ShapeColor,
        index @ 77..=92 => qicut_project::QiCutAnimatedProperty::BackgroundGradientStopColorAt {
            index: (index - 77) as u8,
        },
        index @ 93..=108 => qicut_project::QiCutAnimatedProperty::TextGradientStopColorAt {
            index: (index - 93) as u8,
        },
        index @ 113..=168 => qicut_project::QiCutAnimatedProperty::FilterDropShadowAt {
            index: (index - 97) as u8,
        },
        109 => qicut_project::QiCutAnimatedProperty::AudioGain,
        110 => qicut_project::QiCutAnimatedProperty::AudioPan,
        111 => qicut_project::QiCutAnimatedProperty::TextLetterSpacingPx,
        112 => qicut_project::QiCutAnimatedProperty::PerspectiveStrength,
        _ => qicut_project::QiCutAnimatedProperty::Position,
    }
}

unsafe fn qicut_set_keyframe_property(hwnd: HWND, property: qicut_project::QiCutAnimatedProperty) {
    let index = match property {
        qicut_project::QiCutAnimatedProperty::Position => 0,
        qicut_project::QiCutAnimatedProperty::Scale => 1,
        qicut_project::QiCutAnimatedProperty::Anchor => 2,
        qicut_project::QiCutAnimatedProperty::AnchorX => 41,
        qicut_project::QiCutAnimatedProperty::AnchorY => 42,
        qicut_project::QiCutAnimatedProperty::StrokeTrimPercent => 43,
        qicut_project::QiCutAnimatedProperty::RotationDeg => 3,
        qicut_project::QiCutAnimatedProperty::DepthPx => 4,
        qicut_project::QiCutAnimatedProperty::RotationXDeg => 5,
        qicut_project::QiCutAnimatedProperty::RotationYDeg => 6,
        qicut_project::QiCutAnimatedProperty::Opacity => 7,
        qicut_project::QiCutAnimatedProperty::AudioGain => 109,
        qicut_project::QiCutAnimatedProperty::AudioPan => 110,
        qicut_project::QiCutAnimatedProperty::TextLetterSpacingPx => 111,
        qicut_project::QiCutAnimatedProperty::PerspectiveStrength => 112,
        qicut_project::QiCutAnimatedProperty::FilterBrightness => 8,
        qicut_project::QiCutAnimatedProperty::FilterContrast => 9,
        qicut_project::QiCutAnimatedProperty::FilterSaturation => 10,
        qicut_project::QiCutAnimatedProperty::FilterHueDeg => 11,
        qicut_project::QiCutAnimatedProperty::FilterGrayscale => 12,
        qicut_project::QiCutAnimatedProperty::FilterInvert => 13,
        qicut_project::QiCutAnimatedProperty::FilterSepia => 40,
        qicut_project::QiCutAnimatedProperty::FilterGlowPx => 14,
        qicut_project::QiCutAnimatedProperty::FilterBlurPx => 15,
        qicut_project::QiCutAnimatedProperty::MaskPosition => 16,
        qicut_project::QiCutAnimatedProperty::MaskSize => 17,
        qicut_project::QiCutAnimatedProperty::MaskRotationDeg => 18,
        qicut_project::QiCutAnimatedProperty::MaskFeatherPercent => 19,
        qicut_project::QiCutAnimatedProperty::MaskRadiusPercent => 20,
        qicut_project::QiCutAnimatedProperty::MaskCornerRadiiPercent => 21,
        qicut_project::QiCutAnimatedProperty::BorderRadiusPercent => 22,
        qicut_project::QiCutAnimatedProperty::FilterDropShadow => 23,
        qicut_project::QiCutAnimatedProperty::FilterDropShadowAt { index } => {
            if index <= 15 {
                24 + usize::from(index)
            } else {
                97 + usize::from(index)
            }
        }
        qicut_project::QiCutAnimatedProperty::FaceRetouch { parameter } => {
            44 + qicut_project::QiCutFaceRetouchParameter::ALL
                .into_iter()
                .position(|candidate| candidate == parameter)
                .unwrap_or_default()
        }
        qicut_project::QiCutAnimatedProperty::FaceRetouchColor { pigment } => {
            66 + qicut_project::QiCutFaceRetouchPigment::ALL
                .into_iter()
                .position(|candidate| candidate == pigment)
                .unwrap_or_default()
        }
        qicut_project::QiCutAnimatedProperty::TextGradientPosition => 69,
        qicut_project::QiCutAnimatedProperty::TextGradientSize => 70,
        qicut_project::QiCutAnimatedProperty::BackgroundGradientPosition => 71,
        qicut_project::QiCutAnimatedProperty::BackgroundGradientSize => 72,
        qicut_project::QiCutAnimatedProperty::TextColor => 73,
        qicut_project::QiCutAnimatedProperty::BackgroundImagePosition => 74,
        qicut_project::QiCutAnimatedProperty::BackgroundImageSize => 75,
        qicut_project::QiCutAnimatedProperty::ShapeColor => 76,
        qicut_project::QiCutAnimatedProperty::BackgroundGradientStopColorAt { index } => {
            77 + usize::from(index)
        }
        qicut_project::QiCutAnimatedProperty::TextGradientStopColorAt { index } => {
            93 + usize::from(index)
        }
        qicut_project::QiCutAnimatedProperty::CustomMaskCss => 24,
        qicut_project::QiCutAnimatedProperty::Text => return,
    };
    qicut_editor::qicut_set_inspector_keyframe_property(property);
    let combo = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_KEYFRAME_PROPERTY)) };
    unsafe { SendMessageW(combo, CB_SETCURSEL, index, 0) };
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
    let settings = unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_CAPTION_SETTINGS)? };
    let start = qicut_parse_caption_time(
        &unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_CAPTION_START)? },
        "Caption start",
    )?;
    let end = qicut_parse_caption_time(
        &unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_CAPTION_END)? },
        "Caption end",
    )?;
    qicut_editor::qicut_save_selected_caption(text, settings, start, end)
}

unsafe fn qicut_save_review_from_controls(hwnd: HWND) -> Result<(), String> {
    let body =
        unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_REVIEW_BODY)? }.replace("\r\n", "\n");
    if qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open) {
        let title = unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_REVIEW_START)? };
        let service_id = unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_REVIEW_END)? };
        let model_id = unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_CANVAS_MODEL)? };
        return qicut_editor::qicut_save_selected_canvas_content(title, body, service_id, model_id);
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

unsafe fn qicut_confirm_remove_asset(hwnd: HWND) -> Result<(), String> {
    let count = qicut_editor::qicut_lock_state().map_or(0, |state| {
        if state.selected_asset_ids.is_empty() {
            usize::from(state.selected_asset_id.is_some())
        } else {
            state.selected_asset_ids.len()
        }
    });
    if count == 0 {
        return Err("Select one or more media assets to remove".to_owned());
    }
    let prompt = qicut_wide(&format!(
        "Remove {count} selected asset(s) from this project as one undoable operation? If any asset is used by a timeline clip, composition, or Canvas node, the whole operation is rejected. Managed media files are retained so Undo can restore the assets."
    ));
    let title = qicut_wide("QiCut — Remove Media Assets");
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
    qicut_editor::qicut_remove_selected_asset()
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
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let has_project = qicut_editor::qicut_lock_state().is_some_and(|state| state.project.is_some());
    let mut left = qicut_workspace_layout::QICUT_WORKSPACE_MENU_START_PX;
    unsafe {
        for (id, x) in [
            (QICUT_BUTTON_WINDOW_CLOSE, 14),
            (QICUT_BUTTON_WINDOW_MINIMIZE, 34),
            (QICUT_BUTTON_WINDOW_MAXIMIZE, 54),
        ] {
            MoveWindow(GetDlgItem(hwnd, i32::from(id)), x, 8, 20, 30, 1);
        }
        for (id, create, label) in [
            (QICUT_BUTTON_NEW, true, "New project"),
            (QICUT_BUTTON_OPEN, false, "Open project"),
        ] {
            let button = GetDlgItem(hwnd, i32::from(id));
            if has_project {
                ShowWindow(button, SW_HIDE);
            } else {
                let bounds =
                    qicut_project_hub::qicut_project_hub_action_bounds(client.right, create);
                MoveWindow(
                    button,
                    bounds.left,
                    bounds.top,
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top,
                    1,
                );
                SetWindowTextW(button, qicut_ui_wide(label).as_ptr());
                ShowWindow(button, SW_SHOW);
            }
        }
        for (index, label) in QICUT_MENU_BUTTON_LABELS.iter().enumerate() {
            let width = (label.len() as i32 * 8 + 14).max(46);
            let control = GetDlgItem(hwnd, i32::from(QICUT_MENU_BUTTON_BASE) + index as i32);
            MoveWindow(control, left, 8, width, 30, 1);
            ShowWindow(
                control,
                if left + width + 200 < client.right {
                    SW_SHOW
                } else {
                    SW_HIDE
                },
            );
            left += width + 8;
        }
    }
    unsafe {
        ShowWindow(
            GetDlgItem(hwnd, i32::from(QICUT_BUTTON_AI_WORKSPACE)),
            SW_HIDE,
        );
        let share = GetDlgItem(hwnd, i32::from(QICUT_BUTTON_SHARE));
        let share_bounds = qicut_workspace_layout::qicut_header_share_bounds(client.right);
        MoveWindow(
            share,
            share_bounds.left.max(left + 4),
            share_bounds.top,
            share_bounds.right - share_bounds.left,
            share_bounds.bottom - share_bounds.top,
            1,
        );
        ShowWindow(
            share,
            if has_project && client.right > left + 280 {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        let import = GetDlgItem(hwnd, i32::from(QICUT_BUTTON_IMPORT));
        let import_top = qicut_workspace_layout::QICUT_LIBRARY_SEARCH_TOP;
        let import_height = qicut_workspace_layout::QICUT_LIBRARY_SEARCH_HEIGHT;
        let import_width = 78;
        MoveWindow(
            import,
            qicut_media_panel_width() - 8 - import_width,
            import_top,
            import_width,
            import_height,
            1,
        );
        SetWindowTextW(import, qicut_wide("+ Import").as_ptr());
        let media_tab = qicut_editor::qicut_lock_state()
            .is_some_and(|state| state.library_tab == 0 && !state.canvas_panel_open);
        ShowWindow(
            import,
            if has_project && media_tab {
                SW_SHOW
            } else {
                SW_HIDE
            },
        );
        for id in [
            QICUT_BUTTON_PREVIEW,
            QICUT_BUTTON_LIBRARY,
            QICUT_BUTTON_CANVAS,
            QICUT_BUTTON_REVIEW,
            QICUT_BUTTON_PROJECT_PACKAGE,
            QICUT_BUTTON_DELETE,
            QICUT_BUTTON_TRANSITIONS,
            QICUT_BUTTON_LINKS,
            QICUT_BUTTON_REDO,
            QICUT_BUTTON_ADD_VIDEO_TRACK,
            QICUT_BUTTON_ADD_AUDIO_TRACK,
            QICUT_BUTTON_ADD_OVERLAY_TRACK,
            QICUT_BUTTON_DELETE_TRACK,
            QICUT_BUTTON_MOVE_TRACK_UP,
            QICUT_BUTTON_MOVE_TRACK_DOWN,
            QICUT_BUTTON_ADD_CAPTIONS_TRACK,
        ] {
            ShowWindow(GetDlgItem(hwnd, i32::from(id)), SW_HIDE);
        }
        let mut tool_left = 18;
        let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
        let has_project = qicut_editor::qicut_lock_state()
            .is_some_and(|state| !state.canvas_panel_open && state.project.is_some());
        for (id, width) in [
            (QICUT_BUTTON_TIMELINE_SELECT, 28),
            (QICUT_BUTTON_SPLIT, 28),
            (QICUT_BUTTON_TIMELINE_HAND, 28),
            (QICUT_BUTTON_TIMELINE_TEXT, 28),
            (QICUT_BUTTON_UNDO, 28),
            (QICUT_BUTTON_TOGGLE_SNAP, 64),
        ] {
            let control = GetDlgItem(hwnd, i32::from(id));
            MoveWindow(control, tool_left, timeline_top + 8, width, 28, 1);
            ShowWindow(
                control,
                if has_project && client.right >= 800 {
                    SW_SHOW
                } else {
                    SW_HIDE
                },
            );
            tool_left += width + 4;
        }
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_BUTTON_MORE_COMMANDS)),
            8,
            8,
            76,
            30,
            1,
        );
        ShowWindow(
            GetDlgItem(hwnd, i32::from(QICUT_BUTTON_MORE_COMMANDS)),
            SW_HIDE,
        );
        let export_bounds = qicut_workspace_layout::qicut_header_export_bounds(client.right);
        MoveWindow(
            GetDlgItem(hwnd, i32::from(QICUT_BUTTON_EXPORT)),
            export_bounds.left,
            export_bounds.top,
            export_bounds.right - export_bounds.left,
            export_bounds.bottom - export_bounds.top,
            1,
        );
        ShowWindow(
            GetDlgItem(hwnd, i32::from(QICUT_BUTTON_EXPORT)),
            if has_project { SW_SHOW } else { SW_HIDE },
        );
    }
}

unsafe fn qicut_handle_project_hub_click(hwnd: HWND, point: LPARAM) -> bool {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let x = point as i16 as i32;
    let y = (point >> 16) as i16 as i32;
    let (has_project, recent_projects, scroll_rows) = qicut_editor::qicut_lock_state().map_or_else(
        || (true, Vec::new(), 0),
        |state| {
            (
                state.project.is_some(),
                state
                    .hub_recent_projects
                    .iter()
                    .map(|project| project.manifest_path.clone())
                    .collect::<Vec<_>>(),
                state.hub_recent_scroll_rows,
            )
        },
    );
    if has_project {
        return false;
    }

    let scroll_rows = qicut_project_hub::qicut_project_hub_recent_scroll_rows(
        client.right,
        client.bottom,
        recent_projects.len(),
        scroll_rows,
        0,
    );
    let index = qicut_project_hub::qicut_project_hub_recent_index_at(
        client.right,
        client.bottom,
        recent_projects.len(),
        x,
        y,
    )
    .map(|visible_index| {
        scroll_rows * qicut_project_hub::qicut_project_hub_recent_columns(client.right)
            + visible_index
    });
    if let Some(path) = index.and_then(|index| recent_projects.get(index)).cloned() {
        if let Err(error) = qicut_editor::qicut_open_project(path) {
            qicut_set_status(format!("Could not open recent project: {error}"));
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
    }
    true
}

unsafe fn qicut_handle_project_hub_wheel(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> bool {
    if message != WM_MOUSEWHEEL {
        return false;
    }
    let Some((available, current_rows)) = qicut_editor::qicut_lock_state().and_then(|state| {
        state.project.is_none().then_some((
            state.hub_recent_projects.len(),
            state.hub_recent_scroll_rows,
        ))
    }) else {
        return false;
    };
    if available == 0 {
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
    if point.x < 0
        || point.x >= client.right
        || point.y < qicut_project_hub::QICUT_PROJECT_HUB_RECENT_TOP - 30
    {
        return false;
    }
    let delta = ((wparam >> 16) as i16) as i32;
    let steps = qicut_editor::qicut_project_hub_wheel_steps(delta);
    if steps == 0 {
        return true;
    }
    let rows = qicut_project_hub::qicut_project_hub_recent_scroll_rows(
        client.right,
        client.bottom,
        available,
        current_rows,
        -(steps as isize),
    );
    if let Some(mut state) = qicut_editor::qicut_lock_state() {
        state.hub_recent_scroll_rows = rows;
    }
    true
}

fn qicut_show_toolbar_commands(hwnd: HWND) -> Result<(), String> {
    let commands = [
        (QICUT_BUTTON_NEW, "New project"),
        (QICUT_BUTTON_OPEN, "Open project"),
        (QICUT_BUTTON_CLOSE_PROJECT, "Close project"),
        (QICUT_BUTTON_IMPORT_OPENFILM, "Import OpenFilm project"),
        (QICUT_BUTTON_PROJECT_PACKAGE, "Package"),
        (QICUT_BUTTON_IMPORT, "Import media"),
        (QICUT_BUTTON_LIBRARY, "Library"),
        (QICUT_BUTTON_PREVIEW, "Preview frame"),
        (QICUT_BUTTON_AI_WORKSPACE, "AI Workspace"),
        (QICUT_BUTTON_SHARE, "Share as portable QiCut package"),
        (QICUT_BUTTON_EXPORT, "Export"),
        (QICUT_BUTTON_TIMELINE_SELECT, "Timeline selection tool"),
        (QICUT_BUTTON_TIMELINE_HAND, "Timeline hand tool"),
        (QICUT_BUTTON_TIMELINE_TEXT, "Add a title at the playhead"),
        (QICUT_BUTTON_UNDO, "Undo"),
        (QICUT_BUTTON_TOGGLE_SNAP, "Toggle timeline snapping"),
        (QICUT_BUTTON_TOGGLE_MAGNET, "Toggle magnetic timeline"),
        (QICUT_BUTTON_TOGGLE_LINKAGE, "Toggle linked clip movement"),
        (QICUT_BUTTON_TRANSITIONS, "Transitions"),
        (QICUT_BUTTON_LINKS, "Clip tools"),
        (QICUT_BUTTON_SPLIT, "Split"),
        (QICUT_BUTTON_DELETE, "Delete"),
        (QICUT_BUTTON_ADD_VIDEO_TRACK, "Add video track"),
        (QICUT_BUTTON_ADD_AUDIO_TRACK, "Add audio track"),
        (QICUT_BUTTON_ADD_OVERLAY_TRACK, "Add overlay track"),
        (QICUT_BUTTON_ADD_CAPTIONS_TRACK, "Add captions track"),
        (QICUT_BUTTON_DELETE_TRACK, "Delete track"),
        (QICUT_BUTTON_MOVE_TRACK_UP, "Move track up"),
        (QICUT_BUTTON_MOVE_TRACK_DOWN, "Move track down"),
        (QICUT_BUTTON_PLAY_PAUSE, "Play / pause"),
        (QICUT_BUTTON_REVIEW, "Review"),
        (QICUT_BUTTON_CANVAS, "Canvas"),
    ];
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the commands menu".to_owned());
    }
    for (id, label) in commands {
        unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                usize::from(id),
                qicut_ui_wide(label).as_ptr(),
            );
        }
    }
    let mut point = POINT::default();
    unsafe {
        GetCursorPos(&mut point);
    }
    let choice = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        )
    };
    unsafe {
        DestroyMenu(menu);
    }
    if choice != 0 {
        unsafe { qicut_handle_command(hwnd, choice as u16) };
    }
    Ok(())
}

fn qicut_show_workspace_menu(hwnd: HWND, index: usize) -> Result<(), String> {
    let has_project = qicut_editor::qicut_lock_state().is_some_and(|state| state.project.is_some());
    let mut entries = Vec::new();
    match index {
        0 => {
            entries.extend([
                (QICUT_BUTTON_NEW, "New project"),
                (QICUT_BUTTON_OPEN, "Open project"),
                (QICUT_BUTTON_IMPORT_OPENFILM, "Import OpenFilm project…"),
                (QICUT_BUTTON_PROJECT_PACKAGE, "Project package"),
            ]);
            if has_project {
                entries.splice(
                    2..2,
                    [
                        (QICUT_BUTTON_CLOSE_PROJECT, "Close project"),
                        (
                            QICUT_BUTTON_PROJECT_VERSION_HISTORY,
                            "Project version history…",
                        ),
                        (QICUT_BUTTON_IMPORT, "Import media"),
                        (QICUT_BUTTON_OPENFILM_GENERATION, "Generate with OpenFilm…"),
                    ],
                );
                entries.push((QICUT_BUTTON_EXPORT, "Export"));
            }
        }
        1 => entries.extend([
            (QICUT_BUTTON_UNDO, "Undo"),
            (QICUT_BUTTON_REDO, "Redo"),
            (QICUT_BUTTON_SPLIT, "Split clip"),
            (QICUT_BUTTON_DELETE, "Delete clip"),
        ]),
        2 => entries.extend([
            (QICUT_BUTTON_SPLIT, "Split clip"),
            (QICUT_BUTTON_DELETE, "Delete clip"),
            (QICUT_BUTTON_TRANSITIONS, "Transitions and motion"),
            (QICUT_BUTTON_LINKS, "Clip tools"),
        ]),
        3 => entries.extend([
            (QICUT_BUTTON_ADD_SEQUENCE, "New sequence"),
            (QICUT_BUTTON_DELETE_SEQUENCE, "Delete current sequence"),
            (QICUT_BUTTON_SEQUENCE_SETTINGS, "Sequence settings"),
            (QICUT_BUTTON_ADD_VIDEO_TRACK, "Add video track"),
            (QICUT_BUTTON_ADD_AUDIO_TRACK, "Add audio track"),
            (QICUT_BUTTON_ADD_OVERLAY_TRACK, "Add overlay track"),
        ]),
        4 => entries.extend([
            (QICUT_BUTTON_PREVIEW, "Preview frame"),
            (QICUT_BUTTON_TOGGLE_SNAP, "Toggle snapping"),
            (QICUT_BUTTON_TOGGLE_MAGNET, "Toggle magnetic timeline"),
            (QICUT_BUTTON_TOGGLE_LINKAGE, "Toggle linked clip movement"),
        ]),
        5 => entries.extend([
            (QICUT_BUTTON_CANVAS, "Canvas"),
            (QICUT_BUTTON_REVIEW, "Review"),
            (QICUT_BUTTON_AI_WORKSPACE, "AI workspace"),
            (QICUT_BUTTON_LIBRARY, "Sound library"),
        ]),
        _ => return qicut_show_toolbar_commands(hwnd),
    }
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the workspace menu".to_owned());
    }
    for (id, label) in entries {
        unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                usize::from(id),
                qicut_ui_wide(label).as_ptr(),
            );
        }
    }
    let mut point = POINT::default();
    unsafe {
        GetCursorPos(&mut point);
    }
    let choice = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        )
    };
    unsafe {
        DestroyMenu(menu);
    }
    if choice != 0 {
        unsafe {
            qicut_handle_command(hwnd, choice as u16);
        }
    }
    Ok(())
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
            state.canvas_snap_to_grid,
        )
    });
    let (visible, labels, selected_index, grid_snap_enabled) = canvas_state.unwrap_or_default();
    let right = (client.right - 296).max(QICUT_CANVAS_ORIGIN_X + 300);
    let available = (right - QICUT_CANVAS_ORIGIN_X - 12).max(1);
    let compact = available < 880;
    let widths = if compact {
        [100, 34, 36, 40, 38, 46, 42, 42, 48, 44, 36, 42, 50]
    } else {
        [130, 56, 54, 48, 46, 70, 54, 54, 78, 68, 76, 64, 62]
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
        QICUT_CONTROL_CANVAS_TEMPLATE,
        QICUT_CONTROL_CANVAS_MATERIAL_LIBRARY,
        QICUT_CONTROL_CANVAS_GRID_SNAP,
        QICUT_CONTROL_CANVAS_HISTORY,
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
                (QICUT_CONTROL_CANVAS_TEMPLATE, "Tpl"),
                (QICUT_CONTROL_CANVAS_MATERIAL_LIBRARY, "Style"),
                (QICUT_CONTROL_CANVAS_HISTORY, "Hist"),
                (
                    QICUT_CONTROL_CANVAS_GRID_SNAP,
                    if grid_snap_enabled {
                        "Grid ✓"
                    } else {
                        "Grid ·"
                    },
                ),
            ] {
                SetWindowTextW(
                    GetDlgItem(hwnd, i32::from(id)),
                    qicut_ui_wide(label).as_ptr(),
                );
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
                (QICUT_CONTROL_CANVAS_TEMPLATE, "Templates"),
                (QICUT_CONTROL_CANVAS_MATERIAL_LIBRARY, "Library"),
                (QICUT_CONTROL_CANVAS_HISTORY, "History"),
                (
                    QICUT_CONTROL_CANVAS_GRID_SNAP,
                    if grid_snap_enabled {
                        "Grid: On"
                    } else {
                        "Grid: Off"
                    },
                ),
            ] {
                SetWindowTextW(
                    GetDlgItem(hwnd, i32::from(id)),
                    qicut_ui_wide(label).as_ptr(),
                );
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

unsafe fn qicut_fit_canvas_in_window(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    qicut_canvas_viewport::qicut_fit_canvas(client.right, client.bottom);
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

unsafe extern "system" fn qicut_hide_non_preview_child(child: HWND, _data: LPARAM) -> i32 {
    let id = unsafe { GetDlgCtrlID(child) } as u16;
    if !matches!(
        id,
        QICUT_BUTTON_PLAY_PAUSE
            | QICUT_CONTROL_PREVIEW_PREV_FRAME
            | QICUT_CONTROL_PREVIEW_NEXT_FRAME
            | QICUT_CONTROL_PREVIEW_FIT
            | QICUT_CONTROL_PREVIEW_QUALITY
            | QICUT_CONTROL_PREVIEW_FULLSCREEN
    ) {
        unsafe { ShowWindow(child, SW_HIDE) };
    }
    1
}

unsafe fn qicut_apply_preview_fullscreen_child_visibility(hwnd: HWND) {
    if qicut_editor::qicut_preview_fullscreen_active() {
        unsafe { EnumChildWindows(hwnd, Some(qicut_hide_non_preview_child), 0) };
    }
}

unsafe fn qicut_toggle_preview_fullscreen(hwnd: HWND) {
    if qicut_editor::qicut_preview_fullscreen_active() {
        qicut_editor::qicut_set_preview_fullscreen(false);
        let restore_maximized = QICUT_PREVIEW_FULLSCREEN_RESTORE_MAXIMIZED.load(Ordering::Acquire);
        unsafe {
            ShowWindow(
                hwnd,
                if restore_maximized {
                    SW_MAXIMIZE
                } else {
                    SW_RESTORE
                },
            );
        }
    } else {
        QICUT_PREVIEW_FULLSCREEN_RESTORE_MAXIMIZED
            .store(unsafe { IsZoomed(hwnd) } != 0, Ordering::Release);
        qicut_editor::qicut_set_preview_fullscreen(true);
        unsafe { ShowWindow(hwnd, SW_MAXIMIZE) };
    }
    unsafe {
        SetFocus(hwnd);
        qicut_layout_toolbar(hwnd);
        qicut_layout_preview_controls(hwnd);
        qicut_apply_preview_fullscreen_child_visibility(hwnd);
        InvalidateRect(hwnd, null(), 0);
    }
}

unsafe fn qicut_layout_preview_controls(hwnd: HWND) {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let preview_right =
        (client.right - qicut_editor::qicut_inspector_panel_width(client.right)).max(400);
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
    let play = unsafe { GetDlgItem(hwnd, i32::from(QICUT_BUTTON_PLAY_PAUSE)) };
    let fit = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_PREVIEW_FIT)) };
    let quality = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_PREVIEW_QUALITY)) };
    let fullscreen = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_PREVIEW_FULLSCREEN)) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let left = qicut_media_panel_width();
    let preview_panel_left = left + 12;
    let preview_panel_right = preview_right - 6;
    let preview_fullscreen = qicut_editor::qicut_preview_fullscreen_active();
    let center = if preview_fullscreen {
        client.right / 2
    } else {
        ((preview_panel_left + preview_panel_right) / 2)
            .max(preview_panel_left + 290)
            .min(preview_panel_right - 80)
    };
    let controls_y = if preview_fullscreen {
        client.bottom - 60
    } else {
        timeline_top - 52
    };
    let controls_right = if preview_fullscreen {
        client.right
    } else {
        preview_right
    };
    let quality_label = qicut_editor::qicut_lock_state()
        .map(|state| state.preview_quality.label())
        .unwrap_or("Full");
    let zoom_label = qicut_editor::qicut_lock_state().map_or(0, |state| state.preview_zoom_percent);
    let fit_label = if zoom_label == 0 {
        "Fit ▾".to_owned()
    } else {
        format!("{zoom_label}% ▾")
    };
    unsafe {
        MoveWindow(prev, center - 68, controls_y, 32, 30, 1);
        MoveWindow(play, center - 20, controls_y - 5, 40, 40, 1);
        MoveWindow(next, center + 36, controls_y, 32, 30, 1);
        MoveWindow(fit, controls_right - 160, controls_y + 3, 52, 28, 1);
        MoveWindow(quality, controls_right - 100, controls_y + 3, 56, 28, 1);
        MoveWindow(fullscreen, controls_right - 36, controls_y + 3, 28, 28, 1);
        SetWindowTextW(fit, qicut_wide(&fit_label).as_ptr());
        SetWindowTextW(quality, qicut_wide(&format!("{quality_label} ▾")).as_ptr());
        SetWindowTextW(fullscreen, qicut_wide("⛶").as_ptr());
        let visibility = if has_sequence { SW_SHOW } else { SW_HIDE };
        ShowWindow(prev, visibility);
        ShowWindow(next, visibility);
        ShowWindow(play, visibility);
        let viewer_controls_visible = if has_sequence
            && (preview_fullscreen
                || preview_right - left
                    >= qicut_workspace_layout::QICUT_PREVIEW_CONTROLS_MIN_PREVIEW_WIDTH)
        {
            SW_SHOW
        } else {
            SW_HIDE
        };
        ShowWindow(fit, viewer_controls_visible);
        ShowWindow(quality, viewer_controls_visible);
        ShowWindow(fullscreen, viewer_controls_visible);
        if viewer_controls_visible == SW_SHOW {
            for control in [fit, quality, fullscreen] {
                InvalidateRect(control, null(), 1);
                UpdateWindow(control);
            }
        }
    }
}

fn qicut_show_preview_zoom_menu(hwnd: HWND) -> Result<(), String> {
    let current = qicut_editor::qicut_lock_state().map_or(0, |state| state.preview_zoom_percent);
    let choices = [
        (0, "Fit"),
        (50, "50%"),
        (75, "75%"),
        (100, "100%"),
        (125, "125%"),
        (150, "150%"),
        (200, "200%"),
    ];
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the preview zoom menu".to_owned());
    }
    for (index, (percent, label)) in choices.into_iter().enumerate() {
        let flags = MF_STRING | if current == percent { MF_CHECKED } else { 0 };
        unsafe {
            AppendMenuW(
                menu,
                flags,
                usize::from(QICUT_MENU_PREVIEW_ZOOM_BASE) + index,
                qicut_ui_wide(label).as_ptr(),
            );
        }
    }
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) };
    let choice = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        )
    };
    unsafe { DestroyMenu(menu) };
    let index = choice
        .checked_sub(i32::from(QICUT_MENU_PREVIEW_ZOOM_BASE))
        .and_then(|index| usize::try_from(index).ok());
    if let Some((percent, _)) = index.and_then(|index| choices.get(index)) {
        qicut_editor::qicut_set_preview_zoom_percent(*percent);
        unsafe { InvalidateRect(hwnd, null(), 0) };
    }
    Ok(())
}

fn qicut_show_preview_quality_menu(hwnd: HWND) -> Result<(), String> {
    let current = qicut_editor::qicut_lock_state().map(|state| state.preview_quality);
    let choices = [
        (qicut_editor::QiCutDesktopPreviewQuality::Full, "Full"),
        (qicut_editor::QiCutDesktopPreviewQuality::Half, "Half"),
        (qicut_editor::QiCutDesktopPreviewQuality::Quarter, "Quarter"),
        (qicut_editor::QiCutDesktopPreviewQuality::Auto, "Auto"),
    ];
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the preview quality menu".to_owned());
    }
    for (index, (quality, label)) in choices.into_iter().enumerate() {
        let flags = MF_STRING
            | if current == Some(quality) {
                MF_CHECKED
            } else {
                0
            };
        unsafe {
            AppendMenuW(
                menu,
                flags,
                usize::from(QICUT_MENU_PREVIEW_QUALITY_BASE) + index,
                qicut_ui_wide(label).as_ptr(),
            );
        }
    }
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) };
    let choice = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        )
    };
    unsafe { DestroyMenu(menu) };
    let index = choice
        .checked_sub(i32::from(QICUT_MENU_PREVIEW_QUALITY_BASE))
        .and_then(|index| usize::try_from(index).ok());
    if let Some((quality, _)) = index.and_then(|index| choices.get(index)) {
        qicut_editor::qicut_set_preview_quality(*quality);
        if !qicut_editor::qicut_playback_active() {
            qicut_editor::qicut_spawn_preview(hwnd)?;
        }
    }
    Ok(())
}

unsafe fn qicut_sync_playback_button(hwnd: HWND) {
    let label = qicut_ui_wide(if qicut_editor::qicut_playback_active() {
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
        id if (QICUT_MENU_BUTTON_BASE..QICUT_MENU_BUTTON_BASE + 7).contains(&id) => {
            qicut_show_workspace_menu(hwnd, usize::from(id - QICUT_MENU_BUTTON_BASE))
        }
        QICUT_BUTTON_UNDO => qicut_editor::qicut_undo(),
        QICUT_BUTTON_REDO => qicut_editor::qicut_redo(),
        QICUT_BUTTON_TIMELINE_SELECT => {
            qicut_editor::qicut_set_timeline_hand_tool(false);
            Ok(())
        }
        QICUT_BUTTON_TIMELINE_HAND => {
            qicut_editor::qicut_set_timeline_hand_tool(
                !qicut_editor::qicut_timeline_hand_tool_active(),
            );
            Ok(())
        }
        QICUT_BUTTON_TIMELINE_TEXT => qicut_add_title_at_playhead(hwnd),
        QICUT_BUTTON_MORE_COMMANDS => qicut_show_toolbar_commands(hwnd),
        QICUT_BUTTON_NEW => unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::SaveProject) }
            .map(qicut_editor::qicut_create_project)
            .unwrap_or(Ok(())),
        QICUT_BUTTON_OPEN => {
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::OpenProject) }
                .map(qicut_editor::qicut_open_project)
                .unwrap_or(Ok(()))
        }
        QICUT_BUTTON_CLOSE_PROJECT => {
            if qicut_editor::qicut_lock_state().is_some_and(|state| state.busy) {
                Err("Wait for the current project operation to finish before closing it".to_owned())
            } else {
                qicut_timeline_navigation::qicut_cancel_shuttle();
                qicut_editor::qicut_cancel_font_preview(hwnd);
                qicut_editor::qicut_stop_library_preview();
                qicut_editor::qicut_close_project()
            }
        }
        QICUT_BUTTON_PROJECT_PACKAGE => qicut_show_project_package_menu(hwnd),
        QICUT_BUTTON_PROJECT_VERSION_HISTORY => {
            qicut_project_version_history_dialog::qicut_open(hwnd)
        }
        QICUT_BUTTON_IMPORT_OPENFILM => {
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::ImportOpenFilm) }
                .map(|path| qicut_openfilm_project_import::qicut_spawn(hwnd, path))
                .unwrap_or(Ok(()))
        }
        QICUT_BUTTON_IMPORT => unsafe { qicut_choose_media_files(hwnd) }
            .map(|paths| qicut_editor::qicut_spawn_import_files(hwnd, paths))
            .unwrap_or(Ok(())),
        QICUT_BUTTON_OPENFILM_GENERATION => {
            unsafe { qicut_openfilm_generation_dialog::qicut_open(hwnd) };
            Ok(())
        }
        QICUT_BUTTON_LIBRARY => qicut_show_sound_library_menu(hwnd),
        QICUT_BUTTON_PREVIEW => qicut_editor::qicut_spawn_preview(hwnd),
        QICUT_BUTTON_PLAY_PAUSE => qicut_editor::qicut_toggle_playback().map(|_| ()),
        QICUT_CONTROL_PREVIEW_PREV_FRAME => qicut_step_preview_frame(hwnd, -1),
        QICUT_CONTROL_PREVIEW_NEXT_FRAME => qicut_step_preview_frame(hwnd, 1),
        QICUT_CONTROL_PREVIEW_FIT => qicut_show_preview_zoom_menu(hwnd),
        QICUT_CONTROL_PREVIEW_QUALITY => qicut_show_preview_quality_menu(hwnd),
        QICUT_CONTROL_PREVIEW_FULLSCREEN => {
            unsafe { qicut_toggle_preview_fullscreen(hwnd) };
            Ok(())
        }
        QICUT_BUTTON_EXPORT => qicut_show_export_menu(hwnd),
        QICUT_BUTTON_SHARE => qicut_share_project(hwnd),
        QICUT_BUTTON_TRANSITIONS => qicut_show_transition_menu(hwnd),
        QICUT_BUTTON_LINKS => qicut_show_link_menu(hwnd),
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
        QICUT_BUTTON_TOGGLE_MAGNET => {
            qicut_editor::qicut_toggle_timeline_magnet();
            Ok(())
        }
        QICUT_BUTTON_TOGGLE_LINKAGE => {
            qicut_editor::qicut_toggle_timeline_linkage();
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
        QICUT_BUTTON_AI_WORKSPACE => {
            unsafe { qicut_agent_workspace::qicut_open(hwnd) };
            Ok(())
        }
        QICUT_CONTROL_CANVAS_NEW_BOARD => qicut_editor::qicut_create_canvas_board(),
        QICUT_CONTROL_CANVAS_DELETE_BOARD => unsafe { qicut_confirm_delete_canvas_board(hwnd) },
        QICUT_CONTROL_CANVAS_NEW_NOTE => qicut_editor::qicut_create_canvas_note(),
        QICUT_CONTROL_CANVAS_NEW_CUT => qicut_editor::qicut_create_canvas_cut(),
        QICUT_CONTROL_CANVAS_NEW_GENERATION => qicut_show_canvas_generation_menu(hwnd),
        QICUT_CONTROL_CANVAS_SERVICE_PICKER => qicut_show_canvas_provider_menu(hwnd),
        QICUT_CONTROL_CANVAS_GROUP => qicut_editor::qicut_toggle_canvas_group(),
        QICUT_CONTROL_CANVAS_LINK => qicut_editor::qicut_connect_canvas_selection(),
        QICUT_CONTROL_CANVAS_TO_TIMELINE => {
            qicut_editor::qicut_canvas_send_selected_cut_to_timeline()
        }
        QICUT_CONTROL_CANVAS_TEMPLATE => qicut_show_canvas_template_menu(hwnd),
        QICUT_CONTROL_CANVAS_GRID_SNAP => qicut_editor::qicut_toggle_canvas_grid_snap(),
        QICUT_CONTROL_CANVAS_HISTORY => qicut_canvas_history_dialog::qicut_open(hwnd),
        QICUT_CONTROL_CANVAS_MATERIAL_LIBRARY => {
            qicut_canvas_material_library_dialog::qicut_open(hwnd, None)
        }
        QICUT_CONTROL_SEQUENCE_SETTINGS_SAVE => unsafe {
            qicut_save_sequence_settings_from_controls(hwnd)
        },
        QICUT_CONTROL_SEQUENCE_FRAME_PRESETS => unsafe {
            qicut_show_sequence_frame_preset_menu(hwnd)
        },
        QICUT_CONTROL_SEQUENCE_SETTINGS_REFRAME => unsafe {
            qicut_reframe_sequence_canvas_from_controls(hwnd)
        },
        QICUT_CONTROL_SEQUENCE_SETTINGS_CANCEL => {
            qicut_editor::qicut_set_sequence_settings_open(false)
        }
        QICUT_CONTROL_CAPTION_NEW => qicut_editor::qicut_create_caption_at_playhead(),
        QICUT_CONTROL_CAPTION_SAVE => unsafe { qicut_save_caption_from_controls(hwnd) },
        QICUT_CONTROL_CAPTION_BROWSER => qicut_caption_browser::qicut_open(hwnd),
        QICUT_CONTROL_CAPTION_STYLES_TOGGLE => {
            let was_visual_open = QICUT_CAPTION_VISUAL_EDITOR_OPEN.load(Ordering::Relaxed);
            let open = !QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed);
            QICUT_CAPTION_STYLE_EDITOR_OPEN.store(open, Ordering::Relaxed);
            QICUT_CAPTION_VISUAL_EDITOR_OPEN.store(false, Ordering::Relaxed);
            if !open || was_visual_open {
                qicut_editor::qicut_cancel_font_preview(hwnd);
            }
            if !open {
                unsafe { qicut_sync_caption_style_controls(hwnd) };
            }
            Ok(())
        }
        QICUT_CONTROL_CAPTION_VISUAL_TOGGLE => {
            let was_style_editor_open = QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed);
            let open = !QICUT_CAPTION_VISUAL_EDITOR_OPEN.load(Ordering::Relaxed);
            QICUT_CAPTION_VISUAL_EDITOR_OPEN.store(open, Ordering::Relaxed);
            QICUT_CAPTION_STYLE_EDITOR_OPEN.store(false, Ordering::Relaxed);
            if open {
                if was_style_editor_open {
                    qicut_editor::qicut_cancel_font_preview(hwnd);
                }
                unsafe { qicut_sync_caption_visual_controls(hwnd) };
            } else {
                qicut_editor::qicut_cancel_font_preview(hwnd);
                unsafe { qicut_sync_caption_style_controls(hwnd) };
            }
            Ok(())
        }
        QICUT_CONTROL_CAPTION_STYLES_APPLY => unsafe {
            qicut_editor::qicut_cancel_font_preview(hwnd);
            qicut_save_caption_styles_from_controls(hwnd)
                .and_then(|()| qicut_editor::qicut_spawn_preview(hwnd))
        },
        QICUT_CONTROL_CAPTION_ANIMATION => qicut_show_caption_animation_menu(hwnd),
        QICUT_CONTROL_CAPTION_PLACEMENT => qicut_show_caption_placement_menu(hwnd),
        QICUT_CONTROL_CAPTION_VISUAL_APPLY => unsafe {
            qicut_save_caption_visual_from_controls(hwnd)
        },
        QICUT_CONTROL_CAPTION_STYLE_SCOPE => {
            let apply_all = !qicut_editor::qicut_caption_style_apply_all();
            qicut_editor::qicut_set_caption_style_apply_all(apply_all)
                .map(|()| unsafe { qicut_sync_caption_visual_controls(hwnd) })
        }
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
        QICUT_CONTROL_KEYFRAME_AUTO => {
            let enabled = !QICUT_KEYFRAME_AUTO.load(Ordering::Relaxed);
            QICUT_KEYFRAME_AUTO.store(enabled, Ordering::Relaxed);
            Ok(())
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
                qicut_editor::qicut_set_inspector_keyframe_curve_editing(editing);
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
                if QICUT_KEYFRAME_AUTO.load(Ordering::Relaxed) {
                    qicut_editor::qicut_set_selected_clip_keyframe(property, &value, unsafe {
                        qicut_selected_keyframe_easing(hwnd)
                    })
                } else {
                    qicut_editor::qicut_set_selected_clip_static_transform(property, &value)
                }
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
        QICUT_CONTROL_LAYER_MOVE_BACK => qicut_editor::qicut_move_selected_composition_layer(-1),
        QICUT_CONTROL_LAYER_MOVE_FORWARD => qicut_editor::qicut_move_selected_composition_layer(1),
        QICUT_CONTROL_MEDIA_PLACE => qicut_editor::qicut_place_selected_asset(),
        QICUT_CONTROL_MEDIA_NAME_APPLY => {
            unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_MEDIA_NAME) }
                .and_then(qicut_editor::qicut_set_selected_asset_display_name)
        }
        QICUT_CONTROL_MEDIA_REMOVE => unsafe { qicut_confirm_remove_asset(hwnd) },
        QICUT_CONTROL_MEDIA_PROXY => qicut_editor::qicut_spawn_asset_proxy(hwnd),
        QICUT_CONTROL_MEDIA_RELINK => {
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::RelinkMedia) }
                .map(|path| qicut_editor::qicut_spawn_asset_relink(hwnd, path))
                .unwrap_or(Ok(()))
        }
        QICUT_CONTROL_MEDIA_LINK => {
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::ImportMedia) }
                .map(|path| {
                    let authorize_parent =
                        unsafe { qicut_confirm_media_link_location(hwnd, &path) };
                    qicut_editor::qicut_spawn_media_link(hwnd, path, authorize_parent, false)
                })
                .unwrap_or(Ok(()))
        }
        QICUT_CONTROL_MEDIA_RELINK_LINK => {
            let selected_assets = qicut_editor::qicut_selected_asset_link_labels();
            if selected_assets.len() > 1 {
                unsafe { qicut_choose_media_files(hwnd) }
                    .map(|paths| {
                        if paths.len() != selected_assets.len() {
                            return Err(format!(
                                "Select one replacement file per selected asset ({} assets, {} files)",
                                selected_assets.len(),
                                paths.len()
                            ));
                        }
                        if paths.iter().any(|path| {
                            path.extension()
                                .and_then(|extension| extension.to_str())
                                .is_some_and(|extension| extension.eq_ignore_ascii_case("vtt") || extension.eq_ignore_ascii_case("srt"))
                        }) {
                            return Err(
                                "Choose media files; SRT and WebVTT cannot replace a media asset".to_owned(),
                            );
                        }
                        match unsafe {
                            qicut_confirm_media_link_batch(hwnd, &selected_assets, &paths)
                        } {
                            Ok(true) => qicut_editor::qicut_spawn_media_relink_links(
                                hwnd, paths, true,
                            ),
                            Ok(false) => Ok(()),
                            Err(error) => Err(error),
                        }
                    })
                    .unwrap_or(Ok(()))
            } else {
                unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::ImportMedia) }
                    .map(|path| {
                        let authorize_parent =
                            unsafe { qicut_confirm_media_link_location(hwnd, &path) };
                        qicut_editor::qicut_spawn_media_link(hwnd, path, authorize_parent, true)
                    })
                    .unwrap_or(Ok(()))
            }
        }
        value
            if (QICUT_TRACK_CONTROL_BASE..QICUT_TRACK_CONTROL_BASE + QICUT_TRACK_CONTROL_COUNT)
                .contains(&value) =>
        {
            let offset = value - QICUT_TRACK_CONTROL_BASE;
            let visible_row = usize::from(offset / 5);
            match offset % 5 {
                0 => qicut_editor::qicut_visible_track_audio_role_state(visible_row).and_then(
                    |(track_kind, _)| {
                        let property = if track_kind == QiCutTrackKind::Audio {
                            qicut_editor::QiCutDesktopTrackState::Muted
                        } else {
                            qicut_editor::QiCutDesktopTrackState::Enabled
                        };
                        qicut_editor::qicut_toggle_visible_track_state(visible_row, property)
                    },
                ),
                1 => qicut_editor::qicut_toggle_visible_track_state(
                    visible_row,
                    qicut_editor::QiCutDesktopTrackState::Muted,
                ),
                2 => qicut_editor::qicut_toggle_visible_track_state(
                    visible_row,
                    qicut_editor::QiCutDesktopTrackState::Locked,
                ),
                3 => qicut_editor::qicut_toggle_solo_track(
                    visible_row,
                    unsafe { GetKeyState(VK_MENU as i32) } < 0,
                ),
                _ => unsafe { qicut_show_track_menu(hwnd, visible_row) },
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
            if matches!(
                command,
                QICUT_CONTROL_CAPTION_STYLES_TOGGLE | QICUT_CONTROL_CAPTION_VISUAL_TOGGLE
            ) && (QICUT_CAPTION_STYLE_EDITOR_OPEN.load(Ordering::Relaxed)
                || QICUT_CAPTION_VISUAL_EDITOR_OPEN.load(Ordering::Relaxed))
            {
                unsafe { qicut_sync_caption_style_controls(hwnd) };
            }
            if matches!(
                command,
                QICUT_CONTROL_CAPTION_STYLES_APPLY
                    | QICUT_CONTROL_CAPTION_VISUAL_APPLY
                    | QICUT_CONTROL_CAPTION_ANIMATION
            ) {
                unsafe { qicut_sync_caption_style_controls(hwnd) };
                if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                    qicut_set_status(format!("Caption style saved; preview failed: {error}"));
                }
            }
            if command == QICUT_CONTROL_CAPTION_PLACEMENT {
                unsafe { qicut_sync_caption_controls(hwnd) };
                if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                    qicut_set_status(format!("Caption placement saved; preview failed: {error}"));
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
                    | QICUT_CONTROL_CANVAS_TEMPLATE
                    | QICUT_CONTROL_CANVAS_GRID_SNAP
                    | QICUT_CONTROL_CANVAS_HISTORY
                    | QICUT_CONTROL_CANVAS_MATERIAL_LIBRARY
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
                QICUT_CONTROL_KEYFRAME_AUTO
                    | QICUT_CONTROL_KEYFRAME_CURVE_MODE
                    | QICUT_CONTROL_KEYFRAME_SET
                    | QICUT_CONTROL_KEYFRAME_REMOVE
                    | QICUT_CONTROL_STATIC_TRANSFORM_APPLY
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
            if matches!(
                command,
                QICUT_CONTROL_LAYER_MOVE_BACK | QICUT_CONTROL_LAYER_MOVE_FORWARD
            ) {
                unsafe { qicut_sync_text_animation_controls(hwnd) };
                if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                    qicut_set_status(format!("Layer order changed; preview failed: {error}"));
                }
            }
            if command == QICUT_CONTROL_MEDIA_NAME_APPLY {
                unsafe { qicut_sync_media_name_control(hwnd) };
                unsafe { qicut_layout_media_controls(hwnd) };
            }
        }
        Err(error) => qicut_set_status(format!("Operation failed: {error}")),
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

unsafe fn qicut_sync_media_name_control(hwnd: HWND) {
    let name = qicut_editor::qicut_selected_asset_display_name().unwrap_or_default();
    let wide_name = qicut_wide(&name);
    unsafe {
        SetWindowTextW(
            GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_NAME)),
            wide_name.as_ptr(),
        );
    }
}

#[derive(Clone, Copy)]
enum QiCutFileDialogPurpose {
    SaveProject,
    OpenProject,
    SaveProjectPackage,
    OpenProjectPackage,
    ImportMedia,
    ImportOpenFilm,
    RelinkMedia,
    ImportProjectFont,
    ImportCanvasTemplate,
    ExportCanvasTemplate,
    ImportCubeLut,
    ExportCubeLut,
    ExportEdl,
    ExportEdlBundle,
}

unsafe fn qicut_confirm_openfilm_project_import(hwnd: HWND, film_path: &Path) -> bool {
    let film_path = match std::fs::canonicalize(film_path) {
        Ok(path) if path.file_name().and_then(|name| name.to_str()) == Some("film.html") => path,
        Ok(_) => {
            let prompt =
                qicut_wide("Choose the root-level film.html file from an OpenFilm project folder.");
            let title = qicut_wide("QiCut — Invalid OpenFilm Project");
            unsafe {
                MessageBoxW(hwnd, prompt.as_ptr(), title.as_ptr(), MB_ICONWARNING);
            }
            return false;
        }
        Err(error) => {
            let prompt = qicut_wide(&format!(
                "Could not resolve the selected film.html: {error}"
            ));
            let title = qicut_wide("QiCut — OpenFilm Import Unavailable");
            unsafe {
                MessageBoxW(hwnd, prompt.as_ptr(), title.as_ptr(), MB_ICONWARNING);
            }
            return false;
        }
    };
    let Some(project_root) = film_path.parent() else {
        return true;
    };
    let manifest_path = project_root.join("QiCut.project.json");
    match std::fs::symlink_metadata(&manifest_path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => true,
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => {
            let prompt = qicut_wide(
                "A QiCut project already exists beside this film.html. Importing will replace its media, sequences, compositions, font registrations, and LUT registrations in one undoable edit. Continue?",
            );
            let title = qicut_wide("QiCut — Import OpenFilm Project");
            unsafe {
                MessageBoxW(
                    hwnd,
                    prompt.as_ptr(),
                    title.as_ptr(),
                    MB_YESNO | MB_ICONWARNING,
                ) == IDYES
            }
        }
        Ok(_) | Err(_) => {
            let prompt = qicut_wide(
                "The destination QiCut.project.json is not a regular project file. Choose another OpenFilm project folder.",
            );
            let title = qicut_wide("QiCut — OpenFilm Import Unavailable");
            unsafe {
                MessageBoxW(hwnd, prompt.as_ptr(), title.as_ptr(), MB_ICONWARNING);
            }
            false
        }
    }
}

unsafe fn qicut_choose_file(hwnd: HWND, purpose: QiCutFileDialogPurpose) -> Option<PathBuf> {
    let save = matches!(
        purpose,
        QiCutFileDialogPurpose::SaveProject
            | QiCutFileDialogPurpose::SaveProjectPackage
            | QiCutFileDialogPurpose::ExportCubeLut
            | QiCutFileDialogPurpose::ExportCanvasTemplate
            | QiCutFileDialogPurpose::ExportEdl
            | QiCutFileDialogPurpose::ExportEdlBundle
    );
    let mut filename = vec![0_u16; 32_768];
    if save {
        let initial = qicut_wide(match purpose {
            QiCutFileDialogPurpose::SaveProjectPackage => "QiCut-Project.qicutpkg",
            QiCutFileDialogPurpose::ExportCubeLut => "QiCut-Color-Grade.cube",
            QiCutFileDialogPurpose::ExportCanvasTemplate => "QiCut-Canvas-Template.json",
            QiCutFileDialogPurpose::ExportEdl => "QiCut-Sequence.edl",
            QiCutFileDialogPurpose::ExportEdlBundle => "QiCut-Sequence.qicut-edl.zip",
            _ => "QiCut.project.json",
        });
        let copy_length = initial.len().min(filename.len());
        filename[..copy_length].copy_from_slice(&initial[..copy_length]);
    }
    let (filter_text, default_extension) = match purpose {
        QiCutFileDialogPurpose::SaveProject | QiCutFileDialogPurpose::OpenProject => (
            "QiCut project\0QiCut.project.json\0JSON files\0*.json\0All files\0*.*\0",
            "json",
        ),
        QiCutFileDialogPurpose::SaveProjectPackage | QiCutFileDialogPurpose::OpenProjectPackage => {
            (
                "QiCut portable project package\0*.qicutpkg\0All files\0*.*\0",
                "qicutpkg",
            )
        }
        QiCutFileDialogPurpose::ImportMedia | QiCutFileDialogPurpose::RelinkMedia => (
            "Media and SRT/WebVTT files\0*.mp4;*.mov;*.mkv;*.webm;*.wav;*.mp3;*.m4a;*.aac;*.ogg;*.flac;*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif;*.tif;*.tiff;*.avif;*.svg;*.vtt;*.srt\0All files\0*.*\0",
            "",
        ),
        QiCutFileDialogPurpose::ImportOpenFilm => (
            "OpenFilm project entry (film.html)\0film.html\0HTML files\0*.html;*.htm\0All files\0*.*\0",
            "html",
        ),
        QiCutFileDialogPurpose::ImportProjectFont => (
            "QiCut project font (.ttf, .otf)\0*.ttf;*.otf\0All files\0*.*\0",
            "",
        ),
        QiCutFileDialogPurpose::ImportCanvasTemplate => (
            "QiCut Canvas template package (.json)\0*.json\0All files\0*.*\0",
            "json",
        ),
        QiCutFileDialogPurpose::ExportCanvasTemplate => (
            "QiCut Canvas template package (.json)\0*.json\0All files\0*.*\0",
            "json",
        ),
        QiCutFileDialogPurpose::ImportCubeLut => (
            "3D color LUT (.cube, .ctf, .clf)\0*.cube;*.ctf;*.clf\0All files\0*.*\0",
            "cube",
        ),
        QiCutFileDialogPurpose::ExportCubeLut => {
            ("3D color LUT (.cube)\0*.cube\0All files\0*.*\0", "cube")
        }
        QiCutFileDialogPurpose::ExportEdl => {
            ("CMX 3600 EDL (.edl)\0*.edl\0All files\0*.*\0", "edl")
        }
        QiCutFileDialogPurpose::ExportEdlBundle => (
            "QiCut multitrack EDL bundle (.qicut-edl.zip)\0*.qicut-edl.zip\0ZIP files\0*.zip\0All files\0*.*\0",
            "zip",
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
            | if matches!(
                purpose,
                QiCutFileDialogPurpose::SaveProject
                    | QiCutFileDialogPurpose::ExportCubeLut
                    | QiCutFileDialogPurpose::ExportCanvasTemplate
                    | QiCutFileDialogPurpose::ExportEdl
                    | QiCutFileDialogPurpose::ExportEdlBundle
            ) {
                OFN_OVERWRITEPROMPT
            } else if !save {
                OFN_FILEMUSTEXIST
            } else {
                0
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

unsafe fn qicut_choose_media_files(hwnd: HWND) -> Option<Vec<PathBuf>> {
    let mut filename = vec![0_u16; 32_768];
    let filter = qicut_wide(
        "Media and SRT/WebVTT files\0*.mp4;*.mov;*.mkv;*.webm;*.wav;*.mp3;*.m4a;*.aac;*.ogg;*.flac;*.png;*.jpg;*.jpeg;*.webp;*.bmp;*.gif;*.tif;*.tiff;*.avif;*.svg;*.vtt;*.srt\0All files\0*.*\0",
    );
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: filename.as_mut_ptr(),
        nMaxFile: filename.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_PATHMUSTEXIST
            | OFN_FILEMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_ALLOWMULTISELECT,
        ..OPENFILENAMEW::default()
    };
    // Explorer multi-select returns a directory followed by names, each NUL-terminated.
    let chosen = unsafe { GetOpenFileNameW(&mut dialog) };
    if chosen == 0 {
        return None;
    }
    let mut segments = Vec::new();
    let mut start = 0;
    while start < filename.len() && filename[start] != 0 {
        let end = filename[start..].iter().position(|unit| *unit == 0)? + start;
        segments.push(filename[start..end].to_vec());
        start = end + 1;
    }
    let first = segments.first()?;
    if segments.len() == 1 {
        return Some(vec![PathBuf::from(OsString::from_wide(first))]);
    }
    let directory = PathBuf::from(OsString::from_wide(first));
    Some(
        segments
            .iter()
            .skip(1)
            .map(|segment| {
                let path = PathBuf::from(OsString::from_wide(segment));
                if path.is_absolute() {
                    path
                } else {
                    directory.join(path)
                }
            })
            .collect(),
    )
}

unsafe fn qicut_choose_local_media_directory(hwnd: HWND) -> Option<PathBuf> {
    unsafe { qicut_choose_local_directory(hwnd, "Choose a local media folder") }
}

unsafe fn qicut_choose_project_plugin_directory(hwnd: HWND) -> Option<PathBuf> {
    unsafe { qicut_choose_local_directory(hwnd, "Choose an OpenFilm plugin folder") }
}

unsafe fn qicut_choose_local_directory(hwnd: HWND, prompt: &str) -> Option<PathBuf> {
    let mut display_name = vec![0_u16; 32_768];
    let title = qicut_wide(prompt);
    let dialog = BROWSEINFOW {
        hwndOwner: hwnd,
        pszDisplayName: display_name.as_mut_ptr(),
        lpszTitle: title.as_ptr(),
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE,
        ..BROWSEINFOW::default()
    };
    let item_id_list = unsafe { SHBrowseForFolderW(&dialog) };
    if item_id_list.is_null() {
        return None;
    }
    let mut path = vec![0_u16; 32_768];
    let resolved = unsafe { SHGetPathFromIDListW(item_id_list, path.as_mut_ptr()) } != 0;
    unsafe { CoTaskMemFree(item_id_list.cast::<c_void>()) };
    if !resolved {
        return None;
    }
    let end = path.iter().position(|unit| *unit == 0)?;
    Some(PathBuf::from(OsString::from_wide(&path[..end])))
}

unsafe fn qicut_confirm_media_link_location(hwnd: HWND, path: &Path) -> bool {
    let canonical_path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let location = canonical_path.parent().map_or_else(
        || canonical_path.display().to_string(),
        |parent| parent.display().to_string(),
    );
    let prompt = qicut_wide(&format!(
        "Linking without copying lets QiCut read media files in this directory:\n\n{location}\n\nAuthorize this directory for QiCut media links? You can review or revoke it later from Manage Authorized Media Folders or QiCut's MCP location tools."
    ));
    let title = qicut_wide("QiCut — Authorize Linked Media");
    unsafe {
        MessageBoxW(
            hwnd,
            prompt.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        ) == IDYES
    }
}

unsafe fn qicut_edit_face_retouch_colors(hwnd: HWND) -> Result<(), String> {
    let mut colors = qicut_editor::qicut_selected_clip_face_retouch_colors()?;
    let mut custom_colors = [0_u32; 16];
    for (index, label) in ["Lip color", "Blush color", "Shadow color"]
        .into_iter()
        .enumerate()
    {
        let Some(color) = (unsafe {
            qicut_choose_face_retouch_color(hwnd, &colors[index], label, &mut custom_colors)
        })?
        else {
            return Ok(());
        };
        colors[index] = color;
    }
    qicut_editor::qicut_set_selected_clip_face_retouch_colors(colors)
}

unsafe fn qicut_choose_face_retouch_color(
    hwnd: HWND,
    initial_color: &str,
    label: &str,
    custom_colors: &mut [u32; 16],
) -> Result<Option<String>, String> {
    let rgb = initial_color
        .strip_prefix('#')
        .filter(|value| value.len() == 6)
        .ok_or_else(|| "Face-retouch color must use #RRGGBB".to_owned())?;
    let red = u8::from_str_radix(&rgb[0..2], 16)
        .map_err(|_| "Face-retouch color contains invalid hexadecimal digits".to_owned())?;
    let green = u8::from_str_radix(&rgb[2..4], 16)
        .map_err(|_| "Face-retouch color contains invalid hexadecimal digits".to_owned())?;
    let blue = u8::from_str_radix(&rgb[4..6], 16)
        .map_err(|_| "Face-retouch color contains invalid hexadecimal digits".to_owned())?;
    let mut dialog = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: hwnd,
        rgbResult: u32::from(red) | (u32::from(green) << 8) | (u32::from(blue) << 16),
        lpCustColors: custom_colors.as_mut_ptr(),
        Flags: CC_RGBINIT,
        ..Default::default()
    };
    qicut_set_status(format!("Choose the {label} for Face Retouch"));
    let selected = unsafe { ChooseColorW(&mut dialog) };
    if selected == 0 {
        return Ok(None);
    }
    Ok(Some(format!(
        "#{:02X}{:02X}{:02X}",
        dialog.rgbResult & 0xff,
        (dialog.rgbResult >> 8) & 0xff,
        (dialog.rgbResult >> 16) & 0xff
    )))
}

unsafe fn qicut_confirm_media_link_batch(
    hwnd: HWND,
    selected_assets: &[(String, String)],
    paths: &[PathBuf],
) -> Result<bool, String> {
    if selected_assets.len() < 2 || selected_assets.len() != paths.len() {
        return Err("Select the same number of assets and replacement files".to_owned());
    }
    let first_path = paths
        .first()
        .ok_or_else(|| "No replacement files were selected".to_owned())?;
    let first_path = std::fs::canonicalize(first_path).map_err(|error| error.to_string())?;
    let parent = first_path
        .parent()
        .ok_or_else(|| "The selected media file has no parent directory".to_owned())?;
    let mut mapping = String::new();
    for (index, ((asset_id, current_name), path)) in selected_assets.iter().zip(paths).enumerate() {
        let replacement_name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        mapping.push_str(&format!(
            "{}. {} ({})  ←  {}\n",
            index + 1,
            asset_id,
            current_name,
            replacement_name
        ));
    }
    let prompt = qicut_wide(&format!(
        "Relink the selected assets to the replacement files in the order shown? Every replacement must keep the asset's media type. The whole batch will be one undoable operation.\n\n{mapping}\nQiCut will read media from:\n{}\n\nAuthorize this directory for linked media? You can revoke access later through QiCut's MCP location tools.",
        parent.display()
    ));
    let title = qicut_wide("QiCut — Confirm Batch Media Relink");
    Ok(unsafe {
        MessageBoxW(
            hwnd,
            prompt.as_ptr(),
            title.as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        ) == IDYES
    })
}

fn qicut_show_canvas_template_menu(hwnd: HWND) -> Result<(), String> {
    let templates = qicut_editor::qicut_canvas_template_menu_items()?;
    if templates.is_empty() {
        return Err("No QiCut Canvas templates are available".to_owned());
    }
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the Canvas template menu".to_owned());
    }
    let mut labels = Vec::with_capacity(templates.len());
    let result = (|| {
        for (index, template) in templates.iter().enumerate() {
            labels.push(qicut_wide(&template.1));
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_CANVAS_TEMPLATE_BASE + index as u32) as usize,
                    labels[index].as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not populate the Canvas template menu".to_owned());
            }
        }
        labels.push(qicut_wide("Install Template Package…"));
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_CANVAS_TEMPLATE_INSTALL as usize,
                    labels.last().expect("install menu label exists").as_ptr(),
                )
            } == 0
        {
            return Err("Windows could not add the template-install command".to_owned());
        }
        labels.push(qicut_wide("Export Current Board as Template…"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_CANVAS_TEMPLATE_EXPORT as usize,
                labels.last().expect("export menu label exists").as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the template-export command".to_owned());
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not read the Canvas template menu position".to_owned());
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
        return Ok(());
    }
    if command == QICUT_MENU_CANVAS_TEMPLATE_INSTALL {
        if let Some(path) =
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::ImportCanvasTemplate) }
        {
            match qicut_editor::qicut_install_canvas_template_file(&path) {
                Ok(status) => qicut_set_status(status),
                Err(error) => qicut_set_status(format!("Template install failed: {error}")),
            }
            unsafe { InvalidateRect(hwnd, null(), 0) };
        }
        return Ok(());
    }
    if command == QICUT_MENU_CANVAS_TEMPLATE_EXPORT {
        if let Some(path) =
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::ExportCanvasTemplate) }
        {
            match qicut_editor::qicut_export_canvas_template_file(&path) {
                Ok(status) => qicut_set_status(status),
                Err(error) => qicut_set_status(format!("Template export failed: {error}")),
            }
            unsafe { InvalidateRect(hwnd, null(), 0) };
        }
        return Ok(());
    }
    let index = command
        .checked_sub(QICUT_MENU_CANVAS_TEMPLATE_BASE)
        .ok_or_else(|| "Windows returned an unknown Canvas template command".to_owned())?
        as usize;
    let template = templates
        .get(index)
        .ok_or_else(|| "Windows returned an unknown Canvas template".to_owned())?;
    qicut_editor::qicut_create_canvas_template(&template.0)?;
    unsafe { qicut_fit_canvas_in_window(hwnd) };
    Ok(())
}

fn qicut_show_canvas_generation_menu(hwnd: HWND) -> Result<(), String> {
    let kinds = [
        qicut_project::QiCutCanvasMediaKind::Image,
        qicut_project::QiCutCanvasMediaKind::Video,
        qicut_project::QiCutCanvasMediaKind::Speech,
        qicut_project::QiCutCanvasMediaKind::Music,
        qicut_project::QiCutCanvasMediaKind::SoundEffect,
    ];
    let labels = [
        qicut_wide("Image brief"),
        qicut_wide("Video brief"),
        qicut_wide("Speech brief"),
        qicut_wide("Music brief"),
        qicut_wide("Sound effect brief"),
    ];
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the Canvas generation menu".to_owned());
    }
    let result = (|| {
        for (index, label) in labels.iter().enumerate() {
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_CANVAS_GENERATION_BASE + index as u32) as usize,
                    label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not populate the Canvas generation menu".to_owned());
            }
        }
        if qicut_editor::qicut_canvas_generation_selection_available() {
            if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
                return Err("Windows could not separate Canvas generation actions".to_owned());
            }
            let run_label = qicut_wide("Run Selected Brief…");
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_CANVAS_RUN_SELECTED_GENERATION as usize,
                    run_label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add the Canvas provider action".to_owned());
            }
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not read the Canvas generation menu position".to_owned());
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
        return Ok(());
    }
    if command == QICUT_MENU_CANVAS_RUN_SELECTED_GENERATION {
        return qicut_run_selected_canvas_generation(hwnd);
    }
    let index = command
        .checked_sub(QICUT_MENU_CANVAS_GENERATION_BASE)
        .ok_or_else(|| "Windows returned an unknown Canvas generation command".to_owned())?
        as usize;
    let kind = kinds
        .get(index)
        .copied()
        .ok_or_else(|| "Windows returned an unknown Canvas generation type".to_owned())?;
    qicut_editor::qicut_create_canvas_generation(kind)
}

fn qicut_run_selected_canvas_generation(hwnd: HWND) -> Result<(), String> {
    let mut request = qicut_editor::qicut_prepare_canvas_generation()?;
    let service_id = request
        .arguments
        .get("service_id")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    if service_id.is_empty() {
        return Err(
            "Set a configured Provider Service ID in the Canvas inspector and save the brief first."
                .to_owned(),
        );
    }
    if request.tool_name == "canvas.generate_image"
        && request
            .arguments
            .get("model")
            .and_then(serde_json::Value::as_str)
            .is_none_or(str::is_empty)
    {
        return Err(
            "Set an image Model ID in the Canvas inspector and save the brief first".to_owned(),
        );
    }
    let model_id = request
        .arguments
        .get("model")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("provider default");
    let prompt = request.prompt.replace(['\r', '\n'], " ");
    let prompt_preview = prompt.chars().take(240).collect::<String>();
    let prompt_preview = if prompt.chars().count() > 240 {
        format!("{prompt_preview}… (truncated; review the full brief in Canvas before approval)")
    } else {
        prompt_preview
    };
    let duration_line = request
        .duration_description
        .as_deref()
        .map(|duration| format!("\nDuration: {duration}"))
        .unwrap_or_default();
    let message = format!(
        "Run the {} Canvas brief through QiCut MCP?\n\nPrompt: {}\n\nService: {}\nModel: {}{}\n\nThe configured provider may charge for this request. QiCut has no live price estimate.",
        request.title, prompt_preview, service_id, model_id, duration_line
    );
    let approved = unsafe {
        MessageBoxW(
            hwnd,
            qicut_wide(&message).as_ptr(),
            qicut_wide("Run QiCut Canvas Provider").as_ptr(),
            MB_YESNO | MB_ICONWARNING,
        )
    } == IDYES;
    if !approved {
        return Ok(());
    }
    request.arguments["cost_approved_by_user"] = serde_json::json!(true);
    qicut_editor::qicut_begin_canvas_generation(&request)?;
    unsafe { InvalidateRect(hwnd, null(), 0) };

    let node_id = request.node_id.clone();
    let worker_node_id = node_id.clone();
    let manifest_path = request.manifest_path.clone();
    let tool_name = request.tool_name.clone();
    let arguments = request.arguments.clone();
    let target_window = hwnd as isize;
    let worker = std::thread::Builder::new()
        .name("qicut-canvas-provider".to_owned())
        .spawn(move || {
            let result = qicut_agent_workspace::qicut_canvas_generation_call(
                &manifest_path,
                &tool_name,
                &arguments,
            );
            qicut_editor::qicut_store_canvas_generation_result(worker_node_id, result);
            let posted = unsafe {
                PostMessageW(
                    target_window as HWND,
                    QICUT_WM_CANVAS_GENERATION_FINISHED,
                    0,
                    0,
                )
            };
            if posted == 0
                && let Some((node_id, result)) = qicut_editor::qicut_take_canvas_generation_result()
            {
                qicut_editor::qicut_finish_canvas_generation(&node_id, result);
            }
        });
    if let Err(error) = worker {
        qicut_editor::qicut_finish_canvas_generation(&node_id, Err(error.to_string()));
        return Err(format!(
            "Could not start the Canvas provider worker: {error}"
        ));
    }
    Ok(())
}

fn qicut_show_canvas_provider_menu(hwnd: HWND) -> Result<(), String> {
    if !qicut_editor::qicut_canvas_generation_selection_available() {
        return Err(
            "Select one Canvas generation brief before choosing a provider service".to_owned(),
        );
    }
    let services = qicut_agent_workspace::qicut_canvas_provider_services()?;
    if services.is_empty() {
        return Err("Configure a QiCut service before selecting a Canvas provider".to_owned());
    }
    if services.len() > 128 {
        return Err(
            "QiCut has more provider services than the Canvas picker can display".to_owned(),
        );
    }
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the Canvas provider service menu".to_owned());
    }
    let mut labels = Vec::with_capacity(services.len());
    let result = (|| {
        for (index, service) in services.iter().enumerate() {
            let key_state = if service.has_key {
                ""
            } else {
                " · missing key"
            };
            labels.push(qicut_wide(&format!(
                "{} · {}{}",
                service.name, service.id, key_state
            )));
            let flags = if service.has_key {
                MF_STRING
            } else {
                MF_STRING | MF_GRAYED
            };
            if unsafe {
                AppendMenuW(
                    menu,
                    flags,
                    (QICUT_MENU_CANVAS_PROVIDER_BASE + index as u32) as usize,
                    labels[index].as_ptr(),
                )
            } == 0
            {
                return Err(
                    "Windows could not populate the Canvas provider service menu".to_owned(),
                );
            }
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not read the Canvas provider menu position".to_owned());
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
        return Ok(());
    }
    let index = command
        .checked_sub(QICUT_MENU_CANVAS_PROVIDER_BASE)
        .ok_or_else(|| "Windows returned an unknown Canvas provider menu command".to_owned())?
        as usize;
    let service = services
        .get(index)
        .filter(|service| service.has_key)
        .ok_or_else(|| "The selected Canvas provider service has no saved API key".to_owned())?;
    let control = unsafe { GetDlgItem(hwnd, i32::from(QICUT_CONTROL_REVIEW_END)) };
    if control.is_null() {
        return Err("Canvas provider service field is unavailable".to_owned());
    }
    unsafe { SetWindowTextW(control, qicut_wide(&service.id).as_ptr()) };
    qicut_set_status(format!(
        "Selected QiCut provider service {}; save the brief to apply it",
        service.name
    ));
    unsafe { InvalidateRect(hwnd, null(), 0) };
    Ok(())
}

fn qicut_append_caption_placement_group(
    menu: HMENU,
    command_base: u32,
    labels: [&str; 7],
) -> Result<(), String> {
    for (index, label) in labels.iter().enumerate() {
        let label = qicut_ui_wide(label);
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                (command_base + index as u32) as usize,
                label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not populate caption placement actions".to_owned());
        }
    }
    Ok(())
}

fn qicut_show_caption_placement_menu(hwnd: HWND) -> Result<(), String> {
    if qicut_editor::qicut_selected_caption_styles().is_none() {
        return Err("Select a captions track or one of its cues first".to_owned());
    }
    let has_selected_cue =
        qicut_editor::qicut_lock_state().is_some_and(|state| state.selected_caption_id.is_some());
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the caption placement menu".to_owned());
    }
    let result = (|| {
        if has_selected_cue {
            let heading = qicut_wide("Selected cue");
            if unsafe { AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, heading.as_ptr()) } == 0 {
                return Err(
                    "Windows could not create the selected cue placement section".to_owned(),
                );
            }
            qicut_append_caption_placement_group(
                menu,
                QICUT_MENU_CAPTION_CUE_PLACEMENT_BASE,
                [
                    "Align left",
                    "Align center",
                    "Align right",
                    "Place top (12%)",
                    "Place middle (55%)",
                    "Place bottom (90%)",
                    "Reset vertical position",
                ],
            )?;
            if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
                return Err("Windows could not separate cue and track placement".to_owned());
            }
        }
        let heading = qicut_wide("Entire captions track");
        if unsafe { AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, heading.as_ptr()) } == 0 {
            return Err("Windows could not create the track placement section".to_owned());
        }
        qicut_append_caption_placement_group(
            menu,
            QICUT_MENU_CAPTION_TRACK_PLACEMENT_BASE,
            [
                "Align all left",
                "Align all center",
                "Align all right",
                "Place all top (12%)",
                "Place all middle (55%)",
                "Place all bottom (90%)",
                "Reset all vertical positions",
            ],
        )?;
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not read the caption placement menu position".to_owned());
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
        return Ok(());
    }
    let (command_base, apply_to_track) = if (QICUT_MENU_CAPTION_CUE_PLACEMENT_BASE
        ..QICUT_MENU_CAPTION_CUE_PLACEMENT_BASE + 7)
        .contains(&command)
    {
        (QICUT_MENU_CAPTION_CUE_PLACEMENT_BASE, false)
    } else if (QICUT_MENU_CAPTION_TRACK_PLACEMENT_BASE..QICUT_MENU_CAPTION_TRACK_PLACEMENT_BASE + 7)
        .contains(&command)
    {
        (QICUT_MENU_CAPTION_TRACK_PLACEMENT_BASE, true)
    } else {
        return Err("Windows returned an unknown caption placement command".to_owned());
    };
    let edit = match command - command_base {
        0 => qicut_project::QiCutCaptionPlacementEdit {
            alignment: Some(qicut_project::QiCutCaptionAlignment::Start),
            ..Default::default()
        },
        1 => qicut_project::QiCutCaptionPlacementEdit {
            alignment: Some(qicut_project::QiCutCaptionAlignment::Center),
            ..Default::default()
        },
        2 => qicut_project::QiCutCaptionPlacementEdit {
            alignment: Some(qicut_project::QiCutCaptionAlignment::End),
            ..Default::default()
        },
        3 => qicut_project::QiCutCaptionPlacementEdit {
            line_percent: Some(12.0),
            ..Default::default()
        },
        4 => qicut_project::QiCutCaptionPlacementEdit {
            line_percent: Some(55.0),
            ..Default::default()
        },
        5 => qicut_project::QiCutCaptionPlacementEdit {
            line_percent: Some(90.0),
            ..Default::default()
        },
        6 => qicut_project::QiCutCaptionPlacementEdit {
            reset_vertical: true,
            ..Default::default()
        },
        _ => return Err("Windows returned an unknown caption placement action".to_owned()),
    };
    qicut_editor::qicut_apply_selected_caption_placement(edit, apply_to_track)
}

fn qicut_show_caption_animation_menu(hwnd: HWND) -> Result<(), String> {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the caption animation menu".to_owned());
    }
    let labels = [
        qicut_wide("Fade In (600 ms)"),
        qicut_wide("Fade Out (600 ms)"),
        qicut_wide("Pop (600 ms)"),
        qicut_wide("Pulse (600 ms)"),
        qicut_wide("Remove QiCut Animation"),
    ];
    let auto_time_label = qicut_wide("Estimate Untimed Word Times");
    let word_effect_labels = [
        qicut_wide("Word FX: None"),
        qicut_wide("Word FX: Color (Gold)"),
        qicut_wide("Word FX: Reveal"),
        qicut_wide("Word FX: Fade"),
        qicut_wide("Word FX: Rise"),
        qicut_wide("Word FX: Pop"),
        qicut_wide("Word FX: Blur"),
        qicut_wide("Word FX: Grow"),
        qicut_wide("Word FX: Bump"),
        qicut_wide("Word FX: Mark"),
        qicut_wide("Word FX: Box"),
        qicut_wide("Word FX: Underline"),
        qicut_wide("Karaoke: Current Word Color"),
        qicut_wide("Karaoke: Current Word Box"),
        qicut_wide("Karaoke: Current Word Pop"),
    ];
    let look_labels = [
        qicut_wide("Look: Outline"),
        qicut_wide("Look: Bar"),
        qicut_wide("Look: Bold"),
        qicut_wide("Look: Yellow"),
        qicut_wide("Look: Clean"),
        qicut_wide("Look: Soft Box"),
        qicut_wide("Look: White Box"),
        qicut_wide("Look: Yellow Box"),
        qicut_wide("Look: News"),
        qicut_wide("Look: Variety"),
        qicut_wide("Look: Pink"),
        qicut_wide("Look: Blue Edge"),
        qicut_wide("Look: Gold"),
        qicut_wide("Look: Block"),
        qicut_wide("Look: Neon"),
        qicut_wide("Look: Cinema"),
        qicut_wide("Look: Typewriter"),
        qicut_wide("Look: Thin"),
        qicut_wide("Look: Renderer Default"),
    ];
    let saved_looks = qicut_editor::qicut_saved_caption_looks()?;
    if saved_looks.len() > QICUT_MENU_CAPTION_SAVED_LOOK_LIMIT as usize {
        return Err("QiCut returned more saved caption looks than the menu can display".to_owned());
    }
    let result = (|| {
        for (index, label) in labels.iter().enumerate() {
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_CAPTION_ANIMATION_BASE + index as u32) as usize,
                    label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not populate the caption animation menu".to_owned());
            }
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_CAPTION_ANIMATION_BASE + 5) as usize,
                    auto_time_label.as_ptr(),
                )
            } == 0
            || unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
        {
            return Err("Windows could not populate caption word timing actions".to_owned());
        }
        for (index, label) in word_effect_labels.iter().enumerate() {
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_CAPTION_ANIMATION_BASE + 6 + index as u32) as usize,
                    label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not populate caption word effects".to_owned());
            }
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not add the caption look menu section".to_owned());
        }
        for (index, label) in look_labels.iter().enumerate() {
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_CAPTION_LOOK_BASE + index as u32) as usize,
                    label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not populate the caption look presets".to_owned());
            }
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not add the saved caption looks section".to_owned());
        }
        for (index, look) in saved_looks.iter().enumerate() {
            let label = qicut_wide(&format!("Saved look: {}", look.name));
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_CAPTION_SAVED_LOOK_BASE + index as u32) as usize,
                    label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not populate saved caption looks".to_owned());
            }
        }
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_CAPTION_SAVE_LOOK as usize,
                qicut_wide("Save current look").as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the save caption look action".to_owned());
        }
        if !saved_looks.is_empty() {
            if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
                return Err("Windows could not add saved look management actions".to_owned());
            }
            for (index, look) in saved_looks.iter().enumerate() {
                let label = qicut_wide(&format!("Delete saved look: {}", look.name));
                if unsafe {
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        (QICUT_MENU_CAPTION_DELETE_LOOK_BASE + index as u32) as usize,
                        label.as_ptr(),
                    )
                } == 0
                {
                    return Err(
                        "Windows could not populate saved look management actions".to_owned()
                    );
                }
            }
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not read the caption animation menu position".to_owned());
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
        return Ok(());
    }
    if command == QICUT_MENU_CAPTION_ANIMATION_BASE + 5 {
        return qicut_editor::qicut_auto_time_selected_caption_words();
    }
    if (QICUT_MENU_CAPTION_ANIMATION_BASE + 6..QICUT_MENU_CAPTION_ANIMATION_BASE + 21)
        .contains(&command)
    {
        let effect = qicut_project::QiCutCaptionWordEffect::ALL
            [(command - QICUT_MENU_CAPTION_ANIMATION_BASE - 6) as usize];
        return qicut_editor::qicut_apply_selected_caption_word_effect(effect);
    }
    if (QICUT_MENU_CAPTION_LOOK_BASE..QICUT_MENU_CAPTION_LOOK_BASE + 19).contains(&command) {
        let look =
            qicut_project::QiCutCaptionLook::ALL[(command - QICUT_MENU_CAPTION_LOOK_BASE) as usize];
        return qicut_editor::qicut_apply_selected_caption_look(look);
    }
    if (QICUT_MENU_CAPTION_SAVED_LOOK_BASE
        ..QICUT_MENU_CAPTION_SAVED_LOOK_BASE + QICUT_MENU_CAPTION_SAVED_LOOK_LIMIT)
        .contains(&command)
    {
        let index = (command - QICUT_MENU_CAPTION_SAVED_LOOK_BASE) as usize;
        let look = saved_looks
            .get(index)
            .ok_or_else(|| "The selected saved caption look is no longer available".to_owned())?;
        return qicut_editor::qicut_apply_selected_saved_caption_look(&look.id);
    }
    if command == QICUT_MENU_CAPTION_SAVE_LOOK {
        let look = qicut_editor::qicut_save_selected_caption_look()?;
        qicut_set_status(format!("Saved caption look {}", look.name));
        return Ok(());
    }
    if (QICUT_MENU_CAPTION_DELETE_LOOK_BASE
        ..QICUT_MENU_CAPTION_DELETE_LOOK_BASE + QICUT_MENU_CAPTION_SAVED_LOOK_LIMIT)
        .contains(&command)
    {
        let index = (command - QICUT_MENU_CAPTION_DELETE_LOOK_BASE) as usize;
        let look = saved_looks
            .get(index)
            .ok_or_else(|| "The selected saved caption look is no longer available".to_owned())?;
        qicut_editor::qicut_delete_saved_caption_look(&look.id)?;
        qicut_set_status(format!("Deleted saved caption look {}", look.name));
        return Ok(());
    }
    let preset = match command.checked_sub(QICUT_MENU_CAPTION_ANIMATION_BASE) {
        Some(0) => qicut_project::QiCutCaptionAnimationPreset::FadeIn,
        Some(1) => qicut_project::QiCutCaptionAnimationPreset::FadeOut,
        Some(2) => qicut_project::QiCutCaptionAnimationPreset::Pop,
        Some(3) => qicut_project::QiCutCaptionAnimationPreset::Pulse,
        Some(4) => qicut_project::QiCutCaptionAnimationPreset::None,
        _ => return Err("Windows returned an unknown caption animation command".to_owned()),
    };
    qicut_editor::qicut_apply_selected_caption_animation_preset(preset)
}

fn qicut_show_transition_menu(hwnd: HWND) -> Result<(), String> {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the transition menu".to_owned());
    }
    let labels = [
        qicut_wide("Fade In (500 ms)"),
        qicut_wide("Fade Out (500 ms)"),
        qicut_wide("Dip to Black (500 ms)"),
        qicut_wide("Dip to White (500 ms)"),
        qicut_wide("Dip to Black at In (500 ms)"),
        qicut_wide("Dip to Black at Out (500 ms)"),
        qicut_wide("Dip to White at In (500 ms)"),
        qicut_wide("Dip to White at Out (500 ms)"),
        qicut_wide("Dissolve (500 ms)"),
        qicut_wide("Audio Crossfade (500 ms)"),
    ];
    let management = [
        qicut_wide("Resize to 250 ms"),
        qicut_wide("Resize to 500 ms"),
        qicut_wide("Resize to 1 second"),
        qicut_wide("Remove Saved Transition"),
    ];
    let motion_catalog = qicut_clip_motion_preset_catalog();
    let result = (|| {
        for (index, label) in labels.iter().enumerate() {
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_TRANSITION_BASE + index as u32) as usize,
                    label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not populate the transition menu".to_owned());
            }
        }
        let move_presets = QiCutTimelineMovePreset::ALL;
        for (offset, preset) in move_presets.iter().enumerate() {
            if matches!(offset, 4 | 8 | 11 | 15 | 20)
                && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            {
                return Err("Windows could not add a move-preset section separator".to_owned());
            }
            let duration_ms = preset.default_duration_us() / 1_000;
            let label = qicut_wide(&format!("{} ({} ms)", preset.label(), duration_ms));
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_TRANSITION_BASE + 10 + offset as u32) as usize,
                    label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not populate OpenFilm move presets".to_owned());
            }
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not add a transition management separator".to_owned());
        }
        for (offset, label) in management.iter().enumerate() {
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_TRANSITION_BASE + 36 + offset as u32) as usize,
                    label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not populate transition management commands".to_owned());
            }
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not separate transition and clip-motion menus".to_owned());
        }
        for (slot, slot_name, slot_index) in [
            (QiCutClipMotionSlot::In, "In", 0_u32),
            (QiCutClipMotionSlot::Out, "Out", 1_u32),
            (QiCutClipMotionSlot::Loop, "Loop", 2_u32),
        ] {
            qicut_append_clip_motion_submenu(menu, slot, slot_name, slot_index, &motion_catalog)?;
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not read the transition menu position".to_owned());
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
        return Ok(());
    }
    if let Some(index) = command
        .checked_sub(QICUT_MENU_CLIP_MOTION_BASE)
        .and_then(|index| usize::try_from(index).ok())
        .filter(|index| *index < motion_catalog.len())
    {
        let preset = motion_catalog
            .get(index)
            .ok_or_else(|| "The selected QiCut motion preset is no longer available".to_owned())?;
        return qicut_editor::qicut_apply_selected_clip_motion_preset(preset.id);
    }
    let clear_base = QICUT_MENU_CLIP_MOTION_BASE + motion_catalog.len() as u32;
    if let Some(slot_index) = command
        .checked_sub(clear_base)
        .filter(|slot_index| *slot_index < 3)
    {
        let slot = match slot_index {
            0 => QiCutClipMotionSlot::In,
            1 => QiCutClipMotionSlot::Out,
            2 => QiCutClipMotionSlot::Loop,
            _ => return Err("Windows returned an unknown QiCut motion slot".to_owned()),
        };
        return qicut_editor::qicut_clear_selected_clip_motion_preset(slot);
    }
    match command.checked_sub(QICUT_MENU_TRANSITION_BASE) {
        Some(0) => {
            qicut_editor::qicut_apply_selected_transition(QiCutTimelineTransitionKind::FadeIn, None)
        }
        Some(1) => qicut_editor::qicut_apply_selected_transition(
            QiCutTimelineTransitionKind::FadeOut,
            None,
        ),
        Some(2) => qicut_editor::qicut_apply_selected_transition(
            QiCutTimelineTransitionKind::DipBlack,
            None,
        ),
        Some(3) => qicut_editor::qicut_apply_selected_transition(
            QiCutTimelineTransitionKind::DipWhite,
            None,
        ),
        Some(4..=7) => {
            let offset = command - QICUT_MENU_TRANSITION_BASE;
            let kind = if offset < 6 {
                QiCutTimelineTransitionKind::DipBlack
            } else {
                QiCutTimelineTransitionKind::DipWhite
            };
            let edge = if offset.is_multiple_of(2) {
                QiCutTimelineTransitionEdge::In
            } else {
                QiCutTimelineTransitionEdge::Out
            };
            qicut_editor::qicut_apply_selected_dip_edge(kind, edge)
        }
        Some(8) => qicut_editor::qicut_apply_selected_transition(
            QiCutTimelineTransitionKind::Dissolve,
            None,
        ),
        Some(9) => qicut_editor::qicut_apply_selected_transition(
            QiCutTimelineTransitionKind::Crossfade,
            None,
        ),
        Some(offset @ 10..=35) => {
            let preset = QiCutTimelineMovePreset::ALL
                .get((offset - 10) as usize)
                .copied()
                .ok_or_else(|| "Windows returned an unknown move preset".to_owned())?;
            qicut_editor::qicut_apply_selected_transition(
                QiCutTimelineTransitionKind::Move,
                Some(preset),
            )
        }
        Some(36) => qicut_editor::qicut_resize_selected_transition(250_000),
        Some(37) => qicut_editor::qicut_resize_selected_transition(500_000),
        Some(38) => qicut_editor::qicut_resize_selected_transition(1_000_000),
        Some(39) => qicut_editor::qicut_remove_selected_transition(),
        _ => Err("Windows returned an unknown transition command".to_owned()),
    }
}

fn qicut_append_clip_motion_submenu(
    parent_menu: HMENU,
    slot: QiCutClipMotionSlot,
    slot_name: &str,
    slot_index: u32,
    catalog: &[qicut_project::QiCutClipMotionPresetDescriptor],
) -> Result<(), String> {
    let submenu = unsafe { CreatePopupMenu() };
    if submenu.is_null() {
        return Err("Windows could not create a QiCut clip-motion submenu".to_owned());
    }
    let result = (|| {
        for (index, preset) in catalog
            .iter()
            .enumerate()
            .filter(|(_, preset)| preset.slot == slot)
        {
            let label = qicut_wide(&format!(
                "{} ({:.1} s)",
                preset.name,
                preset.default_duration_us as f64 / 1_000_000.0,
            ));
            let command = QICUT_MENU_CLIP_MOTION_BASE
                .checked_add(index as u32)
                .ok_or_else(|| "The QiCut motion menu exhausted command IDs".to_owned())?;
            if unsafe { AppendMenuW(submenu, MF_STRING, command as usize, label.as_ptr()) } == 0 {
                return Err("Windows could not populate QiCut clip-motion presets".to_owned());
            }
        }
        if unsafe { AppendMenuW(submenu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not add a QiCut motion-slot separator".to_owned());
        }
        let clear_label = qicut_wide(&format!("Clear {slot_name} Motion"));
        let clear_command = QICUT_MENU_CLIP_MOTION_BASE
            .checked_add(catalog.len() as u32)
            .and_then(|base| base.checked_add(slot_index))
            .ok_or_else(|| "The QiCut motion menu exhausted command IDs".to_owned())?;
        if unsafe {
            AppendMenuW(
                submenu,
                MF_STRING,
                clear_command as usize,
                clear_label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add a QiCut motion-slot clear command".to_owned());
        }
        let heading = qicut_wide(&format!("Clip Motion - {slot_name}"));
        if unsafe { AppendMenuW(parent_menu, MF_POPUP, submenu as usize, heading.as_ptr()) } == 0 {
            return Err("Windows could not attach the QiCut clip-motion submenu".to_owned());
        }
        Ok(())
    })();
    if result.is_err() {
        unsafe { DestroyMenu(submenu) };
    }
    result
}

fn qicut_clip_attribute_group_menu_command(group: qicut_core::QiCutClipAttributeGroup) -> u32 {
    match group {
        qicut_core::QiCutClipAttributeGroup::Place => QICUT_MENU_PASTE_ATTRIBUTE_PLACE,
        qicut_core::QiCutClipAttributeGroup::Blend => QICUT_MENU_PASTE_ATTRIBUTE_BLEND,
        qicut_core::QiCutClipAttributeGroup::Mask => QICUT_MENU_PASTE_ATTRIBUTE_MASK,
        qicut_core::QiCutClipAttributeGroup::Volume => QICUT_MENU_PASTE_ATTRIBUTE_VOLUME,
        qicut_core::QiCutClipAttributeGroup::Fade => QICUT_MENU_PASTE_ATTRIBUTE_FADE,
    }
}

fn qicut_clip_attribute_menu_command_group(
    command: u32,
) -> Option<qicut_core::QiCutClipAttributeGroup> {
    match command {
        QICUT_MENU_PASTE_ATTRIBUTE_PLACE => Some(qicut_core::QiCutClipAttributeGroup::Place),
        QICUT_MENU_PASTE_ATTRIBUTE_BLEND => Some(qicut_core::QiCutClipAttributeGroup::Blend),
        QICUT_MENU_PASTE_ATTRIBUTE_MASK => Some(qicut_core::QiCutClipAttributeGroup::Mask),
        QICUT_MENU_PASTE_ATTRIBUTE_VOLUME => Some(qicut_core::QiCutClipAttributeGroup::Volume),
        QICUT_MENU_PASTE_ATTRIBUTE_FADE => Some(qicut_core::QiCutClipAttributeGroup::Fade),
        _ => None,
    }
}

fn qicut_clip_attribute_group_label(group: qicut_core::QiCutClipAttributeGroup) -> &'static str {
    match group {
        qicut_core::QiCutClipAttributeGroup::Place => "Placement and size",
        qicut_core::QiCutClipAttributeGroup::Blend => "Blend and opacity",
        qicut_core::QiCutClipAttributeGroup::Mask => "Mask",
        qicut_core::QiCutClipAttributeGroup::Volume => "Volume",
        qicut_core::QiCutClipAttributeGroup::Fade => "Fade in / out",
    }
}

unsafe fn qicut_show_clip_attribute_paste_menu(
    hwnd: HWND,
    origin: Option<POINT>,
) -> Result<(), String> {
    let offered_groups = qicut_editor::qicut_copied_clip_attribute_groups();
    if offered_groups.is_empty() {
        return Err("Copy clip attributes before pasting them".to_owned());
    }
    if !qicut_editor::qicut_clip_attribute_paste_available() {
        return Err("Select one or more target clips before pasting attributes".to_owned());
    }
    let mut selected_groups = offered_groups.clone();
    let mut point = origin.unwrap_or_default();
    if origin.is_none() && unsafe { GetCursorPos(&mut point) } == 0 {
        return Err("Windows could not locate the attribute menu".to_owned());
    }
    loop {
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return Err("Windows could not create the attribute paste menu".to_owned());
        }
        let populated = offered_groups.iter().all(|group| {
            let label = qicut_wide(qicut_clip_attribute_group_label(*group));
            let flags = MF_STRING
                | if selected_groups.contains(group) {
                    MF_CHECKED
                } else {
                    0
                };
            unsafe {
                AppendMenuW(
                    menu,
                    flags,
                    qicut_clip_attribute_group_menu_command(*group) as usize,
                    label.as_ptr(),
                ) != 0
            }
        });
        let apply_label = qicut_wide("Paste checked groups");
        let appended_apply = populated
            && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) != 0 }
            && unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING
                        | if selected_groups.is_empty() {
                            MF_GRAYED
                        } else {
                            0
                        },
                    QICUT_MENU_PASTE_ATTRIBUTE_APPLY as usize,
                    apply_label.as_ptr(),
                ) != 0
            };
        if !appended_apply {
            unsafe { DestroyMenu(menu) };
            return Err("Windows could not populate the attribute paste menu".to_owned());
        }
        let command = unsafe {
            TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                0,
                hwnd,
                null(),
            ) as u32
        };
        unsafe { DestroyMenu(menu) };
        if command == 0 {
            return Ok(());
        }
        if command == QICUT_MENU_PASTE_ATTRIBUTE_APPLY {
            return qicut_editor::qicut_paste_selected_clip_attributes(selected_groups);
        }
        if let Some(group) = qicut_clip_attribute_menu_command_group(command) {
            if selected_groups.contains(&group) {
                selected_groups.retain(|selected| *selected != group);
            } else {
                selected_groups.push(group);
            }
        } else {
            return Ok(());
        }
    }
}

fn qicut_show_link_menu(hwnd: HWND) -> Result<(), String> {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the clip tools menu".to_owned());
    }
    let link_label = qicut_wide("Link Selected Clips  (Ctrl+G)");
    let unlink_label = qicut_wide("Unlink Selected Clips  (Ctrl+Shift+G)");
    let compound_label = qicut_wide("Create Editable Compound Clip from Selection");
    let dissolve_compound_label = qicut_wide("Dissolve Selected Compound Clip");
    let copy_color_grade_label = qicut_wide("Copy Full Color Grade to Selected Clips");
    let reset_color_grade_label = qicut_wide("Reset Full Color Grade on Selected Clips");
    let copy_attributes_label = qicut_wide("Copy Clip Attributes  (Ctrl+Shift+C)");
    let paste_attributes_label = qicut_wide("Paste Clip Attributes…  (Ctrl+Shift+V)");
    let insert_freeze_label = qicut_wide("Insert Freeze Frame (3 seconds)");
    let overwrite_freeze_label = qicut_wide("Overwrite with Freeze Frame (3 seconds)");
    let transcript_cut_label = qicut_wide("Cut by Transcript…");
    let cutout_image_label = qicut_wide("Remove Image Background (Local AI)");
    let cutout_fast_label = qicut_wide("Remove Video Background — MediaPipe Fast");
    let cutout_portrait_label = qicut_wide("Remove Video Background — Portrait");
    let cutout_subject_label = qicut_wide("Remove Video Background — Subject");
    let cutout_chroma_label = qicut_wide("Remove Video Background — Chroma Key");
    let cutout_vitmatte_label = qicut_wide("Remove Video Background — ViTMatte Refine");
    let cutout_preview_menu_label = qicut_wide("Preview Selected Video Cutout Frame");
    let cutout_preview_fast_label = qicut_wide("MediaPipe Fast");
    let cutout_preview_portrait_label = qicut_wide("MODNet Portrait");
    let cutout_preview_subject_label = qicut_wide("BiRefNet Subject");
    let cutout_preview_chroma_label = qicut_wide("Chroma Key");
    let cutout_preview_vitmatte_label = qicut_wide("ViTMatte Refine");
    let selected_asset_kind = qicut_editor::qicut_selected_media_asset_kind();
    let copy_color_grade_flags = MF_STRING
        | if qicut_editor::qicut_selected_clip_color_grade_copy_available() {
            0
        } else {
            MF_GRAYED
        };
    let reset_color_grade_flags = MF_STRING
        | if qicut_editor::qicut_selected_clip_color_grade_reset_available() {
            0
        } else {
            MF_GRAYED
        };
    let copy_attributes_flags = MF_STRING
        | if qicut_editor::qicut_selected_clip_attribute_copy_available() {
            0
        } else {
            MF_GRAYED
        };
    let paste_attributes_flags = MF_STRING
        | if qicut_editor::qicut_clip_attribute_paste_available() {
            0
        } else {
            MF_GRAYED
        };
    let result = (|| {
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_LINK_BASE as usize,
                link_label.as_ptr(),
            )
        } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_LINK_BASE + 1) as usize,
                    unlink_label.as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_LINK_BASE + 4) as usize,
                    compound_label.as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_LINK_BASE + 5) as usize,
                    dissolve_compound_label.as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    copy_color_grade_flags,
                    (QICUT_MENU_LINK_BASE + 2) as usize,
                    copy_color_grade_label.as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    reset_color_grade_flags,
                    (QICUT_MENU_LINK_BASE + 3) as usize,
                    reset_color_grade_label.as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    copy_attributes_flags,
                    (QICUT_MENU_LINK_BASE + 6) as usize,
                    copy_attributes_label.as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    paste_attributes_flags,
                    (QICUT_MENU_LINK_BASE + 7) as usize,
                    paste_attributes_label.as_ptr(),
                )
            } == 0
        {
            return Err("Windows could not populate the clip tools menu".to_owned());
        }
        let image_cutout_flags = MF_STRING
            | if selected_asset_kind == Some(QiCutAssetKind::Image) {
                0
            } else {
                MF_GRAYED
            };
        let video_cutout_flags = MF_STRING
            | if selected_asset_kind == Some(QiCutAssetKind::Video) {
                0
            } else {
                MF_GRAYED
            };
        let preview_menu = unsafe { CreatePopupMenu() };
        if preview_menu.is_null() {
            return Err("Windows could not create the video cutout preview menu".to_owned());
        }
        let preview_menu_ok = unsafe {
            AppendMenuW(
                preview_menu,
                video_cutout_flags,
                QICUT_MENU_VISION_PREVIEW_VIDEO_FAST as usize,
                cutout_preview_fast_label.as_ptr(),
            )
        } != 0
            && unsafe {
                AppendMenuW(
                    preview_menu,
                    video_cutout_flags,
                    QICUT_MENU_VISION_PREVIEW_VIDEO_PORTRAIT as usize,
                    cutout_preview_portrait_label.as_ptr(),
                )
            } != 0
            && unsafe {
                AppendMenuW(
                    preview_menu,
                    video_cutout_flags,
                    QICUT_MENU_VISION_PREVIEW_VIDEO_SUBJECT as usize,
                    cutout_preview_subject_label.as_ptr(),
                )
            } != 0
            && unsafe {
                AppendMenuW(
                    preview_menu,
                    video_cutout_flags,
                    QICUT_MENU_VISION_PREVIEW_VIDEO_CHROMA as usize,
                    cutout_preview_chroma_label.as_ptr(),
                )
            } != 0
            && unsafe {
                AppendMenuW(
                    preview_menu,
                    video_cutout_flags,
                    QICUT_MENU_VISION_PREVIEW_VIDEO_VITMATTE as usize,
                    cutout_preview_vitmatte_label.as_ptr(),
                )
            } != 0;
        if !preview_menu_ok {
            unsafe { DestroyMenu(preview_menu) };
            return Err("Windows could not populate the video cutout preview menu".to_owned());
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_POPUP | MF_STRING,
                    preview_menu as usize,
                    cutout_preview_menu_label.as_ptr(),
                )
            } == 0
        {
            unsafe { DestroyMenu(preview_menu) };
            return Err("Windows could not attach the video cutout preview menu".to_owned());
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    image_cutout_flags,
                    QICUT_MENU_VISION_CUTOUT_IMAGE as usize,
                    cutout_image_label.as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    video_cutout_flags,
                    QICUT_MENU_VISION_CUTOUT_VIDEO_FAST as usize,
                    cutout_fast_label.as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    video_cutout_flags,
                    QICUT_MENU_VISION_CUTOUT_VIDEO_PORTRAIT as usize,
                    cutout_portrait_label.as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    video_cutout_flags,
                    QICUT_MENU_VISION_CUTOUT_VIDEO_SUBJECT as usize,
                    cutout_subject_label.as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    video_cutout_flags,
                    QICUT_MENU_VISION_CUTOUT_VIDEO_CHROMA as usize,
                    cutout_chroma_label.as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    video_cutout_flags,
                    QICUT_MENU_VISION_CUTOUT_VIDEO_VITMATTE as usize,
                    cutout_vitmatte_label.as_ptr(),
                )
            } == 0
        {
            return Err("Windows could not populate the local vision menu".to_owned());
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_FREEZE_INSERT as usize,
                    insert_freeze_label.as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_FREEZE_OVERWRITE as usize,
                    overwrite_freeze_label.as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_TRANSCRIPT_CUT as usize,
                    transcript_cut_label.as_ptr(),
                )
            } == 0
        {
            return Err("Windows could not populate the clip tools menu".to_owned());
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not read the clip tools menu position".to_owned());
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
        QICUT_MENU_LINK_BASE => qicut_editor::qicut_link_selected_clips(),
        command if command == QICUT_MENU_LINK_BASE + 1 => {
            qicut_editor::qicut_unlink_selected_clips()
        }
        command if command == QICUT_MENU_LINK_BASE + 2 => {
            qicut_editor::qicut_copy_selected_color_grade()
        }
        command if command == QICUT_MENU_LINK_BASE + 3 => {
            qicut_editor::qicut_reset_selected_color_grade()
        }
        command if command == QICUT_MENU_LINK_BASE + 4 => {
            qicut_editor::qicut_compound_selected_clips()
        }
        command if command == QICUT_MENU_LINK_BASE + 5 => {
            qicut_editor::qicut_dissolve_selected_compound_clip()
        }
        command if command == QICUT_MENU_LINK_BASE + 6 => {
            qicut_editor::qicut_copy_selected_clip_attributes().map(|_| ())
        }
        command if command == QICUT_MENU_LINK_BASE + 7 => unsafe {
            qicut_show_clip_attribute_paste_menu(hwnd, None)
        },
        QICUT_MENU_FREEZE_INSERT => {
            qicut_editor::qicut_spawn_freeze_frame(hwnd, qicut_core::QiCutFreezeFrameMode::Insert)
        }
        QICUT_MENU_FREEZE_OVERWRITE => qicut_editor::qicut_spawn_freeze_frame(
            hwnd,
            qicut_core::QiCutFreezeFrameMode::Overwrite,
        ),
        QICUT_MENU_TRANSCRIPT_CUT => qicut_transcript_dialog::qicut_open(hwnd),
        QICUT_MENU_VISION_PREVIEW_VIDEO_FAST => qicut_editor::qicut_spawn_video_cutout_preview(
            hwnd,
            qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoFast,
        ),
        QICUT_MENU_VISION_PREVIEW_VIDEO_PORTRAIT => qicut_editor::qicut_spawn_video_cutout_preview(
            hwnd,
            qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoPortrait,
        ),
        QICUT_MENU_VISION_PREVIEW_VIDEO_SUBJECT => qicut_editor::qicut_spawn_video_cutout_preview(
            hwnd,
            qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoSubject,
        ),
        QICUT_MENU_VISION_PREVIEW_VIDEO_CHROMA => qicut_editor::qicut_spawn_video_cutout_preview(
            hwnd,
            qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoChromaKey,
        ),
        QICUT_MENU_VISION_PREVIEW_VIDEO_VITMATTE => qicut_editor::qicut_spawn_video_cutout_preview(
            hwnd,
            qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoVitMatte,
        ),
        QICUT_MENU_VISION_CUTOUT_IMAGE => qicut_editor::qicut_spawn_background_cutout(
            hwnd,
            qicut_vision_tools::QiCutDesktopVisionCutoutTarget::StillImage,
        ),
        QICUT_MENU_VISION_CUTOUT_VIDEO_FAST => qicut_editor::qicut_spawn_background_cutout(
            hwnd,
            qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoFast,
        ),
        QICUT_MENU_VISION_CUTOUT_VIDEO_PORTRAIT => qicut_editor::qicut_spawn_background_cutout(
            hwnd,
            qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoPortrait,
        ),
        QICUT_MENU_VISION_CUTOUT_VIDEO_SUBJECT => qicut_editor::qicut_spawn_background_cutout(
            hwnd,
            qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoSubject,
        ),
        QICUT_MENU_VISION_CUTOUT_VIDEO_CHROMA => qicut_editor::qicut_spawn_background_cutout(
            hwnd,
            qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoChromaKey,
        ),
        QICUT_MENU_VISION_CUTOUT_VIDEO_VITMATTE => qicut_editor::qicut_spawn_background_cutout(
            hwnd,
            qicut_vision_tools::QiCutDesktopVisionCutoutTarget::VideoVitMatte,
        ),
        _ => Ok(()),
    }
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
        qicut_wide("Mixed sequence audio — WAV"),
        qicut_wide("Mixed sequence audio — M4A"),
        qicut_wide("Mixed sequence audio — MP3"),
        qicut_wide("OpenFilm role stems — float WAV"),
        qicut_wide("Animated GIF — 640 px, 15 fps"),
        qicut_wide("Sequence midpoint poster — PNG"),
        qicut_wide("Saved/scene stills — numbered PNGs in ZIP"),
        qicut_wide("Scene stills — PDF pages"),
        qicut_wide("Scene stills — PowerPoint slides"),
        qicut_wide("Select saved still moments…"),
        qicut_wide("Export selected track as CMX 3600 EDL..."),
        qicut_wide("Configure video export..."),
        qicut_wide("Per-track audio stems — float WAV"),
        qicut_wide("Export complete sequence as multitrack EDL ZIP..."),
        qicut_wide("Editable OpenFilm project package..."),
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
            || unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_AUDIO_WAV as usize,
                    labels[7].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_AUDIO_M4A as usize,
                    labels[8].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_AUDIO_MP3 as usize,
                    labels[9].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_AUDIO_STEMS as usize,
                    labels[10].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_AUDIO_TRACK_STEMS as usize,
                    labels[19].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_GIF as usize,
                    labels[11].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_STILL as usize,
                    labels[12].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_STILLS as usize,
                    labels[13].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_STILLS_PDF as usize,
                    labels[14].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_STILLS_PPTX as usize,
                    labels[15].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_SELECT_STILL_MOMENTS as usize,
                    labels[16].as_ptr(),
                )
            } == 0
            || unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_EDL as usize,
                    labels[17].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_EDL_BUNDLE as usize,
                    labels[20].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_EXPORT_OPENFILM_PACKAGE as usize,
                    labels[21].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_CONFIGURE_VIDEO_EXPORT as usize,
                    labels[18].as_ptr(),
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
        QICUT_MENU_EXPORT_AUDIO_WAV => {
            qicut_editor::qicut_spawn_audio_export(hwnd, qicut_render::QiCutAudioExportFormat::Wav)
        }
        QICUT_MENU_EXPORT_AUDIO_M4A => {
            qicut_editor::qicut_spawn_audio_export(hwnd, qicut_render::QiCutAudioExportFormat::M4a)
        }
        QICUT_MENU_EXPORT_AUDIO_MP3 => {
            qicut_editor::qicut_spawn_audio_export(hwnd, qicut_render::QiCutAudioExportFormat::Mp3)
        }
        QICUT_MENU_EXPORT_AUDIO_STEMS => qicut_editor::qicut_spawn_audio_stems_export(
            hwnd,
            qicut_render::QiCutAudioStemGrouping::Role,
        ),
        QICUT_MENU_EXPORT_AUDIO_TRACK_STEMS => qicut_editor::qicut_spawn_audio_stems_export(
            hwnd,
            qicut_render::QiCutAudioStemGrouping::Track,
        ),
        QICUT_MENU_EXPORT_GIF => qicut_editor::qicut_spawn_gif_export(hwnd),
        QICUT_MENU_EXPORT_STILL => qicut_editor::qicut_spawn_still_export(hwnd),
        QICUT_MENU_EXPORT_STILLS => qicut_editor::qicut_spawn_stills_export(hwnd),
        QICUT_MENU_EXPORT_STILLS_PDF => qicut_editor::qicut_spawn_stills_pdf_export(hwnd),
        QICUT_MENU_EXPORT_STILLS_PPTX => qicut_editor::qicut_spawn_stills_pptx_export(hwnd),
        QICUT_MENU_SELECT_STILL_MOMENTS => qicut_still_moment_dialog::qicut_open(hwnd),
        QICUT_MENU_EXPORT_EDL => {
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::ExportEdl) }
                .map(|path| qicut_editor::qicut_spawn_edl_export(hwnd, path))
                .unwrap_or(Ok(()))
        }
        QICUT_MENU_EXPORT_EDL_BUNDLE => {
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::ExportEdlBundle) }
                .map(|path| qicut_editor::qicut_spawn_edl_bundle_export(hwnd, path))
                .unwrap_or(Ok(()))
        }
        QICUT_MENU_EXPORT_OPENFILM_PACKAGE => {
            qicut_editor::qicut_spawn_openfilm_project_export(hwnd)
        }
        QICUT_MENU_CONFIGURE_VIDEO_EXPORT => qicut_video_export_dialog::qicut_open(hwnd),
        _ => Ok(()),
    }
}

fn qicut_share_project(hwnd: HWND) -> Result<(), String> {
    if !qicut_editor::qicut_lock_state().is_some_and(|state| state.project.is_some()) {
        return Err("Open a QiCut project before creating a share package".to_owned());
    }
    let Some(path) =
        (unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::SaveProjectPackage) })
    else {
        return Ok(());
    };
    qicut_editor::qicut_spawn_project_package_export(hwnd, path)
}

fn qicut_show_project_package_menu(hwnd: HWND) -> Result<(), String> {
    if !qicut_editor::qicut_lock_state().is_some_and(|state| state.project.is_some()) {
        return qicut_show_project_package_import_menu(hwnd);
    }
    let (plugins, plugin_listing_error) = match qicut_editor::qicut_project_plugin_menu_items() {
        Ok(plugins) => (plugins, None),
        Err(error) => {
            qicut_set_status(format!("Project plugin controls unavailable: {error}"));
            (Vec::new(), Some(error))
        }
    };
    if plugins.len() > 64 {
        return Err("project plugin menu exceeds its 64-plugin limit".to_owned());
    }
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the QiCut package menu".to_owned());
    }
    let mut labels = vec![
        qicut_wide("Export portable project package…"),
        qicut_wide("Import package and open project…"),
        qicut_wide("Install OpenFilm plugin folder…"),
    ];
    let result = (|| {
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_PROJECT_PACKAGE_EXPORT as usize,
                labels[0].as_ptr(),
            )
        } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_PROJECT_PACKAGE_IMPORT as usize,
                    labels[1].as_ptr(),
                )
            } == 0
            || unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_PROJECT_PLUGIN_INSTALL as usize,
                    labels[2].as_ptr(),
                )
            } == 0
        {
            return Err("Windows could not populate the QiCut package menu".to_owned());
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not separate the QiCut package and plugin menus".to_owned());
        }
        let builtin_menu = unsafe { CreatePopupMenu() };
        if builtin_menu.is_null() {
            return Err("Windows could not create the bundled workbench menu".to_owned());
        }
        labels.push(qicut_wide("Install Bundled Workbench"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING | MF_POPUP,
                builtin_menu as usize,
                labels.last().expect("label exists").as_ptr(),
            )
        } == 0
        {
            unsafe { DestroyMenu(builtin_menu) };
            return Err("Windows could not attach the bundled workbench menu".to_owned());
        }
        for (index, workbench) in qicut_project_plugins::QICUT_BUILTIN_WORKBENCHES
            .iter()
            .enumerate()
        {
            let installed = plugins.iter().any(|plugin| plugin.id == workbench.id);
            labels.push(qicut_wide(workbench.title));
            if unsafe {
                AppendMenuW(
                    builtin_menu,
                    MF_STRING | if installed { MF_GRAYED } else { 0 },
                    QICUT_MENU_BUILTIN_WORKBENCH_BASE as usize + index,
                    labels.last().expect("label exists").as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add a bundled workbench item".to_owned());
            }
        }
        labels.push(qicut_wide("Project Plugins"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING | MF_GRAYED,
                0,
                labels.last().expect("plugin menu heading exists").as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the project plugin heading".to_owned());
        }
        if plugins.is_empty() {
            let empty_label = if plugin_listing_error.is_some() {
                "Plugin list unavailable; see status"
            } else {
                "No project plugins installed"
            };
            labels.push(qicut_wide(empty_label));
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING | MF_GRAYED,
                    0,
                    labels.last().expect("empty plugin label exists").as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add the empty plugin label".to_owned());
            }
        }
        for (index, plugin) in plugins.iter().enumerate() {
            let label = &plugin.label;
            let enabled = &plugin.enabled;
            labels.push(qicut_ui_wide(label));
            let flags = MF_STRING | if *enabled { MF_CHECKED } else { 0 };
            if unsafe {
                AppendMenuW(
                    menu,
                    flags,
                    QICUT_MENU_PROJECT_PLUGIN_BASE as usize + index,
                    labels.last().expect("plugin menu label exists").as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add a project plugin toggle".to_owned());
            }
        }
        let workbenches = plugins
            .iter()
            .enumerate()
            .filter(|(_, plugin)| plugin.enabled && plugin.workbench.is_some())
            .collect::<Vec<_>>();
        if !workbenches.is_empty() {
            let workspace_menu = unsafe { CreatePopupMenu() };
            if workspace_menu.is_null() {
                return Err("Windows could not create the native workbench menu".to_owned());
            }
            labels.push(qicut_wide("Open Native Workbench"));
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING | MF_POPUP,
                    workspace_menu as usize,
                    labels.last().expect("workbench label exists").as_ptr(),
                )
            } == 0
            {
                unsafe { DestroyMenu(workspace_menu) };
                return Err("Windows could not attach the native workbench menu".to_owned());
            }
            for (index, plugin) in workbenches {
                labels.push(qicut_wide(&plugin.label));
                if unsafe {
                    AppendMenuW(
                        workspace_menu,
                        MF_STRING,
                        QICUT_MENU_PROJECT_PLUGIN_WORKBENCH_BASE as usize + index,
                        labels.last().expect("workbench item exists").as_ptr(),
                    )
                } == 0
                {
                    return Err("Windows could not add a native workbench item".to_owned());
                }
            }
        }
        if plugins
            .iter()
            .any(|plugin| plugin.enabled && !plugin.actions.is_empty())
        {
            let actions_menu = unsafe { CreatePopupMenu() };
            if actions_menu.is_null() {
                return Err("Could not create plugin actions menu".to_owned());
            }
            labels.push(qicut_wide("Plugin Clip Actions"));
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING | MF_POPUP,
                    actions_menu as usize,
                    labels.last().unwrap().as_ptr(),
                )
            } == 0
            {
                unsafe { DestroyMenu(actions_menu) };
                return Err("Could not attach plugin actions menu".to_owned());
            }
            for (plugin_index, plugin) in plugins.iter().enumerate().filter(|(_, p)| p.enabled) {
                for (action_index, action) in plugin.actions.iter().enumerate() {
                    labels.push(qicut_wide(&format!("{} · {}", plugin.label, action.title)));
                    if unsafe {
                        AppendMenuW(
                            actions_menu,
                            MF_STRING,
                            (QICUT_MENU_PLUGIN_ACTION_BASE
                                + (plugin_index * 32 + action_index) as u32)
                                as usize,
                            labels.last().unwrap().as_ptr(),
                        )
                    } == 0
                    {
                        return Err("Could not add plugin action".to_owned());
                    }
                }
            }
        }
        if !plugins.is_empty() {
            let uninstall_menu = unsafe { CreatePopupMenu() };
            if uninstall_menu.is_null() {
                return Err("Windows could not create the project plugin removal menu".to_owned());
            }
            labels.push(qicut_wide("Uninstall Project Plugin…"));
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING | MF_POPUP,
                    uninstall_menu as usize,
                    labels
                        .last()
                        .expect("uninstall submenu label exists")
                        .as_ptr(),
                )
            } == 0
            {
                unsafe { DestroyMenu(uninstall_menu) };
                return Err("Windows could not attach the project plugin removal menu".to_owned());
            }
            for (index, plugin) in plugins.iter().enumerate() {
                labels.push(qicut_wide(&plugin.id));
                if unsafe {
                    AppendMenuW(
                        uninstall_menu,
                        MF_STRING,
                        QICUT_MENU_PROJECT_PLUGIN_UNINSTALL_BASE as usize + index,
                        labels
                            .last()
                            .expect("uninstall plugin label exists")
                            .as_ptr(),
                    )
                } == 0
                {
                    return Err("Windows could not add a project plugin removal item".to_owned());
                }
            }
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not read the QiCut package menu position".to_owned());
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
        command
            if command >= QICUT_MENU_PLUGIN_ACTION_BASE
                && command - QICUT_MENU_PLUGIN_ACTION_BASE < (plugins.len() * 32) as u32 =>
        {
            let index = (command - QICUT_MENU_PLUGIN_ACTION_BASE) as usize;
            let plugin = &plugins[index / 32];
            let action = plugin
                .actions
                .get(index % 32)
                .ok_or_else(|| "Unknown plugin action".to_owned())?;
            qicut_editor::qicut_apply_plugin_workbench_action(&plugin.id, &action.id)?;
            unsafe { InvalidateRect(hwnd, null(), 1) };
            Ok(())
        }
        QICUT_MENU_PROJECT_PACKAGE_EXPORT => {
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::SaveProjectPackage) }
                .map(|path| qicut_editor::qicut_spawn_project_package_export(hwnd, path))
                .unwrap_or(Ok(()))
        }
        QICUT_MENU_PROJECT_PACKAGE_IMPORT => {
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::OpenProjectPackage) }
                .map(|path| qicut_editor::qicut_spawn_project_package_import(hwnd, path))
                .unwrap_or(Ok(()))
        }
        command
            if command >= QICUT_MENU_BUILTIN_WORKBENCH_BASE
                && command - QICUT_MENU_BUILTIN_WORKBENCH_BASE
                    < qicut_project_plugins::QICUT_BUILTIN_WORKBENCHES.len() as u32 =>
        {
            let workbench = &qicut_project_plugins::QICUT_BUILTIN_WORKBENCHES
                [(command - QICUT_MENU_BUILTIN_WORKBENCH_BASE) as usize];
            qicut_editor::qicut_install_builtin_workbench(workbench.id)?;
            qicut_set_status(format!("QiCut {} workbench installed", workbench.title));
            unsafe { InvalidateRect(hwnd, null(), 1) };
            Ok(())
        }
        QICUT_MENU_PROJECT_PLUGIN_INSTALL => {
            if let Some(source_directory) = unsafe { qicut_choose_project_plugin_directory(hwnd) } {
                let folder_name = source_directory
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("selected folder");
                let prompt = qicut_wide(&format!(
                    "Install project plugin '{folder_name}'? QiCut copies only its validated openfilm.json, root and declared nested SKILL.md files, and MCP references that match already configured QiCut services or trusted local server IDs. HTML pages, JavaScript, package files, process commands, credentials, and arbitrary companions are never copied or run."
                ));
                let title = qicut_wide("QiCut — Install Project Plugin");
                if unsafe {
                    MessageBoxW(
                        hwnd,
                        prompt.as_ptr(),
                        title.as_ptr(),
                        MB_YESNO | MB_ICONWARNING,
                    )
                } == IDYES
                {
                    let plugin_id =
                        qicut_editor::qicut_install_project_plugin_directory(&source_directory)?;
                    qicut_set_status(format!("Project plugin {plugin_id} installed and enabled"));
                    unsafe { InvalidateRect(hwnd, null(), 1) };
                }
            }
            Ok(())
        }
        command
            if command >= QICUT_MENU_PROJECT_PLUGIN_WORKBENCH_BASE
                && command - QICUT_MENU_PROJECT_PLUGIN_WORKBENCH_BASE < plugins.len() as u32 =>
        {
            let plugin = &plugins[(command - QICUT_MENU_PROJECT_PLUGIN_WORKBENCH_BASE) as usize];
            if !plugin.enabled {
                return Err("Project plugin is disabled".to_owned());
            }
            qicut_editor::qicut_open_plugin_workbench(
                plugin
                    .workbench
                    .ok_or_else(|| "Plugin has no native workbench".to_owned())?,
            );
            unsafe { InvalidateRect(hwnd, null(), 1) };
            Ok(())
        }
        command
            if command >= QICUT_MENU_PROJECT_PLUGIN_BASE
                && (command - QICUT_MENU_PROJECT_PLUGIN_BASE) < plugins.len() as u32 =>
        {
            let index = (command - QICUT_MENU_PROJECT_PLUGIN_BASE) as usize;
            let plugin_id = &plugins[index].id;
            let enabled = !plugins[index].enabled;
            qicut_editor::qicut_set_project_plugin_enabled(plugin_id, enabled)?;
            qicut_set_status(format!(
                "Project plugin {plugin_id} {}",
                if enabled { "enabled" } else { "disabled" }
            ));
            unsafe { InvalidateRect(hwnd, null(), 1) };
            Ok(())
        }
        command
            if command >= QICUT_MENU_PROJECT_PLUGIN_UNINSTALL_BASE
                && (command - QICUT_MENU_PROJECT_PLUGIN_UNINSTALL_BASE) < plugins.len() as u32 =>
        {
            let index = (command - QICUT_MENU_PROJECT_PLUGIN_UNINSTALL_BASE) as usize;
            let plugin_id = &plugins[index].id;
            let prompt = qicut_wide(&format!(
                "Uninstall project plugin '{plugin_id}'? QiCut will move its folder and activation state into the project recovery archive. Plugin-provided files are not executed."
            ));
            let title = qicut_wide("QiCut — Uninstall Project Plugin");
            if unsafe {
                MessageBoxW(
                    hwnd,
                    prompt.as_ptr(),
                    title.as_ptr(),
                    MB_YESNO | MB_ICONWARNING,
                )
            } == IDYES
            {
                qicut_editor::qicut_uninstall_project_plugin(plugin_id)?;
                qicut_set_status(format!("Project plugin {plugin_id} archived for recovery"));
                unsafe { InvalidateRect(hwnd, null(), 1) };
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn qicut_show_project_package_import_menu(hwnd: HWND) -> Result<(), String> {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the QiCut package import menu".to_owned());
    }
    let label = qicut_wide("Import package and open project…");
    if unsafe {
        AppendMenuW(
            menu,
            MF_STRING,
            QICUT_MENU_PROJECT_PACKAGE_IMPORT as usize,
            label.as_ptr(),
        )
    } == 0
    {
        unsafe { DestroyMenu(menu) };
        return Err("Windows could not populate the QiCut package import menu".to_owned());
    }
    let mut point = POINT::default();
    if unsafe { GetCursorPos(&mut point) } == 0 {
        unsafe { DestroyMenu(menu) };
        return Err("Windows could not read the QiCut package menu position".to_owned());
    }
    let choice = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        )
    };
    unsafe { DestroyMenu(menu) };
    if choice == QICUT_MENU_PROJECT_PACKAGE_IMPORT as i32 {
        unsafe { qicut_handle_command(hwnd, choice as u16) };
    }
    Ok(())
}

fn qicut_show_sound_library_menu(hwnd: HWND) -> Result<(), String> {
    let query =
        unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_MEDIA_SEARCH).unwrap_or_default() };
    if !query.trim().is_empty() {
        let local =
            qicut_editor::qicut_search_local_media_index(&query, 0, QICUT_LOCAL_INDEX_PAGE_SIZE)?;
        let results = qicut_media::qicut_search_openfilm_library(&query, None, None, 30)
            .map_err(|error| error.to_string())?;
        return qicut_show_combined_library_search_menu(hwnd, &query, local, results);
    }

    let mut sounds =
        qicut_media::qicut_search_builtin_sounds("", 100).map_err(|error| error.to_string())?;
    sounds.sort_by(|left, right| {
        left.collection
            .cmp(right.collection)
            .then_with(|| left.title.cmp(right.title))
    });
    let categories =
        qicut_list_openfilm_library_categories(None).map_err(|error| error.to_string())?;
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the media library menu".to_owned());
    }
    let mut labels = Vec::<Vec<u16>>::with_capacity(sounds.len() + 9);
    let result = (|| {
        labels.push(qicut_wide("QiCut CC0 Sound Effects"));
        if unsafe { AppendMenuW(menu, MF_GRAYED | MF_STRING, 0, labels[0].as_ptr()) } == 0
            || unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
        {
            return Err("Windows could not add the bundled-sound heading".to_owned());
        }
        labels.push(qicut_wide("Record voice-over from microphone…"));
        let record_flags =
            if qicut_editor::qicut_lock_state().is_some_and(|state| state.project.is_some()) {
                MF_STRING
            } else {
                MF_GRAYED | MF_STRING
            };
        let Some(record_label) = labels.last() else {
            return Err("The voice-over menu label could not be prepared".to_owned());
        };
        if unsafe {
            AppendMenuW(
                menu,
                record_flags,
                QICUT_MENU_RECORD_VOICE_OVER as usize,
                record_label.as_ptr(),
            )
        } == 0
            || unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
        {
            return Err("Windows could not add voice-over recording".to_owned());
        }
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
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not add a local media separator".to_owned());
        }
        for (command, label) in [
            (QICUT_MENU_LOCAL_INDEX_BUILD, "Index Local Media Folder…"),
            (QICUT_MENU_LOCAL_INDEX_BROWSE, "Browse Local Media Index…"),
        ] {
            labels.push(qicut_ui_wide(label));
            let menu_label = labels
                .last()
                .ok_or_else(|| "Local media menu label was not created".to_owned())?;
            if unsafe { AppendMenuW(menu, MF_STRING, command as usize, menu_label.as_ptr()) } == 0 {
                return Err("Windows could not add a local media command".to_owned());
            }
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not add an OpenFilm library separator".to_owned());
        }
        for (index, (category, label)) in [
            ("music", "Music"),
            ("sound", "Sound Effects"),
            ("sticker", "Stickers"),
        ]
        .into_iter()
        .enumerate()
        {
            let count = categories
                .iter()
                .filter(|group| group.category == category)
                .map(|group| group.item_count)
                .sum::<usize>();
            labels.push(qicut_wide(&format!("Browse OpenFilm {label} ({count})")));
            let menu_label = labels
                .last()
                .ok_or_else(|| "OpenFilm category label was not created".to_owned())?;
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_OPENFILM_CATEGORY_BASE + index as u32) as usize,
                    menu_label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add an OpenFilm library category".to_owned());
            }
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not add the community library separator".to_owned());
        }
        labels.push(qicut_wide("Browse OpenFilm Community…"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_OPENFILM_COMMUNITY as usize,
                labels
                    .last()
                    .ok_or_else(|| "Community library label was not created".to_owned())?
                    .as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the community library command".to_owned());
        }
        labels.push(qicut_wide("Search Stock Media…"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_STOCK_MEDIA as usize,
                labels
                    .last()
                    .ok_or_else(|| "Stock media label was not created".to_owned())?
                    .as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the Stock Media command".to_owned());
        }
        labels.push(qicut_wide("Browse QiCut Saved Media…"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_OPEN_SAVED_MEDIA as usize,
                labels
                    .last()
                    .ok_or_else(|| "Saved media label was not created".to_owned())?
                    .as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the Saved media command".to_owned());
        }
        if qicut_editor::qicut_library_preview_active() {
            if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
                return Err("Windows could not add the preview control separator".to_owned());
            }
            labels.push(qicut_wide("Stop audio preview"));
            let label = labels
                .last()
                .ok_or_else(|| "Audio-preview stop label was not created".to_owned())?;
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_OPENFILM_STOP_PREVIEW as usize,
                    label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add the preview stop command".to_owned());
            }
        }
        qicut_track_library_menu(hwnd, menu)
    })();
    unsafe { DestroyMenu(menu) };
    let command = result?;
    if command == QICUT_MENU_RECORD_VOICE_OVER {
        return qicut_editor::qicut_spawn_audio_input_device_scan(hwnd);
    }
    if command >= QICUT_MENU_SOUND_BASE && command < QICUT_MENU_SOUND_BASE + sounds.len() as u32 {
        let index = (command - QICUT_MENU_SOUND_BASE) as usize;
        let Some(sound) = sounds.get(index) else {
            return Err("Windows returned an unknown sound library item".to_owned());
        };
        qicut_editor::qicut_spawn_builtin_sound(hwnd, sound.id.to_owned())?;
    } else if command == QICUT_MENU_LOCAL_INDEX_BUILD {
        if let Some(root) = unsafe { qicut_choose_local_media_directory(hwnd) } {
            qicut_editor::qicut_spawn_local_media_index_build(hwnd, root)?;
        }
    } else if command == QICUT_MENU_LOCAL_INDEX_BROWSE {
        qicut_show_local_media_results_menu(hwnd, "", 0)?;
    } else if command == QICUT_MENU_OPENFILM_STOP_PREVIEW {
        qicut_editor::qicut_stop_library_preview();
        unsafe { InvalidateRect(hwnd, null(), 0) };
    } else if command == QICUT_MENU_OPENFILM_COMMUNITY {
        qicut_community_library_dialog::qicut_open(hwnd)?;
    } else if command == QICUT_MENU_STOCK_MEDIA {
        qicut_stock_media_dialog::qicut_open(hwnd)?;
    } else if command == QICUT_MENU_OPEN_SAVED_MEDIA {
        qicut_show_saved_media_menu(hwnd)?;
    } else if (QICUT_MENU_OPENFILM_CATEGORY_BASE..QICUT_MENU_OPENFILM_CATEGORY_BASE + 3)
        .contains(&command)
    {
        let category = ["music", "sound", "sticker"]
            .get((command - QICUT_MENU_OPENFILM_CATEGORY_BASE) as usize)
            .ok_or_else(|| "Windows returned an unknown OpenFilm category".to_owned())?;
        qicut_show_openfilm_group_menu(hwnd, category)?;
    }
    Ok(())
}

fn qicut_open_saved_media_folder() -> Result<(), String> {
    let library = qicut_media::QiCutSavedMediaLibrary::for_current_user()
        .map_err(|error| error.to_string())?;
    Command::new("explorer.exe")
        .arg(library.root())
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Windows could not open the QiCut Saved media folder: {error}"))
}

fn qicut_show_saved_media_menu(hwnd: HWND) -> Result<(), String> {
    const ROOT: u32 = 26_000;
    const PARENT: u32 = 26_001;
    const PREVIOUS: u32 = 26_002;
    const NEXT: u32 = 26_003;
    const OPEN_FOLDER: u32 = 26_004;
    const SAVE_SELECTED: u32 = 26_005;
    const SAVE_TIMELINE: u32 = 26_006;
    const SEARCH: u32 = 26_007;
    const CLEAR_SEARCH: u32 = 26_008;
    const CREATE_FOLDER: u32 = 26_009;
    const THUMBNAILS: u32 = 26_010;
    const SAVE_PAGE: u32 = 26_011;
    const ITEM: u32 = 26_100;
    const PAGE_SIZE: usize = 40;
    let library = qicut_media::QiCutSavedMediaLibrary::for_current_user()
        .map_err(|error| error.to_string())?;
    let mut directory = String::new();
    let mut offset = 0;
    let mut search = String::new();
    loop {
        let page = if search.is_empty() {
            library.list(&directory, "", offset, PAGE_SIZE)
        } else {
            library.search(&search, offset, PAGE_SIZE)
        }
        .map_err(|error| error.to_string())?;
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return Err("Windows could not create the Saved media menu".to_owned());
        }
        let result = (|| {
            let append = |flags, command: usize, label: &str| {
                let label = qicut_ui_wide(label);
                if unsafe { AppendMenuW(menu, flags, command, label.as_ptr()) } == 0 {
                    Err("Windows could not populate the Saved media menu".to_owned())
                } else {
                    Ok(())
                }
            };
            append(
                MF_STRING | MF_GRAYED,
                0,
                &if search.is_empty() {
                    format!("Saved / {directory}")
                } else {
                    format!("Saved search: {search}")
                },
            )?;
            append(MF_STRING, SEARCH as usize, "Search using media search box")?;
            append(MF_STRING, CREATE_FOLDER as usize, "Create folder…")?;
            append(
                MF_STRING,
                THUMBNAILS as usize,
                "Browse media thumbnails in this folder",
            )?;
            if !search.is_empty() {
                append(MF_STRING, CLEAR_SEARCH as usize, "Clear Saved search")?;
            } else if !directory.is_empty() {
                append(MF_STRING, ROOT as usize, "Go to root")?;
                append(MF_STRING, PARENT as usize, "Go to parent")?;
            }
            append(
                MF_STRING,
                OPEN_FOLDER as usize,
                "Open folder in File Explorer…",
            )?;
            append(
                MF_STRING,
                SAVE_SELECTED as usize,
                "Save selected project asset here",
            )?;
            append(
                MF_STRING,
                SAVE_TIMELINE as usize,
                "Save selected timeline clips here",
            )?;
            append(
                MF_STRING,
                SAVE_PAGE as usize,
                "Save selected composition as page here",
            )?;
            if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
                return Err("Windows could not add the Saved media separator".to_owned());
            }
            for (index, entry) in page.entries.iter().enumerate() {
                let prefix = match entry.kind {
                    qicut_media::QiCutSavedMediaEntryKind::Folder => "[Folder] ",
                    qicut_media::QiCutSavedMediaEntryKind::Bundle => "[Editable bundle] ",
                    qicut_media::QiCutSavedMediaEntryKind::File => "",
                };
                append(
                    MF_STRING,
                    ITEM as usize + index,
                    &format!("{prefix}{}", entry.name),
                )?;
            }
            if offset > 0 {
                append(MF_STRING, PREVIOUS as usize, "Previous page")?;
            }
            if offset.saturating_add(PAGE_SIZE) < page.total_matches {
                append(MF_STRING, NEXT as usize, "Next page")?;
            }
            qicut_track_library_menu(hwnd, menu)
        })();
        unsafe { DestroyMenu(menu) };
        match result? {
            0 => return Ok(()),
            ROOT => {
                directory.clear();
                search.clear();
                offset = 0;
            }
            PARENT => {
                directory = directory
                    .rsplit_once('/')
                    .map_or_else(String::new, |(parent, _)| parent.to_owned());
                offset = 0;
            }
            PREVIOUS => offset = offset.saturating_sub(PAGE_SIZE),
            NEXT => offset = offset.saturating_add(PAGE_SIZE),
            SEARCH => {
                search = unsafe { qicut_read_control_text(hwnd, QICUT_CONTROL_MEDIA_SEARCH) }
                    .unwrap_or_default()
                    .trim()
                    .to_owned();
                offset = 0;
            }
            CLEAR_SEARCH => {
                search.clear();
                offset = 0;
            }
            THUMBNAILS => {
                let items = page
                    .entries
                    .iter()
                    .filter_map(|entry| {
                        if entry.kind != qicut_media::QiCutSavedMediaEntryKind::File {
                            return None;
                        }
                        let path = library.resolve_file(&entry.relative_path).ok()?;
                        let kind = qicut_media::qicut_local_media_kind(&path)?;
                        let relative_path = PathBuf::from(&entry.relative_path);
                        Some(qicut_media::QiCutLocalMediaIndexSearchResult {
                            path,
                            relative_path,
                            file_name: entry.name.clone(),
                            kind,
                            size_bytes: entry.size_bytes.unwrap_or_default(),
                            stale: false,
                        })
                    })
                    .collect::<Vec<_>>();
                if items.is_empty() {
                    return Err("No supported media on this page of QiCut Saved".to_owned());
                }
                qicut_editor::qicut_publish_local_media_results(hwnd, items);
                qicut_set_status(
                    "Saved media thumbnails: click to preview, double-click to import.".to_owned(),
                );
                return Ok(());
            }
            CREATE_FOLDER => {
                if let Some(name) = qicut_saved_media_name_dialog::qicut_prompt(
                    hwnd,
                    "QiCut Saved",
                    "Folder name in the current directory:",
                    "",
                )? {
                    let path = if directory.is_empty() {
                        name
                    } else {
                        format!("{directory}/{name}")
                    };
                    library
                        .create_folder(&path)
                        .map_err(|error| error.to_string())?;
                    search.clear();
                    offset = 0;
                }
            }
            OPEN_FOLDER => return qicut_open_saved_media_folder(),
            SAVE_PAGE => return qicut_editor::qicut_save_selected_page_bundle(hwnd, &directory),
            SAVE_TIMELINE => {
                return qicut_editor::qicut_save_selected_timeline_bundle(hwnd, &directory);
            }
            SAVE_SELECTED => {
                let asset_id = qicut_editor::qicut_selected_single_media_asset_id()?;
                let source = qicut_editor::qicut_resolve_asset_media_info_path(&asset_id)?;
                let name = source
                    .file_name()
                    .and_then(|name| name.to_str())
                    .ok_or_else(|| "The selected asset has no valid filename".to_owned())?;
                let destination = if directory.is_empty() {
                    name.to_owned()
                } else {
                    format!("{directory}/{name}")
                };
                let hwnd_token = hwnd as usize;
                qicut_set_status("Saving asset to QiCut Saved media…".to_owned());
                std::thread::spawn(move || {
                    let result = library.add_file(&source, &destination);
                    qicut_set_status(match result {
                        Ok(entry) => format!("Saved media: {}", entry.relative_path),
                        Err(error) => format!("Could not save media: {error}"),
                    });
                    unsafe { PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0) };
                });
                return Ok(());
            }
            command if command >= ITEM && (command - ITEM) < page.entries.len() as u32 => {
                let entry = &page.entries[(command - ITEM) as usize];
                match qicut_saved_media_entry_action(hwnd, entry)? {
                    0 => continue,
                    2 => {
                        if let Some(destination) = qicut_saved_media_name_dialog::qicut_prompt(
                            hwnd,
                            "Move QiCut Saved item",
                            "Destination path relative to Saved:",
                            &entry.relative_path,
                        )? {
                            let source = entry.relative_path.clone();
                            let kind = entry.kind;
                            let hwnd_token = hwnd as usize;
                            qicut_set_status("Moving QiCut Saved item…".to_owned());
                            std::thread::spawn(move || {
                                let result = match kind {
                                    qicut_media::QiCutSavedMediaEntryKind::File => {
                                        library.move_file(&source, &destination)
                                    }
                                    _ => library.move_folder(&source, &destination),
                                };
                                qicut_set_status(match result {
                                    Ok(item) => format!("Moved Saved item: {}", item.relative_path),
                                    Err(error) => format!("Could not move Saved item: {error}"),
                                });
                                unsafe { PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0) };
                            });
                            return Ok(());
                        }
                        continue;
                    }
                    3 => {
                        let prompt = qicut_wide(&format!(
                            "Delete {} from QiCut Saved?",
                            entry.relative_path
                        ));
                        let title = qicut_wide("QiCut Saved");
                        if unsafe {
                            MessageBoxW(
                                hwnd,
                                prompt.as_ptr(),
                                title.as_ptr(),
                                MB_YESNO | MB_ICONWARNING,
                            )
                        } == IDYES
                        {
                            match entry.kind {
                                qicut_media::QiCutSavedMediaEntryKind::File => {
                                    library.remove_file(&entry.relative_path)
                                }
                                qicut_media::QiCutSavedMediaEntryKind::Folder => {
                                    library.remove_empty_folder(&entry.relative_path)
                                }
                                qicut_media::QiCutSavedMediaEntryKind::Bundle => {
                                    library.remove_bundle(&entry.relative_path)
                                }
                            }
                            .map_err(|error| error.to_string())?;
                            offset = 0;
                        }
                        continue;
                    }
                    _ => {}
                }
                if entry.kind == qicut_media::QiCutSavedMediaEntryKind::Folder {
                    directory = entry.relative_path.clone();
                    search.clear();
                    offset = 0;
                } else if entry.kind == qicut_media::QiCutSavedMediaEntryKind::Bundle {
                    return qicut_editor::qicut_spawn_take_saved_timeline(
                        hwnd,
                        &entry.relative_path,
                    );
                } else {
                    let path = library
                        .resolve_file(&entry.relative_path)
                        .map_err(|error| error.to_string())?;
                    return qicut_editor::qicut_spawn_import(hwnd, path);
                }
            }
            _ => return Err("Windows returned an unknown Saved media command".to_owned()),
        }
    }
}

fn qicut_saved_media_entry_action(
    hwnd: HWND,
    entry: &qicut_media::QiCutSavedMediaEntry,
) -> Result<u32, String> {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the Saved item menu".to_owned());
    }
    let result = (|| {
        for (command, label) in [(1, "Open / import"), (2, "Rename or move…"), (3, "Delete…")] {
            let label = qicut_ui_wide(label);
            if unsafe { AppendMenuW(menu, MF_STRING, command, label.as_ptr()) } == 0 {
                return Err(format!(
                    "Windows could not create the menu for {}",
                    entry.name
                ));
            }
        }
        qicut_track_library_menu(hwnd, menu)
    })();
    unsafe { DestroyMenu(menu) };
    result
}

fn qicut_show_openfilm_group_menu(hwnd: HWND, category: &str) -> Result<(), String> {
    let groups = qicut_list_openfilm_library_categories(Some(category))
        .map_err(|error| error.to_string())?;
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the OpenFilm group menu".to_owned());
    }
    let mut labels = Vec::<Vec<u16>>::with_capacity(groups.len());
    let result = (|| {
        for (index, group) in groups.iter().enumerate() {
            labels.push(qicut_wide(&format!(
                "{} ({})",
                group.group, group.item_count
            )));
            let label = labels
                .last()
                .ok_or_else(|| "OpenFilm group label was not created".to_owned())?;
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    (QICUT_MENU_OPENFILM_GROUP_BASE + index as u32) as usize,
                    label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add an OpenFilm library group".to_owned());
            }
        }
        qicut_track_library_menu(hwnd, menu)
    })();
    unsafe { DestroyMenu(menu) };
    let command = result?;
    if command >= QICUT_MENU_OPENFILM_GROUP_BASE
        && command < QICUT_MENU_OPENFILM_GROUP_BASE + groups.len() as u32
    {
        let index = (command - QICUT_MENU_OPENFILM_GROUP_BASE) as usize;
        let group = groups
            .get(index)
            .ok_or_else(|| "Windows returned an unknown OpenFilm library group".to_owned())?;
        qicut_show_openfilm_group_items_menu(hwnd, category, &group.group, 0)?;
    }
    Ok(())
}

fn qicut_show_openfilm_group_items_menu(
    hwnd: HWND,
    category: &str,
    group: &str,
    mut offset: usize,
) -> Result<(), String> {
    const QICUT_OPENFILM_DESKTOP_PAGE_SIZE: usize = 30;
    loop {
        let page = qicut_browse_openfilm_library(
            category,
            group,
            offset,
            QICUT_OPENFILM_DESKTOP_PAGE_SIZE,
        )
        .map_err(|error| error.to_string())?;
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return Err("Windows could not create the OpenFilm item menu".to_owned());
        }
        let mut labels = Vec::<Vec<u16>>::with_capacity(page.items.len() + 3);
        let result = (|| {
            labels.push(qicut_wide(&format!(
                "{} · {}–{} of {}",
                group,
                if page.total == 0 { 0 } else { offset + 1 },
                offset + page.items.len(),
                page.total
            )));
            if unsafe { AppendMenuW(menu, MF_GRAYED | MF_STRING, 0, labels[0].as_ptr()) } == 0 {
                return Err("Windows could not add the OpenFilm page heading".to_owned());
            }
            if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
                return Err("Windows could not add the OpenFilm page separator".to_owned());
            }
            for (index, item) in page.items.iter().enumerate() {
                qicut_append_openfilm_item_menu_entries(menu, &mut labels, item, index)?;
            }
            if (offset > 0 || offset + page.items.len() < page.total)
                && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            {
                return Err("Windows could not add an OpenFilm paging separator".to_owned());
            }
            if offset > 0 {
                labels.push(qicut_wide("Previous page"));
                let label = labels
                    .last()
                    .ok_or_else(|| "Previous-page label was not created".to_owned())?;
                if unsafe {
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        QICUT_MENU_OPENFILM_PAGE_PREVIOUS as usize,
                        label.as_ptr(),
                    )
                } == 0
                {
                    return Err("Windows could not add the previous-page item".to_owned());
                }
            }
            if offset + page.items.len() < page.total {
                labels.push(qicut_wide("Next page"));
                let label = labels
                    .last()
                    .ok_or_else(|| "Next-page label was not created".to_owned())?;
                if unsafe {
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        QICUT_MENU_OPENFILM_PAGE_NEXT as usize,
                        label.as_ptr(),
                    )
                } == 0
                {
                    return Err("Windows could not add the next-page item".to_owned());
                }
            }
            qicut_track_library_menu(hwnd, menu)
        })();
        unsafe { DestroyMenu(menu) };
        let command = result?;
        if command == QICUT_MENU_OPENFILM_PAGE_NEXT {
            offset = offset.saturating_add(QICUT_OPENFILM_DESKTOP_PAGE_SIZE);
            continue;
        }
        if command == QICUT_MENU_OPENFILM_PAGE_PREVIOUS {
            offset = offset.saturating_sub(QICUT_OPENFILM_DESKTOP_PAGE_SIZE);
            continue;
        }
        if command >= QICUT_MENU_OPENFILM_PREVIEW_BASE
            && command < QICUT_MENU_OPENFILM_PREVIEW_BASE + page.items.len() as u32
        {
            let index = (command - QICUT_MENU_OPENFILM_PREVIEW_BASE) as usize;
            let item = page
                .items
                .get(index)
                .ok_or_else(|| "Windows returned an unknown OpenFilm preview item".to_owned())?;
            qicut_editor::qicut_spawn_openfilm_library_preview(hwnd, item.id.clone())?;
            return Ok(());
        }
        if command >= QICUT_MENU_OPENFILM_BASE
            && command < QICUT_MENU_OPENFILM_BASE + page.items.len() as u32
        {
            let index = (command - QICUT_MENU_OPENFILM_BASE) as usize;
            let item = page
                .items
                .get(index)
                .ok_or_else(|| "Windows returned an unknown OpenFilm item".to_owned())?;
            qicut_editor::qicut_spawn_openfilm_library_asset(hwnd, item.id.clone())?;
        }
        return Ok(());
    }
}

fn qicut_show_combined_library_search_menu(
    hwnd: HWND,
    query: &str,
    local: Option<qicut_media::QiCutLocalMediaIndexSearchResponse>,
    openfilm_items: Vec<qicut_media::QiCutOpenFilmLibrarySearchResult>,
) -> Result<(), String> {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the media search results menu".to_owned());
    }
    let local_items = local
        .as_ref()
        .map_or(&[][..], |page| page.results.as_slice());
    if let Some(page) = local.as_ref() {
        qicut_editor::qicut_publish_local_media_results(hwnd, page.results.clone());
    } else {
        qicut_editor::qicut_clear_local_media_results(hwnd);
    }
    let mut labels = Vec::<Vec<u16>>::with_capacity(local_items.len() + openfilm_items.len() + 12);
    let result = (|| {
        labels.push(qicut_wide(&format!("Media search: {query}")));
        if unsafe { AppendMenuW(menu, MF_GRAYED | MF_STRING, 0, labels[0].as_ptr()) } == 0
            || unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
        {
            return Err("Windows could not add the media search heading".to_owned());
        }
        labels.push(qicut_wide("Record voice-over from microphone…"));
        let record_flags =
            if qicut_editor::qicut_lock_state().is_some_and(|state| state.project.is_some()) {
                MF_STRING
            } else {
                MF_GRAYED | MF_STRING
            };
        if unsafe {
            AppendMenuW(
                menu,
                record_flags,
                QICUT_MENU_RECORD_VOICE_OVER as usize,
                qicut_last_library_menu_label(&labels)?.as_ptr(),
            )
        } == 0
            || unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
        {
            return Err("Windows could not add voice-over recording".to_owned());
        }
        let local_count = local.as_ref().map_or(0, |page| page.total_matches);
        labels.push(qicut_wide(&format!(
            "Local project media · {local_count} matches"
        )));
        if unsafe {
            AppendMenuW(
                menu,
                MF_GRAYED | MF_STRING,
                0,
                qicut_last_library_menu_label(&labels)?.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the local media heading".to_owned());
        }
        if local_items.is_empty() {
            labels.push(qicut_wide(if local.is_some() {
                "No local media matches"
            } else {
                "No local media index yet"
            }));
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_GRAYED | MF_STRING,
                    0,
                    qicut_last_library_menu_label(&labels)?.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add the local media empty state".to_owned());
            }
        }
        for (index, item) in local_items.iter().enumerate() {
            qicut_append_local_media_index_item(menu, &mut labels, item, index)?;
        }
        labels.push(qicut_wide("Browse all local matches…"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_LOCAL_INDEX_BROWSE as usize,
                qicut_last_library_menu_label(&labels)?.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add local media browsing".to_owned());
        }
        labels.push(qicut_wide("Show project assets"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_LOCAL_INDEX_HIDE_GRID as usize,
                qicut_last_library_menu_label(&labels)?.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the project media view".to_owned());
        }
        labels.push(qicut_wide("Index or refresh a local folder…"));
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_LOCAL_INDEX_BUILD as usize,
                qicut_last_library_menu_label(&labels)?.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add local index refresh".to_owned());
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not add the library separator".to_owned());
        }
        labels.push(qicut_wide(&format!(
            "OpenFilm library · {} matches",
            openfilm_items.len()
        )));
        if unsafe {
            AppendMenuW(
                menu,
                MF_GRAYED | MF_STRING,
                0,
                qicut_last_library_menu_label(&labels)?.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the OpenFilm library heading".to_owned());
        }
        if openfilm_items.is_empty() {
            labels.push(qicut_wide("No OpenFilm library matches"));
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_GRAYED | MF_STRING,
                    0,
                    qicut_last_library_menu_label(&labels)?.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not populate the OpenFilm search menu".to_owned());
            }
        }
        for (index, item) in openfilm_items.iter().enumerate() {
            qicut_append_openfilm_item_menu_entries(menu, &mut labels, item, index)?;
        }
        qicut_track_library_menu(hwnd, menu)
    })();
    unsafe { DestroyMenu(menu) };
    let command = result?;
    if command == QICUT_MENU_RECORD_VOICE_OVER {
        return qicut_editor::qicut_spawn_audio_input_device_scan(hwnd);
    }
    if command == QICUT_MENU_LOCAL_INDEX_BUILD {
        if let Some(root) = unsafe { qicut_choose_local_media_directory(hwnd) } {
            qicut_editor::qicut_spawn_local_media_index_build(hwnd, root)?;
        }
        return Ok(());
    }
    if command == QICUT_MENU_LOCAL_INDEX_BROWSE {
        return qicut_show_local_media_results_menu(hwnd, query, 0);
    }
    if command == QICUT_MENU_LOCAL_INDEX_HIDE_GRID {
        qicut_editor::qicut_clear_local_media_results(hwnd);
        return Ok(());
    }
    if command >= QICUT_MENU_LOCAL_INDEX_PREVIEW_BASE
        && command < QICUT_MENU_LOCAL_INDEX_PREVIEW_BASE + local_items.len() as u32
    {
        let index = (command - QICUT_MENU_LOCAL_INDEX_PREVIEW_BASE) as usize;
        let item = local_items
            .get(index)
            .ok_or_else(|| "Windows returned an unknown local media preview result".to_owned())?;
        if item.stale {
            return Err(
                "This indexed file changed or disappeared; rebuild the local media index first."
                    .to_owned(),
            );
        }
        return qicut_editor::qicut_spawn_local_media_preview(
            hwnd,
            item.path.clone(),
            item.file_name.clone(),
            item.kind,
        );
    }
    if command >= QICUT_MENU_LOCAL_INDEX_ITEM_BASE
        && command < QICUT_MENU_LOCAL_INDEX_ITEM_BASE + local_items.len() as u32
    {
        let index = (command - QICUT_MENU_LOCAL_INDEX_ITEM_BASE) as usize;
        let item = local_items
            .get(index)
            .ok_or_else(|| "Windows returned an unknown local media result".to_owned())?;
        if item.stale {
            return Err(
                "This indexed file changed or disappeared; rebuild the local media index first."
                    .to_owned(),
            );
        }
        return qicut_editor::qicut_spawn_import(hwnd, item.path.clone());
    }
    if command >= QICUT_MENU_OPENFILM_PREVIEW_BASE
        && command < QICUT_MENU_OPENFILM_PREVIEW_BASE + openfilm_items.len() as u32
    {
        let index = (command - QICUT_MENU_OPENFILM_PREVIEW_BASE) as usize;
        let item = openfilm_items
            .get(index)
            .ok_or_else(|| "Windows returned an unknown OpenFilm preview item".to_owned())?;
        qicut_editor::qicut_spawn_openfilm_library_preview(hwnd, item.id.clone())?;
        return Ok(());
    }
    if command >= QICUT_MENU_OPENFILM_BASE
        && command < QICUT_MENU_OPENFILM_BASE + openfilm_items.len() as u32
    {
        let index = (command - QICUT_MENU_OPENFILM_BASE) as usize;
        let item = openfilm_items
            .get(index)
            .ok_or_else(|| "Windows returned an unknown OpenFilm search result".to_owned())?;
        qicut_editor::qicut_spawn_openfilm_library_asset(hwnd, item.id.clone())?;
    }
    Ok(())
}

fn qicut_show_local_media_results_menu(
    hwnd: HWND,
    query: &str,
    mut offset: usize,
) -> Result<(), String> {
    loop {
        let page = qicut_editor::qicut_search_local_media_index(
            query,
            offset,
            QICUT_LOCAL_INDEX_PAGE_SIZE,
        )?
        .ok_or_else(|| "Build a local media index from the Library menu first.".to_owned())?;
        qicut_editor::qicut_publish_local_media_results(hwnd, page.results.clone());
        let menu = unsafe { CreatePopupMenu() };
        if menu.is_null() {
            return Err("Windows could not create the local media results menu".to_owned());
        }
        let start = if page.results.is_empty() {
            0
        } else {
            offset + 1
        };
        let end = offset + page.results.len();
        let mut labels = Vec::<Vec<u16>>::with_capacity(page.results.len() * 2 + 6);
        let result = (|| {
            labels.push(qicut_wide(&format!(
                "Local media · {start}–{end} of {}{}",
                page.total_matches,
                if page.refresh_recommended {
                    " · refresh recommended"
                } else {
                    ""
                }
            )));
            if unsafe { AppendMenuW(menu, MF_GRAYED | MF_STRING, 0, labels[0].as_ptr()) } == 0
                || unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            {
                return Err("Windows could not add the local media page heading".to_owned());
            }
            if page.results.is_empty() {
                labels.push(qicut_wide("No local media matches"));
                if unsafe {
                    AppendMenuW(
                        menu,
                        MF_GRAYED | MF_STRING,
                        0,
                        qicut_last_library_menu_label(&labels)?.as_ptr(),
                    )
                } == 0
                {
                    return Err("Windows could not add the empty media result".to_owned());
                }
            }
            for (index, item) in page.results.iter().enumerate() {
                qicut_append_local_media_index_item(menu, &mut labels, item, index)?;
            }
            if (offset > 0 || page.truncated)
                && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
            {
                return Err("Windows could not add the local pagination separator".to_owned());
            }
            if offset > 0 {
                labels.push(qicut_wide("Previous page"));
                if unsafe {
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        QICUT_MENU_LOCAL_INDEX_PREVIOUS as usize,
                        qicut_last_library_menu_label(&labels)?.as_ptr(),
                    )
                } == 0
                {
                    return Err("Windows could not add the previous local media page".to_owned());
                }
            }
            if page.truncated {
                labels.push(qicut_wide("Next page"));
                if unsafe {
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        QICUT_MENU_LOCAL_INDEX_NEXT as usize,
                        qicut_last_library_menu_label(&labels)?.as_ptr(),
                    )
                } == 0
                {
                    return Err("Windows could not add the next local media page".to_owned());
                }
            }
            labels.push(qicut_wide("Rebuild local media index…"));
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_LOCAL_INDEX_BUILD as usize,
                    qicut_last_library_menu_label(&labels)?.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add local media index refresh".to_owned());
            }
            labels.push(qicut_wide("Show project assets"));
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_LOCAL_INDEX_HIDE_GRID as usize,
                    qicut_last_library_menu_label(&labels)?.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add the project media view".to_owned());
            }
            qicut_track_library_menu(hwnd, menu)
        })();
        unsafe { DestroyMenu(menu) };
        let command = result?;
        if command == QICUT_MENU_LOCAL_INDEX_PREVIOUS {
            offset = offset.saturating_sub(QICUT_LOCAL_INDEX_PAGE_SIZE);
            continue;
        }
        if command == QICUT_MENU_LOCAL_INDEX_NEXT {
            offset = offset.saturating_add(page.results.len());
            continue;
        }
        if command == QICUT_MENU_LOCAL_INDEX_BUILD {
            if let Some(root) = unsafe { qicut_choose_local_media_directory(hwnd) } {
                qicut_editor::qicut_spawn_local_media_index_build(hwnd, root)?;
            }
            return Ok(());
        }
        if command == QICUT_MENU_LOCAL_INDEX_HIDE_GRID {
            qicut_editor::qicut_clear_local_media_results(hwnd);
            return Ok(());
        }
        if command >= QICUT_MENU_LOCAL_INDEX_PREVIEW_BASE
            && command < QICUT_MENU_LOCAL_INDEX_PREVIEW_BASE + page.results.len() as u32
        {
            let index = (command - QICUT_MENU_LOCAL_INDEX_PREVIEW_BASE) as usize;
            let item = page.results.get(index).ok_or_else(|| {
                "Windows returned an unknown local media preview result".to_owned()
            })?;
            if item.stale {
                return Err("This indexed file changed or disappeared; rebuild the local media index first.".to_owned());
            }
            return qicut_editor::qicut_spawn_local_media_preview(
                hwnd,
                item.path.clone(),
                item.file_name.clone(),
                item.kind,
            );
        }
        if command >= QICUT_MENU_LOCAL_INDEX_ITEM_BASE
            && command < QICUT_MENU_LOCAL_INDEX_ITEM_BASE + page.results.len() as u32
        {
            let index = (command - QICUT_MENU_LOCAL_INDEX_ITEM_BASE) as usize;
            let item = page
                .results
                .get(index)
                .ok_or_else(|| "Windows returned an unknown local media result".to_owned())?;
            if item.stale {
                return Err("This indexed file changed or disappeared; rebuild the local media index first.".to_owned());
            }
            return qicut_editor::qicut_spawn_import(hwnd, item.path.clone());
        }
        return Ok(());
    }
}

fn qicut_append_local_media_index_item(
    menu: HMENU,
    labels: &mut Vec<Vec<u16>>,
    item: &qicut_media::QiCutLocalMediaIndexSearchResult,
    index: usize,
) -> Result<(), String> {
    let kind = match item.kind {
        qicut_project::QiCutAssetKind::Video => "Video",
        qicut_project::QiCutAssetKind::Audio => "Audio",
        qicut_project::QiCutAssetKind::Image => "Image",
    };
    let relative_path = item.relative_path.to_string_lossy();
    let concise_path = relative_path.chars().take(140).collect::<String>();
    let path_label = if relative_path.chars().count() > 140 {
        format!("{concise_path}…")
    } else {
        concise_path
    };
    let size = if item.size_bytes < 1_048_576 {
        format!("{} KB", item.size_bytes.div_ceil(1024))
    } else {
        format!("{:.1} MB", item.size_bytes as f64 / 1_048_576.0)
    };
    let stale_label = if item.stale { " · STALE" } else { "" };
    labels.push(qicut_wide(&format!(
        "Preview [{kind}] {path_label} · {size}{stale_label}"
    )));
    if unsafe {
        AppendMenuW(
            menu,
            MF_STRING | if item.stale { MF_GRAYED } else { 0 },
            (QICUT_MENU_LOCAL_INDEX_PREVIEW_BASE + index as u32) as usize,
            qicut_last_library_menu_label(labels)?.as_ptr(),
        )
    } == 0
    {
        return Err("Windows could not add a local media preview result".to_owned());
    }
    labels.push(qicut_wide(&format!(
        "Import [{kind}] {path_label} · {size}{stale_label}"
    )));
    if unsafe {
        AppendMenuW(
            menu,
            MF_STRING | if item.stale { MF_GRAYED } else { 0 },
            (QICUT_MENU_LOCAL_INDEX_ITEM_BASE + index as u32) as usize,
            qicut_last_library_menu_label(labels)?.as_ptr(),
        )
    } == 0
    {
        return Err("Windows could not add a local media import result".to_owned());
    }
    Ok(())
}

fn qicut_last_library_menu_label(labels: &[Vec<u16>]) -> Result<&[u16], String> {
    labels
        .last()
        .map(|label| label.as_slice())
        .ok_or_else(|| "Library menu label was not created".to_owned())
}

fn qicut_append_openfilm_item_menu_entries(
    menu: HMENU,
    labels: &mut Vec<Vec<u16>>,
    item: &qicut_media::QiCutOpenFilmLibrarySearchResult,
    index: usize,
) -> Result<(), String> {
    let english = item.names.get("en").map(String::as_str).unwrap_or(&item.id);
    let chinese = item
        .names
        .get("zh-CN")
        .map(String::as_str)
        .unwrap_or(english);
    let name = if chinese == english {
        chinese.to_owned()
    } else {
        format!("{chinese} / {english}")
    };
    let duration = item.duration_us.map_or_else(String::new, |duration| {
        format!(" · {:.1}s", duration as f64 / 1_000_000.0)
    });
    if item.take_path.is_some() || item.preview_path.is_some() {
        labels.push(qicut_wide(&format!("Preview: {name}{duration}")));
        let label = labels
            .last()
            .ok_or_else(|| "OpenFilm preview label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                (QICUT_MENU_OPENFILM_PREVIEW_BASE + index as u32) as usize,
                label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add an OpenFilm preview command".to_owned());
        }
    }
    labels.push(qicut_wide(&format!(
        "Add: {name}{duration} · {}",
        item.license
    )));
    let label = labels
        .last()
        .ok_or_else(|| "OpenFilm add label was not created".to_owned())?;
    let flags = if item.take_supported {
        MF_STRING
    } else {
        MF_GRAYED | MF_STRING
    };
    if unsafe {
        AppendMenuW(
            menu,
            flags,
            (QICUT_MENU_OPENFILM_BASE + index as u32) as usize,
            label.as_ptr(),
        )
    } == 0
    {
        return Err("Windows could not add an OpenFilm catalog item".to_owned());
    }
    Ok(())
}

fn qicut_track_library_menu(hwnd: HWND, menu: HMENU) -> Result<u32, String> {
    let mut point = POINT::default();
    if unsafe { GetCursorPos(&mut point) } == 0 {
        return Err("Windows could not read the library menu position".to_owned());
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
}

const QICUT_MEDIA_CONTEXT_INSPECT_INFO: i32 = 4_559;
const QICUT_MEDIA_CONTEXT_EDIT_METADATA: i32 = 4_560;
const QICUT_MEDIA_CONTEXT_MANAGE_LOCATIONS: i32 = 4_561;
const QICUT_MEDIA_FOLDER_MENU_ROOT: u32 = 29_999;
const QICUT_MEDIA_FOLDER_MENU_NAV_BASE: u32 = 30_000;
const QICUT_MEDIA_FOLDER_MENU_CREATE: u32 = 34_100;
const QICUT_MEDIA_FOLDER_MENU_RENAME: u32 = 34_101;
const QICUT_MEDIA_FOLDER_MENU_DELETE: u32 = 34_102;
const QICUT_MEDIA_FOLDER_MENU_MOVE_ROOT: u32 = 40_999;
const QICUT_MEDIA_FOLDER_MENU_MOVE_BASE: u32 = 41_000;
const QICUT_MEDIA_FOLDER_MENU_REPARENT_ROOT: u32 = 45_999;
const QICUT_MEDIA_FOLDER_MENU_REPARENT_BASE: u32 = 46_000;

fn qicut_media_folder_menu_label(path: &str) -> String {
    let mut characters = path.chars();
    let mut label = characters.by_ref().take(75).collect::<String>();
    if characters.next().is_some() {
        label.push('…');
    }
    label
}

unsafe fn qicut_open_media_folder_menu(hwnd: HWND, client_x: i32, client_y: i32) -> bool {
    let folders = qicut_editor::qicut_media_folder_menu_entries();
    let current = qicut_editor::qicut_media_folder_current_snapshot();
    let reparent_destinations = qicut_editor::qicut_media_folder_move_destinations();
    let selected_asset_count = qicut_editor::qicut_selected_media_asset_ids().len();
    let menu = unsafe { CreatePopupMenu() };
    let navigation = unsafe { CreatePopupMenu() };
    if menu.is_null() || navigation.is_null() {
        if !menu.is_null() {
            unsafe { DestroyMenu(menu) };
        }
        if !navigation.is_null() {
            unsafe { DestroyMenu(navigation) };
        }
        qicut_set_status("Windows could not open the project folder menu".to_owned());
        return true;
    }

    let root_flags = MF_STRING | if current.is_none() { MF_CHECKED } else { 0 };
    unsafe {
        AppendMenuW(
            navigation,
            root_flags,
            QICUT_MEDIA_FOLDER_MENU_ROOT as usize,
            qicut_wide("Project bin").as_ptr(),
        );
    }
    for (index, (folder_id, path)) in folders.iter().enumerate() {
        let checked = current
            .as_ref()
            .is_some_and(|(current_id, _, _)| current_id == folder_id);
        let label = qicut_wide(&qicut_media_folder_menu_label(path));
        unsafe {
            AppendMenuW(
                navigation,
                MF_STRING | if checked { MF_CHECKED } else { 0 },
                (QICUT_MEDIA_FOLDER_MENU_NAV_BASE + index as u32) as usize,
                label.as_ptr(),
            );
        }
    }
    if folders.is_empty() {
        unsafe {
            AppendMenuW(
                navigation,
                MF_STRING | MF_GRAYED,
                0,
                qicut_wide("No project folders yet").as_ptr(),
            );
        }
    }
    unsafe {
        AppendMenuW(
            menu,
            MF_POPUP | MF_STRING,
            navigation as usize,
            qicut_wide("Open folder").as_ptr(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(
            menu,
            MF_STRING,
            QICUT_MEDIA_FOLDER_MENU_CREATE as usize,
            qicut_wide("New folder…").as_ptr(),
        );
        if current.is_some() {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MEDIA_FOLDER_MENU_RENAME as usize,
                qicut_wide("Rename current folder…").as_ptr(),
            );
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MEDIA_FOLDER_MENU_DELETE as usize,
                qicut_wide("Delete current folder").as_ptr(),
            );
        }
    }

    if let Some((_, _, current_parent_id)) = current.as_ref() {
        let reparent_menu = unsafe { CreatePopupMenu() };
        if !reparent_menu.is_null() {
            let root_flags = MF_STRING
                | if current_parent_id.is_none() {
                    MF_CHECKED
                } else {
                    0
                };
            unsafe {
                AppendMenuW(
                    reparent_menu,
                    root_flags,
                    QICUT_MEDIA_FOLDER_MENU_REPARENT_ROOT as usize,
                    qicut_wide("Project bin").as_ptr(),
                );
            }
            for (index, (folder_id, path)) in reparent_destinations.iter().enumerate() {
                let flags = MF_STRING
                    | if current_parent_id.as_ref() == Some(folder_id) {
                        MF_CHECKED
                    } else {
                        0
                    };
                let label = qicut_wide(&qicut_media_folder_menu_label(path));
                unsafe {
                    AppendMenuW(
                        reparent_menu,
                        flags,
                        (QICUT_MEDIA_FOLDER_MENU_REPARENT_BASE + index as u32) as usize,
                        label.as_ptr(),
                    );
                }
            }
            unsafe {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                AppendMenuW(
                    menu,
                    MF_POPUP | MF_STRING,
                    reparent_menu as usize,
                    qicut_wide("Move current folder to").as_ptr(),
                );
            }
        }
    }

    if selected_asset_count > 0 {
        let move_menu = unsafe { CreatePopupMenu() };
        if !move_menu.is_null() {
            unsafe {
                AppendMenuW(
                    move_menu,
                    MF_STRING,
                    QICUT_MEDIA_FOLDER_MENU_MOVE_ROOT as usize,
                    qicut_wide("Project bin").as_ptr(),
                );
            }
            for (index, (_, path)) in folders.iter().enumerate() {
                let label = qicut_wide(&qicut_media_folder_menu_label(path));
                unsafe {
                    AppendMenuW(
                        move_menu,
                        MF_STRING,
                        (QICUT_MEDIA_FOLDER_MENU_MOVE_BASE + index as u32) as usize,
                        label.as_ptr(),
                    );
                }
            }
            unsafe {
                AppendMenuW(menu, MF_SEPARATOR, 0, null());
                AppendMenuW(
                    menu,
                    MF_POPUP | MF_STRING,
                    move_menu as usize,
                    qicut_wide(&format!("Move {selected_asset_count} selected to")).as_ptr(),
                );
            }
        }
    }

    let mut screen_point = POINT {
        x: client_x,
        y: client_y,
    };
    unsafe { ClientToScreen(hwnd, &mut screen_point) };
    let selection = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            screen_point.x,
            screen_point.y,
            0,
            hwnd,
            null(),
        ) as u32
    };
    unsafe { DestroyMenu(menu) };

    if selection == QICUT_MEDIA_FOLDER_MENU_ROOT {
        if let Err(error) = qicut_editor::qicut_set_media_folder(None) {
            qicut_set_status(error);
        }
    } else if let Some(index) = selection
        .checked_sub(QICUT_MEDIA_FOLDER_MENU_NAV_BASE)
        .and_then(|index| folders.get(index as usize))
    {
        if let Err(error) = qicut_editor::qicut_set_media_folder(Some(index.0.clone())) {
            qicut_set_status(error);
        }
    } else if selection == QICUT_MEDIA_FOLDER_MENU_CREATE {
        match qicut_saved_media_name_dialog::qicut_prompt(
            hwnd,
            "QiCut — New Media Folder",
            "Folder name",
            "",
        ) {
            Ok(Some(name)) if !name.is_empty() => {
                if let Err(error) = qicut_editor::qicut_create_media_folder(name) {
                    qicut_set_status(format!("Could not create folder: {error}"));
                }
            }
            Ok(_) => {}
            Err(error) => qicut_set_status(format!("Could not create folder: {error}")),
        }
    } else if selection == QICUT_MEDIA_FOLDER_MENU_RENAME {
        if let Some((_, current_name, _)) = current {
            match qicut_saved_media_name_dialog::qicut_prompt(
                hwnd,
                "QiCut — Rename Media Folder",
                "Folder name",
                &current_name,
            ) {
                Ok(Some(name)) if !name.is_empty() => {
                    if let Err(error) = qicut_editor::qicut_rename_current_media_folder(name) {
                        qicut_set_status(format!("Could not rename folder: {error}"));
                    }
                }
                Ok(_) => {}
                Err(error) => qicut_set_status(format!("Could not rename folder: {error}")),
            }
        }
    } else if selection == QICUT_MEDIA_FOLDER_MENU_DELETE {
        if let Err(error) = qicut_editor::qicut_delete_current_media_folder() {
            qicut_set_status(format!("Could not delete folder: {error}"));
        }
    } else if selection == QICUT_MEDIA_FOLDER_MENU_REPARENT_ROOT {
        if let Err(error) = qicut_editor::qicut_move_current_media_folder(None) {
            qicut_set_status(format!("Could not move folder: {error}"));
        }
    } else if let Some(index) = selection
        .checked_sub(QICUT_MEDIA_FOLDER_MENU_REPARENT_BASE)
        .and_then(|index| reparent_destinations.get(index as usize))
        && let Err(error) = qicut_editor::qicut_move_current_media_folder(Some(index.0.clone()))
    {
        qicut_set_status(format!("Could not move folder: {error}"));
    } else if selection == QICUT_MEDIA_FOLDER_MENU_MOVE_ROOT {
        if let Err(error) = qicut_editor::qicut_move_selected_media_to_folder(None) {
            qicut_set_status(format!("Could not move media: {error}"));
        }
    } else if let Some(index) = selection
        .checked_sub(QICUT_MEDIA_FOLDER_MENU_MOVE_BASE)
        .and_then(|index| folders.get(index as usize))
        && let Err(error) = qicut_editor::qicut_move_selected_media_to_folder(Some(index.0.clone()))
    {
        qicut_set_status(format!("Could not move media: {error}"));
    }
    true
}

unsafe fn qicut_handle_media_context_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let (canvas_open, local_grid_active, preview_card_visible) = qicut_editor::qicut_lock_state()
        .map(|state| {
            (
                state.canvas_panel_open,
                state.local_media_grid_active,
                state.library_preview_title.is_some(),
            )
        })
        .unwrap_or_default();
    let media_list_top = qicut_media_list_top(preview_card_visible);
    let list_bottom = if canvas_open {
        client.bottom - QICUT_MEDIA_BOTTOM_RESERVE
    } else {
        timeline_top - QICUT_MEDIA_BOTTOM_RESERVE
    };
    if !local_grid_active
        && (media_list_top - 23..media_list_top).contains(&y)
        && (8..qicut_media_panel_width() - 96).contains(&x)
    {
        return unsafe { qicut_open_media_folder_menu(hwnd, x, y) };
    }
    if local_grid_active
        || !(8..qicut_media_panel_width() - 8).contains(&x)
        || !(media_list_top..list_bottom).contains(&y)
    {
        return false;
    }
    let row = ((y - media_list_top) / qicut_media_row_height()) as usize;
    let visible_rows = ((list_bottom - media_list_top).max(0) / qicut_media_row_height()) as usize;
    if row >= visible_rows {
        return false;
    }
    let scroll = qicut_editor::qicut_lock_state().map_or(0, |state| state.media_asset_scroll);
    let column = usize::from(x >= qicut_media_grid_column_divider(qicut_media_panel_width()));
    let slot = scroll.saturating_add(row * QICUT_MEDIA_GRID_COLUMNS + column);
    let folders = qicut_editor::qicut_visible_media_bin_folders();
    if let Some((folder_id, _, _)) = folders.get(slot) {
        if let Err(error) = qicut_editor::qicut_set_media_folder(Some(folder_id.clone())) {
            qicut_set_status(format!("Could not open folder: {error}"));
        }
        return unsafe { qicut_open_media_folder_menu(hwnd, x, y) };
    }
    let Some(asset) = qicut_editor::qicut_visible_media_assets()
        .into_iter()
        .nth(slot.saturating_sub(folders.len()))
    else {
        return false;
    };
    if !qicut_editor::qicut_selected_media_asset_ids().contains(&asset.id) {
        qicut_editor::qicut_select_media_asset(asset.id, false, false);
    }
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        qicut_set_status("Windows could not open the media context menu".to_owned());
        return true;
    }
    let inspect_label = qicut_wide("Inspect Technical Details...");
    let metadata_label = qicut_wide("Edit Asset Metadata...");
    let locations_label = qicut_wide("Manage Authorized Media Folders...");
    unsafe {
        for (id, label) in [
            (QICUT_CONTROL_MEDIA_PLACE, "Place at playhead"),
            (QICUT_CONTROL_MEDIA_LINK, "Link external media"),
            (QICUT_CONTROL_MEDIA_PROXY, "Generate preview proxy"),
            (QICUT_CONTROL_MEDIA_RELINK, "Relink media"),
            (QICUT_CONTROL_MEDIA_RELINK_LINK, "Relink as external link"),
            (QICUT_CONTROL_MEDIA_REMOVE, "Remove asset"),
        ] {
            AppendMenuW(
                menu,
                MF_STRING,
                usize::from(id),
                qicut_ui_wide(label).as_ptr(),
            );
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(
            menu,
            MF_STRING,
            QICUT_MEDIA_CONTEXT_INSPECT_INFO as usize,
            inspect_label.as_ptr(),
        );
        AppendMenuW(
            menu,
            MF_STRING,
            QICUT_MEDIA_CONTEXT_EDIT_METADATA as usize,
            metadata_label.as_ptr(),
        );
        AppendMenuW(
            menu,
            MF_STRING,
            QICUT_MEDIA_CONTEXT_MANAGE_LOCATIONS as usize,
            locations_label.as_ptr(),
        );
    }
    let mut screen_point = POINT { x, y };
    unsafe { ClientToScreen(hwnd, &mut screen_point) };
    let selected = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            screen_point.x,
            screen_point.y,
            0,
            hwnd,
            null(),
        )
    };
    unsafe { DestroyMenu(menu) };
    if [
        QICUT_CONTROL_MEDIA_PLACE,
        QICUT_CONTROL_MEDIA_LINK,
        QICUT_CONTROL_MEDIA_PROXY,
        QICUT_CONTROL_MEDIA_RELINK,
        QICUT_CONTROL_MEDIA_RELINK_LINK,
        QICUT_CONTROL_MEDIA_REMOVE,
    ]
    .contains(&(selected as u16))
    {
        unsafe { qicut_handle_command(hwnd, selected as u16) };
        return true;
    }
    if selected == QICUT_MEDIA_CONTEXT_INSPECT_INFO
        && let Err(error) = qicut_asset_media_info_dialog::qicut_open(hwnd)
    {
        qicut_set_status(format!("Could not inspect asset details: {error}"));
    } else if selected == QICUT_MEDIA_CONTEXT_EDIT_METADATA
        && let Err(error) = qicut_asset_metadata_dialog::qicut_open(hwnd)
    {
        qicut_set_status(format!("Could not edit asset metadata: {error}"));
    } else if selected == QICUT_MEDIA_CONTEXT_MANAGE_LOCATIONS
        && let Err(error) = qicut_media_location_manager::qicut_open(hwnd)
    {
        qicut_set_status(format!("Could not manage authorized folders: {error}"));
    }
    true
}

unsafe fn qicut_handle_library_tabs(hwnd: HWND, lparam: LPARAM) -> bool {
    if qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open) {
        return false;
    }
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let index = qicut_workspace_layout::qicut_library_tab_at(qicut_media_panel_width(), x, y);
    if let Some(index) = index {
        if qicut_editor::qicut_lock_state().is_some_and(|state| state.library_tab == index) {
            return true;
        }
        qicut_editor::qicut_set_library_tab(index);
        unsafe {
            SetFocus(hwnd);
            QICUT_MEDIA_SEARCH_PLACEHOLDER.store(true, Ordering::Relaxed);
            SetWindowTextW(
                GetDlgItem(hwnd, i32::from(QICUT_CONTROL_MEDIA_SEARCH)),
                qicut_wide(qicut_library_search_placeholder(index)).as_ptr(),
            );
            qicut_layout_media_controls(hwnd);
            InvalidateRect(hwnd, null(), 0);
        }
        return true;
    }
    let tab = qicut_editor::qicut_lock_state().map_or(0, |state| state.library_tab);
    if tab == 1 && unsafe { qicut_handle_effect_library_card(hwnd, x, y) } {
        return true;
    }
    if tab == 2 && unsafe { qicut_handle_transition_library_card(hwnd, x, y) } {
        return true;
    }
    if tab == 4 && unsafe { qicut_handle_audio_library_card(hwnd, x, y) } {
        return true;
    }
    if tab == 4
        && (132..164).contains(&y)
        && ((qicut_media_panel_width() - 158..qicut_media_panel_width() - 82).contains(&x)
            || (qicut_media_panel_width() - 76..qicut_media_panel_width() - 12).contains(&x))
    {
        let (recording_active, operation_pending) =
            qicut_editor::qicut_lock_state().map_or((false, false), |state| {
                (
                    state.audio_recording.is_some(),
                    state.audio_recording_starting
                        || state.audio_recording_stopping
                        || state.audio_input_scan_pending,
                )
            });
        let primary_button =
            (qicut_media_panel_width() - 158..qicut_media_panel_width() - 82).contains(&x);
        let result = if recording_active {
            if primary_button {
                let result = qicut_editor::qicut_stop_voice_over_recording(hwnd);
                if result.is_ok() {
                    unsafe { KillTimer(hwnd, QICUT_AUDIO_RECORDING_TIMER) };
                }
                result
            } else {
                unsafe { KillTimer(hwnd, QICUT_AUDIO_RECORDING_TIMER) };
                qicut_editor::qicut_discard_voice_over_recording()
            }
        } else if operation_pending {
            Ok(())
        } else if primary_button {
            if let Some(sound_id) = qicut_editor::qicut_previewed_builtin_sound_id() {
                qicut_editor::qicut_stop_library_preview();
                qicut_editor::qicut_spawn_builtin_sound(hwnd, sound_id)
            } else {
                qicut_editor::qicut_spawn_audio_input_device_scan(hwnd)
            }
        } else {
            qicut_show_sound_library_menu(hwnd)
        };
        if let Err(error) = result {
            qicut_set_status(format!("Audio action failed: {error}"));
        }
        unsafe {
            qicut_layout_timeline_dependent_controls(hwnd);
            InvalidateRect(hwnd, null(), 0);
        }
        return true;
    }
    if tab == 3 && unsafe { qicut_handle_title_library_card(hwnd, x, y) } {
        return true;
    }
    if matches!(tab, 1 | 2)
        && (12..qicut_media_panel_width() - 12).contains(&x)
        && (132..164).contains(&y)
    {
        let result = match tab {
            1 => qicut_show_library_effects(hwnd),
            2 => qicut_show_transition_menu(hwnd),
            _ => unreachable!(),
        };
        if let Err(error) = result {
            qicut_set_status(format!("Library action failed: {error}"));
        }
        unsafe {
            qicut_layout_timeline_dependent_controls(hwnd);
            InvalidateRect(hwnd, null(), 0);
        }
        return true;
    }
    if tab != 3 || !(12..qicut_media_panel_width() - 12).contains(&x) || !(132..164).contains(&y) {
        return false;
    }
    let index = tab;
    let result = match index {
        3 => qicut_add_title_at_playhead(hwnd),
        _ => unreachable!(),
    };
    if let Err(error) = result {
        qicut_set_status(format!("Library action failed: {error}"));
    }
    unsafe {
        qicut_layout_timeline_dependent_controls(hwnd);
        InvalidateRect(hwnd, null(), 0);
    }
    true
}

fn qicut_show_audio_input_device_menu(
    hwnd: HWND,
    devices: Vec<QiCutAudioInputDevice>,
) -> Result<(), String> {
    if devices.is_empty() {
        return Err("Windows did not report any microphone inputs".to_owned());
    }
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the microphone input menu".to_owned());
    }
    let mut labels = Vec::<Vec<u16>>::with_capacity(devices.len() + 1);
    labels.push(qicut_wide("Record voice-over from microphone"));
    let result = (|| {
        if unsafe { AppendMenuW(menu, MF_GRAYED | MF_STRING, 0, labels[0].as_ptr()) } == 0
            || unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0
        {
            return Err("Windows could not add the microphone menu heading".to_owned());
        }
        for (index, device) in devices.iter().enumerate() {
            labels.push(qicut_wide(&device.name));
            let command = QICUT_MENU_AUDIO_INPUT_DEVICE_BASE + index as u32;
            let Some(label) = labels.last() else {
                return Err("The microphone menu item could not be prepared".to_owned());
            };
            if unsafe { AppendMenuW(menu, MF_STRING, command as usize, label.as_ptr()) } == 0 {
                return Err("Windows could not add a microphone input".to_owned());
            }
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not locate the pointer for the microphone menu".to_owned());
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
            )
        })
    })();
    unsafe { DestroyMenu(menu) };
    let command = result?;
    let Some(index) = command
        .checked_sub(QICUT_MENU_AUDIO_INPUT_DEVICE_BASE as i32)
        .and_then(|index| usize::try_from(index).ok())
        .filter(|index| *index < devices.len())
    else {
        return Ok(());
    };
    qicut_editor::qicut_start_voice_over_recording(hwnd, devices[index].name.clone())
}

unsafe fn qicut_handle_transition_library_card(hwnd: HWND, x: i32, y: i32) -> bool {
    if !(12..qicut_media_panel_width() - 12).contains(&x) {
        return false;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let (canvas_open, scroll_rows, query) = qicut_editor::qicut_lock_state()
        .map(|state| {
            (
                state.canvas_panel_open,
                state.library_transition_scroll_rows,
                state.library_catalog_search.clone(),
            )
        })
        .unwrap_or_default();
    let content_bottom = if canvas_open {
        client.bottom
    } else {
        qicut_timeline::qicut_timeline_top(client.bottom)
    } - QICUT_MEDIA_BOTTOM_RESERVE;
    let row_height = qicut_workspace_layout::QICUT_LIBRARY_CARD_HEIGHT
        + qicut_workspace_layout::QICUT_LIBRARY_CARD_GAP;
    let visible_rows = ((content_bottom - qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP).max(0)
        / row_height) as usize;
    if !(qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP..content_bottom).contains(&y) {
        return false;
    }
    let first = scroll_rows * qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS;
    let presets = qicut_editor::qicut_library_transitions(&query);
    for slot in 0..visible_rows * qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS {
        let bounds =
            qicut_workspace_layout::qicut_library_card_bounds(qicut_media_panel_width(), slot);
        if (bounds.left..bounds.right).contains(&x)
            && (bounds.top..bounds.bottom).contains(&y)
            && let Some(preset) = presets.get(first + slot).copied()
        {
            match qicut_editor::qicut_apply_selected_transition(
                QiCutTimelineTransitionKind::Move,
                Some(preset),
            ) {
                Ok(()) => qicut_set_status(format!("Applied {} transition", preset.label())),
                Err(error) => qicut_set_status(format!("Could not apply transition: {error}")),
            }
            unsafe {
                qicut_layout_timeline_dependent_controls(hwnd);
                InvalidateRect(hwnd, null(), 0);
            }
            return true;
        }
    }
    false
}

fn qicut_set_library_tab_hover(index: Option<usize>) -> bool {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if state.library_tab_hover == index {
        return false;
    }
    state.library_tab_hover = index;
    true
}

fn qicut_library_tab_hover_at(x: i32, y: i32) -> Option<usize> {
    qicut_editor::qicut_lock_state().and_then(|state| {
        if state.project.is_some() && !state.canvas_panel_open {
            qicut_workspace_layout::qicut_library_tab_at(qicut_media_panel_width(), x, y)
        } else {
            None
        }
    })
}

unsafe fn qicut_handle_effect_library_card(hwnd: HWND, x: i32, y: i32) -> bool {
    if !(12..qicut_media_panel_width() - 12).contains(&x) {
        return false;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let (canvas_open, scroll_rows, query) = qicut_editor::qicut_lock_state()
        .map(|state| {
            (
                state.canvas_panel_open,
                state.library_effect_scroll_rows,
                state.library_catalog_search.clone(),
            )
        })
        .unwrap_or_default();
    let content_bottom = if canvas_open {
        client.bottom
    } else {
        qicut_timeline::qicut_timeline_top(client.bottom)
    } - QICUT_MEDIA_BOTTOM_RESERVE;
    let card_height =
        qicut_workspace_layout::qicut_page_template_card_height(qicut_media_panel_width());
    let row_height = card_height + qicut_workspace_layout::QICUT_LIBRARY_CARD_GAP;
    let visible_rows = ((content_bottom - qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP).max(0)
        / row_height) as usize;
    if !(qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP..content_bottom).contains(&y) {
        return false;
    }
    let first = scroll_rows * qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS;
    let templates = match qicut_editor::qicut_library_effects(&query) {
        Ok(templates) => templates,
        Err(error) => {
            qicut_set_status(format!("Could not load effect templates: {error}"));
            return true;
        }
    };
    for slot in 0..visible_rows * qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS {
        let bounds = qicut_workspace_layout::qicut_page_template_card_bounds(
            qicut_media_panel_width(),
            slot,
        );
        if (bounds.left..bounds.right).contains(&x)
            && (bounds.top..bounds.bottom).contains(&y)
            && let Some(template) = templates.get(first + slot)
        {
            match qicut_editor::qicut_spawn_openfilm_effect_apply(hwnd, template.id.clone()) {
                Ok(()) => qicut_set_status(format!("Adding effect: {}…", template.name)),
                Err(error) => qicut_set_status(format!("Could not add effect: {error}")),
            }
            unsafe {
                qicut_layout_timeline_dependent_controls(hwnd);
                InvalidateRect(hwnd, null(), 0);
            }
            return true;
        }
    }
    false
}

unsafe fn qicut_handle_audio_library_card(hwnd: HWND, x: i32, y: i32) -> bool {
    if !(12..qicut_media_panel_width() - 12).contains(&x) {
        return false;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let (canvas_open, preview_visible, recording_active, scroll_rows, query) =
        qicut_editor::qicut_lock_state()
            .map(|state| {
                (
                    state.canvas_panel_open,
                    state.library_preview_title.is_some() && state.library_preview_is_audio,
                    state.audio_recording.is_some(),
                    state.library_audio_scroll_rows,
                    state.library_catalog_search.clone(),
                )
            })
            .unwrap_or_default();
    let content_bottom = if canvas_open {
        client.bottom
    } else {
        qicut_timeline::qicut_timeline_top(client.bottom)
    } - QICUT_MEDIA_BOTTOM_RESERVE;
    let row_height = qicut_workspace_layout::QICUT_LIBRARY_CARD_HEIGHT
        + qicut_workspace_layout::QICUT_LIBRARY_CARD_GAP;
    let card_top =
        qicut_workspace_layout::qicut_audio_library_card_top(preview_visible, recording_active);
    let visible_rows = ((content_bottom - card_top).max(0) / row_height) as usize;
    if !(card_top..content_bottom).contains(&y) {
        return false;
    }
    if recording_active {
        return true;
    }
    let first = scroll_rows * qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS;
    let sounds = qicut_editor::qicut_library_sounds(&query);
    for slot in 0..visible_rows * qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS {
        let bounds = qicut_workspace_layout::qicut_library_card_bounds_at(
            qicut_media_panel_width(),
            slot,
            card_top,
        );
        if (bounds.left..bounds.right).contains(&x)
            && (bounds.top..bounds.bottom).contains(&y)
            && let Some(sound) = sounds.get(first + slot)
        {
            let title = sound.title.to_owned();
            match qicut_editor::qicut_spawn_builtin_sound_preview(hwnd, sound.id.to_owned()) {
                Ok(()) => qicut_set_status(format!("Previewing CC0 sound: {title}")),
                Err(error) => qicut_set_status(format!("Could not preview sound: {error}")),
            }
            unsafe {
                qicut_layout_timeline_dependent_controls(hwnd);
                InvalidateRect(hwnd, null(), 0);
            }
            return true;
        }
    }
    false
}

unsafe fn qicut_handle_title_library_card(hwnd: HWND, x: i32, y: i32) -> bool {
    if !(12..qicut_media_panel_width() - 12).contains(&x) {
        return false;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let (canvas_open, scroll_rows, query) = qicut_editor::qicut_lock_state()
        .map(|state| {
            (
                state.canvas_panel_open,
                state.library_title_scroll_rows,
                state.library_catalog_search.clone(),
            )
        })
        .unwrap_or_default();
    let content_bottom = if canvas_open {
        client.bottom
    } else {
        qicut_timeline::qicut_timeline_top(client.bottom)
    } - QICUT_MEDIA_BOTTOM_RESERVE;
    let card_height =
        qicut_workspace_layout::qicut_page_template_card_height(qicut_media_panel_width());
    let row_height = card_height + qicut_workspace_layout::QICUT_LIBRARY_CARD_GAP;
    let visible_rows = ((content_bottom - qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP).max(0)
        / row_height) as usize;
    if !(qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP..content_bottom).contains(&y) {
        return false;
    }
    let first = scroll_rows * qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS;
    let templates = match qicut_openfilm::qicut_openfilm_search_title_templates(&query) {
        Ok(templates) => templates,
        Err(error) => {
            qicut_set_status(format!("Could not load title templates: {error}"));
            return true;
        }
    };
    for slot in 0..visible_rows * qicut_workspace_layout::QICUT_LIBRARY_CARD_COLUMNS {
        let bounds = qicut_workspace_layout::qicut_page_template_card_bounds(
            qicut_media_panel_width(),
            slot,
        );
        if (bounds.left..bounds.right).contains(&x)
            && (bounds.top..bounds.bottom).contains(&y)
            && let Some(template) = templates.get(first + slot)
        {
            match qicut_editor::qicut_spawn_openfilm_title_apply(hwnd, template.id.clone()) {
                Ok(()) => qicut_set_status(format!("Adding title: {}…", template.name)),
                Err(error) => qicut_set_status(format!("Could not add title: {error}")),
            }
            unsafe {
                qicut_layout_timeline_dependent_controls(hwnd);
                InvalidateRect(hwnd, null(), 0);
            }
            return true;
        }
    }
    false
}

fn qicut_add_title_at_playhead(hwnd: HWND) -> Result<(), String> {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the title preset menu".to_owned());
    }
    for (index, (_, name, description)) in qicut_editor::QICUT_TITLE_PRESETS.iter().enumerate() {
        let label = qicut_wide(&format!("{name} — {description}"));
        unsafe {
            AppendMenuW(menu, MF_STRING, index + 1, label.as_ptr());
        }
    }
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) };
    let selection = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        )
    };
    unsafe { DestroyMenu(menu) };
    let Some((preset, _, _)) = selection
        .checked_sub(1)
        .and_then(|index| qicut_editor::QICUT_TITLE_PRESETS.get(index as usize))
    else {
        return Ok(());
    };
    qicut_add_title_preset_at_playhead(hwnd, *preset)
}

fn qicut_add_title_preset_at_playhead(
    hwnd: HWND,
    preset: Option<qicut_project::QiCutTextPreset>,
) -> Result<(), String> {
    qicut_editor::qicut_create_title_composition_at_playhead()
        .and_then(|()| qicut_editor::qicut_add_selected_title_layer(preset))
        .and_then(|()| unsafe { qicut_composition_workspace::qicut_open_text_editor(hwnd) })
}

fn qicut_show_library_effects(hwnd: HWND) -> Result<(), String> {
    let filters = qicut_media::qicut_openfilm_filter_catalog();
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the effects menu".to_owned());
    }
    for (index, filter) in filters.iter().enumerate() {
        let label = filter
            .names
            .get("en")
            .or_else(|| filter.names.values().next())
            .unwrap_or(&filter.id);
        unsafe {
            AppendMenuW(menu, MF_STRING, index + 1, qicut_ui_wide(label).as_ptr());
        }
    }
    let mut point = POINT::default();
    unsafe {
        GetCursorPos(&mut point);
    }
    let selection = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        )
    };
    unsafe {
        DestroyMenu(menu);
    }
    if let Some(filter) = selection
        .checked_sub(1)
        .and_then(|index| filters.get(index as usize))
    {
        let effect = qicut_media::qicut_openfilm_filter_effect(&filter.id, 1.0)
            .map_err(|error| error.to_string())?;
        qicut_editor::qicut_add_selected_clip_effect(effect)?;
        qicut_editor::qicut_set_inspector_mode(qicut_editor::QiCutDesktopInspectorMode::Effects);
    }
    Ok(())
}

fn qicut_media_folder_card_id_at(hwnd: HWND, x: i32, y: i32) -> Option<String> {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let (canvas_open, local_grid_active, preview_card_visible, scroll) =
        qicut_editor::qicut_lock_state().map(|state| {
            (
                state.canvas_panel_open,
                state.local_media_grid_active,
                state.library_preview_title.is_some(),
                state.media_asset_scroll,
            )
        })?;
    if local_grid_active || !(8..qicut_media_panel_width() - 8).contains(&x) {
        return None;
    }
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let media_list_top = qicut_media_list_top(preview_card_visible);
    let list_bottom = if canvas_open {
        client.bottom - QICUT_MEDIA_BOTTOM_RESERVE
    } else {
        timeline_top - QICUT_MEDIA_BOTTOM_RESERVE
    };
    if !(media_list_top..list_bottom).contains(&y) {
        return None;
    }
    let row = ((y - media_list_top) / qicut_media_row_height()) as usize;
    let visible_rows = ((list_bottom - media_list_top).max(0) / qicut_media_row_height()) as usize;
    if row >= visible_rows {
        return None;
    }
    let column = usize::from(x >= qicut_media_grid_column_divider(qicut_media_panel_width()));
    let slot = scroll.saturating_add(row * QICUT_MEDIA_GRID_COLUMNS + column);
    qicut_editor::qicut_visible_media_bin_folders()
        .get(slot)
        .map(|(folder_id, _, _)| folder_id.clone())
}

unsafe fn qicut_handle_media_click(hwnd: HWND, lparam: LPARAM) -> bool {
    if qicut_editor::qicut_lock_state()
        .is_some_and(|state| state.library_tab != 0 && !state.canvas_panel_open)
    {
        return false;
    }
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let (canvas_open, local_grid_active, preview_card_visible) = qicut_editor::qicut_lock_state()
        .map(|state| {
            (
                state.canvas_panel_open,
                state.local_media_grid_active,
                state.library_preview_title.is_some(),
            )
        })
        .unwrap_or_default();
    let media_list_top = qicut_media_list_top(preview_card_visible);
    let list_bottom = if canvas_open {
        client.bottom - QICUT_MEDIA_BOTTOM_RESERVE
    } else {
        timeline_top - QICUT_MEDIA_BOTTOM_RESERVE
    };
    if !local_grid_active
        && (media_list_top - 23..media_list_top).contains(&y)
        && (8..qicut_media_panel_width() - 96).contains(&x)
    {
        return unsafe { qicut_open_media_folder_menu(hwnd, x, y) };
    }
    if !(8..qicut_media_panel_width() - 8).contains(&x)
        || !(media_list_top..list_bottom).contains(&y)
    {
        return false;
    }
    if local_grid_active {
        if let Some(item) = unsafe { qicut_local_media_grid_item_at(hwnd, lparam) } {
            if item.stale {
                qicut_set_status(
                    "This indexed file changed or disappeared; rebuild the local media index first."
                        .to_owned(),
                );
            } else if let Err(error) = qicut_editor::qicut_spawn_local_media_preview(
                hwnd,
                item.path,
                item.file_name,
                item.kind,
            ) {
                qicut_set_status(format!("Could not preview local media: {error}"));
            }
        }
        return true;
    }
    let row = ((y - media_list_top) / qicut_media_row_height()) as usize;
    let visible_rows = ((list_bottom - media_list_top).max(0) / qicut_media_row_height()) as usize;
    if row >= visible_rows {
        return false;
    }
    let scroll = qicut_editor::qicut_lock_state().map_or(0, |state| state.media_asset_scroll);
    let column = usize::from(x >= qicut_media_grid_column_divider(qicut_media_panel_width()));
    let slot = scroll.saturating_add(row * QICUT_MEDIA_GRID_COLUMNS + column);
    let folders = qicut_editor::qicut_visible_media_bin_folders();
    if let Some((folder_id, _, _)) = folders.get(slot) {
        if let Err(error) = qicut_editor::qicut_set_media_folder(Some(folder_id.clone())) {
            qicut_set_status(format!("Could not open folder: {error}"));
        }
        return true;
    }
    let Some(asset) = qicut_editor::qicut_visible_media_assets()
        .into_iter()
        .nth(slot.saturating_sub(folders.len()))
    else {
        return false;
    };
    let control = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    let asset_id = asset.id;
    let selected_already = qicut_editor::qicut_lock_state()
        .is_some_and(|state| state.selected_asset_ids.contains(&asset_id));
    if selected_already && !control && !shift {
        qicut_editor::qicut_focus_selected_media_asset(asset_id.clone());
    } else {
        qicut_editor::qicut_select_media_asset(asset_id.clone(), control, shift);
    }
    if !control && !shift {
        qicut_editor::qicut_begin_timeline_asset_drop(asset_id, x, y);
    }
    true
}

unsafe fn qicut_local_media_grid_item_at(
    hwnd: HWND,
    lparam: LPARAM,
) -> Option<qicut_media::QiCutLocalMediaIndexSearchResult> {
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let state = qicut_editor::qicut_lock_state()?;
    if !state.local_media_grid_active {
        return None;
    }
    let list_bottom = if state.canvas_panel_open {
        client.bottom - QICUT_MEDIA_BOTTOM_RESERVE
    } else {
        timeline_top - QICUT_MEDIA_BOTTOM_RESERVE
    };
    let media_list_top = qicut_media_list_top(state.library_preview_title.is_some());
    let local_grid_top = qicut_local_media_grid_top(media_list_top);
    if !(8..qicut_media_panel_width() - 8).contains(&x)
        || !(local_grid_top..list_bottom).contains(&y)
    {
        return None;
    }
    let grid_left = 10;
    let cell_width = QICUT_LOCAL_MEDIA_GRID_TILE_WIDTH + QICUT_LOCAL_MEDIA_GRID_GAP;
    let column_offset = x - grid_left;
    if column_offset < 0 {
        return None;
    }
    let column = (column_offset / cell_width) as usize;
    if column >= QICUT_LOCAL_MEDIA_GRID_COLUMNS
        || column_offset % cell_width >= QICUT_LOCAL_MEDIA_GRID_TILE_WIDTH
    {
        return None;
    }
    let row = ((y - local_grid_top) / QICUT_LOCAL_MEDIA_GRID_TILE_HEIGHT) as usize;
    let visible_index = state
        .local_media_grid_scroll
        .saturating_add(row)
        .saturating_mul(QICUT_LOCAL_MEDIA_GRID_COLUMNS)
        .saturating_add(column);
    state.local_media_grid_items.get(visible_index).cloned()
}

unsafe fn qicut_handle_canvas_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if !state.canvas_panel_open || state.project.is_none() {
        return false;
    }
    let canvas_open = state.canvas_panel_open;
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
    let additive_selection = shift_down || unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    if let Some(node_id) = qicut_editor::qicut_canvas_node_at(x, y) {
        qicut_editor::qicut_select_canvas_node(node_id.clone(), additive_selection);
        if !additive_selection && qicut_editor::qicut_begin_canvas_drag(node_id, x, y) {
            unsafe { SetCapture(hwnd) };
        }
        return true;
    }
    if qicut_editor::qicut_begin_canvas_marquee(
        x,
        y,
        additive_selection,
        selected_asset && !additive_selection,
    ) {
        unsafe { SetCapture(hwnd) };
    }
    true
}

unsafe fn qicut_canvas_place_selected_asset_at(hwnd: HWND, screen_x: i32, screen_y: i32) {
    let Some((canvas_x, canvas_y)) =
        qicut_canvas_viewport::qicut_canvas_screen_to_position(screen_x, screen_y)
    else {
        return;
    };
    let x_px = canvas_x - f64::from(qicut_editor::QICUT_CANVAS_CARD_WIDTH) / 2.0;
    let y_px = canvas_y - f64::from(qicut_editor::QICUT_CANVAS_CARD_HEIGHT) / 2.0;
    if let Err(error) = qicut_editor::qicut_add_selected_asset_to_canvas_at(x_px, y_px) {
        qicut_set_status(format!("Could not add media to Canvas: {error}"));
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

unsafe fn qicut_handle_canvas_context_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if !state.canvas_panel_open || state.project.is_none() {
        return false;
    }
    drop(state);
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let canvas_right = (client.right - 296).max(QICUT_CANVAS_ORIGIN_X + 300);
    if x < QICUT_CANVAS_ORIGIN_X - 8 || x >= canvas_right || !(88..client.bottom - 24).contains(&y)
    {
        return false;
    }
    let clicked_canvas_node = qicut_editor::qicut_canvas_node_at(x, y);
    if let Some(node_id) = clicked_canvas_node.as_ref() {
        let already_selected = qicut_editor::qicut_lock_state().is_some_and(|state| {
            state
                .selected_canvas_node_ids
                .iter()
                .any(|selected| selected == node_id)
        });
        if !already_selected {
            qicut_editor::qicut_select_canvas_node(node_id.clone(), false);
        }
    }
    let history_position =
        qicut_canvas_viewport::qicut_canvas_screen_to_position(x, y).map(|(canvas_x, canvas_y)| {
            let offset_x = if clicked_canvas_node.is_some() {
                f64::from(qicut_editor::QICUT_CANVAS_CARD_WIDTH) + 32.0
            } else {
                0.0
            };
            (
                canvas_x + offset_x - f64::from(qicut_editor::QICUT_CANVAS_CARD_WIDTH) / 2.0,
                canvas_y - f64::from(qicut_editor::QICUT_CANVAS_CARD_HEIGHT) / 2.0,
            )
        });
    let has_selection = qicut_editor::qicut_lock_state()
        .is_some_and(|state| !state.selected_canvas_node_ids.is_empty());
    let has_clipboard = qicut_editor::qicut_canvas_clipboard_available();
    let generation_outputs = qicut_editor::qicut_canvas_generation_output_menu_state();
    let generation_asset = qicut_editor::qicut_canvas_generation_attach_asset_menu();
    let made_history = qicut_editor::qicut_canvas_made_history_menu();
    let uploaded_history = qicut_editor::qicut_canvas_uploaded_history_menu();
    let note_versions = qicut_editor::qicut_canvas_note_version_menu();
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        qicut_set_status("Windows could not create the Canvas context menu".to_owned());
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    let labels = [
        (QICUT_MENU_CANVAS_COPY, "Copy", has_selection),
        (QICUT_MENU_CANVAS_CUT, "Cut", has_selection),
        (QICUT_MENU_CANVAS_DUPLICATE, "Duplicate", has_selection),
        (QICUT_MENU_CANVAS_PASTE, "Paste", has_clipboard),
        (QICUT_MENU_CANVAS_DELETE, "Delete", has_selection),
    ]
    .map(|(id, label, enabled)| (id, enabled, qicut_ui_wide(label)));
    let mut history_labels = Vec::new();
    let mut history_group_labels = Vec::new();
    let mut upload_labels = Vec::new();
    let menu_result = (|| {
        for (index, (id, enabled, label)) in labels.iter().enumerate() {
            if index == 4 && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
                return Err("Windows could not separate Canvas context actions".to_owned());
            }
            let flags = MF_STRING | if *enabled { 0 } else { MF_GRAYED };
            if unsafe { AppendMenuW(menu, flags, *id as usize, label.as_ptr()) } == 0 {
                return Err("Windows could not populate the Canvas context menu".to_owned());
            }
        }
        if let Some((output_count, active_index)) = generation_outputs {
            if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
                return Err("Windows could not separate Canvas generation results".to_owned());
            }
            let heading = qicut_wide("Generation results");
            if unsafe { AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, heading.as_ptr()) } == 0 {
                return Err("Windows could not label Canvas generation results".to_owned());
            }
            for index in 0..output_count.min(QICUT_MENU_CANVAS_OUTPUT_COUNT as usize) {
                let suffix = if active_index == Some(index) {
                    " (active)"
                } else {
                    ""
                };
                let label = qicut_wide(&format!("Use result {}{suffix}", index + 1));
                if unsafe {
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        (QICUT_MENU_CANVAS_OUTPUT_BASE + index as u32) as usize,
                        label.as_ptr(),
                    )
                } == 0
                {
                    return Err("Windows could not list Canvas generation results".to_owned());
                }
            }
        }
        if let Some((asset_name, can_attach)) = generation_asset {
            let label = asset_name.chars().take(48).collect::<String>();
            let label = qicut_wide(&format!("Add selected media as result: {label}"));
            let flags = MF_STRING | if can_attach { 0 } else { MF_GRAYED };
            if unsafe {
                AppendMenuW(
                    menu,
                    flags,
                    QICUT_MENU_CANVAS_ADD_SELECTED_ASSET as usize,
                    label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add the Canvas media-version action".to_owned());
            }
        }
        if let Some(history) = made_history.as_ref() {
            let history_menu = unsafe { CreatePopupMenu() };
            if history_menu.is_null() {
                return Err("Windows could not create the Canvas made history menu".to_owned());
            }
            let history_heading = qicut_wide("Made history");
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_POPUP | MF_STRING,
                    history_menu as usize,
                    history_heading.as_ptr(),
                )
            } == 0
            {
                unsafe { DestroyMenu(history_menu) };
                return Err("Windows could not attach the Canvas made history menu".to_owned());
            }
            history_labels.reserve(history.targets.len().min(QICUT_MENU_CANVAS_HISTORY_COUNT));
            history_group_labels.reserve(history.groups.len());
            for group in &history.groups {
                let entries = group
                    .entries
                    .iter()
                    .filter(|(index, _)| *index < QICUT_MENU_CANVAS_HISTORY_COUNT)
                    .collect::<Vec<_>>();
                if entries.is_empty() {
                    continue;
                }
                let project_menu = unsafe { CreatePopupMenu() };
                if project_menu.is_null() {
                    return Err("Windows could not create a Canvas project history menu".to_owned());
                }
                history_group_labels.push(qicut_wide(&group.label));
                if unsafe {
                    AppendMenuW(
                        history_menu,
                        MF_POPUP | MF_STRING,
                        project_menu as usize,
                        history_group_labels
                            .last()
                            .expect("history project label was added")
                            .as_ptr(),
                    )
                } == 0
                {
                    unsafe { DestroyMenu(project_menu) };
                    return Err("Windows could not attach a Canvas project history menu".to_owned());
                }
                for (index, label) in entries {
                    history_labels.push(qicut_ui_wide(label));
                    if unsafe {
                        AppendMenuW(
                            project_menu,
                            MF_STRING,
                            (QICUT_MENU_CANVAS_HISTORY_BASE + *index as u32) as usize,
                            history_labels
                                .last()
                                .expect("history label was added")
                                .as_ptr(),
                        )
                    } == 0
                    {
                        return Err("Windows could not list Canvas made history".to_owned());
                    }
                }
            }
            if history.targets.is_empty() {
                let empty_label = qicut_wide("No generated media in recent projects");
                if unsafe {
                    AppendMenuW(history_menu, MF_STRING | MF_GRAYED, 0, empty_label.as_ptr())
                } == 0
                {
                    return Err("Windows could not label empty Canvas made history".to_owned());
                }
            }
        }
        if let Some(history) = uploaded_history.as_ref() {
            let history_menu = unsafe { CreatePopupMenu() };
            if history_menu.is_null() {
                return Err("Windows could not create the Canvas uploaded history menu".to_owned());
            }
            let history_heading = qicut_wide("Uploaded history");
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_POPUP | MF_STRING,
                    history_menu as usize,
                    history_heading.as_ptr(),
                )
            } == 0
            {
                unsafe { DestroyMenu(history_menu) };
                return Err("Windows could not attach the Canvas uploaded history menu".to_owned());
            }
            upload_labels.reserve(history.len().min(QICUT_MENU_CANVAS_UPLOAD_COUNT));
            for (index, (_, label)) in history
                .iter()
                .take(QICUT_MENU_CANVAS_UPLOAD_COUNT)
                .enumerate()
            {
                upload_labels.push(qicut_ui_wide(label));
                if unsafe {
                    AppendMenuW(
                        history_menu,
                        MF_STRING,
                        (QICUT_MENU_CANVAS_UPLOAD_BASE + index as u32) as usize,
                        upload_labels
                            .last()
                            .expect("upload label was added")
                            .as_ptr(),
                    )
                } == 0
                {
                    return Err("Windows could not list Canvas uploaded history".to_owned());
                }
            }
            if history.is_empty() {
                let empty_label = qicut_wide("No media cards on this board");
                if unsafe {
                    AppendMenuW(history_menu, MF_STRING | MF_GRAYED, 0, empty_label.as_ptr())
                } == 0
                {
                    return Err("Windows could not label empty Canvas uploaded history".to_owned());
                }
            }
        }
        if let Some(versions) = note_versions {
            let history_menu = unsafe { CreatePopupMenu() };
            if history_menu.is_null() {
                return Err("Windows could not create the Canvas note history menu".to_owned());
            }
            let history_heading = qicut_wide("Note history");
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_POPUP | MF_STRING,
                    history_menu as usize,
                    history_heading.as_ptr(),
                )
            } == 0
            {
                unsafe { DestroyMenu(history_menu) };
                return Err("Windows could not attach the Canvas note history menu".to_owned());
            }
            for (index, preview) in versions
                .into_iter()
                .take(QICUT_MENU_CANVAS_NOTE_VERSION_COUNT as usize)
            {
                let version_menu = unsafe { CreatePopupMenu() };
                if version_menu.is_null() {
                    return Err("Windows could not create a Canvas note version menu".to_owned());
                }
                let version_label = qicut_wide(&format!("Version {} · {preview}", index + 1));
                if unsafe {
                    AppendMenuW(
                        history_menu,
                        MF_POPUP | MF_STRING,
                        version_menu as usize,
                        version_label.as_ptr(),
                    )
                } == 0
                {
                    unsafe { DestroyMenu(version_menu) };
                    return Err("Windows could not list Canvas note versions".to_owned());
                }
                let restore_label = qicut_wide("Restore this text");
                let remove_label = qicut_wide("Remove this version");
                if unsafe {
                    AppendMenuW(
                        version_menu,
                        MF_STRING,
                        (QICUT_MENU_CANVAS_NOTE_RESTORE_BASE + index as u32) as usize,
                        restore_label.as_ptr(),
                    )
                } == 0
                    || unsafe {
                        AppendMenuW(
                            version_menu,
                            MF_STRING,
                            (QICUT_MENU_CANVAS_NOTE_REMOVE_BASE + index as u32) as usize,
                            remove_label.as_ptr(),
                        )
                    } == 0
                {
                    return Err("Windows could not populate Canvas note history actions".to_owned());
                }
            }
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) } == 0 {
            return Err("Windows could not read the Canvas context menu position".to_owned());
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
    let command = match menu_result {
        Ok(command) => command,
        Err(error) => {
            qicut_set_status(error);
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return true;
        }
    };
    let note_restore_index = command
        .checked_sub(QICUT_MENU_CANVAS_NOTE_RESTORE_BASE)
        .filter(|index| *index < QICUT_MENU_CANVAS_NOTE_VERSION_COUNT);
    let note_remove_index = command
        .checked_sub(QICUT_MENU_CANVAS_NOTE_REMOVE_BASE)
        .filter(|index| *index < QICUT_MENU_CANVAS_NOTE_VERSION_COUNT);
    let history_index = command
        .checked_sub(QICUT_MENU_CANVAS_HISTORY_BASE)
        .filter(|index| (*index as usize) < QICUT_MENU_CANVAS_HISTORY_COUNT);
    let upload_index = command
        .checked_sub(QICUT_MENU_CANVAS_UPLOAD_BASE)
        .filter(|index| (*index as usize) < QICUT_MENU_CANVAS_UPLOAD_COUNT);
    let result = if let Some(index) = note_restore_index {
        qicut_editor::qicut_restore_canvas_note_version(index as usize)
    } else if let Some(index) = note_remove_index {
        qicut_editor::qicut_remove_canvas_note_version(index as usize)
    } else if let Some(index) = history_index {
        made_history
            .as_ref()
            .and_then(|history| history.targets.get(index as usize))
            .zip(history_position)
            .map(|(target, (x_px, y_px))| match target {
                qicut_editor::QiCutCanvasMadeHistoryTarget::CurrentProject { asset_id } => {
                    qicut_editor::qicut_add_canvas_history_asset_at(asset_id, x_px, y_px)
                }
                qicut_editor::QiCutCanvasMadeHistoryTarget::OtherProject {
                    manifest_path,
                    project_id,
                    asset_id,
                } => qicut_editor::qicut_bring_canvas_made_history_asset_at(
                    manifest_path,
                    project_id,
                    asset_id,
                    x_px,
                    y_px,
                ),
                qicut_editor::QiCutCanvasMadeHistoryTarget::UploadedAsset { asset_id } => {
                    qicut_editor::qicut_add_canvas_uploaded_asset_at(asset_id, x_px, y_px)
                }
            })
            .unwrap_or_else(|| {
                Err(
                    "The selected Canvas history item or placement point is no longer available"
                        .to_owned(),
                )
            })
    } else if let Some(index) = upload_index {
        uploaded_history
            .as_ref()
            .and_then(|history| history.get(index as usize))
            .zip(history_position)
            .map(|((asset_id, _), (x_px, y_px))| {
                qicut_editor::qicut_add_canvas_uploaded_asset_at(asset_id, x_px, y_px)
            })
            .unwrap_or_else(|| {
                Err(
                    "The selected Canvas upload or placement point is no longer available"
                        .to_owned(),
                )
            })
    } else if command == QICUT_MENU_CANVAS_ADD_SELECTED_ASSET {
        qicut_editor::qicut_add_selected_asset_to_canvas_generation()
    } else if let Some(index) = command
        .checked_sub(QICUT_MENU_CANVAS_OUTPUT_BASE)
        .filter(|index| *index < QICUT_MENU_CANVAS_OUTPUT_COUNT)
    {
        qicut_editor::qicut_select_canvas_generation_output(index as usize)
    } else {
        match command {
            QICUT_MENU_CANVAS_COPY => qicut_editor::qicut_copy_selected_canvas_nodes().map(|_| ()),
            QICUT_MENU_CANVAS_CUT => qicut_editor::qicut_cut_selected_canvas_nodes().map(|_| ()),
            QICUT_MENU_CANVAS_DUPLICATE => {
                qicut_editor::qicut_duplicate_selected_canvas_nodes().map(|_| ())
            }
            QICUT_MENU_CANVAS_PASTE => qicut_editor::qicut_paste_canvas_nodes().map(|_| ()),
            QICUT_MENU_CANVAS_DELETE => qicut_editor::qicut_delete_selected_canvas_nodes(),
            _ => Ok(()),
        }
    };
    if let Err(error) = result {
        qicut_set_status(format!("Canvas action failed: {error}"));
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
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
    let content = RECT {
        left: QICUT_CANVAS_ORIGIN_X,
        top: 46,
        right: (client.right - 280).max(400),
        bottom: (client.bottom - 24).max(100),
    };
    if message == WM_MOUSEWHEEL
        && qicut_canvas_viewport::qicut_handle_canvas_outline_wheel(
            ((wparam >> 16) as i16) as i32,
            point.x,
            point.y,
            content,
        )
    {
        return true;
    }
    let canvas_right = (client.right - 296).max(QICUT_CANVAS_ORIGIN_X + 300);
    if point.x < QICUT_CANVAS_ORIGIN_X
        || point.x >= canvas_right
        || point.y < 88
        || point.y >= client.bottom - 24
    {
        return false;
    }
    let wheel_delta = ((wparam >> 16) as i16) as i32;
    if message == WM_MOUSEWHEEL && unsafe { GetKeyState(VK_CONTROL as i32) } < 0 {
        qicut_canvas_viewport::qicut_zoom_canvas_wheel(wheel_delta, point.x, point.y);
        return true;
    }
    let horizontal = message == WM_MOUSEHWHEEL || unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    qicut_canvas_viewport::qicut_scroll_canvas(wheel_delta, horizontal);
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
    let (
        canvas_open,
        local_grid_active,
        preview_card_visible,
        library_audio_preview_visible,
        audio_recording_active,
        library_tab,
    ) = qicut_editor::qicut_lock_state()
        .map(|state| {
            (
                state.canvas_panel_open,
                state.local_media_grid_active,
                state.library_preview_title.is_some(),
                state.library_preview_title.is_some() && state.library_preview_is_audio,
                state.audio_recording.is_some(),
                state.library_tab,
            )
        })
        .unwrap_or_default();
    let media_list_top = if library_tab == 4 {
        qicut_workspace_layout::qicut_audio_library_card_top(
            library_audio_preview_visible,
            audio_recording_active,
        )
    } else if matches!(library_tab, 1..=4) {
        qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP
    } else {
        qicut_media_list_top(preview_card_visible)
    };
    let list_bottom = if canvas_open {
        client.bottom - QICUT_MEDIA_BOTTOM_RESERVE
    } else {
        timeline_top - QICUT_MEDIA_BOTTOM_RESERVE
    };
    if point.x < 0
        || point.x >= qicut_media_panel_width()
        || !(media_list_top..list_bottom).contains(&point.y)
    {
        return false;
    }
    let delta = ((wparam >> 16) as i16) as i32;
    let steps = qicut_editor::qicut_media_wheel_steps(delta);
    let library_card_top = if library_tab == 4 {
        qicut_workspace_layout::qicut_audio_library_card_top(
            library_audio_preview_visible,
            audio_recording_active,
        )
    } else {
        qicut_workspace_layout::QICUT_LIBRARY_CARD_TOP
    };
    if matches!(library_tab, 1..=4) && point.y >= library_card_top {
        let card_height = if matches!(library_tab, 1 | 3) {
            qicut_workspace_layout::qicut_page_template_card_height(qicut_media_panel_width())
        } else {
            qicut_workspace_layout::QICUT_LIBRARY_CARD_HEIGHT
        };
        let row_height = card_height + qicut_workspace_layout::QICUT_LIBRARY_CARD_GAP;
        let visible_rows = ((list_bottom - library_card_top).max(0) / row_height) as usize;
        if library_tab == 1 {
            let query = qicut_editor::qicut_lock_state()
                .map_or_else(String::new, |state| state.library_catalog_search.clone());
            let matching_count =
                qicut_editor::qicut_library_effects(&query).map_or(0, |templates| templates.len());
            qicut_editor::qicut_scroll_effect_library(-steps, visible_rows, matching_count);
        } else if library_tab == 2 {
            qicut_editor::qicut_scroll_transition_library(-steps, visible_rows);
        } else if library_tab == 3 {
            let query = qicut_editor::qicut_lock_state()
                .map_or_else(String::new, |state| state.library_catalog_search.clone());
            let matching_count = qicut_openfilm::qicut_openfilm_search_title_templates(&query)
                .map_or(0, |templates| templates.len());
            qicut_editor::qicut_scroll_title_library(-steps, visible_rows, matching_count);
        } else {
            let query = qicut_editor::qicut_lock_state()
                .map_or_else(String::new, |state| state.library_catalog_search.clone());
            let matching_count = qicut_editor::qicut_library_sounds(&query).len();
            qicut_editor::qicut_scroll_audio_library(-steps, visible_rows, matching_count);
        }
        return true;
    }
    if local_grid_active {
        let local_grid_top = qicut_local_media_grid_top(media_list_top);
        let visible_rows =
            ((list_bottom - local_grid_top).max(0) / QICUT_LOCAL_MEDIA_GRID_TILE_HEIGHT) as usize;
        if point.y >= local_grid_top {
            qicut_editor::qicut_scroll_local_media_grid(-steps, visible_rows);
        }
    } else {
        let visible_rows = ((list_bottom - media_list_top).max(0) / qicut_media_row_height())
            as usize
            * QICUT_MEDIA_GRID_COLUMNS;
        qicut_editor::qicut_scroll_media_assets(-steps, visible_rows);
    }
    true
}

unsafe fn qicut_begin_timeline_panel_resize(hwnd: HWND, lparam: LPARAM) -> bool {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let center_x = client.right / 2;
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    if (x - center_x).abs() > 36 || (y - timeline_top).abs() > 6 {
        return false;
    }
    qicut_editor::qicut_begin_timeline_panel_resize(y)
}

unsafe fn qicut_layout_timeline_dependent_controls(hwnd: HWND) {
    unsafe {
        qicut_transform_inspector::qicut_layout_controls(hwnd);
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
    }
}

unsafe fn qicut_track_height_boundary_target(hwnd: HWND, lparam: LPARAM) -> Option<(usize, i32)> {
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    if x < 8 || x >= client.right {
        return None;
    }
    let track_area_top = qicut_timeline::qicut_timeline_top(client.bottom)
        + qicut_timeline::QICUT_TIMELINE_TRACK_AREA_TOP_PX;
    if y < track_area_top
        || y > track_area_top + qicut_timeline::qicut_timeline_track_viewport_height_px()
    {
        return None;
    }
    let state = qicut_editor::qicut_lock_state()?;
    if state.canvas_panel_open || state.review_panel_open {
        return None;
    }
    let sequence = state
        .project
        .as_ref()?
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
    let (_, visible_row) = qicut_timeline::qicut_track_boundary_at_y_for_state(
        sequence,
        state.timeline_track_scroll,
        &state,
        y - track_area_top,
    )?;
    Some((visible_row, y))
}

unsafe fn qicut_begin_track_height_resize(hwnd: HWND, lparam: LPARAM) -> bool {
    let Some((visible_row, cursor_y)) =
        (unsafe { qicut_track_height_boundary_target(hwnd, lparam) })
    else {
        return false;
    };
    qicut_editor::qicut_begin_timeline_track_resize(visible_row, cursor_y)
}

unsafe fn qicut_begin_track_reorder(hwnd: HWND, lparam: LPARAM) -> bool {
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    if !(48..QICUT_TIMELINE_CONTENT_LEFT).contains(&x) {
        return false;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let track_area_top = qicut_timeline::qicut_timeline_top(client.bottom)
        + qicut_timeline::QICUT_TIMELINE_TRACK_AREA_TOP_PX;
    if !(track_area_top..track_area_top + qicut_timeline::qicut_timeline_track_viewport_height_px())
        .contains(&y)
    {
        return false;
    }
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if state.canvas_panel_open || state.review_panel_open {
        return false;
    }
    let Some(sequence) = state.project.as_ref().and_then(|project| {
        project
            .sequences
            .iter()
            .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    }) else {
        return false;
    };
    let Some((_, visible_row)) = qicut_timeline::qicut_track_index_at_y_for_state(
        sequence,
        state.timeline_track_scroll,
        &state,
        y - track_area_top,
    ) else {
        return false;
    };
    if qicut_timeline::qicut_visible_track_rows_for_state(
        sequence,
        state.timeline_track_scroll,
        &state,
        None,
    )
    .get(visible_row)
    .is_some_and(|row| {
        y >= track_area_top + row.y_offset + row.base_height_px.min(row.visible_height_px)
    }) {
        return false;
    }
    drop(state);
    qicut_editor::qicut_begin_timeline_track_reorder(visible_row, x, y)
}

unsafe fn qicut_reset_track_height_at_boundary(hwnd: HWND, lparam: LPARAM) -> bool {
    let Some((visible_row, _)) = (unsafe { qicut_track_height_boundary_target(hwnd, lparam) })
    else {
        return false;
    };
    if let Err(error) = qicut_editor::qicut_set_visible_track_height(visible_row, None) {
        qicut_set_status(format!("Track height reset failed: {error}"));
    }
    true
}

unsafe fn qicut_begin_timeline_audio_gain_drag(hwnd: HWND, lparam: LPARAM) -> bool {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    qicut_editor::qicut_update_timeline_hover_track_pointer(x, y, client.right, client.bottom);
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let track_area_top = timeline_top + qicut_timeline::QICUT_TIMELINE_TRACK_AREA_TOP_PX;
    if y < track_area_top || x < QICUT_TIMELINE_CONTENT_LEFT || x >= client.right - 12 {
        return false;
    }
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
    let Some((row_index, visible_row)) = qicut_timeline::qicut_track_index_at_y_for_state(
        sequence,
        state.timeline_track_scroll,
        &state,
        y - track_area_top,
    ) else {
        return false;
    };
    let Some(row) = qicut_timeline::qicut_visible_track_rows_for_state(
        sequence,
        state.timeline_track_scroll,
        &state,
        None,
    )
    .get(visible_row)
    .copied() else {
        return false;
    };
    if row.track_index != row_index
        || row.visible_height_px < row.base_height_px
        || y >= track_area_top + row.y_offset + row.base_height_px
    {
        return false;
    }
    let Some(track) = sequence.tracks.get(row_index).filter(|track| !track.locked) else {
        return false;
    };
    let Some(clip_id) = state.timeline_hover_audio_clip_id.as_deref() else {
        return false;
    };
    let Some(clip) = track.clips.iter().find(|clip| clip.id == clip_id) else {
        return false;
    };
    if !qicut_timeline_audio_gain::qicut_clip_has_timeline_audio(project, track, clip) {
        return false;
    }
    let Some(clip_duration_us) = clip.timeline_duration_us() else {
        return false;
    };
    let timeline_left = QICUT_TIMELINE_CONTENT_LEFT;
    let timeline_right = client.right;
    let timeline_width = (timeline_right - timeline_left - 12).max(1) as f64;
    let display_duration_us = qicut_timeline::qicut_timeline_display_duration_us(sequence);
    let (view_start_us, view_duration_us) = qicut_timeline::qicut_timeline_view_range(
        display_duration_us,
        state.timeline_zoom,
        state.timeline_scroll_us,
    );
    if view_duration_us == 0 {
        return false;
    }
    let view_end_us = view_start_us.saturating_add(view_duration_us);
    let clip_end_us = clip.start_us.saturating_add(clip_duration_us);
    if clip_end_us <= view_start_us || clip.start_us >= view_end_us {
        return false;
    }
    let clip_left = timeline_left
        + ((clip
            .start_us
            .max(view_start_us)
            .saturating_sub(view_start_us) as f64
            / view_duration_us as f64)
            * timeline_width) as i32;
    let clip_right = timeline_left
        + ((clip_end_us.min(view_end_us).saturating_sub(view_start_us) as f64
            / view_duration_us as f64)
            * timeline_width) as i32;
    let clip_top = track_area_top + row.y_offset + 5;
    let clip_bottom = track_area_top + row.y_offset + row.base_height_px - 5;
    let clip_height = clip_bottom - clip_top;
    if clip_height < 8
        || x < clip_left.max(timeline_left) + 5
        || x >= clip_right.min(timeline_right) - 5
    {
        return false;
    }
    let area_top_y =
        qicut_timeline_audio_gain::qicut_audio_gain_band_top(track.kind, clip_top, clip_bottom);
    let area_height_px = clip_bottom - area_top_y;
    if area_height_px < 8 {
        return false;
    }
    let line_y = (area_top_y
        + qicut_timeline_audio_gain::qicut_audio_gain_line_offset(clip.audio_gain, area_height_px))
    .clamp(area_top_y + 4, clip_bottom - 4);
    if y.abs_diff(line_y) > 6 {
        return false;
    }
    let track_id = track.id.clone();
    let clip_id = clip.id.clone();
    drop(state);
    qicut_editor::qicut_begin_timeline_audio_gain_drag(
        qicut_editor::QiCutTimelineAudioGainDragStart {
            track_id,
            clip_id,
            cursor_y: y,
            area_top_y,
            area_height_px,
        },
    )
}

unsafe fn qicut_begin_timeline_fade_drag(hwnd: HWND, lparam: LPARAM) -> bool {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let track_area_top = timeline_top + qicut_timeline::QICUT_TIMELINE_TRACK_AREA_TOP_PX;
    if y < track_area_top || x < QICUT_TIMELINE_CONTENT_LEFT {
        return false;
    }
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
    let Some((row_index, visible_row)) = qicut_timeline::qicut_track_index_at_y_for_state(
        sequence,
        state.timeline_track_scroll,
        &state,
        y - track_area_top,
    ) else {
        return false;
    };
    let Some(row) = qicut_timeline::qicut_visible_track_rows_for_state(
        sequence,
        state.timeline_track_scroll,
        &state,
        None,
    )
    .get(visible_row)
    .copied() else {
        return false;
    };
    if row.track_index != row_index
        || y >= track_area_top + row.y_offset + row.visible_height_px
        || y >= track_area_top + row.y_offset + row.base_height_px.min(row.visible_height_px)
    {
        return false;
    }
    let Some(track) = sequence.tracks.get(row_index).filter(|track| !track.locked) else {
        return false;
    };
    let selected_clip_id = state.selected_clip_id.as_deref();
    let Some(clip) = track.clips.iter().find(|clip| {
        Some(clip.id.as_str()) == selected_clip_id
            || state
                .selected_clip_ids
                .iter()
                .any(|selected| selected == &clip.id)
    }) else {
        return false;
    };
    let Some((clip_start_us, clip_duration_us)) =
        qicut_editor::qicut_timeline_preview_clip_range(&state, clip).or_else(|| {
            clip.timeline_duration_us()
                .map(|duration| (clip.start_us, duration))
        })
    else {
        return false;
    };
    let timeline_left = QICUT_TIMELINE_CONTENT_LEFT;
    let timeline_right = client.right;
    let timeline_width = (timeline_right - timeline_left - 12).max(1) as f64;
    let display_duration_us = qicut_timeline::qicut_timeline_display_duration_us(sequence);
    let (view_start_us, view_duration_us) = qicut_timeline::qicut_timeline_view_range(
        display_duration_us,
        state.timeline_zoom,
        state.timeline_scroll_us,
    );
    let view_end_us = view_start_us.saturating_add(view_duration_us);
    let clip_end_us = clip_start_us.saturating_add(clip_duration_us);
    if clip_end_us <= view_start_us || clip_start_us >= view_end_us {
        return false;
    }
    let clip_left = timeline_left
        + ((clip_start_us
            .max(view_start_us)
            .saturating_sub(view_start_us) as f64
            / view_duration_us as f64)
            * timeline_width) as i32;
    let clip_right = timeline_left
        + ((clip_end_us.min(view_end_us).saturating_sub(view_start_us) as f64
            / view_duration_us as f64)
            * timeline_width) as i32;
    let clip_bounds = RECT {
        left: clip_left,
        top: track_area_top + row.y_offset + 5,
        right: clip_right,
        bottom: track_area_top + row.y_offset + row.visible_height_px - 5,
    };
    let (audio_supported, visual_supported) =
        qicut_paint::qicut_timeline_fade_capabilities(project, track, clip);
    let Some((channel, edge)) = qicut_paint::qicut_hit_test_timeline_fade_handle(
        qicut_paint::QiCutTimelineFadeDraw {
            clip,
            selected: true,
            audio_supported,
            visual_supported,
            preview: None,
            clip_start_us,
            clip_duration_us,
            timeline_left,
            timeline_width,
            view_start_us,
            view_duration_us,
            clip_bounds,
        },
        x,
        y,
    ) else {
        return false;
    };
    let track_id = track.id.clone();
    let clip_id = clip.id.clone();
    let frame_rate = sequence.frame_rate;
    drop(state);
    qicut_editor::qicut_begin_timeline_fade_drag(qicut_editor::QiCutTimelineFadeDragStart {
        track_id,
        clip_id,
        channel,
        edge,
        cursor_x: x,
        timeline_left,
        timeline_width_px: timeline_width,
        view_start_us,
        view_duration_us,
        sequence_duration_us: display_duration_us,
        frame_rate,
    })
}

unsafe fn qicut_handle_timeline_transition_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let track_area_top = timeline_top + qicut_timeline::QICUT_TIMELINE_TRACK_AREA_TOP_PX;
    let timeline_left = QICUT_TIMELINE_CONTENT_LEFT;
    let timeline_right = client.right;
    let timeline_width = (timeline_right - timeline_left - 12).max(1) as f64;
    if x < timeline_left || x >= timeline_left + timeline_width as i32 || y < track_area_top {
        return false;
    }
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
    let display_duration_us = qicut_timeline::qicut_timeline_display_duration_us(sequence);
    let (view_start_us, view_duration_us) = qicut_timeline::qicut_timeline_view_range(
        display_duration_us,
        state.timeline_zoom,
        state.timeline_scroll_us,
    );
    if view_duration_us == 0 {
        return false;
    }
    let visible_rows = qicut_timeline::qicut_visible_track_rows_for_state(
        sequence,
        state.timeline_track_scroll,
        &state,
        None,
    );
    let hit = project
        .transitions
        .iter()
        .rev()
        .filter(|transition| transition.sequence_id == sequence.id)
        .find_map(|transition| {
            let block = qicut_timeline::qicut_timeline_transition_block(
                &state,
                sequence,
                transition,
                &visible_rows,
                qicut_timeline::QiCutTimelineTransitionViewport {
                    left: timeline_left,
                    width: timeline_width,
                    track_area_top,
                    view_start_us,
                    view_duration_us,
                },
            )?;
            if x < block.left || x >= block.right || y < block.top || y >= block.bottom {
                return None;
            }
            let range = block.range;
            let handle = if block.actual_right - block.actual_left >= 12 {
                let start_handle = range.resize_start
                    && range.start_us >= view_start_us
                    && x.abs_diff(block.actual_left) <= 7;
                let end_handle = range.resize_end
                    && range.end_us <= view_start_us.saturating_add(view_duration_us)
                    && x.abs_diff(block.actual_right) <= 7;
                match (start_handle, end_handle) {
                    (true, true) => Some(
                        if x.abs_diff(block.actual_left) <= x.abs_diff(block.actual_right) {
                            qicut_editor::QiCutTimelineTransitionResizeHandle::Start
                        } else {
                            qicut_editor::QiCutTimelineTransitionResizeHandle::End
                        },
                    ),
                    (true, false) => Some(qicut_editor::QiCutTimelineTransitionResizeHandle::Start),
                    (false, true) => Some(qicut_editor::QiCutTimelineTransitionResizeHandle::End),
                    (false, false) => None,
                }
            } else {
                None
            };
            Some((
                transition.id.clone(),
                range.anchor_us,
                range.resize_mode,
                handle,
                sequence.frame_rate,
            ))
        });
    let Some((transition_id, anchor_us, resize_mode, handle, frame_rate)) = hit else {
        return false;
    };
    drop(state);
    if !qicut_editor::qicut_select_timeline_transition(&transition_id) {
        return false;
    }
    if let Some(handle) = handle {
        let _ = qicut_editor::qicut_begin_timeline_transition_drag(
            qicut_editor::QiCutTimelineTransitionDragStart {
                transition_id,
                anchor_us,
                resize_mode,
                handle,
                cursor_x: x,
                timeline_left,
                timeline_width_px: timeline_width,
                view_start_us,
                view_duration_us,
                sequence_duration_us: display_duration_us,
                frame_rate,
            },
        );
    }
    true
}

unsafe fn qicut_begin_timeline_hand_pan_at(hwnd: HWND, lparam: LPARAM) -> bool {
    if !qicut_editor::qicut_timeline_hand_tool_active() {
        return false;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    if !(timeline_top + qicut_timeline::QICUT_TIMELINE_RULER_TOP_PX
        ..client.bottom - qicut_timeline::QICUT_TIMELINE_BOTTOM_CONTENT_GAP_PX)
        .contains(&y)
        || !(QICUT_TIMELINE_CONTENT_LEFT..client.right - 12).contains(&x)
    {
        return false;
    }
    qicut_editor::qicut_begin_timeline_hand_pan(
        x,
        (client.right - QICUT_TIMELINE_CONTENT_LEFT - 12).max(1),
    )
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
    let track_area_top = timeline_top + qicut_timeline::QICUT_TIMELINE_TRACK_AREA_TOP_PX;
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if state.timeline_hand_tool_active
        && (timeline_top + qicut_timeline::QICUT_TIMELINE_RULER_TOP_PX
            ..client.bottom - qicut_timeline::QICUT_TIMELINE_BOTTOM_CONTENT_GAP_PX)
            .contains(&y)
        && (QICUT_TIMELINE_CONTENT_LEFT..client.right - 12).contains(&x)
    {
        drop(state);
        return qicut_editor::qicut_begin_timeline_hand_pan(
            x,
            (client.right - QICUT_TIMELINE_CONTENT_LEFT - 12).max(1),
        );
    }
    if x >= QICUT_TIMELINE_CONTENT_LEFT && y >= track_area_top {
        state.selected_timeline_transition_id = None;
    }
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
    if (timeline_top + 8..timeline_top + qicut_timeline::QICUT_TIMELINE_TOOLBAR_HEIGHT_PX)
        .contains(&y)
        && (630..817).contains(&x)
    {
        let has_range = state
            .timeline_range
            .as_ref()
            .is_some_and(|(range_sequence_id, _)| range_sequence_id == &sequence_id);
        if has_range && x < 684 {
            drop(state);
            if let Err(error) = qicut_editor::qicut_play_marked_timeline_range() {
                qicut_set_status(format!("Could not play marked range: {error}"));
            }
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return false;
        }
        if has_range && (688..752).contains(&x) {
            drop(state);
            if let Err(error) = qicut_editor::qicut_spawn_marked_range_export(hwnd) {
                qicut_set_status(format!("Could not export marked range: {error}"));
            }
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return false;
        }
        if has_range && (755..817).contains(&x) {
            drop(state);
            qicut_editor::qicut_clear_marked_timeline_range(&sequence_id);
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return false;
        }
    }
    if (52..205).contains(&x) && y >= track_area_top {
        let Some((track_index, visible_row)) = qicut_timeline::qicut_track_index_at_y_for_state(
            sequence,
            state.timeline_track_scroll,
            &state,
            y - track_area_top,
        ) else {
            return false;
        };
        let Some(row) = qicut_timeline::qicut_visible_track_rows_for_state(
            sequence,
            state.timeline_track_scroll,
            &state,
            None,
        )
        .get(visible_row)
        .copied() else {
            return false;
        };
        let Some(track) = sequence.tracks.get(track_index) else {
            return false;
        };
        let lane_top = track_area_top + row.y_offset + row.base_height_px + 4;
        if y >= lane_top {
            let lane_index =
                ((y - lane_top) / qicut_timeline::QICUT_TIMELINE_MOTION_LANE_HEIGHT_PX) as usize;
            let lanes =
                qicut_timeline::qicut_motion_lane_rows_for_state(&state, sequence, &track.id);
            if let Some(lane) = lanes.get(lane_index) {
                let Some(clip_id) = state.selected_clip_id.clone() else {
                    return false;
                };
                let Some(clip) = track.clips.iter().find(|clip| clip.id == clip_id) else {
                    return false;
                };
                let clip_start_us = qicut_editor::qicut_timeline_preview_start(&state, &clip.id)
                    .unwrap_or(clip.start_us);
                let playhead_us = state.playhead_us;
                let property = lane.property;
                let keyframes = lane.keyframes.clone();
                let keyframe_global_times = keyframes
                    .iter()
                    .filter_map(|keyframe| {
                        qicut_editor::qicut_timeline_keyframe_global_time_us(
                            clip_start_us,
                            clip,
                            keyframe.at_us,
                        )
                        .map(|time_us| (time_us, keyframe.at_us))
                    })
                    .collect::<Vec<_>>();
                let track_id = track.id.clone();
                let clip_id = clip.id.clone();
                drop(state);
                if x < 105 {
                    qicut_editor::qicut_select_timeline_keyframes_for_property(
                        track_id, clip_id, property,
                    );
                    unsafe { qicut_set_keyframe_property(hwnd, property) };
                } else if x < 130 {
                    let previous = keyframe_global_times
                        .iter()
                        .copied()
                        .filter(|(time_us, _)| *time_us < playhead_us)
                        .max_by_key(|(time_us, _)| *time_us);
                    if let Some((time_us, at_us)) = previous
                        && qicut_editor::qicut_select_clip_keyframe(
                            track_id.clone(),
                            clip_id.clone(),
                            time_us,
                        )
                    {
                        qicut_editor::qicut_select_timeline_keyframe(
                            track_id, clip_id, property, at_us, false,
                        );
                        unsafe { qicut_set_keyframe_property(hwnd, property) };
                    }
                } else if x < 155 {
                    unsafe { qicut_set_keyframe_property(hwnd, property) };
                    match qicut_editor::qicut_selected_clip_animation_value(property) {
                        Some(value) => {
                            if let Err(error) = qicut_editor::qicut_set_selected_clip_keyframe(
                                property,
                                &value,
                                unsafe { qicut_selected_keyframe_easing(hwnd) },
                            ) {
                                qicut_set_status(format!("Add keyframe failed: {error}"));
                            } else if let Some(at_us) =
                                qicut_editor::qicut_selected_clip_keyframe_at_us()
                            {
                                qicut_editor::qicut_select_timeline_keyframe(
                                    track_id.clone(),
                                    clip_id.clone(),
                                    property,
                                    at_us,
                                    false,
                                );
                            }
                        }
                        None => qicut_set_status(
                            "Cannot sample this property at the current playhead".to_owned(),
                        ),
                    }
                } else if x < 180 {
                    unsafe { qicut_set_keyframe_property(hwnd, property) };
                    let frame_duration_us = (1_000_000_u128 * u128::from(frame_rate.denominator)
                        / u128::from(frame_rate.numerator.max(1)))
                    .max(1) as u64;
                    let removal = keyframe_global_times
                        .iter()
                        .map(|(time_us, _)| *time_us)
                        .min_by_key(|time_us| time_us.abs_diff(playhead_us))
                        .filter(|time_us| time_us.abs_diff(playhead_us) <= frame_duration_us / 2);
                    if let Some(time_us) = removal {
                        if qicut_editor::qicut_select_clip_keyframe(track_id, clip_id, time_us) {
                            unsafe { qicut_set_keyframe_property(hwnd, property) };
                            if let Err(error) =
                                qicut_editor::qicut_remove_selected_clip_keyframe(property)
                            {
                                qicut_set_status(format!("Remove keyframe failed: {error}"));
                            } else {
                                qicut_editor::qicut_clear_timeline_keyframe_selection();
                            }
                        }
                    } else {
                        qicut_set_status(
                            "Move the playhead onto a keyframe to remove it".to_owned(),
                        );
                    }
                } else {
                    let next = keyframe_global_times
                        .iter()
                        .copied()
                        .filter(|(time_us, _)| *time_us > playhead_us)
                        .min_by_key(|(time_us, _)| *time_us);
                    if let Some((time_us, at_us)) = next
                        && qicut_editor::qicut_select_clip_keyframe(
                            track_id.clone(),
                            clip_id.clone(),
                            time_us,
                        )
                    {
                        qicut_editor::qicut_select_timeline_keyframe(
                            track_id, clip_id, property, at_us, false,
                        );
                        unsafe { qicut_set_keyframe_property(hwnd, property) };
                    }
                }
                unsafe { InvalidateRect(hwnd, null(), 0) };
                return true;
            }
        }
    }
    if x < QICUT_TIMELINE_CONTENT_LEFT {
        return false;
    }
    let timeline_left = QICUT_TIMELINE_CONTENT_LEFT;
    let timeline_right = client.right;
    let timeline_width = (timeline_right - timeline_left - 12).max(1) as f64;
    let sequence_duration_us = qicut_timeline::qicut_sequence_duration_us(sequence);
    let display_duration_us = qicut_timeline::qicut_timeline_display_duration_us(sequence);
    let (view_start_us, view_duration_us) = qicut_timeline::qicut_timeline_view_range(
        display_duration_us,
        state.timeline_zoom,
        state.timeline_scroll_us,
    );
    let view_end_us = view_start_us.saturating_add(view_duration_us);
    if y < track_area_top {
        if !(timeline_top + qicut_timeline::QICUT_TIMELINE_RULER_TOP_PX..track_area_top)
            .contains(&y)
            || x > timeline_left + timeline_width as i32
        {
            return false;
        }
        let marker_hit = sequence
            .markers
            .iter()
            .filter_map(|marker| {
                let marker_time_us = qicut_timeline_marker_position_us(sequence, marker)?;
                if !(view_start_us..=view_end_us).contains(&marker_time_us) {
                    return None;
                }
                let marker_x = timeline_left
                    + ((marker_time_us.saturating_sub(view_start_us) as f64
                        / view_duration_us as f64)
                        * timeline_width)
                        .round() as i32;
                Some((x.abs_diff(marker_x), marker.id.clone()))
            })
            .filter(|(distance_px, _)| *distance_px <= 7)
            .min_by_key(|(distance_px, _)| *distance_px);
        if let Some((_, marker_id)) = marker_hit {
            drop(state);
            return qicut_editor::qicut_begin_timeline_marker_drag(
                qicut_editor::QiCutTimelineMarkerDragStart {
                    sequence_id,
                    marker_id,
                    cursor_x: x,
                    timeline_left,
                    timeline_width_px: timeline_width,
                    view_start_us,
                    view_duration_us,
                    sequence_duration_us: display_duration_us,
                    frame_rate,
                },
            );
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
                    sequence_duration_us,
                },
            )
        } else {
            qicut_editor::qicut_begin_timeline_scrub(
                x,
                timeline_left,
                timeline_width,
                view_start_us,
                view_duration_us,
                display_duration_us,
            )
        };
        if began {
            unsafe { InvalidateRect(hwnd, null(), 0) };
        }
        return began;
    }
    let Some((row, visible_row)) = qicut_timeline::qicut_track_index_at_y_for_state(
        sequence,
        state.timeline_track_scroll,
        &state,
        y - track_area_top,
    ) else {
        return false;
    };
    let Some(track) = sequence.tracks.get(row) else {
        return false;
    };
    if x > timeline_left + timeline_width as i32 {
        return false;
    }
    let track_id = track.id.clone();
    let track_scroll = state.timeline_track_scroll;
    let is_caption_track = matches!(track.kind, QiCutTrackKind::Captions);
    if let Some(row_layout) =
        qicut_timeline::qicut_visible_track_rows_for_state(sequence, track_scroll, &state, None)
            .get(visible_row)
            .copied()
    {
        let lane_top = track_area_top + row_layout.y_offset + row_layout.base_height_px + 4;
        if y >= lane_top {
            let lane_index =
                ((y - lane_top) / qicut_timeline::QICUT_TIMELINE_MOTION_LANE_HEIGHT_PX) as usize;
            let lanes =
                qicut_timeline::qicut_motion_lane_rows_for_state(&state, sequence, &track_id);
            if let Some(lane) = lanes.get(lane_index) {
                let mut keyframe_hit = None;
                let mut keyframe_budget = qicut_timeline::QICUT_TIMELINE_KEYFRAME_MARKER_BUDGET;
                if let Some(clip) = state
                    .selected_clip_id
                    .as_deref()
                    .and_then(|clip_id| track.clips.iter().find(|clip| clip.id == clip_id))
                    && let Some((clip_start_us, _clip_duration_us)) =
                        qicut_editor::qicut_timeline_preview_clip_range(&state, clip).or_else(
                            || {
                                clip.timeline_duration_us()
                                    .map(|duration| (clip.start_us, duration))
                            },
                        )
                {
                    for keyframe in &lane.keyframes {
                        if keyframe_budget == 0 {
                            break;
                        }
                        keyframe_budget -= 1;
                        let preview_at_us = qicut_editor::qicut_timeline_keyframe_preview_at(
                            &state,
                            &track.id,
                            &clip.id,
                            lane.property,
                            keyframe.at_us,
                        )
                        .unwrap_or(keyframe.at_us);
                        let Some(keyframe_time_us) =
                            qicut_editor::qicut_timeline_keyframe_global_time_us(
                                clip_start_us,
                                clip,
                                preview_at_us,
                            )
                        else {
                            continue;
                        };
                        if !(view_start_us..=view_end_us).contains(&keyframe_time_us) {
                            continue;
                        }
                        let marker_x = timeline_left
                            + ((keyframe_time_us.saturating_sub(view_start_us) as f64
                                / view_duration_us as f64)
                                * timeline_width) as i32;
                        if x.abs_diff(marker_x) <= 4 {
                            keyframe_hit = Some((
                                clip.id.clone(),
                                keyframe_time_us,
                                keyframe.at_us,
                                lane.property,
                            ));
                        }
                    }
                }
                if let Some((clip_id, keyframe_time_us, keyframe_at_us, property)) = keyframe_hit {
                    let additive = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
                    drop(state);
                    if qicut_editor::qicut_select_clip_keyframe(
                        track_id.clone(),
                        clip_id.clone(),
                        keyframe_time_us,
                    ) {
                        let selected = qicut_editor::qicut_select_timeline_keyframe(
                            track_id.clone(),
                            clip_id.clone(),
                            property,
                            keyframe_at_us,
                            additive,
                        );
                        unsafe { qicut_set_keyframe_property(hwnd, property) };
                        if !selected {
                            unsafe { InvalidateRect(hwnd, null(), 0) };
                            return true;
                        }
                        let began = qicut_editor::qicut_begin_timeline_keyframe_drag(
                            qicut_editor::QiCutTimelineKeyframeDragStart {
                                track_id,
                                clip_id,
                                property,
                                at_us: keyframe_at_us,
                                cursor_x: x,
                                timeline_left,
                                timeline_width_px: timeline_width,
                                view_start_us,
                                view_duration_us,
                                sequence_duration_us,
                                frame_rate,
                            },
                        );
                        unsafe { InvalidateRect(hwnd, null(), 0) };
                        return began;
                    }
                    unsafe { InvalidateRect(hwnd, null(), 0) };
                    return false;
                }
                if unsafe { GetKeyState(VK_SHIFT as i32) } >= 0 {
                    qicut_editor::qicut_clear_timeline_keyframe_selection();
                    unsafe { InvalidateRect(hwnd, null(), 0) };
                }
                return false;
            }
        }
    }
    if qicut_timeline::qicut_visible_track_rows_for_state(sequence, track_scroll, &state, None)
        .get(visible_row)
        .is_some_and(|layout| {
            (track_area_top + layout.y_offset + 6..=track_area_top + layout.y_offset + 14)
                .contains(&y)
        })
    {
        let mut keyframe_budget = qicut_timeline::QICUT_TIMELINE_KEYFRAME_MARKER_BUDGET;
        let mut keyframe_hit = None;
        for clip in &track.clips {
            if state.selected_clip_id.as_deref() == Some(clip.id.as_str())
                && !qicut_timeline::qicut_motion_lane_rows_for_state(&state, sequence, &track_id)
                    .is_empty()
            {
                continue;
            }
            let Some(clip_duration_us) = clip.timeline_duration_us() else {
                continue;
            };
            let clip_start_us = qicut_editor::qicut_timeline_preview_start(&state, &clip.id)
                .unwrap_or(clip.start_us);
            let clip_end_us = clip_start_us.saturating_add(clip_duration_us);
            if clip_end_us <= view_start_us || clip_start_us >= view_end_us {
                continue;
            }
            for animation in &clip.animations {
                for keyframe in &animation.keyframes {
                    if keyframe_budget == 0 {
                        break;
                    }
                    keyframe_budget -= 1;
                    let Some(keyframe_time_us) =
                        qicut_editor::qicut_timeline_keyframe_global_time_us(
                            clip_start_us,
                            clip,
                            keyframe.at_us,
                        )
                    else {
                        continue;
                    };
                    if !(view_start_us..=view_end_us).contains(&keyframe_time_us) {
                        continue;
                    }
                    let marker_x = timeline_left
                        + ((keyframe_time_us.saturating_sub(view_start_us) as f64
                            / view_duration_us as f64)
                            * timeline_width) as i32;
                    if x.abs_diff(marker_x) <= 4 {
                        keyframe_hit = Some((
                            clip.id.clone(),
                            keyframe_time_us,
                            animation.property,
                            keyframe.at_us,
                        ));
                    }
                }
                if keyframe_budget == 0 {
                    break;
                }
            }
            if keyframe_budget == 0 {
                break;
            }
        }
        if let Some((clip_id, keyframe_time_us, property, keyframe_at_us)) = keyframe_hit {
            let additive = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
            drop(state);
            if qicut_editor::qicut_select_clip_keyframe(
                track_id.clone(),
                clip_id.clone(),
                keyframe_time_us,
            ) {
                let selected = qicut_editor::qicut_select_timeline_keyframe(
                    track_id.clone(),
                    clip_id.clone(),
                    property,
                    keyframe_at_us,
                    additive,
                );
                unsafe { qicut_set_keyframe_property(hwnd, property) };
                if !selected {
                    unsafe { InvalidateRect(hwnd, null(), 0) };
                    return true;
                }
                let began = qicut_editor::qicut_begin_timeline_keyframe_drag(
                    qicut_editor::QiCutTimelineKeyframeDragStart {
                        track_id,
                        clip_id,
                        property,
                        at_us: keyframe_at_us,
                        cursor_x: x,
                        timeline_left,
                        timeline_width_px: timeline_width,
                        view_start_us,
                        view_duration_us,
                        sequence_duration_us,
                        frame_rate,
                    },
                );
                unsafe { InvalidateRect(hwnd, null(), 0) };
                return began;
            }
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return false;
        }
    }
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
            let speed_mode = state.timeline_speed_mode_clip_id.as_deref() == Some(clip.id.as_str());
            let edge_width = if speed_mode {
                ((hit_right - clip_left) / 3).clamp(1, 7)
            } else {
                7
            };
            let alt_down = unsafe { GetKeyState(VK_MENU as i32) } < 0;
            let mut roll_pair = None;
            let mut drag_kind = if alt_down {
                qicut_editor::QiCutTimelineDragKind::Slip
            } else if speed_mode && clip.start_us >= view_start_us && x < clip_left + edge_width {
                qicut_editor::QiCutTimelineDragKind::SpeedStart
            } else if speed_mode && clip_end <= view_end_us && x > hit_right - edge_width {
                qicut_editor::QiCutTimelineDragKind::SpeedEnd
            } else if clip.start_us >= view_start_us && x < clip_left + edge_width {
                qicut_editor::QiCutTimelineDragKind::TrimStart
            } else if clip_end <= view_end_us && x > hit_right - edge_width {
                qicut_editor::QiCutTimelineDragKind::TrimEnd
            } else {
                qicut_editor::QiCutTimelineDragKind::Move
            };
            if !alt_down
                && !speed_mode
                && hit_right - clip_left >= edge_width * 2
                && drag_kind == qicut_editor::QiCutTimelineDragKind::TrimStart
                && x <= clip_left + 3
                && let Some(previous) = track.clips.iter().find(|other| {
                    other.id != clip.id
                        && other.timeline_duration_us().is_some_and(|other_duration| {
                            other.start_us.checked_add(other_duration) == Some(clip.start_us)
                        })
                })
            {
                roll_pair = Some((previous.id.clone(), clip.id.clone()));
                drag_kind = qicut_editor::QiCutTimelineDragKind::RollCut;
            } else if !alt_down
                && !speed_mode
                && hit_right - clip_left >= edge_width * 2
                && drag_kind == qicut_editor::QiCutTimelineDragKind::TrimEnd
                && x >= hit_right - 3
                && let Some(next) = track
                    .clips
                    .iter()
                    .find(|other| other.id != clip.id && other.start_us == clip_end)
            {
                roll_pair = Some((clip.id.clone(), next.id.clone()));
                drag_kind = qicut_editor::QiCutTimelineDragKind::RollCut;
            }
            selected = Some((
                clip.id.clone(),
                clip.start_us,
                clip.playback_rate,
                clip.source_out_us.saturating_sub(clip.source_in_us),
                drag_kind,
                roll_pair,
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
            let edge_width = 7;
            let kind = if cue.start_us >= view_start_us && x < cue_left + edge_width {
                qicut_editor::QiCutCaptionTimelineDragKind::TrimStart
            } else if cue.end_us <= view_end_us && x > cue_right - edge_width {
                qicut_editor::QiCutCaptionTimelineDragKind::TrimEnd
            } else {
                qicut_editor::QiCutCaptionTimelineDragKind::Move
            };
            selected_caption = Some((cue.id.clone(), cue.start_us, kind));
            break;
        }
    }
    drop(state);
    let additive_selection = unsafe { GetKeyState(VK_CONTROL as i32) } < 0
        || unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    if let Some((caption_id, start_us, kind)) = selected_caption {
        qicut_editor::qicut_select_track(track_id.clone(), false);
        qicut_editor::qicut_select_caption(caption_id.clone(), start_us);
        return qicut_editor::qicut_begin_caption_timeline_drag(
            qicut_editor::QiCutCaptionTimelineDragStart {
                sequence_id,
                track_id,
                caption_id,
                kind,
                cursor_x: x,
                timeline_left,
                timeline_width_px: timeline_width,
                view_start_us,
                view_duration_us,
                sequence_duration_us: display_duration_us,
                frame_rate,
            },
        );
    }
    if let Some((clip_id, start_us, playback_rate, source_duration_us, drag_kind, roll_pair)) =
        selected
    {
        qicut_editor::qicut_select_track(track_id, true);
        let pointer_us_at_start = if timeline_width > 0.0 {
            let progress =
                ((f64::from(x) - f64::from(timeline_left)) / timeline_width).clamp(0.0, 1.0);
            view_start_us.saturating_add((view_duration_us as f64 * progress).round() as u64)
        } else {
            view_start_us
        };
        return qicut_editor::qicut_begin_clip_drag(qicut_editor::QiCutTimelineDragStart {
            clip_id,
            additive_selection,
            start_us,
            playback_rate,
            source_duration_us,
            kind: drag_kind,
            start_x: x,
            pointer_us_at_start,
            timeline_duration_us: view_duration_us,
            timeline_width_px: timeline_width,
            roll_pair,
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
                sequence_duration_us,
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
        .min(sequence_duration_us.saturating_sub(1));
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
    let timeline_right = client.right;
    if point.x < 0
        || point.x >= client.right
        || point.y < timeline_top
        || point.y >= client.bottom - qicut_timeline::QICUT_TIMELINE_BOTTOM_CONTENT_GAP_PX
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
        if point.x < QICUT_TIMELINE_CONTENT_LEFT || point.x >= timeline_right {
            return false;
        }
        let timeline_width = (timeline_right - QICUT_TIMELINE_CONTENT_LEFT - 12).max(1) as f64;
        let anchor_fraction =
            ((point.x - QICUT_TIMELINE_CONTENT_LEFT) as f64 / timeline_width).clamp(0.0, 1.0);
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

unsafe fn qicut_track_mouse_leave(hwnd: HWND) {
    if QICUT_MOUSE_LEAVE_TRACKED.swap(true, Ordering::AcqRel) {
        return;
    }
    let mut event = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: hwnd,
        dwHoverTime: 0,
    };
    if unsafe { TrackMouseEvent(&mut event) } == 0 {
        QICUT_MOUSE_LEAVE_TRACKED.store(false, Ordering::Release);
    }
}

fn qicut_timeline_skim_time_at_client(hwnd: HWND, x: i32, y: i32) -> Option<u64> {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    if !(timeline_top + qicut_timeline::QICUT_TIMELINE_RULER_TOP_PX
        ..client.bottom - qicut_timeline::QICUT_TIMELINE_BOTTOM_CONTENT_GAP_PX)
        .contains(&y)
        || x < QICUT_TIMELINE_CONTENT_LEFT
    {
        return None;
    }
    let timeline_right = client.right;
    let timeline_width = (timeline_right - QICUT_TIMELINE_CONTENT_LEFT - 12).max(1);
    if x > QICUT_TIMELINE_CONTENT_LEFT + timeline_width {
        return None;
    }
    let state = qicut_editor::qicut_lock_state()?;
    let sequence = state
        .project
        .as_ref()?
        .sequences
        .iter()
        .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())?;
    if qicut_timeline::qicut_sequence_duration_us(sequence) == 0 || !sequence.frame_rate.is_valid()
    {
        return None;
    }
    let display_duration_us = qicut_timeline::qicut_timeline_display_duration_us(sequence);
    let (view_start_us, view_duration_us) = qicut_timeline::qicut_timeline_view_range(
        display_duration_us,
        state.timeline_zoom,
        state.timeline_scroll_us,
    );
    let offset_px = (x - QICUT_TIMELINE_CONTENT_LEFT).clamp(0, timeline_width) as u128;
    let width_px = timeline_width as u128;
    let offset_us = (u128::from(view_duration_us) * offset_px + width_px / 2) / width_px;
    let time_us = view_start_us.saturating_add(offset_us.min(u128::from(u64::MAX)) as u64);
    Some(qicut_editor::qicut_snap_timeline_time_us(
        time_us,
        sequence.frame_rate,
        display_duration_us,
    ))
}

unsafe fn qicut_handle_track_context_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    if !(48..QICUT_TIMELINE_CONTENT_LEFT).contains(&x) {
        return false;
    }
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let track_area_top = timeline_top + qicut_timeline::QICUT_TIMELINE_TRACK_AREA_TOP_PX;
    if !(track_area_top..track_area_top + qicut_timeline::qicut_timeline_track_viewport_height_px())
        .contains(&y)
    {
        return false;
    }
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    if state.canvas_panel_open || state.review_panel_open {
        return false;
    }
    let Some(sequence) = state.project.as_ref().and_then(|project| {
        project
            .sequences
            .iter()
            .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    }) else {
        return false;
    };
    let Some((_, visible_row)) = qicut_timeline::qicut_track_index_at_y_for_state(
        sequence,
        state.timeline_track_scroll,
        &state,
        y - track_area_top,
    ) else {
        return false;
    };
    drop(state);
    if let Err(error) = unsafe { qicut_show_track_menu(hwnd, visible_row) } {
        qicut_set_status(format!("Could not open track menu: {error}"));
    }
    unsafe {
        qicut_layout_track_state_controls(hwnd);
        InvalidateRect(hwnd, null(), 0);
    }
    true
}

unsafe fn qicut_handle_timeline_context_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    if x < QICUT_TIMELINE_CONTENT_LEFT
        || x >= client.right
        || !(timeline_top + qicut_timeline::QICUT_TIMELINE_RULER_TOP_PX
            ..timeline_top + qicut_timeline::QICUT_TIMELINE_TRACK_AREA_TOP_PX)
            .contains(&y)
    {
        return qicut_handle_timeline_clip_context_click(hwnd, lparam);
    }
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return false;
    }
    let label = qicut_wide("Mouse preview while hovering (S)");
    let flags = MF_STRING
        | if qicut_editor::qicut_timeline_skimming_is_enabled() {
            MF_CHECKED
        } else {
            0
        };
    if unsafe {
        AppendMenuW(
            menu,
            flags,
            QICUT_MENU_TOGGLE_TIMELINE_SKIMMING as usize,
            label.as_ptr(),
        )
    } == 0
    {
        unsafe { DestroyMenu(menu) };
        return false;
    }
    let mut point = POINT { x, y };
    if unsafe { ClientToScreen(hwnd, &mut point) } == 0 {
        unsafe { DestroyMenu(menu) };
        return false;
    }
    let command = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        ) as u32
    };
    unsafe { DestroyMenu(menu) };
    if command == QICUT_MENU_TOGGLE_TIMELINE_SKIMMING {
        qicut_editor::qicut_toggle_timeline_skimming();
        unsafe { InvalidateRect(hwnd, null(), 0) };
    }
    true
}

fn qicut_handle_timeline_clip_context_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let track_area_top = timeline_top + qicut_timeline::QICUT_TIMELINE_TRACK_AREA_TOP_PX;
    let timeline_left = QICUT_TIMELINE_CONTENT_LEFT;
    let timeline_width = (client.right - timeline_left - 12).max(1) as f64;
    if x < timeline_left
        || x > timeline_left + timeline_width as i32
        || y < track_area_top
        || y >= client.bottom
    {
        return false;
    }
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    let Some(sequence) = state.project.as_ref().and_then(|project| {
        project
            .sequences
            .iter()
            .find(|sequence| Some(&sequence.id) == state.selected_sequence_id.as_ref())
    }) else {
        return false;
    };
    let Some((track_index, visible_row)) = qicut_timeline::qicut_track_index_at_y_for_state(
        sequence,
        state.timeline_track_scroll,
        &state,
        y - track_area_top,
    ) else {
        return false;
    };
    let Some(track) = sequence.tracks.get(track_index) else {
        return false;
    };
    if matches!(track.kind, QiCutTrackKind::Captions) {
        return false;
    }
    if track.locked {
        return true;
    }
    let visible_rows = qicut_timeline::qicut_visible_track_rows_for_state(
        sequence,
        state.timeline_track_scroll,
        &state,
        None,
    );
    let Some(row_layout) = visible_rows.get(visible_row).copied() else {
        return false;
    };
    let display_duration_us = qicut_timeline::qicut_timeline_display_duration_us(sequence);
    let (view_start_us, view_duration_us) = qicut_timeline::qicut_timeline_view_range(
        display_duration_us,
        state.timeline_zoom,
        state.timeline_scroll_us,
    );
    if view_duration_us > 0 {
        let transition_id = state.project.as_ref().and_then(|project| {
            project
                .transitions
                .iter()
                .rev()
                .filter(|transition| transition.sequence_id == sequence.id)
                .find_map(|transition| {
                    let block = qicut_timeline::qicut_timeline_transition_block(
                        &state,
                        sequence,
                        transition,
                        &visible_rows,
                        qicut_timeline::QiCutTimelineTransitionViewport {
                            left: timeline_left,
                            width: timeline_width,
                            track_area_top,
                            view_start_us,
                            view_duration_us,
                        },
                    )?;
                    if block.range.track_index != track_index
                        || x < block.left
                        || x >= block.right
                        || y < block.top
                        || y >= block.bottom
                    {
                        return None;
                    }
                    Some(transition.id.clone())
                })
        });
        if let Some(transition_id) = transition_id {
            drop(state);
            if !qicut_editor::qicut_select_timeline_transition(&transition_id) {
                return true;
            }
            let menu = unsafe { CreatePopupMenu() };
            if menu.is_null() {
                return true;
            }
            let label = qicut_wide("Remove Transition");
            let appended = unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_REMOVE_TIMELINE_TRANSITION as usize,
                    label.as_ptr(),
                )
            } != 0;
            if !appended {
                unsafe { DestroyMenu(menu) };
                return true;
            }
            let mut point = POINT { x, y };
            if unsafe { ClientToScreen(hwnd, &mut point) } == 0 {
                unsafe { DestroyMenu(menu) };
                return true;
            }
            let command = unsafe {
                TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    point.x,
                    point.y,
                    0,
                    hwnd,
                    null(),
                ) as u32
            };
            unsafe { DestroyMenu(menu) };
            if command == QICUT_MENU_REMOVE_TIMELINE_TRANSITION
                && let Err(error) = qicut_editor::qicut_remove_timeline_transition(&transition_id)
            {
                qicut_set_status(format!("Transition removal failed: {error}"));
            }
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return true;
        }
    }
    let view_end_us = view_start_us.saturating_add(view_duration_us);
    let lane_top = track_area_top + row_layout.y_offset + row_layout.base_height_px + 4;
    if y >= lane_top {
        return false;
    }
    let target_clip_id = track.clips.iter().find_map(|clip| {
        let duration_us = clip.timeline_duration_us()?;
        let clip_end_us = clip.start_us.saturating_add(duration_us);
        if clip_end_us <= view_start_us || clip.start_us >= view_end_us {
            return None;
        }
        let clip_left = timeline_left
            + ((clip.start_us.max(view_start_us) - view_start_us) as f64 / view_duration_us as f64
                * timeline_width) as i32;
        let clip_right = timeline_left
            + ((clip_end_us.min(view_end_us) - view_start_us) as f64 / view_duration_us as f64
                * timeline_width) as i32;
        let hit_right = clip_right
            .max(clip_left + 8)
            .min(timeline_left + timeline_width as i32);
        (clip_left..=hit_right)
            .contains(&x)
            .then(|| clip.id.clone())
    });
    let Some(target_clip_id) = target_clip_id else {
        let width_px = timeline_width.max(1.0) as u128;
        let offset_px = (x - timeline_left).clamp(0, timeline_width as i32) as u128;
        let offset_us = (u128::from(view_duration_us) * offset_px + width_px / 2) / width_px;
        let at_us = view_start_us.saturating_add(offset_us.min(u128::from(u64::MAX)) as u64);
        let track_id = track.id.clone();
        drop(state);
        let gap = match qicut_editor::qicut_visible_track_gap_at(visible_row, at_us) {
            Ok(Some((_, start_us, end_us))) => Some((start_us, end_us)),
            Ok(None) => None,
            Err(error) => {
                qicut_set_status(format!("Gap lookup failed: {error}"));
                return true;
            }
        };
        let can_paste = match qicut_editor::qicut_visible_track_paste_available(visible_row) {
            Ok(can_paste) => can_paste,
            Err(error) => {
                qicut_set_status(format!("Paste availability check failed: {error}"));
                return true;
            }
        };
        if gap.is_none() && !can_paste {
            return false;
        }
        return unsafe {
            qicut_show_timeline_lane_context_menu(hwnd, x, y, track_id, at_us, gap, can_paste)
        };
    };
    let track_id = track.id.clone();
    drop(state);
    if !qicut_editor::qicut_select_timeline_context_clip(track_id, target_clip_id) {
        return false;
    }
    let context_state = match qicut_editor::qicut_selected_timeline_clip_context_state() {
        Ok(context_state) => context_state,
        Err(error) => {
            qicut_set_status(format!("Clip menu unavailable: {error}"));
            return true;
        }
    };
    let can_fill_gaps =
        context_state.can_edit && qicut_editor::qicut_selected_clip_gaps_available();
    let speed_mode_enabled = qicut_editor::qicut_selected_clip_speed_mode_enabled();
    let can_replace_asset = context_state.can_edit
        && context_state.selected_clip_count == 1
        && qicut_editor::qicut_selected_clip_asset_replacement_available();

    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        qicut_set_status("Windows could not create the clip menu".to_owned());
        return true;
    }
    let append_action = |command: u32, label: &str, enabled: bool| {
        let label = qicut_ui_wide(label);
        unsafe {
            AppendMenuW(
                menu,
                MF_STRING | if enabled { 0 } else { MF_GRAYED },
                command as usize,
                label.as_ptr(),
            ) != 0
        }
    };
    let selected_clip_label = if context_state.selected_clip_count == 1 {
        "selected clip"
    } else {
        "selected clips"
    };
    let copy_label = format!("Copy {selected_clip_label}");
    let duplicate_label = format!("Duplicate {selected_clip_label}");
    let delete_label = format!("Delete {selected_clip_label}");
    let ripple_delete_label = format!("Ripple delete {selected_clip_label}");
    let toggle_clip_label = if context_state.all_disabled {
        format!("Enable {selected_clip_label}")
    } else {
        format!("Disable {selected_clip_label}")
    };
    let mut populated = append_action(
        QICUT_MENU_SPLIT_CLIP,
        "Split at playhead",
        context_state.can_split,
    ) && append_action(
        QICUT_MENU_RIPPLE_TRIM_START,
        "Ripple trim start to playhead (Q)",
        context_state.can_split,
    ) && append_action(
        QICUT_MENU_RIPPLE_TRIM_END,
        "Ripple trim end to playhead (W)",
        context_state.can_split,
    ) && append_action(
        QICUT_MENU_ROLL_START_EARLIER,
        "Roll start cut 1 frame earlier",
        context_state.can_roll_start,
    ) && append_action(
        QICUT_MENU_ROLL_START_LATER,
        "Roll start cut 1 frame later",
        context_state.can_roll_start,
    ) && append_action(
        QICUT_MENU_ROLL_END_EARLIER,
        "Roll end cut 1 frame earlier",
        context_state.can_roll_end,
    ) && append_action(
        QICUT_MENU_ROLL_END_LATER,
        "Roll end cut 1 frame later",
        context_state.can_roll_end,
    ) && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) != 0 }
        && append_action(
            QICUT_MENU_TOGGLE_CLIPS_ENABLED,
            &toggle_clip_label,
            context_state.can_edit,
        )
        && unsafe {
            let label = qicut_wide("Speed edge editing");
            let flags = MF_STRING
                | if context_state.can_change_speed {
                    0
                } else {
                    MF_GRAYED
                }
                | if speed_mode_enabled { MF_CHECKED } else { 0 };
            AppendMenuW(
                menu,
                flags,
                QICUT_MENU_TOGGLE_SPEED_MODE as usize,
                label.as_ptr(),
            ) != 0
        }
        && append_action(
            QICUT_MENU_REPLACE_CLIP_ASSET,
            "Replace with selected media asset",
            can_replace_asset,
        )
        && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) != 0 }
        && append_action(QICUT_MENU_COPY_CLIPS, &copy_label, true)
        && append_action(
            QICUT_MENU_DUPLICATE_CLIPS,
            &duplicate_label,
            context_state.can_edit,
        );
    if context_state.can_link || context_state.can_unlink {
        populated = populated && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) != 0 };
        if context_state.can_link {
            populated =
                populated && append_action(QICUT_MENU_LINK_CLIPS, "Link selected clips", true);
        }
        if context_state.can_unlink {
            populated =
                populated && append_action(QICUT_MENU_UNLINK_CLIPS, "Unlink selected clips", true);
        }
    }
    populated = populated
        && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) != 0 }
        && append_action(
            QICUT_MENU_COPY_ATTRIBUTES,
            "Copy clip attributes  (Ctrl+Shift+C)",
            qicut_editor::qicut_selected_clip_attribute_copy_available(),
        )
        && append_action(
            QICUT_MENU_PASTE_ATTRIBUTES,
            "Paste clip attributes…  (Ctrl+Shift+V)",
            qicut_editor::qicut_clip_attribute_paste_available(),
        );
    populated = populated
        && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) != 0 }
        && append_action(
            QICUT_MENU_COMPOUND_CLIPS,
            "Create compound clip",
            context_state.can_edit,
        )
        && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) != 0 }
        && append_action(
            QICUT_MENU_DELETE_CLIPS,
            &delete_label,
            context_state.can_edit,
        )
        && append_action(
            QICUT_MENU_RIPPLE_DELETE_CLIPS,
            &ripple_delete_label,
            context_state.can_edit,
        );
    if can_fill_gaps {
        populated = populated
            && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) != 0 }
            && append_action(
                QICUT_MENU_FILL_SELECTED_GAPS,
                "Fill gaps after selected clips (F)",
                true,
            );
    }
    if !populated {
        unsafe { DestroyMenu(menu) };
        qicut_set_status("Windows could not populate the clip menu".to_owned());
        return true;
    }
    let mut point = POINT { x, y };
    if unsafe { ClientToScreen(hwnd, &mut point) } == 0 {
        unsafe { DestroyMenu(menu) };
        qicut_set_status("Windows could not locate the clip menu".to_owned());
        return true;
    }
    let command = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        ) as u32
    };
    unsafe { DestroyMenu(menu) };
    let result = match command {
        QICUT_MENU_SPLIT_CLIP => qicut_editor::qicut_split_selected_clip(),
        QICUT_MENU_RIPPLE_TRIM_START => qicut_editor::qicut_ripple_trim_selected_clip_to_playhead(
            qicut_core::QiCutRippleTrimEdge::Start,
        ),
        QICUT_MENU_RIPPLE_TRIM_END => qicut_editor::qicut_ripple_trim_selected_clip_to_playhead(
            qicut_core::QiCutRippleTrimEdge::End,
        ),
        QICUT_MENU_ROLL_START_EARLIER => qicut_editor::qicut_roll_selected_cut_one_frame(
            qicut_core::QiCutClipTrimEdge::Start,
            -1,
        ),
        QICUT_MENU_ROLL_START_LATER => {
            qicut_editor::qicut_roll_selected_cut_one_frame(qicut_core::QiCutClipTrimEdge::Start, 1)
        }
        QICUT_MENU_ROLL_END_EARLIER => {
            qicut_editor::qicut_roll_selected_cut_one_frame(qicut_core::QiCutClipTrimEdge::End, -1)
        }
        QICUT_MENU_ROLL_END_LATER => {
            qicut_editor::qicut_roll_selected_cut_one_frame(qicut_core::QiCutClipTrimEdge::End, 1)
        }
        QICUT_MENU_TOGGLE_SPEED_MODE => qicut_editor::qicut_toggle_selected_clip_speed_mode(),
        QICUT_MENU_TOGGLE_CLIPS_ENABLED => qicut_editor::qicut_toggle_selected_clips_enabled(),
        QICUT_MENU_COPY_ATTRIBUTES => {
            qicut_editor::qicut_copy_selected_clip_attributes().map(|_| ())
        }
        QICUT_MENU_PASTE_ATTRIBUTES => unsafe {
            qicut_show_clip_attribute_paste_menu(hwnd, Some(point))
        },
        QICUT_MENU_REPLACE_CLIP_ASSET => {
            qicut_editor::qicut_replace_selected_clip_with_selected_asset()
        }
        QICUT_MENU_COPY_CLIPS => qicut_editor::qicut_copy_selected_timeline_clips().map(|_| ()),
        QICUT_MENU_DUPLICATE_CLIPS => qicut_editor::qicut_duplicate_selected_clip(),
        QICUT_MENU_LINK_CLIPS => qicut_editor::qicut_link_selected_clips(),
        QICUT_MENU_UNLINK_CLIPS => qicut_editor::qicut_unlink_selected_clips(),
        QICUT_MENU_COMPOUND_CLIPS => qicut_editor::qicut_compound_selected_clips(),
        QICUT_MENU_DELETE_CLIPS => qicut_editor::qicut_delete_selected_clip(),
        QICUT_MENU_RIPPLE_DELETE_CLIPS => qicut_editor::qicut_ripple_delete_selected_clip(),
        QICUT_MENU_FILL_SELECTED_GAPS => qicut_editor::qicut_fill_selected_clip_gaps(),
        _ => Ok(()),
    };
    if let Err(error) = result {
        qicut_set_status(format!("Clip action failed: {error}"));
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
    true
}
unsafe fn qicut_show_timeline_lane_context_menu(
    hwnd: HWND,
    x: i32,
    y: i32,
    track_id: String,
    at_us: u64,
    gap: Option<(u64, u64)>,
    can_paste: bool,
) -> bool {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        qicut_set_status("Windows could not create the track lane menu".to_owned());
        return true;
    }
    let mut populated = true;
    if gap.is_some() {
        let label = qicut_wide("Close this gap");
        populated = unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_CLOSE_GAP as usize,
                label.as_ptr(),
            ) != 0
        };
    }
    if can_paste {
        if gap.is_some() {
            populated = populated && unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) != 0 };
        }
        let label = qicut_wide("Paste here");
        populated = populated
            && unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_PASTE_AT_POINT as usize,
                    label.as_ptr(),
                ) != 0
            };
    }
    if !populated {
        unsafe { DestroyMenu(menu) };
        qicut_set_status("Windows could not populate the track lane menu".to_owned());
        return true;
    }
    let mut point = POINT { x, y };
    if unsafe { ClientToScreen(hwnd, &mut point) } == 0 {
        unsafe { DestroyMenu(menu) };
        qicut_set_status("Windows could not locate the track lane menu".to_owned());
        return true;
    }
    let command = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        ) as u32
    };
    unsafe { DestroyMenu(menu) };
    let result = match command {
        QICUT_MENU_CLOSE_GAP => gap.map_or_else(
            || Err("The clicked gap is no longer available".to_owned()),
            |(start_us, end_us)| {
                qicut_editor::qicut_close_gap_in_track(track_id.clone(), start_us, end_us)
            },
        ),
        QICUT_MENU_PASTE_AT_POINT => {
            qicut_editor::qicut_paste_timeline_clipboard_at_track(track_id, at_us)
        }
        _ => Ok(()),
    };
    if let Err(error) = result {
        qicut_set_status(format!("Timeline lane action failed: {error}"));
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
    true
}

unsafe fn qicut_choose_transform_projection(
    hwnd: HWND,
    bounds: RECT,
    current: Option<qicut_project::QiCutTransformProjection>,
) -> Option<qicut_project::QiCutTransformProjection> {
    const QICUT_PROJECTION_PERSPECTIVE_COMMAND: i32 = 50_001;
    const QICUT_PROJECTION_ORTHOGRAPHIC_COMMAND: i32 = 50_002;
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        qicut_set_status("Could not open the 3D projection menu".to_owned());
        return None;
    }
    let menu_ready = unsafe {
        AppendMenuW(
            menu,
            MF_STRING
                | if current == Some(qicut_project::QiCutTransformProjection::Perspective) {
                    MF_CHECKED
                } else {
                    0
                },
            QICUT_PROJECTION_PERSPECTIVE_COMMAND as usize,
            qicut_wide("Perspective").as_ptr(),
        ) != 0
            && AppendMenuW(
                menu,
                MF_STRING
                    | if current == Some(qicut_project::QiCutTransformProjection::Orthographic) {
                        MF_CHECKED
                    } else {
                        0
                    },
                QICUT_PROJECTION_ORTHOGRAPHIC_COMMAND as usize,
                qicut_wide("Orthographic").as_ptr(),
            ) != 0
    };
    if !menu_ready {
        unsafe { DestroyMenu(menu) };
        qicut_set_status("Could not populate the 3D projection menu".to_owned());
        return None;
    }
    let mut point = POINT {
        x: bounds.left,
        y: bounds.bottom,
    };
    unsafe { ClientToScreen(hwnd, &mut point) };
    let selected = unsafe {
        TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        )
    };
    unsafe { DestroyMenu(menu) };
    match selected {
        QICUT_PROJECTION_PERSPECTIVE_COMMAND => {
            Some(qicut_project::QiCutTransformProjection::Perspective)
        }
        QICUT_PROJECTION_ORTHOGRAPHIC_COMMAND => {
            Some(qicut_project::QiCutTransformProjection::Orthographic)
        }
        _ => None,
    }
}

unsafe fn qicut_handle_inspector_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let right = client.right;
    let left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    if x < left || y < 47 || y >= timeline_top {
        return false;
    }
    let has_selected_clip =
        qicut_editor::qicut_lock_state().is_some_and(|state| state.selected_clip_id.is_some());
    let has_selected_track_audio = qicut_editor::qicut_selected_track_audio_mix().is_some();
    if !has_selected_clip && !has_selected_track_audio {
        return false;
    }
    let visual_properties =
        has_selected_clip && qicut_editor::qicut_selected_clip_supports_visual_properties();
    if (54..82).contains(&y)
        && let Some((_, (_, mode))) = qicut_workspace_layout::QICUT_INSPECTOR_TABS
            .iter()
            .enumerate()
            .find(|(index, _)| {
                let rect = qicut_workspace_layout::qicut_inspector_tab_bounds(left, right, *index);
                (rect.left..rect.right).contains(&x)
            })
    {
        if !has_selected_clip && *mode != qicut_editor::QiCutDesktopInspectorMode::Audio {
            return true;
        }
        if !visual_properties
            && !matches!(
                mode,
                qicut_editor::QiCutDesktopInspectorMode::Audio
                    | qicut_editor::QiCutDesktopInspectorMode::Animation
            )
        {
            return true;
        }
        qicut_editor::qicut_set_inspector_mode(*mode);
        unsafe {
            if *mode == qicut_editor::QiCutDesktopInspectorMode::Animation && !visual_properties {
                qicut_set_keyframe_property(hwnd, qicut_project::QiCutAnimatedProperty::AudioGain);
            }
            qicut_layout_keyframe_controls(hwnd);
            qicut_sync_text_animation_controls(hwnd);
            qicut_layout_text_animation_controls(hwnd);
            InvalidateRect(hwnd, null(), 0);
        }
        qicut_color_scopes_view::qicut_request_color_scopes(hwnd);
        return true;
    }
    let y = y.saturating_add(
        qicut_editor::qicut_lock_state()
            .filter(|state| {
                state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Transform
            })
            .map_or(0, |_| {
                qicut_editor::QICUT_INSPECTOR_CONTENT_SCROLL
                    .load(std::sync::atomic::Ordering::Relaxed)
                    .clamp(
                        0,
                        qicut_workspace_layout::qicut_transform_inspector_scroll_limit(
                            timeline_top,
                        ),
                    )
            }),
    );
    let inspector_mode = qicut_editor::qicut_lock_state()
        .map(|state| state.inspector_mode)
        .unwrap_or_default();
    if !has_selected_clip {
        if inspector_mode != qicut_editor::QiCutDesktopInspectorMode::Audio {
            return false;
        }
        let adjust_gain = match y {
            156..=179 => Some(true),
            186..=209 => Some(false),
            _ => None,
        };
        let Some(adjust_gain) = adjust_gain else {
            return false;
        };
        let start = left + 100;
        let end = (right - 74).max(start + 8);
        if !(start - 6..=end + 6).contains(&x) {
            return false;
        }
        let fraction = f64::from(x.clamp(start, end) - start) / f64::from(end - start);
        let value = if adjust_gain {
            100.0 * fraction.powi(3)
        } else {
            fraction * 2.0 - 1.0
        };
        if let Err(error) = qicut_editor::qicut_set_selected_track_audio_mix(adjust_gain, value) {
            qicut_set_status(format!("Track audio mix update failed: {error}"));
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    if inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Animation
        && qicut_editor::qicut_selected_composition_layer_animation_target()
    {
        let bounds = qicut_workspace_layout::qicut_transform_projection_bounds_at(
            left,
            right,
            qicut_workspace_layout::QICUT_LAYER_PROJECTION_TOP,
        );
        if (bounds.left..bounds.right).contains(&x) && (bounds.top..bounds.bottom).contains(&y) {
            let current = qicut_editor::qicut_selected_composition_layer_transform_projection();
            let projection = unsafe { qicut_choose_transform_projection(hwnd, bounds, current) };
            if let Some(projection) = projection
                && let Err(error) =
                    qicut_editor::qicut_set_selected_composition_layer_transform_projection(
                        projection,
                    )
            {
                qicut_set_status(format!("3D layer projection edit failed: {error}"));
            }
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return true;
        }
    }
    if inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Animation
        && visual_properties
        && !qicut_editor::qicut_selected_composition_layer_animation_target()
        && let Some(slot_index) =
            qicut_workspace_layout::qicut_clip_motion_slot_at(left, right, x, y)
    {
        let slot = match slot_index {
            0 => QiCutClipMotionSlot::In,
            1 => QiCutClipMotionSlot::Out,
            2 => QiCutClipMotionSlot::Loop,
            _ => return true,
        };
        let bounds = qicut_workspace_layout::qicut_clip_motion_slot_bounds(left, right, slot_index);
        let point = POINT {
            x: bounds.left,
            y: bounds.bottom,
        };
        if let Err(error) =
            qicut_clip_motion_inspector::qicut_show_clip_motion_slot_menu(hwnd, point, slot)
        {
            qicut_set_status(format!("Clip motion menu failed: {error}"));
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    let reset_section_top = match inspector_mode {
        qicut_editor::QiCutDesktopInspectorMode::Color => Some(96),
        qicut_editor::QiCutDesktopInspectorMode::Transform => match y {
            106..=130 => Some(106),
            292..=316 => Some(292),
            456..=480 => Some(456),
            _ => None,
        },
        _ => None,
    };
    if let Some(header_top) = reset_section_top
        && {
            let bounds =
                qicut_workspace_layout::qicut_inspector_reset_bounds(left, right, header_top);
            (bounds.left..bounds.right).contains(&x) && (bounds.top..bounds.bottom).contains(&y)
        }
    {
        let result = match (inspector_mode, header_top) {
            (qicut_editor::QiCutDesktopInspectorMode::Transform, 106) => {
                qicut_editor::qicut_reset_selected_clip_transform()
            }
            (qicut_editor::QiCutDesktopInspectorMode::Transform, 292) => {
                qicut_editor::qicut_reset_selected_clip_color()
            }
            (qicut_editor::QiCutDesktopInspectorMode::Transform, 456) => {
                qicut_editor::qicut_reset_selected_video_stabilization()
            }
            (qicut_editor::QiCutDesktopInspectorMode::Color, 96) => {
                qicut_editor::qicut_reset_selected_clip_color()
            }
            _ => Ok(()),
        };
        if let Err(error) = result {
            qicut_set_status(format!("Inspector reset failed: {error}"));
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    if qicut_editor::qicut_lock_state()
        .is_some_and(|state| state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Color)
        && (128..300).contains(&y)
    {
        use qicut_editor::QiCutDesktopColorProperty as Property;
        let properties = [
            Property::Exposure,
            Property::Contrast,
            Property::Saturation,
            Property::Temperature,
            Property::Tint,
            Property::Highlights,
            Property::Shadows,
        ];
        let row = ((y - 128) / 24) as usize;
        let start = left + 100;
        let end = (right - 74).max(start + 8);
        if (start - 6..end + 6).contains(&x)
            && let Some(property) = properties.get(row)
        {
            let fraction = f64::from(x.clamp(start, end) - start) / f64::from(end - start);
            let limit = if matches!(property, Property::Exposure) {
                4.0
            } else {
                100.0
            };
            if let Err(error) = qicut_editor::qicut_set_selected_clip_color(
                *property,
                (fraction * 2.0 - 1.0) * limit,
            ) {
                qicut_set_status(format!("Color edit failed: {error}"));
            }
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return true;
        }
        let direction = if (right - 56..right - 34).contains(&x) {
            -1
        } else if (right - 30..right - 8).contains(&x) {
            1
        } else {
            return true;
        };
        if let Some(property) = properties.get(row)
            && let Err(error) = qicut_editor::qicut_adjust_selected_clip_color(*property, direction)
        {
            qicut_set_status(format!("Color adjustment failed: {error}"));
        }
        unsafe {
            InvalidateRect(hwnd, null(), 0);
        }
        return true;
    }
    if visual_properties || qicut_editor::qicut_selected_clip_supports_audio_animation() {
        let in_transform_header = visual_properties
            && qicut_editor::qicut_lock_state().is_some_and(|state| {
                state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Transform
                    && (96..=124).contains(&y)
                    && (right - 40..right - 8).contains(&x)
            });
        let in_secondary_mode_menu = qicut_editor::qicut_lock_state().is_some_and(|state| {
            state.inspector_mode != qicut_editor::QiCutDesktopInspectorMode::Transform
                && (qicut_editor::QICUT_INSPECTOR_MODE_TOP
                    ..qicut_editor::QICUT_INSPECTOR_MODE_TOP + 20)
                    .contains(&y)
        });
        if in_transform_header || in_secondary_mode_menu {
            let menu = unsafe { CreatePopupMenu() };
            if menu.is_null() {
                qicut_set_status("Could not open inspector menu".to_owned());
                return true;
            }
            let modes = qicut_workspace_layout::QICUT_INSPECTOR_MODES
                .iter()
                .filter(|(mode, _)| {
                    visual_properties
                        || matches!(
                            mode,
                            qicut_editor::QiCutDesktopInspectorMode::Audio
                                | qicut_editor::QiCutDesktopInspectorMode::Animation
                        )
                })
                .collect::<Vec<_>>();
            let current = qicut_editor::qicut_lock_state().map(|state| state.inspector_mode);
            for (index, (mode, label)) in modes.iter().enumerate() {
                let flags = MF_STRING | if current == Some(*mode) { 8 } else { 0 };
                unsafe { AppendMenuW(menu, flags, index + 1, qicut_ui_wide(label).as_ptr()) };
            }
            const QICUT_MENU_PROJECTION_PERSPECTIVE: u32 = 0xD541;
            const QICUT_MENU_PROJECTION_ORTHOGRAPHIC: u32 = 0xD542;
            let current_projection = if current
                == Some(qicut_editor::QiCutDesktopInspectorMode::Transform)
                && visual_properties
            {
                qicut_editor::qicut_selected_clip_transform_projection()
            } else {
                None
            };
            if let Some(current_projection) = current_projection {
                unsafe {
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                    AppendMenuW(
                        menu,
                        MF_STRING
                            | if current_projection
                                == qicut_project::QiCutTransformProjection::Perspective
                            {
                                MF_CHECKED
                            } else {
                                0
                            },
                        QICUT_MENU_PROJECTION_PERSPECTIVE as usize,
                        qicut_wide("3D Projection · Perspective").as_ptr(),
                    );
                    AppendMenuW(
                        menu,
                        MF_STRING
                            | if current_projection
                                == qicut_project::QiCutTransformProjection::Orthographic
                            {
                                MF_CHECKED
                            } else {
                                0
                            },
                        QICUT_MENU_PROJECTION_ORTHOGRAPHIC as usize,
                        qicut_wide("3D Projection · Orthographic").as_ptr(),
                    );
                }
            }
            let mut point = POINT {
                x: left + 12,
                y: y + 20,
            };
            unsafe { ClientToScreen(hwnd, &mut point) };
            let selected = unsafe {
                TrackPopupMenu(
                    menu,
                    TPM_RETURNCMD | TPM_RIGHTBUTTON,
                    point.x,
                    point.y,
                    0,
                    hwnd,
                    null(),
                )
            };
            unsafe { DestroyMenu(menu) };
            let selected_projection = match selected as u32 {
                QICUT_MENU_PROJECTION_PERSPECTIVE => {
                    Some(qicut_project::QiCutTransformProjection::Perspective)
                }
                QICUT_MENU_PROJECTION_ORTHOGRAPHIC => {
                    Some(qicut_project::QiCutTransformProjection::Orthographic)
                }
                _ => None,
            };
            if let Some(projection) = selected_projection {
                if let Err(error) =
                    qicut_editor::qicut_set_selected_clip_transform_projection(projection)
                {
                    qicut_set_status(format!("3D projection edit failed: {error}"));
                }
                unsafe { InvalidateRect(hwnd, null(), 0) };
                return true;
            }
            if let Some((mode, _)) = selected
                .checked_sub(1)
                .and_then(|index| modes.get(index as usize))
            {
                qicut_editor::qicut_set_inspector_mode(*mode);
                if *mode == qicut_editor::QiCutDesktopInspectorMode::Animation && !visual_properties
                {
                    unsafe {
                        qicut_set_keyframe_property(
                            hwnd,
                            qicut_project::QiCutAnimatedProperty::AudioGain,
                        );
                    }
                }
                if matches!(
                    mode,
                    qicut_editor::QiCutDesktopInspectorMode::Color
                        | qicut_editor::QiCutDesktopInspectorMode::ColorScopes
                        | qicut_editor::QiCutDesktopInspectorMode::ColorWheels
                        | qicut_editor::QiCutDesktopInspectorMode::ColorCurves
                ) {
                    qicut_color_scopes_view::qicut_request_color_scopes(hwnd);
                }
                unsafe {
                    qicut_layout_keyframe_controls(hwnd);
                    qicut_sync_text_animation_controls(hwnd);
                    qicut_layout_text_animation_controls(hwnd);
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            return true;
        }
        let mode = qicut_editor::qicut_lock_state()
            .map(|state| state.inspector_mode)
            .unwrap_or_default();
        let handled = match mode {
            qicut_editor::QiCutDesktopInspectorMode::Audio
            | qicut_editor::QiCutDesktopInspectorMode::Speed => false,
            qicut_editor::QiCutDesktopInspectorMode::Animation => {
                qicut_handle_keyframe_bezier_graph_click(hwnd, x, y, right, timeline_top)
            }
            qicut_editor::QiCutDesktopInspectorMode::TextAnimation => false,
            qicut_editor::QiCutDesktopInspectorMode::LayerEffects => {
                qicut_handle_effect_inspector_click(hwnd, x, y, right, client.bottom, true, false)
            }
            qicut_editor::QiCutDesktopInspectorMode::Color => {
                qicut_handle_color_inspector_click(x, y, right, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::ColorScopes => {
                qicut_color_scopes_view::qicut_handle_scope_click(hwnd, x, y, left, right)
            }
            qicut_editor::QiCutDesktopInspectorMode::ColorWheels => {
                qicut_handle_color_wheels_inspector_click(x, y, right)
            }
            qicut_editor::QiCutDesktopInspectorMode::ColorCurves => {
                qicut_handle_color_curves_inspector_click(hwnd, x, y, right, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::ColorGradeLayers => {
                qicut_handle_color_grade_layers_inspector_click(x, y, right, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::ColorShots => {
                qicut_handle_color_shots_inspector_click(hwnd, x, y, right, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::ColorActivity => {
                qicut_handle_color_activity_inspector_click(hwnd, x, y, right, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::ColorStyles => {
                qicut_handle_color_styles_inspector_click(hwnd, x, y, right, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::Source => false,
            qicut_editor::QiCutDesktopInspectorMode::Effects => {
                qicut_handle_effect_inspector_click(hwnd, x, y, right, client.bottom, false, false)
            }
            qicut_editor::QiCutDesktopInspectorMode::Blend => {
                qicut_handle_blend_inspector_click(y, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::Crop => {
                qicut_handle_crop_inspector_click(x, y, right, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::Mask => {
                qicut_handle_mask_inspector_click(hwnd, x, y, right, client.bottom)
            }
            qicut_editor::QiCutDesktopInspectorMode::Transform => {
                if (478..=502).contains(&y) && (right - 58..right - 10).contains(&x) {
                    if let Err(error) = qicut_editor::qicut_toggle_selected_video_stabilization() {
                        qicut_set_status(format!("Stabilization update failed: {error}"));
                    }
                    true
                } else {
                    qicut_handle_anchor_inspector_click(x, y, right, client.bottom)
                }
            }
        };
        if handled {
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return true;
        }
    }
    let mode = qicut_editor::qicut_lock_state()
        .map(|state| state.inspector_mode)
        .unwrap_or_default();
    if mode == qicut_editor::QiCutDesktopInspectorMode::Audio
        && let Some(adjust_gain) = match y {
            296..=319 => Some(true),
            326..=349 => Some(false),
            _ => None,
        }
    {
        let start = left + 100;
        let end = (right - 74).max(start + 8);
        if !(start - 6..=end + 6).contains(&x) {
            return false;
        }
        let fraction = f64::from(x.clamp(start, end) - start) / f64::from(end - start);
        let value = if adjust_gain {
            100.0 * fraction.powi(3)
        } else {
            fraction * 2.0 - 1.0
        };
        if let Err(error) = qicut_editor::qicut_set_selected_track_audio_mix(adjust_gain, value) {
            qicut_set_status(format!("Track audio mix update failed: {error}"));
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    if mode == qicut_editor::QiCutDesktopInspectorMode::Speed
        && (qicut_workspace_layout::QICUT_SPEED_PRESET_TOP
            ..qicut_workspace_layout::QICUT_SPEED_PRESET_TOP
                + qicut_workspace_layout::QICUT_SPEED_PRESET_HEIGHT)
            .contains(&y)
    {
        let rates = [
            qicut_project::QiCutRational {
                numerator: 1,
                denominator: 2,
            },
            qicut_project::QiCutRational::ONE,
            qicut_project::QiCutRational {
                numerator: 2,
                denominator: 1,
            },
            qicut_project::QiCutRational {
                numerator: 4,
                denominator: 1,
            },
        ];
        if let Some(rate) = rates.iter().enumerate().find_map(|(index, rate)| {
            let bounds = qicut_workspace_layout::qicut_speed_preset_bounds(left, right, index);
            ((bounds.left..bounds.right).contains(&x) && (bounds.top..bounds.bottom).contains(&y))
                .then_some(*rate)
        }) {
            if let Err(error) = qicut_editor::qicut_set_selected_clip_playback_rate(rate) {
                qicut_set_status(format!("Speed preset update failed: {error}"));
            }
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return true;
        }
    }
    if mode == qicut_editor::QiCutDesktopInspectorMode::Transform && visual_properties {
        use qicut_editor::QiCutDesktopColorProperty as Property;
        let rows = [
            (Property::Exposure, 4.0),
            (Property::Contrast, 100.0),
            (Property::Saturation, 100.0),
            (Property::Temperature, 100.0),
        ];
        if (qicut_workspace_layout::QICUT_TRANSFORM_COLOR_SLIDER_TOP..446).contains(&y) {
            let row = ((y - qicut_workspace_layout::QICUT_TRANSFORM_COLOR_SLIDER_TOP)
                / qicut_workspace_layout::QICUT_TRANSFORM_COLOR_SLIDER_ROW_HEIGHT)
                as usize;
            let start = left + 100;
            let end = (right - 74).max(start + 8);
            if let Some((property, limit)) = rows.get(row)
                && (start - 6..end + 6).contains(&x)
            {
                let fraction = f64::from(x.clamp(start, end) - start) / f64::from(end - start);
                if let Err(error) = qicut_editor::qicut_set_selected_clip_color(
                    *property,
                    (fraction * 2.0 - 1.0) * limit,
                ) {
                    qicut_set_status(format!("Color edit failed: {error}"));
                }
                unsafe { InvalidateRect(hwnd, null(), 0) };
                return true;
            }
        }
        let slider = if (212..=239).contains(&y) {
            Some(true)
        } else if (244..=271).contains(&y) {
            Some(false)
        } else {
            None
        };
        if let Some(rotation) = slider {
            let start = left + 100;
            let end = (right - 74).max(start + 8);
            if (start - 6..end + 6).contains(&x) {
                let fraction = f64::from(x.clamp(start, end) - start) / f64::from(end - start);
                let value = if rotation {
                    fraction * 360.0 - 180.0
                } else {
                    fraction
                };
                if let Err(error) =
                    qicut_editor::qicut_set_selected_transform_slider(rotation, value)
                {
                    qicut_set_status(format!("Transform edit failed: {error}"));
                }
                unsafe { InvalidateRect(hwnd, null(), 0) };
                return true;
            }
        }
    }
    let property = if mode == qicut_editor::QiCutDesktopInspectorMode::Audio {
        match y {
            162..=179 => Some(qicut_editor::QiCutDesktopClipProperty::AudioGain),
            186..=203 => Some(qicut_editor::QiCutDesktopClipProperty::AudioPan),
            210..=227 => Some(qicut_editor::QiCutDesktopClipProperty::FadeIn),
            234..=251 => Some(qicut_editor::QiCutDesktopClipProperty::FadeOut),
            _ => None,
        }
    } else if mode == qicut_editor::QiCutDesktopInspectorMode::Speed {
        (162..=179)
            .contains(&y)
            .then_some(qicut_editor::QiCutDesktopClipProperty::PlaybackRate)
    } else if mode == qicut_editor::QiCutDesktopInspectorMode::Transform && visual_properties {
        match y {
            212..=239 => Some(qicut_editor::QiCutDesktopClipProperty::Rotation),
            244..=271 => Some(qicut_editor::QiCutDesktopClipProperty::Opacity),
            _ => None,
        }
    } else if visual_properties {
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
        4 | 5 => {
            let axis = if row == 4 {
                qicut_editor::QiCutDesktopObjectPositionAxis::X
            } else {
                qicut_editor::QiCutDesktopObjectPositionAxis::Y
            };
            let direction = if (right - 56..right - 34).contains(&x) {
                -1
            } else if (right - 30..right - 8).contains(&x) {
                1
            } else {
                return true;
            };
            if let Err(error) =
                qicut_editor::qicut_adjust_selected_clip_object_position(axis, direction)
            {
                qicut_set_status(format!("Framing adjustment failed: {error}"));
            }
            return true;
        }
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

fn qicut_handle_mask_inspector_click(
    hwnd: HWND,
    x: i32,
    y: i32,
    right: i32,
    client_height: i32,
) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_MASK_LIST_TOP, QICUT_INSPECTOR_MASK_ROW_COUNT,
        QICUT_INSPECTOR_MASK_ROW_HEIGHT, QICUT_INSPECTOR_PANEL_TOP, QiCutDesktopMaskField,
        QiCutDesktopMaskRadiusAxis,
    };

    if (QICUT_INSPECTOR_PANEL_TOP - 3..QICUT_INSPECTOR_PANEL_TOP + 18).contains(&y) {
        match qicut_editor::qicut_selected_clip_has_mask() {
            Ok(true) if (right - 160..right - 112).contains(&x) => {
                qicut_open_custom_mask_css_dialog(hwnd);
                return true;
            }
            Ok(true) if (right - 108..right - 60).contains(&x) => {
                if let Err(error) = qicut_editor::qicut_toggle_selected_clip_mask_invert() {
                    qicut_set_status(format!("Mask invert failed: {error}"));
                }
                return true;
            }
            Ok(true) if (right - 56..right - 12).contains(&x) => {
                if let Err(error) = qicut_editor::qicut_clear_selected_clip_mask() {
                    qicut_set_status(format!("Mask clear failed: {error}"));
                }
                return true;
            }
            Ok(false) if (right - 56..right - 12).contains(&x) => {
                if let Err(error) = qicut_editor::qicut_add_selected_clip_mask() {
                    qicut_set_status(format!("Mask creation failed: {error}"));
                }
                return true;
            }
            Ok(false) if (right - 108..right - 60).contains(&x) => {
                qicut_open_custom_mask_css_dialog(hwnd);
                return true;
            }
            Err(error) => {
                qicut_set_status(format!("Mask update failed: {error}"));
                return true;
            }
            _ => {}
        }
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
        let panel_left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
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
        let panel_left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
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
        2 | 3 => {
            let (left_field, right_field) = if row == 2 {
                (QiCutDesktopMaskField::Width, QiCutDesktopMaskField::Height)
            } else {
                (
                    QiCutDesktopMaskField::Rotation,
                    QiCutDesktopMaskField::Feather,
                )
            };
            if let Some(direction) = pair_direction(right - 108, right - 82) {
                qicut_editor::qicut_adjust_selected_clip_mask(left_field, direction)
            } else if let Some(direction) = pair_direction(right - 56, right - 30) {
                qicut_editor::qicut_adjust_selected_clip_mask(right_field, direction)
            } else {
                return true;
            }
        }
        4 => {
            if (right - 164..right - 142).contains(&x) {
                qicut_editor::qicut_cycle_selected_clip_mask_radius_target(-1);
                return true;
            }
            if (right - 138..right - 116).contains(&x) {
                qicut_editor::qicut_cycle_selected_clip_mask_radius_target(1);
                return true;
            }
            let (axis, direction) = if let Some(direction) = pair_direction(right - 108, right - 82)
            {
                (QiCutDesktopMaskRadiusAxis::X, direction)
            } else if let Some(direction) = pair_direction(right - 56, right - 30) {
                (QiCutDesktopMaskRadiusAxis::Y, direction)
            } else {
                return true;
            };
            qicut_editor::qicut_adjust_selected_clip_mask_corner_radius(axis, direction)
        }
        _ => return true,
    };
    if let Err(error) = adjustment {
        qicut_set_status(format!("Mask adjustment failed: {error}"));
    }
    true
}

fn qicut_open_custom_mask_css_dialog(hwnd: HWND) {
    match qicut_editor::qicut_selected_clip_custom_mask_css_snapshot()
        .and_then(|snapshot| qicut_custom_mask_css_dialog::qicut_open(hwnd, snapshot))
    {
        Ok(()) => {}
        Err(error) => qicut_set_status(format!("Custom mask editor failed: {error}")),
    }
}

fn qicut_handle_anchor_inspector_click(x: i32, y: i32, right: i32, client_height: i32) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_ANCHOR_LIST_TOP, QICUT_INSPECTOR_ANCHOR_ROW_HEIGHT,
        QICUT_INSPECTOR_ANCHOR_SECTION_TOP,
    };

    let viewport_bottom = qicut_timeline::qicut_timeline_top(client_height);
    let scroll = qicut_editor::QICUT_INSPECTOR_CONTENT_SCROLL
        .load(std::sync::atomic::Ordering::Relaxed)
        .clamp(
            0,
            qicut_workspace_layout::qicut_transform_inspector_scroll_limit(viewport_bottom),
        );
    let timeline_top = viewport_bottom.saturating_add(scroll);
    if (QICUT_INSPECTOR_ANCHOR_SECTION_TOP - 3..QICUT_INSPECTOR_ANCHOR_SECTION_TOP + 18)
        .contains(&y)
    {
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

unsafe fn qicut_preview_viewport_rect(hwnd: HWND) -> Option<RECT> {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let preview_right =
        (client.right - qicut_editor::qicut_inspector_panel_width(client.right)).max(400);
    qicut_editor::qicut_lock_state().and_then(|state| {
        if state.preview_fullscreen {
            return Some(RECT {
                left: 0,
                top: 0,
                right: client.right,
                bottom: (client.bottom - 72).max(1),
            });
        }
        if state.canvas_panel_open {
            return None;
        }
        Some({
            let filmstrip_top = if qicut_editor::qicut_color_desk_mode(state.inspector_mode) {
                qicut_editor::qicut_preview_color_shot_filmstrip_bounds(client.right, client.bottom)
                    .map(|(_, top, _, _)| top - 8)
                    .unwrap_or(timeline_top)
            } else {
                timeline_top
            };
            let scope_right =
                qicut_paint::qicut_color_scope_sidecar_bounds(&state, client.right, client.bottom)
                    .map_or(preview_right, |bounds| bounds.left - 14);
            qicut_workspace_layout::qicut_program_frame(
                qicut_media_panel_width() + 9,
                scope_right - 3,
                46,
                filmstrip_top,
            )
        })
    })
}

unsafe fn qicut_preview_viewport_contains(hwnd: HWND, x: i32, y: i32) -> bool {
    unsafe { qicut_preview_viewport_rect(hwnd) }.is_some_and(|bounds| {
        (bounds.left..bounds.right).contains(&x) && (bounds.top..bounds.bottom).contains(&y)
    })
}

unsafe fn qicut_review_image_rect(hwnd: HWND) -> Option<(i32, i32, i32, i32)> {
    let target = unsafe { qicut_preview_viewport_rect(hwnd) }?;
    let (image_source_width, image_source_height, zoom, pan_x, pan_y) =
        qicut_editor::qicut_lock_state().and_then(|state| {
            let (width, height) = state
                .preview
                .as_ref()
                .map(|preview| (preview.width, preview.height))
                .or_else(|| {
                    let project = state.project.as_ref()?;
                    let sequence = project.sequences.iter().find(|sequence| {
                        Some(&sequence.id) == state.selected_sequence_id.as_ref()
                    })?;
                    Some((sequence.width, sequence.height))
                })?;
            Some((
                width,
                height,
                state.preview_zoom_percent,
                state.preview_pan_x,
                state.preview_pan_y,
            ))
        })?;
    let image = qicut_workspace_layout::qicut_program_image_bounds_for_zoom(
        target,
        image_source_width,
        image_source_height,
        zoom,
        pan_x,
        pan_y,
    )?;
    Some((image.left, image.top, image.right, image.bottom))
}

unsafe fn qicut_begin_preview_pan_at(hwnd: HWND, lparam: LPARAM) -> bool {
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let Some(viewport) = (unsafe { qicut_preview_viewport_rect(hwnd) }) else {
        return false;
    };
    if !(viewport.left..viewport.right).contains(&x)
        || !(viewport.top..viewport.bottom).contains(&y)
    {
        return false;
    }
    let Some(image) = (unsafe { qicut_review_image_rect(hwnd) }) else {
        return false;
    };
    let max_pan_x = ((image.2 - image.0) - (viewport.right - viewport.left)).max(0) / 2;
    let max_pan_y = ((image.3 - image.1) - (viewport.bottom - viewport.top)).max(0) / 2;
    qicut_editor::qicut_begin_preview_pan(x, y, max_pan_x, max_pan_y)
}

unsafe fn qicut_begin_review_region_drag(hwnd: HWND, lparam: LPARAM) -> bool {
    if !unsafe {
        qicut_preview_viewport_contains(
            hwnd,
            (lparam as i16) as i32,
            ((lparam >> 16) as i16) as i32,
        )
    } {
        return false;
    }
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
    let left = (client.right - qicut_editor::qicut_inspector_panel_width(client.right)).max(390);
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
    let left = (client.right - qicut_editor::qicut_inspector_panel_width(client.right)).max(390);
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

fn qicut_handle_keyframe_bezier_graph_click(
    hwnd: HWND,
    x: i32,
    y: i32,
    right: i32,
    timeline_top: i32,
) -> bool {
    let left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
    let Some(plot) = qicut_editor::qicut_keyframe_bezier_graph_plot_rect(left, right, timeline_top)
    else {
        return false;
    };
    let property = unsafe { qicut_selected_keyframe_property(hwnd) };
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    let curve_editing = state.inspector_keyframe_curve_editing;
    let graph_available = if curve_editing {
        qicut_editor::qicut_keyframe_curve_for_inspector_state(&state, property).is_some()
    } else {
        qicut_editor::qicut_motion_graph_view_for_inspector_state(&state, property, plot).is_some()
    };
    if !graph_available {
        return false;
    }
    drop(state);
    let result = if curve_editing {
        qicut_editor::qicut_begin_keyframe_bezier_graph_drag(property, x, y, plot)
    } else {
        qicut_editor::qicut_begin_motion_graph_drag(property, x, y, plot)
    };
    match result {
        Ok(true) => {
            if !curve_editing
                && let Some(graph_property) = qicut_editor::qicut_motion_graph_drag_property()
            {
                unsafe {
                    qicut_set_keyframe_property(hwnd, graph_property);
                    qicut_sync_keyframe_controls(hwnd);
                }
            }
            unsafe {
                SetCapture(hwnd);
                SetFocus(hwnd);
                InvalidateRect(hwnd, null(), 0);
            }
            true
        }
        Ok(false) => false,
        Err(error) => {
            qicut_set_status(format!(
                "Could not edit {}: {error}",
                if curve_editing {
                    "Bezier easing"
                } else {
                    "motion graph"
                }
            ));
            true
        }
    }
}

fn qicut_handle_color_curves_inspector_click(
    hwnd: HWND,
    x: i32,
    y: i32,
    right: i32,
    client_height: i32,
) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_CURVE_CHANNEL_BUTTON_GAP, QICUT_INSPECTOR_CURVE_CHANNEL_BUTTON_WIDTH,
        QICUT_INSPECTOR_CURVE_CHANNEL_ROW_HEIGHT, QICUT_INSPECTOR_CURVE_CHANNEL_TOP,
        QICUT_INSPECTOR_CURVE_PICKER_TOP,
    };

    let left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
    if (437..458).contains(&y) && (right - 62..right - 10).contains(&x) {
        qicut_color_scopes_view::qicut_retry_color_scopes(hwnd);
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    if (QICUT_INSPECTOR_CURVE_PICKER_TOP..QICUT_INSPECTOR_CURVE_PICKER_TOP + 20).contains(&y) {
        let step = if (right - 58..right - 36).contains(&x) {
            -1
        } else if (right - 30..right - 8).contains(&x) {
            1
        } else {
            return false;
        };
        qicut_editor::qicut_cycle_selected_curve_effect(step);
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    let effects = qicut_editor::qicut_inspector_color_effects(&state);
    let effect = qicut_editor::qicut_curve_effect_selected(&state, &effects)
        .and_then(|index| effects.get(index))
        .cloned();
    drop(state);
    let Some(effect) = effect else {
        return false;
    };
    let channel_rows = match &effect {
        qicut_project::QiCutEffect::RgbCurves { .. } => 1,
        qicut_project::QiCutEffect::HueCurves { .. } => 2,
        _ => return false,
    };
    let channel_bottom = QICUT_INSPECTOR_CURVE_CHANNEL_TOP
        + channel_rows * (QICUT_INSPECTOR_CURVE_CHANNEL_ROW_HEIGHT + 2);
    if (QICUT_INSPECTOR_CURVE_CHANNEL_TOP..channel_bottom).contains(&y) {
        let relative_x = x - (left + 16);
        let column_width =
            QICUT_INSPECTOR_CURVE_CHANNEL_BUTTON_WIDTH + QICUT_INSPECTOR_CURVE_CHANNEL_BUTTON_GAP;
        if relative_x < 0 || relative_x >= 4 * column_width {
            return false;
        }
        let column = relative_x / column_width;
        if relative_x % column_width >= QICUT_INSPECTOR_CURVE_CHANNEL_BUTTON_WIDTH {
            return false;
        }
        let row = (y - QICUT_INSPECTOR_CURVE_CHANNEL_TOP)
            / (QICUT_INSPECTOR_CURVE_CHANNEL_ROW_HEIGHT + 2);
        if (y - QICUT_INSPECTOR_CURVE_CHANNEL_TOP) % (QICUT_INSPECTOR_CURVE_CHANNEL_ROW_HEIGHT + 2)
            >= QICUT_INSPECTOR_CURVE_CHANNEL_ROW_HEIGHT
        {
            return false;
        }
        match &effect {
            qicut_project::QiCutEffect::RgbCurves { .. } if row == 0 => {
                let channel = match column {
                    0 => qicut_editor::QiCutRgbCurveChannel::Master,
                    1 => qicut_editor::QiCutRgbCurveChannel::Red,
                    2 => qicut_editor::QiCutRgbCurveChannel::Green,
                    3 => qicut_editor::QiCutRgbCurveChannel::Blue,
                    _ => return false,
                };
                qicut_editor::qicut_set_rgb_curve_channel(channel);
            }
            qicut_project::QiCutEffect::HueCurves { .. } => {
                let index = row * 4 + column;
                let channel = match index {
                    0 => qicut_editor::QiCutHueCurveChannel::HueHue,
                    1 => qicut_editor::QiCutHueCurveChannel::HueSat,
                    2 => qicut_editor::QiCutHueCurveChannel::HueLum,
                    3 => qicut_editor::QiCutHueCurveChannel::LumSat,
                    4 => qicut_editor::QiCutHueCurveChannel::SatSat,
                    5 => qicut_editor::QiCutHueCurveChannel::LumLum,
                    6 => qicut_editor::QiCutHueCurveChannel::SatLum,
                    7 => qicut_editor::QiCutHueCurveChannel::HueFx,
                    _ => return false,
                };
                qicut_editor::qicut_set_hue_curve_channel(channel);
            }
            _ => return false,
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    let Some((graph_top, graph_height)) =
        qicut_editor::qicut_color_curve_graph_geometry(timeline_top, &effect)
    else {
        return false;
    };
    if x < left || x >= right || !(graph_top..graph_top + graph_height).contains(&y) {
        return false;
    }
    let plot = qicut_editor::qicut_curve_graph_plot_rect_at(left, right, graph_top, graph_height);
    let draw_freehand = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    match qicut_editor::qicut_begin_curve_graph_drag(x, y, plot, draw_freehand) {
        Ok(true) => {
            if qicut_editor::qicut_curve_graph_drag_active() {
                unsafe { SetCapture(hwnd) };
            }
        }
        Ok(false) => {}
        Err(error) => qicut_set_status(format!("Curve edit failed: {error}")),
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
    true
}

fn qicut_active_curve_graph_plot_rect(right: i32, client_height: i32) -> RECT {
    let left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
    let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
    let selected = qicut_editor::qicut_lock_state().and_then(|state| {
        if state.inspector_mode != qicut_editor::QiCutDesktopInspectorMode::ColorCurves {
            return None;
        }
        let effects = qicut_editor::qicut_inspector_color_effects(&state);
        let effect = qicut_editor::qicut_curve_effect_selected(&state, &effects)
            .and_then(|index| effects.get(index))?;
        qicut_editor::qicut_color_curve_graph_geometry(timeline_top, effect)
    });
    if let Some((graph_top, graph_height)) = selected {
        qicut_editor::qicut_curve_graph_plot_rect_at(left, right, graph_top, graph_height)
    } else {
        qicut_editor::qicut_curve_graph_plot_rect(left, right)
    }
}

fn qicut_handle_effect_inspector_click(
    hwnd: HWND,
    x: i32,
    y: i32,
    right: i32,
    client_height: i32,
    layer_mode: bool,
    numeric_entry: bool,
) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_CURVE_GRAPH_HEIGHT, QICUT_INSPECTOR_CURVE_GRAPH_TOP,
        QICUT_INSPECTOR_CURVE_LIST_TOP, QICUT_INSPECTOR_EFFECT_ADD_TOP,
        QICUT_INSPECTOR_EFFECT_ROW_HEIGHT, QICUT_INSPECTOR_LAYER_EFFECT_ADD_TOP,
        QICUT_INSPECTOR_LAYER_EFFECT_LIST_TOP,
    };

    if layer_mode && qicut_editor::qicut_selected_composition_layers().is_empty() {
        return true;
    }
    let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
    let add_top = if layer_mode {
        QICUT_INSPECTOR_LAYER_EFFECT_ADD_TOP
    } else {
        QICUT_INSPECTOR_EFFECT_ADD_TOP
    };
    if timeline_top < add_top + 22 {
        return false;
    }
    let left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
    if (add_top..add_top + 20).contains(&y) {
        let relative_x = x - (left + 46);
        if relative_x < 0 {
            return false;
        }
        let column = relative_x / 29;
        if column >= 7 || relative_x % 29 >= 27 {
            return false;
        }
        if column == 6 {
            let result = if layer_mode {
                qicut_show_composition_layer_effect_menu(hwnd, x, y)
            } else {
                qicut_show_lut_menu(hwnd, x, y)
            };
            if let Err(error) = result {
                qicut_set_status(format!("Effect menu failed: {error}"));
            }
            return true;
        }
        let effect = if layer_mode {
            qicut_layer_effect_for_toolbar(column as usize)
        } else {
            qicut_effect_for_toolbar(column as usize)
        };
        let Some(effect) = effect else {
            return false;
        };
        let result = if layer_mode {
            qicut_editor::qicut_add_selected_composition_layer_effect(effect)
        } else {
            qicut_editor::qicut_add_selected_clip_effect(effect)
        };
        if let Err(error) = result {
            qicut_set_status(format!("Effect edit failed: {error}"));
        }
        return true;
    }
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    let effects = if layer_mode {
        qicut_editor::qicut_selected_composition_layer_effects_in_state(&state)
    } else {
        state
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
            .map_or_else(Vec::new, |clip| clip.visual.effects.clone())
    };
    let list_top = if layer_mode {
        QICUT_INSPECTOR_LAYER_EFFECT_LIST_TOP
    } else {
        qicut_editor::qicut_effect_inspector_list_top(&state, &effects, timeline_top)
    };
    let curve_selected =
        !layer_mode && qicut_editor::qicut_curve_effect_selected(&state, &effects).is_some();
    let effect_scroll = state.inspector_effect_scroll;
    drop(state);
    if curve_selected
        && list_top == QICUT_INSPECTOR_CURVE_LIST_TOP
        && (QICUT_INSPECTOR_CURVE_GRAPH_TOP
            ..QICUT_INSPECTOR_CURVE_GRAPH_TOP + QICUT_INSPECTOR_CURVE_GRAPH_HEIGHT)
            .contains(&y)
    {
        let plot = qicut_editor::qicut_curve_graph_plot_rect(left, right);
        let draw_freehand = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
        match qicut_editor::qicut_begin_curve_graph_drag(x, y, plot, draw_freehand) {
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
    if !layer_mode
        && (right - 136..right - 86).contains(&x)
        && matches!(
            effects.get(effect_index),
            Some(QiCutEffect::ColorMatch { .. })
        )
    {
        if numeric_entry {
            if let Err(error) = qicut_editor::qicut_begin_color_match_value_entry(effect_index) {
                qicut_set_status(format!("Could not edit color match value: {error}"));
            }
        } else {
            match qicut_editor::qicut_begin_color_match_value_drag(
                effect_index,
                x,
                right - 136,
                right - 86,
            ) {
                Ok(()) => unsafe {
                    SetCapture(hwnd);
                },
                Err(error) => qicut_set_status(format!("Could not adjust color match: {error}")),
            }
        }
        unsafe {
            SetFocus(hwnd);
            InvalidateRect(hwnd, null(), 0);
        }
        return true;
    }
    if x < right - 82 {
        let result = if layer_mode {
            Ok(())
        } else if matches!(
            effects.get(effect_index),
            Some(QiCutEffect::ColorMatch { .. })
        ) {
            qicut_editor::qicut_toggle_color_match_parameter(effect_index)
        } else if matches!(
            effects.get(effect_index),
            Some(
                QiCutEffect::ChromaKey { .. }
                    | QiCutEffect::VideoCutout { .. }
                    | QiCutEffect::FaceRetouch { .. }
            )
        ) {
            qicut_editor::qicut_cycle_selected_chroma_key_parameter(effect_index)
        } else {
            qicut_editor::qicut_select_curve_effect(effect_index);
            Ok(())
        };
        if let Err(error) = result {
            qicut_set_status(format!("Effect edit failed: {error}"));
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    let result = if (right - 82..right - 60).contains(&x) {
        if layer_mode {
            qicut_editor::qicut_adjust_selected_composition_layer_effect(effect_index, -1)
        } else {
            qicut_editor::qicut_adjust_selected_clip_effect(effect_index, -1)
        }
    } else if (right - 56..right - 34).contains(&x) {
        if layer_mode {
            qicut_editor::qicut_adjust_selected_composition_layer_effect(effect_index, 1)
        } else {
            qicut_editor::qicut_adjust_selected_clip_effect(effect_index, 1)
        }
    } else if (right - 30..right - 8).contains(&x) {
        if layer_mode {
            qicut_editor::qicut_remove_selected_composition_layer_effect(effect_index)
        } else {
            qicut_editor::qicut_remove_selected_clip_effect(effect_index)
        }
    } else {
        return true;
    };
    if let Err(error) = result {
        qicut_set_status(format!("Effect edit failed: {error}"));
    }
    true
}

unsafe fn qicut_handle_color_match_value_context_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let right = client.right;
    let left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    if x < left
        || !(right - 136..right - 86).contains(&x)
        || y < 47
        || y >= qicut_timeline::qicut_timeline_top(client.bottom)
        || !qicut_editor::qicut_lock_state().is_some_and(|state| {
            state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Effects
        })
    {
        return false;
    }
    qicut_handle_effect_inspector_click(hwnd, x, y, right, client.bottom, false, true)
}

fn qicut_handle_curve_graph_context_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client) };
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let left = (client.right - qicut_editor::qicut_inspector_panel_width(client.right)).max(390);
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    let mode = state.inspector_mode;
    if !matches!(
        mode,
        qicut_editor::QiCutDesktopInspectorMode::Effects
            | qicut_editor::QiCutDesktopInspectorMode::ColorCurves
    ) {
        return false;
    }
    let effects = qicut_editor::qicut_inspector_color_effects(&state);
    let selected_index = qicut_editor::qicut_curve_effect_selected(&state, &effects);
    let selected_effect = selected_index.and_then(|index| effects.get(index)).cloned();
    let graph_is_open = selected_index.is_some()
        && (mode == qicut_editor::QiCutDesktopInspectorMode::ColorCurves
            || qicut_editor::qicut_effect_inspector_list_top(&state, &effects, timeline_top)
                == qicut_editor::QICUT_INSPECTOR_CURVE_LIST_TOP);
    drop(state);
    let plot = if mode == qicut_editor::QiCutDesktopInspectorMode::ColorCurves {
        let Some((graph_top, graph_height)) = selected_effect.as_ref().and_then(|effect| {
            qicut_editor::qicut_color_curve_graph_geometry(timeline_top, effect)
        }) else {
            return false;
        };
        qicut_editor::qicut_curve_graph_plot_rect_at(left, client.right, graph_top, graph_height)
    } else {
        qicut_editor::qicut_curve_graph_plot_rect(left, client.right)
    };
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
    let (luts, used_lut_ids, output_lut_id, selected_curve_channel, selected_hue_curve_channel) = {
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
                QiCutEffect::Lut3d { lut_id }
                | QiCutEffect::ColorInputTransform { lut_id }
                | QiCutEffect::ColorOutputTransform { lut_id } => Some(lut_id.clone()),
                _ => None,
            })
            .collect::<std::collections::HashSet<_>>();
        (
            project.luts.clone(),
            used,
            project.color_management.output_transform_lut_id.clone(),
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
        let input_profile_menu = unsafe { CreatePopupMenu() };
        if input_profile_menu.is_null() {
            return Err("Windows could not create the OpenFilm input profile menu".to_owned());
        }
        let input_profiles = qicut_builtin_input_transform_catalog();
        let mut input_profile_labels = Vec::<Vec<u16>>::with_capacity(input_profiles.len());
        for (index, profile) in input_profiles.iter().enumerate() {
            let Some(command) = u32::try_from(index)
                .ok()
                .and_then(|index| QICUT_MENU_LUT_BUILTIN_INPUT_BASE.checked_add(index))
            else {
                unsafe { DestroyMenu(input_profile_menu) };
                return Err("OpenFilm input profile command is out of range".to_owned());
            };
            input_profile_labels.push(qicut_wide(profile.title));
            let label = input_profile_labels
                .last()
                .ok_or_else(|| "OpenFilm input profile label was not created".to_owned())?;
            if unsafe {
                AppendMenuW(
                    input_profile_menu,
                    MF_STRING,
                    command as usize,
                    label.as_ptr(),
                )
            } == 0
            {
                unsafe { DestroyMenu(input_profile_menu) };
                return Err("Windows could not add an OpenFilm input profile".to_owned());
            }
        }
        labels.push(qicut_wide("OpenFilm Camera / HDR Input"));
        let input_profile_menu_label = labels
            .last()
            .ok_or_else(|| "OpenFilm input profile menu label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_POPUP | MF_STRING,
                input_profile_menu as usize,
                input_profile_menu_label.as_ptr(),
            )
        } == 0
        {
            unsafe { DestroyMenu(input_profile_menu) };
            return Err("Windows could not attach the OpenFilm input profile menu".to_owned());
        }
        let output_profile_menu = unsafe { CreatePopupMenu() };
        if output_profile_menu.is_null() {
            return Err("Windows could not create the OpenFilm display output menu".to_owned());
        }
        let output_profiles = qicut_builtin_output_transform_catalog();
        let mut output_profile_labels = Vec::<Vec<u16>>::with_capacity(output_profiles.len());
        for (index, profile) in output_profiles.iter().enumerate() {
            let Some(command) = u32::try_from(index)
                .ok()
                .and_then(|index| QICUT_MENU_LUT_BUILTIN_OUTPUT_BASE.checked_add(index))
            else {
                unsafe { DestroyMenu(output_profile_menu) };
                return Err("OpenFilm output profile command is out of range".to_owned());
            };
            output_profile_labels.push(qicut_wide(profile.title));
            let label = output_profile_labels
                .last()
                .ok_or_else(|| "OpenFilm output profile label was not created".to_owned())?;
            if unsafe {
                AppendMenuW(
                    output_profile_menu,
                    MF_STRING,
                    command as usize,
                    label.as_ptr(),
                )
            } == 0
            {
                unsafe { DestroyMenu(output_profile_menu) };
                return Err("Windows could not add an OpenFilm output profile".to_owned());
            }
        }
        labels.push(qicut_wide("OpenFilm Display Output (selected clip)"));
        let output_profile_menu_label = labels
            .last()
            .ok_or_else(|| "OpenFilm output profile menu label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_POPUP | MF_STRING,
                output_profile_menu as usize,
                output_profile_menu_label.as_ptr(),
            )
        } == 0
        {
            unsafe { DestroyMenu(output_profile_menu) };
            return Err("Windows could not attach the OpenFilm output profile menu".to_owned());
        }
        labels.push(qicut_wide("Add OpenFilm Glow"));
        let glow_label = labels
            .last()
            .ok_or_else(|| "OpenFilm glow label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_ADD_CSS_GLOW as usize,
                glow_label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the OpenFilm glow menu item".to_owned());
        }
        labels.push(qicut_wide("Add CSS Drop Shadow"));
        let drop_shadow_label = labels
            .last()
            .ok_or_else(|| "CSS drop-shadow label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_ADD_CSS_DROP_SHADOW as usize,
                drop_shadow_label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the CSS drop-shadow menu item".to_owned());
        }
        labels.push(qicut_wide("Add RGB Curves"));
        let rgb_curve_label = labels
            .last()
            .ok_or_else(|| "RGB curves label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_ADD_RGB_CURVES as usize,
                rgb_curve_label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the RGB curves menu item".to_owned());
        }
        labels.push(qicut_wide("Add Hue Curves"));
        let hue_curve_label = labels
            .last()
            .ok_or_else(|| "Hue curves label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_ADD_HUE_CURVES as usize,
                hue_curve_label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the hue curves menu item".to_owned());
        }
        labels.push(qicut_wide("Add Chroma Key (green)"));
        let chroma_key_label = labels
            .last()
            .ok_or_else(|| "Chroma key label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_ADD_CHROMA_KEY as usize,
                chroma_key_label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the chroma key menu item".to_owned());
        }
        labels.push(qicut_wide("Add AI Video Cutout (Portrait)"));
        let video_cutout_label = labels
            .last()
            .ok_or_else(|| "AI video cutout label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_ADD_VIDEO_CUTOUT as usize,
                video_cutout_label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the AI video cutout menu item".to_owned());
        }
        labels.push(qicut_wide("Add AI Face Retouch"));
        let face_retouch_label = labels
            .last()
            .ok_or_else(|| "AI face-retouch label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_ADD_FACE_RETOUCH as usize,
                face_retouch_label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the AI face-retouch menu item".to_owned());
        }
        labels.push(qicut_wide("Set Face Makeup Colors..."));
        let face_retouch_colors_label = labels
            .last()
            .ok_or_else(|| "Face makeup color label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_FACE_RETOUCH_COLORS as usize,
                face_retouch_colors_label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the face makeup color menu item".to_owned());
        }
        if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
            return Err("Windows could not add a color tools separator".to_owned());
        }
        labels.push(qicut_wide("Auto Balance Selected Clip"));
        let balance_label = labels
            .last()
            .ok_or_else(|| "Color balance menu label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_COLOR_BALANCE as usize,
                balance_label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the color balance menu item".to_owned());
        }
        let filter_menu = unsafe { CreatePopupMenu() };
        if filter_menu.is_null() {
            return Err("Windows could not create the OpenFilm filter submenu".to_owned());
        }
        let filter_catalog = qicut_openfilm_filter_catalog();
        let mut filter_labels = Vec::<Vec<u16>>::with_capacity(filter_catalog.len());
        for (index, filter) in filter_catalog.iter().enumerate() {
            let Some(command) = u32::try_from(index)
                .ok()
                .and_then(|index| QICUT_MENU_OPENFILM_FILTER_BASE.checked_add(index))
            else {
                unsafe { DestroyMenu(filter_menu) };
                return Err("OpenFilm filter menu command is out of range".to_owned());
            };
            let title = filter
                .names
                .get("en")
                .or_else(|| filter.names.get("zh-CN"))
                .map(String::as_str)
                .unwrap_or(&filter.id);
            filter_labels.push(qicut_wide(&format!(
                "Add to selection: {title}  [{}]",
                filter.id
            )));
            let label = filter_labels
                .last()
                .ok_or_else(|| "OpenFilm filter label was not created".to_owned())?;
            if unsafe { AppendMenuW(filter_menu, MF_STRING, command as usize, label.as_ptr()) } == 0
            {
                unsafe { DestroyMenu(filter_menu) };
                return Err("Windows could not add an OpenFilm filter preset".to_owned());
            }
        }
        labels.push(qicut_wide("OpenFilm Picture Filters"));
        let filter_menu_label = labels
            .last()
            .ok_or_else(|| "OpenFilm filter submenu label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_POPUP | MF_STRING,
                filter_menu as usize,
                filter_menu_label.as_ptr(),
            )
        } == 0
        {
            unsafe { DestroyMenu(filter_menu) };
            return Err("Windows could not attach the OpenFilm filter submenu".to_owned());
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
            labels.push(qicut_wide(&format!(
                "{marker} Grade {label} channel (curves and color match)"
            )));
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
        labels.push(qicut_wide(
            "Export selected clip's static grade as 65³ .cube…",
        ));
        let export_label = labels
            .last()
            .ok_or_else(|| "LUT export menu label was not created".to_owned())?;
        if unsafe {
            AppendMenuW(
                menu,
                MF_STRING,
                QICUT_MENU_LUT_EXPORT as usize,
                export_label.as_ptr(),
            )
        } == 0
        {
            return Err("Windows could not add the LUT export menu item".to_owned());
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
                let input_command = u32::try_from(index)
                    .ok()
                    .and_then(|index| QICUT_MENU_LUT_INPUT_BASE.checked_add(index));
                if let Some(command) = input_command {
                    labels.push(qicut_wide(&format!(
                        "Set input transform: {title}  [{id}]",
                        id = lut.id
                    )));
                    let label = labels
                        .last()
                        .ok_or_else(|| "Input transform label missing".to_owned())?;
                    if unsafe { AppendMenuW(menu, MF_STRING, command as usize, label.as_ptr()) }
                        == 0
                    {
                        return Err("Windows could not add an input transform".to_owned());
                    }
                }
                let clip_output_command = u32::try_from(index)
                    .ok()
                    .and_then(|index| QICUT_MENU_LUT_CLIP_OUTPUT_BASE.checked_add(index));
                if let Some(command) = clip_output_command {
                    labels.push(qicut_wide(&format!(
                        "Set selected clip output transform: {title}  [{id}]",
                        id = lut.id
                    )));
                    let label = labels
                        .last()
                        .ok_or_else(|| "Clip output transform label missing".to_owned())?;
                    if unsafe { AppendMenuW(menu, MF_STRING, command as usize, label.as_ptr()) }
                        == 0
                    {
                        return Err("Windows could not add a clip output transform".to_owned());
                    }
                }
                let output_command = u32::try_from(index)
                    .ok()
                    .and_then(|index| QICUT_MENU_LUT_OUTPUT_BASE.checked_add(index));
                if let Some(command) = output_command {
                    let marker = if output_lut_id.as_deref() == Some(&lut.id) {
                        "• "
                    } else {
                        ""
                    };
                    labels.push(qicut_wide(&format!(
                        "{marker}Set project output: {title}  [{id}]",
                        id = lut.id
                    )));
                    let label = labels
                        .last()
                        .ok_or_else(|| "Output transform label missing".to_owned())?;
                    if unsafe { AppendMenuW(menu, MF_STRING, command as usize, label.as_ptr()) }
                        == 0
                    {
                        return Err("Windows could not add a project output transform".to_owned());
                    }
                }
            }
            if unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, null()) } == 0 {
                return Err("Windows could not add color transform reset actions".to_owned());
            }
            labels.push(qicut_wide("Clear selected clip input transform"));
            let clear_input_label = labels
                .last()
                .ok_or_else(|| "Input reset label missing".to_owned())?;
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_LUT_CLEAR_INPUT as usize,
                    clear_input_label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add the input transform reset".to_owned());
            }
            labels.push(qicut_wide("Clear project output transform"));
            let clear_output_label = labels
                .last()
                .ok_or_else(|| "Output reset label missing".to_owned())?;
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_LUT_CLEAR_OUTPUT as usize,
                    clear_output_label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add the output transform reset".to_owned());
            }
            labels.push(qicut_wide("Clear selected clip output transform"));
            let clear_clip_output_label = labels
                .last()
                .ok_or_else(|| "Clip output reset label missing".to_owned())?;
            if unsafe {
                AppendMenuW(
                    menu,
                    MF_STRING,
                    QICUT_MENU_LUT_CLEAR_CLIP_OUTPUT as usize,
                    clear_clip_output_label.as_ptr(),
                )
            } == 0
            {
                return Err("Windows could not add the clip output transform reset".to_owned());
            }
            let removable = luts
                .iter()
                .enumerate()
                .filter(|(_, lut)| {
                    !used_lut_ids.contains(&lut.id)
                        && output_lut_id.as_deref() != Some(lut.id.as_str())
                })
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
    } else if command == QICUT_MENU_LUT_EXPORT {
        if let Some(path) =
            unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::ExportCubeLut) }
        {
            qicut_editor::qicut_spawn_lut_export(hwnd, path)?;
        }
    } else if command == QICUT_MENU_ADD_CSS_GLOW {
        qicut_editor::qicut_add_selected_clip_effect(QiCutEffect::CssGlow { sigma_px: 0.0 })?;
    } else if command == QICUT_MENU_ADD_CSS_DROP_SHADOW {
        qicut_editor::qicut_add_selected_clip_effect(QiCutEffect::CssDropShadow {
            offset_x_px: 4.0,
            offset_y_px: 4.0,
            sigma_px: 4.0,
            spread_px: 0.0,
            inset: false,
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
            algorithm: qicut_project::QiCutChromaKeyAlgorithm::FfmpegYuv,
            edge: 0.0,
            shrink: 0.0,
            despill: 0.0,
        })?;
    } else if command == QICUT_MENU_ADD_VIDEO_CUTOUT {
        qicut_editor::qicut_add_selected_clip_effect(QiCutEffect::VideoCutout {
            model: qicut_project::QiCutVideoCutoutModel::Portrait,
            edge: 0.25,
            shrink: 0.0,
            temporal_stability: 0.0,
        })?;
    } else if command == QICUT_MENU_ADD_FACE_RETOUCH {
        qicut_editor::qicut_add_selected_clip_effect(QiCutEffect::FaceRetouch {
            smooth: 0.25,
            light: 0.0,
            warm: 0.0,
            rosy: 0.0,
            detail: 0.0,
            even: 0.0,
            blemish: 0.0,
            highlights: 0.0,
            dark_circles: 0.0,
            eye_bright: 0.0,
            teeth: 0.0,
            slim: 0.0,
            jaw: 0.0,
            chin: 0.0,
            eyes: 0.0,
            nose: 0.0,
            lip: 0.0,
            blush: 0.0,
            shadow: 0.0,
            quality: 0.0,
            protect_glasses: 1.0,
            lip_color: "#A62138".to_owned(),
            blush_color: "#C45970".to_owned(),
            shadow_color: "#72505B".to_owned(),
            texture_retention: 0.6,
        })?;
    } else if command == QICUT_MENU_FACE_RETOUCH_COLORS {
        unsafe { qicut_edit_face_retouch_colors(hwnd)? };
    } else if command == QICUT_MENU_COLOR_BALANCE {
        qicut_color_balance_view::qicut_request_color_balance(hwnd);
    } else if (QICUT_MENU_OPENFILM_FILTER_BASE
        ..QICUT_MENU_OPENFILM_FILTER_BASE + QICUT_OPENFILM_FILTER_COUNT)
        .contains(&command)
    {
        let index = (command - QICUT_MENU_OPENFILM_FILTER_BASE) as usize;
        if let Some(filter) = qicut_openfilm_filter_catalog().get(index) {
            let effect =
                qicut_openfilm_filter_effect(&filter.id, 1.0).map_err(|error| error.to_string())?;
            qicut_editor::qicut_add_selected_clip_effect(effect)?;
        }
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
    } else if (QICUT_MENU_LUT_BUILTIN_INPUT_BASE
        ..QICUT_MENU_LUT_BUILTIN_INPUT_BASE + qicut_builtin_input_transform_catalog().len() as u32)
        .contains(&command)
    {
        let index = (command - QICUT_MENU_LUT_BUILTIN_INPUT_BASE) as usize;
        if let Some(profile) = qicut_builtin_input_transform_catalog().get(index) {
            qicut_editor::qicut_spawn_builtin_input_transform(hwnd, profile.id.to_owned())?;
        }
    } else if (QICUT_MENU_LUT_BUILTIN_OUTPUT_BASE
        ..QICUT_MENU_LUT_BUILTIN_OUTPUT_BASE
            + qicut_builtin_output_transform_catalog().len() as u32)
        .contains(&command)
    {
        let index = (command - QICUT_MENU_LUT_BUILTIN_OUTPUT_BASE) as usize;
        if let Some(profile) = qicut_builtin_output_transform_catalog().get(index) {
            qicut_editor::qicut_spawn_builtin_output_transform(hwnd, profile.id.to_owned())?;
        }
    } else if command == QICUT_MENU_LUT_CLEAR_INPUT {
        qicut_editor::qicut_set_selected_clip_input_color_transform(None)?;
    } else if command == QICUT_MENU_LUT_CLEAR_OUTPUT {
        qicut_editor::qicut_set_project_output_color_transform(None)?;
    } else if command == QICUT_MENU_LUT_CLEAR_CLIP_OUTPUT {
        qicut_editor::qicut_set_selected_clip_output_color_transform(None)?;
    } else if (QICUT_MENU_LUT_INPUT_BASE..QICUT_MENU_LUT_OUTPUT_BASE).contains(&command) {
        let index = (command - QICUT_MENU_LUT_INPUT_BASE) as usize;
        if let Some(lut) = luts.get(index) {
            qicut_editor::qicut_set_selected_clip_input_color_transform(Some(lut.id.clone()))?;
        }
    } else if (QICUT_MENU_LUT_OUTPUT_BASE..QICUT_MENU_LUT_CLIP_OUTPUT_BASE).contains(&command) {
        let index = (command - QICUT_MENU_LUT_OUTPUT_BASE) as usize;
        if let Some(lut) = luts.get(index) {
            qicut_editor::qicut_set_project_output_color_transform(Some(lut.id.clone()))?;
        }
    } else if (QICUT_MENU_LUT_CLIP_OUTPUT_BASE..QICUT_MENU_LUT_CLEAR_INPUT).contains(&command) {
        let index = (command - QICUT_MENU_LUT_CLIP_OUTPUT_BASE) as usize;
        if let Some(lut) = luts.get(index) {
            qicut_editor::qicut_set_selected_clip_output_color_transform(Some(lut.id.clone()))?;
        }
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

fn qicut_show_composition_layer_effect_menu(hwnd: HWND, x: i32, y: i32) -> Result<(), String> {
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return Err("Windows could not create the layer filter menu".to_owned());
    }
    let result = (|| {
        let options = [
            "Add CSS blur",
            "Add CSS drop shadow",
            "Add OpenFilm glow",
            "Add CSS brightness",
            "Add CSS contrast",
            "Add CSS saturate",
            "Add CSS hue rotate",
            "Add CSS grayscale",
            "Add CSS sepia",
            "Add CSS invert",
        ];
        let mut labels = Vec::with_capacity(options.len());
        for (index, option) in options.into_iter().enumerate() {
            let command = QICUT_MENU_LAYER_FILTER_BASE + index as u32;
            labels.push(qicut_wide(option));
            let label = labels
                .last()
                .ok_or_else(|| "Layer filter label was not created".to_owned())?;
            if unsafe { AppendMenuW(menu, MF_STRING, command as usize, label.as_ptr()) } == 0 {
                return Err("Windows could not add a composition layer filter".to_owned());
            }
        }
        let mut point = POINT { x, y };
        if unsafe { ClientToScreen(hwnd, &mut point) } == 0 {
            return Err("Windows could not position the layer filter menu".to_owned());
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
    let effect = match command.checked_sub(QICUT_MENU_LAYER_FILTER_BASE) {
        Some(0) => Some(QiCutEffect::GaussianBlur { sigma_px: 0.0 }),
        Some(1) => Some(QiCutEffect::CssDropShadow {
            offset_x_px: 4.0,
            offset_y_px: 4.0,
            sigma_px: 4.0,
            spread_px: 0.0,
            inset: false,
            color: "000000".to_owned(),
            alpha: 0.65,
        }),
        Some(2) => Some(QiCutEffect::CssGlow { sigma_px: 0.0 }),
        Some(3) => Some(QiCutEffect::FilterBrightness { factor: 1.0 }),
        Some(4) => Some(QiCutEffect::FilterContrast { factor: 1.0 }),
        Some(5) => Some(QiCutEffect::FilterSaturation { factor: 1.0 }),
        Some(6) => Some(QiCutEffect::Hue { degrees: 0.0 }),
        Some(7) => Some(QiCutEffect::FilterGrayscale { amount: 0.0 }),
        Some(8) => Some(QiCutEffect::FilterSepia { amount: 0.0 }),
        Some(9) => Some(QiCutEffect::FilterInvert { amount: 0.0 }),
        _ => None,
    };
    if let Some(effect) = effect {
        qicut_editor::qicut_add_selected_composition_layer_effect(effect)?;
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
        let left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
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
    let left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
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

fn qicut_handle_color_grade_layers_inspector_click(
    x: i32,
    y: i32,
    right: i32,
    client_height: i32,
) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_COLOR_GRADE_ACTION_TOP, QICUT_INSPECTOR_COLOR_GRADE_LIST_TOP,
        QICUT_INSPECTOR_COLOR_GRADE_ROW_HEIGHT,
    };

    let left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
    if x < left || x >= right {
        return false;
    }
    if (QICUT_INSPECTOR_COLOR_GRADE_ACTION_TOP..QICUT_INSPECTOR_COLOR_GRADE_ACTION_TOP + 22)
        .contains(&y)
    {
        let operation: Option<fn() -> Result<(), String>> = if (left + 12..left + 82).contains(&x) {
            Some(qicut_editor::qicut_add_shared_color_grade_layer)
        } else if (left + 92..left + 162).contains(&x) {
            Some(qicut_editor::qicut_toggle_selected_color_grade_layer_attachment)
        } else if (right - 82..right - 12).contains(&x) {
            Some(qicut_editor::qicut_remove_inspector_color_grade_layer)
        } else {
            None
        };
        if let Some(operation) = operation
            && let Err(error) = operation()
        {
            qicut_set_status(format!("Color grade layer edit failed: {error}"));
        }
        return true;
    }
    if y < QICUT_INSPECTOR_COLOR_GRADE_LIST_TOP {
        return false;
    }
    let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
    if y >= timeline_top {
        return false;
    }
    let visible_rows = (timeline_top - 10 - QICUT_INSPECTOR_COLOR_GRADE_LIST_TOP).max(0)
        / QICUT_INSPECTOR_COLOR_GRADE_ROW_HEIGHT;
    if visible_rows == 0 {
        return false;
    }
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    let Some(project) = state.project.as_ref() else {
        return false;
    };
    let total_rows = project.color_grade_layers.len() + 1;
    let first_row = state
        .inspector_effect_scroll
        .min(total_rows.saturating_sub(visible_rows as usize));
    let visible_index = ((y - QICUT_INSPECTOR_COLOR_GRADE_LIST_TOP)
        / QICUT_INSPECTOR_COLOR_GRADE_ROW_HEIGHT) as usize;
    if visible_index >= visible_rows as usize {
        return false;
    }
    let row_index = first_row + visible_index;
    let layer_id = if row_index == 0 {
        None
    } else {
        project
            .color_grade_layers
            .get(row_index - 1)
            .map(|layer| layer.id.clone())
    };
    drop(state);
    if let Err(error) = qicut_editor::qicut_select_inspector_color_grade_layer(layer_id) {
        qicut_set_status(format!("Could not select shared color grade: {error}"));
    }
    true
}

fn qicut_handle_color_shot_pick_click(hwnd: HWND, lparam: LPARAM) -> bool {
    let x = (lparam as i16) as i32;
    let y = ((lparam >> 16) as i16) as i32;
    let mut client = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut client) } == 0 {
        return false;
    }

    let (inside_pick_area, target_clip_id) = {
        let Some(state) = qicut_editor::qicut_lock_state() else {
            return false;
        };
        if state.color_shot_pick.is_none() {
            return false;
        }
        let inside_preview_strip =
            qicut_editor::qicut_preview_color_shot_filmstrip_bounds(client.right, client.bottom)
                .is_some_and(|(left, top, right, bottom)| {
                    (left..right).contains(&x) && (top..bottom).contains(&y)
                });
        let inspector_left =
            (client.right - qicut_editor::qicut_inspector_panel_width(client.right)).max(390);
        let inside_inspector_strip = state.inspector_mode
            == qicut_editor::QiCutDesktopInspectorMode::ColorShots
            && (inspector_left..client.right).contains(&x)
            && (qicut_editor::QICUT_INSPECTOR_COLOR_SHOT_LIST_TOP
                ..qicut_timeline::qicut_timeline_top(client.bottom))
                .contains(&y);
        let inside_pick_area = inside_preview_strip || inside_inspector_strip;
        let target_clip_id = if inside_pick_area {
            qicut_editor::qicut_color_shot_pick_target_at(&state, client.right, client.bottom, x, y)
        } else {
            None
        };
        (inside_pick_area, target_clip_id)
    };
    if !inside_pick_area {
        return false;
    }
    let Some(target_clip_id) = target_clip_id else {
        qicut_set_status("Choose a target shot card".to_owned());
        return true;
    };

    match qicut_editor::qicut_complete_color_shot_pick(&target_clip_id) {
        Ok(qicut_editor::QiCutDesktopColorShotPickOutcome::NotPicking) => return false,
        Ok(qicut_editor::QiCutDesktopColorShotPickOutcome::SameShot) => {}
        Ok(qicut_editor::QiCutDesktopColorShotPickOutcome::Match) => {
            qicut_color_match_view::qicut_request_color_match(hwnd);
        }
        Ok(qicut_editor::QiCutDesktopColorShotPickOutcome::Copy) => {
            match qicut_editor::qicut_copy_selected_color_grade() {
                Ok(()) => {
                    if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                        qicut_set_status(format!("Color grade copied; preview failed: {error}"));
                    }
                }
                Err(error) => qicut_set_status(format!("Color grade copy failed: {error}")),
            }
        }
        Err(error) => qicut_set_status(format!("Color shot target failed: {error}")),
    }
    true
}

fn qicut_handle_color_shots_inspector_click(
    hwnd: HWND,
    x: i32,
    y: i32,
    right: i32,
    client_height: i32,
) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_COLOR_SHOT_ACTION_TOP, QICUT_INSPECTOR_COLOR_SHOT_CARD_GAP,
        QICUT_INSPECTOR_COLOR_SHOT_CARD_HEIGHT, QICUT_INSPECTOR_COLOR_SHOT_CARD_WIDTH,
        QICUT_INSPECTOR_COLOR_SHOT_LIST_TOP, QICUT_INSPECTOR_COLOR_SHOT_QUICK_ACTION_TOP,
        QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT,
    };

    let left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
    if x < left || x >= right {
        return false;
    }
    if (QICUT_INSPECTOR_COLOR_SHOT_ACTION_TOP..QICUT_INSPECTOR_COLOR_SHOT_ACTION_TOP + 22)
        .contains(&y)
    {
        let picking = qicut_editor::qicut_lock_state()
            .and_then(|state| state.color_shot_pick.as_ref().map(|(mode, _)| *mode));
        let (result, render_preview) = if (left + 10..left + 72).contains(&x) {
            if picking == Some(qicut_editor::QiCutDesktopColorShotPickMode::Copy) {
                (
                    qicut_editor::qicut_prepare_color_shot_copy_all()
                        .and_then(|()| qicut_editor::qicut_copy_selected_color_grade())
                        .map(|()| qicut_editor::qicut_finish_color_shot_copy_all()),
                    true,
                )
            } else if picking.is_some() {
                return true;
            } else {
                (
                    qicut_editor::qicut_set_color_reference_from_selected(),
                    false,
                )
            }
        } else if (left + 76..left + 124).contains(&x) {
            if picking.is_some() {
                return true;
            }
            qicut_editor::qicut_clear_color_reference();
            (Ok(()), false)
        } else if (left + 128..left + 182).contains(&x) {
            (
                qicut_editor::qicut_toggle_color_shot_pick(
                    qicut_editor::QiCutDesktopColorShotPickMode::Match,
                ),
                false,
            )
        } else if (left + 186..right - 8).contains(&x) {
            (
                qicut_editor::qicut_toggle_color_shot_pick(
                    qicut_editor::QiCutDesktopColorShotPickMode::Copy,
                ),
                false,
            )
        } else {
            return true;
        };
        if let Err(error) = result {
            qicut_set_status(format!("Color reference operation failed: {error}"));
        } else if render_preview && let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
            qicut_set_status(format!("Color grade copied; preview failed: {error}"));
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    if (QICUT_INSPECTOR_COLOR_SHOT_QUICK_ACTION_TOP
        ..QICUT_INSPECTOR_COLOR_SHOT_QUICK_ACTION_TOP + 22)
        .contains(&y)
    {
        if qicut_editor::qicut_lock_state().is_some_and(|state| state.color_shot_pick.is_some()) {
            return true;
        }
        if (left + 10..left + 72).contains(&x) {
            qicut_color_balance_view::qicut_request_color_balance(hwnd);
        } else if (left + 76..left + 124).contains(&x) {
            match qicut_editor::qicut_reset_selected_color_grade() {
                Ok(()) => {
                    if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                        qicut_set_status(format!("Color grade reset; preview failed: {error}"));
                    }
                }
                Err(error) => qicut_set_status(format!("Color grade reset failed: {error}")),
            }
        } else if (left + 128..right - 8).contains(&x)
            && let Some(path) =
                unsafe { qicut_choose_file(hwnd, QiCutFileDialogPurpose::ExportCubeLut) }
            && let Err(error) = qicut_editor::qicut_spawn_lut_export(hwnd, path)
        {
            qicut_set_status(format!("Color LUT export failed: {error}"));
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    if y < QICUT_INSPECTOR_COLOR_SHOT_LIST_TOP {
        return false;
    }
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    let shots = qicut_editor::qicut_color_shots(&state);
    let strip_top = qicut_editor::qicut_color_shot_list_top(
        qicut_editor::qicut_color_shot_comparison_ids(&state, &shots).is_some(),
    );
    if y < strip_top {
        return true;
    }
    let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
    if y >= timeline_top {
        return false;
    }
    if y < strip_top + QICUT_INSPECTOR_COLOR_SHOT_CARD_HEIGHT {
        let visible_count = qicut_editor::qicut_color_shot_strip_visible_count(left, right);
        let first_shot = state
            .inspector_color_shot_strip_scroll
            .min(shots.len().saturating_sub(visible_count));
        let stride = QICUT_INSPECTOR_COLOR_SHOT_CARD_WIDTH + QICUT_INSPECTOR_COLOR_SHOT_CARD_GAP;
        let relative_x = x - (left + 12);
        if relative_x < 0 {
            return true;
        }
        let visible_index = (relative_x / stride) as usize;
        if visible_index >= visible_count
            || relative_x % stride >= QICUT_INSPECTOR_COLOR_SHOT_CARD_WIDTH
        {
            return true;
        }
        let Some(shot) = shots.get(first_shot + visible_index) else {
            return true;
        };
        let clip_id = shot.clip_id.clone();
        drop(state);
        let additive = unsafe { GetKeyState(VK_CONTROL as i32) } < 0
            || unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
        match qicut_editor::qicut_select_color_shot(clip_id, additive) {
            Ok(()) => {
                if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                    qicut_set_status(format!("Shot selected; preview failed: {error}"));
                }
            }
            Err(error) => qicut_set_status(format!("Could not select color shot: {error}")),
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    let list_top = strip_top + QICUT_INSPECTOR_COLOR_SHOT_CARD_HEIGHT + 6;
    let visible_rows =
        (timeline_top - 10 - list_top).max(0) / QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT;
    if visible_rows == 0 {
        return false;
    }
    let first_row = state
        .inspector_color_shot_scroll
        .min(shots.len().saturating_sub(visible_rows as usize));
    let visible_index = ((y - list_top) / QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT) as usize;
    if visible_index >= visible_rows as usize {
        return false;
    }
    let Some(shot) = shots.get(first_row + visible_index) else {
        return false;
    };
    let clip_id = shot.clip_id.clone();
    drop(state);
    let additive = unsafe { GetKeyState(VK_CONTROL as i32) } < 0
        || unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    match qicut_editor::qicut_select_color_shot(clip_id, additive) {
        Ok(()) => {
            if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                qicut_set_status(format!("Shot selected; preview failed: {error}"));
            }
        }
        Err(error) => qicut_set_status(format!("Could not select color shot: {error}")),
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
    true
}

fn qicut_handle_color_activity_inspector_click(
    hwnd: HWND,
    x: i32,
    y: i32,
    right: i32,
    client_height: i32,
) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_COLOR_ACTIVITY_LIST_TOP, QICUT_INSPECTOR_COLOR_ACTIVITY_ROW_HEIGHT,
    };

    let left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
    let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
    if x < left || x >= right || y < QICUT_INSPECTOR_COLOR_ACTIVITY_LIST_TOP || y >= timeline_top {
        return false;
    }
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    let visible_rows = (timeline_top - 10 - QICUT_INSPECTOR_COLOR_ACTIVITY_LIST_TOP).max(0)
        / QICUT_INSPECTOR_COLOR_ACTIVITY_ROW_HEIGHT;
    if visible_rows == 0 || state.color_activity.is_empty() {
        return true;
    }
    let first = state.color_activity_scroll.min(
        state
            .color_activity
            .len()
            .saturating_sub(visible_rows as usize),
    );
    let visible_index = ((y - QICUT_INSPECTOR_COLOR_ACTIVITY_LIST_TOP)
        / QICUT_INSPECTOR_COLOR_ACTIVITY_ROW_HEIGHT) as usize;
    if visible_index >= visible_rows as usize {
        return true;
    }
    let activity_index = first + visible_index;
    let entry_index = state
        .color_activity
        .len()
        .saturating_sub(activity_index + 1);
    let clip_id = state
        .color_activity
        .get(entry_index)
        .and_then(|entry| entry.shots.first())
        .map(|(clip_id, _)| clip_id.clone());
    drop(state);
    if let Some(clip_id) = clip_id {
        match qicut_editor::qicut_select_color_shot(clip_id, false) {
            Ok(()) => {
                if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                    qicut_set_status(format!("Shot selected; preview failed: {error}"));
                }
            }
            Err(error) => qicut_set_status(format!("Could not select color shot: {error}")),
        }
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
    true
}

fn qicut_handle_color_styles_inspector_hover(
    hwnd: HWND,
    x: i32,
    y: i32,
    right: i32,
    client_height: i32,
) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_COLOR_STYLE_COLUMN_GAP, QICUT_INSPECTOR_COLOR_STYLE_HORIZONTAL_PADDING,
        QICUT_INSPECTOR_COLOR_STYLE_LIST_TOP,
    };

    let left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
    let mut target = None;
    if x >= left
        && x < right
        && y >= QICUT_INSPECTOR_COLOR_STYLE_LIST_TOP
        && y < qicut_timeline::qicut_timeline_top(client_height)
        && let Some(state) = qicut_editor::qicut_lock_state()
        && state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::ColorStyles
    {
        let total = qicut_editor::qicut_color_style_catalog().len() + 1;
        let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
        let panel_width = right - left;
        let visible_rows = qicut_editor::qicut_color_style_visible_rows(timeline_top, panel_width);
        let columns = qicut_editor::qicut_color_style_grid_columns(right - left);
        let tile_height = qicut_editor::qicut_color_style_tile_height(panel_width);
        let first = qicut_editor::qicut_color_style_scroll_offset(
            state.color_style_scroll,
            total,
            visible_rows,
            columns,
        );
        let tile_width = qicut_editor::qicut_color_style_grid_tile_width(right - left);
        let tile_stride = tile_width + QICUT_INSPECTOR_COLOR_STYLE_COLUMN_GAP;
        let relative_x = x - (left + QICUT_INSPECTOR_COLOR_STYLE_HORIZONTAL_PADDING);
        let relative_y = y - QICUT_INSPECTOR_COLOR_STYLE_LIST_TOP;
        if visible_rows > 0 && relative_x >= 0 {
            let column = relative_x / tile_stride;
            let row = relative_y / tile_height;
            let in_tile =
                relative_x % tile_stride < tile_width && relative_y % tile_height < tile_height - 4;
            if in_tile && column < columns as i32 && row < visible_rows as i32 {
                let style_index = first + row as usize * columns + column as usize;
                if style_index < total {
                    let filter_id = style_index
                        .checked_sub(1)
                        .and_then(|index| qicut_editor::qicut_color_style_catalog().get(index))
                        .map(|filter| filter.id.clone());
                    let current = qicut_editor::qicut_color_style_current(&state);
                    if current.as_ref().map(|(id, _)| id.clone()) != filter_id {
                        let amount = current.map_or(1.0, |(_, amount)| amount);
                        target = Some((
                            filter_id,
                            if style_index == 0 {
                                0
                            } else {
                                (amount.clamp(0.0, 1.0) * 100.0).round() as u8
                            },
                        ));
                    }
                }
            }
        }
    }
    qicut_editor::qicut_update_color_style_hover_preview(hwnd, target)
}
fn qicut_handle_color_styles_inspector_click(
    hwnd: HWND,
    x: i32,
    y: i32,
    right: i32,
    client_height: i32,
) -> bool {
    use qicut_editor::{
        QICUT_INSPECTOR_COLOR_STYLE_COLUMN_GAP, QICUT_INSPECTOR_COLOR_STYLE_HORIZONTAL_PADDING,
        QICUT_INSPECTOR_COLOR_STYLE_LIST_TOP,
    };

    let left = (right - qicut_editor::qicut_inspector_panel_width(right)).max(390);
    if x < left || x >= right {
        return false;
    }
    let strength_left = left + 112;
    let strength_right = right - 16;
    if (493..506).contains(&y) && (strength_left - 4..strength_right + 4).contains(&x) {
        match qicut_editor::qicut_begin_color_style_strength_drag(
            hwnd,
            x.clamp(strength_left, strength_right),
            strength_left,
            strength_right,
        ) {
            Ok(true) => unsafe {
                SetCapture(hwnd);
            },
            Ok(false) => {}
            Err(error) => qicut_set_status(format!("Could not adjust style strength: {error}")),
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return true;
    }
    if y < QICUT_INSPECTOR_COLOR_STYLE_LIST_TOP {
        return false;
    }
    let timeline_top = qicut_timeline::qicut_timeline_top(client_height);
    if y >= timeline_top {
        return false;
    }
    let panel_width = right - left;
    let visible_rows = qicut_editor::qicut_color_style_visible_rows(timeline_top, panel_width);
    let tile_height = qicut_editor::qicut_color_style_tile_height(panel_width);
    if visible_rows == 0 {
        return true;
    }
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return true;
    };
    let catalog = qicut_editor::qicut_color_style_catalog();
    let total = catalog.len() + 1;
    let columns = qicut_editor::qicut_color_style_grid_columns(right - left);
    let first = qicut_editor::qicut_color_style_scroll_offset(
        state.color_style_scroll,
        total,
        visible_rows,
        columns,
    );
    let tile_width = qicut_editor::qicut_color_style_grid_tile_width(right - left);
    let tile_stride = tile_width + QICUT_INSPECTOR_COLOR_STYLE_COLUMN_GAP;
    let relative_x = x - (left + QICUT_INSPECTOR_COLOR_STYLE_HORIZONTAL_PADDING);
    if relative_x < 0 {
        return true;
    }
    let column = relative_x / tile_stride;
    let row = (y - QICUT_INSPECTOR_COLOR_STYLE_LIST_TOP) / tile_height;
    if column >= columns as i32
        || relative_x % tile_stride >= tile_width
        || row >= visible_rows as i32
    {
        return true;
    }
    let style_index = first + row as usize * columns + column as usize;
    if style_index >= total {
        return true;
    }
    let filter_id = style_index
        .checked_sub(1)
        .and_then(|index| catalog.get(index))
        .map(|filter| filter.id.clone());
    let amount = qicut_editor::qicut_color_style_current(&state).map_or(1.0, |(_, amount)| amount);
    drop(state);
    match qicut_editor::qicut_set_selected_color_style(filter_id.as_deref(), amount) {
        Ok(()) => {
            if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                qicut_set_status(format!("Color style applied; preview failed: {error}"));
            }
        }
        Err(error) => qicut_set_status(format!("Could not apply color style: {error}")),
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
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

fn qicut_layer_effect_for_toolbar(index: usize) -> Option<QiCutEffect> {
    match index {
        0 => Some(QiCutEffect::FilterBrightness { factor: 1.0 }),
        1 => Some(QiCutEffect::FilterContrast { factor: 1.0 }),
        2 => Some(QiCutEffect::FilterSaturation { factor: 1.0 }),
        3 => Some(QiCutEffect::Gamma { value: 1.0 }),
        4 => Some(QiCutEffect::Hue { degrees: 0.0 }),
        5 => Some(QiCutEffect::GaussianBlur { sigma_px: 0.0 }),
        _ => None,
    }
}

unsafe fn qicut_handle_inspector_wheel(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> bool {
    if !matches!(message, WM_MOUSEWHEEL | WM_MOUSEHWHEEL) {
        return false;
    }
    let control_down = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let shift_down = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    if message == WM_MOUSEWHEEL && control_down {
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
    let left = (client.right - qicut_editor::qicut_inspector_panel_width(client.right)).max(390);
    let timeline_top = qicut_timeline::qicut_timeline_top(client.bottom);
    let Some(state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    let mode = state.inspector_mode;
    if mode == qicut_editor::QiCutDesktopInspectorMode::Transform
        && point.x >= left
        && point.y >= 90
        && point.y < timeline_top
    {
        drop(state);
        let delta = ((wparam >> 16) as i16) as i32;
        let steps = qicut_editor::qicut_inspector_effect_wheel_steps(delta);
        if steps != 0 {
            let current = qicut_editor::QICUT_INSPECTOR_CONTENT_SCROLL
                .load(std::sync::atomic::Ordering::Relaxed);
            qicut_editor::QICUT_INSPECTOR_CONTENT_SCROLL.store(
                (current - steps * 48).clamp(
                    0,
                    qicut_workspace_layout::qicut_transform_inspector_scroll_limit(timeline_top),
                ),
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        return true;
    }
    if qicut_editor::qicut_color_desk_mode(mode)
        && let Some((strip_left, strip_top, strip_right, strip_bottom)) =
            qicut_editor::qicut_preview_color_shot_filmstrip_bounds(client.right, client.bottom)
        && point.x >= strip_left
        && point.x < strip_right
        && point.y >= strip_top
        && point.y < strip_bottom
    {
        drop(state);
        let delta = ((wparam >> 16) as i16) as i32;
        let steps = qicut_editor::qicut_inspector_effect_wheel_steps(delta);
        if steps != 0
            && let Some(mut state) = qicut_editor::qicut_lock_state()
        {
            let total = qicut_editor::qicut_color_shots(&state).len();
            let visible = qicut_editor::qicut_preview_color_shot_strip_visible_count(
                client.right,
                client.bottom,
            );
            let maximum = total.saturating_sub(visible) as isize;
            let movement = if message == WM_MOUSEHWHEEL {
                steps as isize
            } else {
                -(steps as isize)
            };
            let next =
                (state.preview_color_shot_strip_scroll as isize + movement).clamp(0, maximum);
            state.preview_color_shot_strip_scroll = next as usize;
        }
        return true;
    }
    if mode == qicut_editor::QiCutDesktopInspectorMode::ColorShots {
        let shots = qicut_editor::qicut_color_shots(&state);
        let strip_top = qicut_editor::qicut_color_shot_list_top(
            qicut_editor::qicut_color_shot_comparison_ids(&state, &shots).is_some(),
        );
        let in_strip = point.x >= left
            && point.x < client.right
            && point.y >= strip_top
            && point.y < strip_top + qicut_editor::QICUT_INSPECTOR_COLOR_SHOT_CARD_HEIGHT
            && point.y < timeline_top;
        if in_strip {
            drop(state);
            let delta = ((wparam >> 16) as i16) as i32;
            let steps = qicut_editor::qicut_inspector_effect_wheel_steps(delta);
            if steps != 0
                && let Some(mut state) = qicut_editor::qicut_lock_state()
            {
                let total = qicut_editor::qicut_color_shots(&state).len();
                let visible =
                    qicut_editor::qicut_color_shot_strip_visible_count(left, client.right);
                let maximum = total.saturating_sub(visible) as isize;
                let movement = if message == WM_MOUSEHWHEEL {
                    steps
                } else {
                    -steps
                };
                state.inspector_color_shot_strip_scroll =
                    (state.inspector_color_shot_strip_scroll as isize + movement as isize)
                        .clamp(0, maximum) as usize;
            }
            return true;
        }
        if message == WM_MOUSEHWHEEL {
            return false;
        }
    }
    if message != WM_MOUSEWHEEL || shift_down {
        return false;
    }
    let effects = if mode == qicut_editor::QiCutDesktopInspectorMode::LayerEffects {
        qicut_editor::qicut_selected_composition_layer_effects_in_state(&state)
    } else {
        state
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
            .map_or_else(Vec::new, |clip| clip.visual.effects.clone())
    };
    let (list_top, row_height) = match mode {
        qicut_editor::QiCutDesktopInspectorMode::Color => (
            qicut_editor::QICUT_INSPECTOR_COLOR_LIST_TOP,
            qicut_editor::QICUT_INSPECTOR_COLOR_ROW_HEIGHT,
        ),
        qicut_editor::QiCutDesktopInspectorMode::Effects => (
            qicut_editor::qicut_effect_inspector_list_top(&state, &effects, timeline_top),
            qicut_editor::QICUT_INSPECTOR_EFFECT_ROW_HEIGHT,
        ),
        qicut_editor::QiCutDesktopInspectorMode::LayerEffects => (
            qicut_editor::QICUT_INSPECTOR_LAYER_EFFECT_LIST_TOP,
            qicut_editor::QICUT_INSPECTOR_EFFECT_ROW_HEIGHT,
        ),
        qicut_editor::QiCutDesktopInspectorMode::ColorGradeLayers => (
            qicut_editor::QICUT_INSPECTOR_COLOR_GRADE_LIST_TOP,
            qicut_editor::QICUT_INSPECTOR_COLOR_GRADE_ROW_HEIGHT,
        ),
        qicut_editor::QiCutDesktopInspectorMode::ColorShots => (
            {
                let shots = qicut_editor::qicut_color_shots(&state);
                qicut_editor::qicut_color_shot_list_top(
                    qicut_editor::qicut_color_shot_comparison_ids(&state, &shots).is_some(),
                ) + qicut_editor::QICUT_INSPECTOR_COLOR_SHOT_CARD_HEIGHT
                    + 6
            },
            qicut_editor::QICUT_INSPECTOR_COLOR_SHOT_ROW_HEIGHT,
        ),
        qicut_editor::QiCutDesktopInspectorMode::ColorActivity => (
            qicut_editor::QICUT_INSPECTOR_COLOR_ACTIVITY_LIST_TOP,
            qicut_editor::QICUT_INSPECTOR_COLOR_ACTIVITY_ROW_HEIGHT,
        ),
        qicut_editor::QiCutDesktopInspectorMode::ColorStyles => (
            qicut_editor::QICUT_INSPECTOR_COLOR_STYLE_LIST_TOP,
            qicut_editor::qicut_color_style_tile_height(client.right - left),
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
        if mode == qicut_editor::QiCutDesktopInspectorMode::ColorShots {
            if let Some(mut state) = qicut_editor::qicut_lock_state() {
                let total_rows = qicut_editor::qicut_color_shots(&state).len();
                let maximum = total_rows.saturating_sub(visible_rows as usize) as isize;
                let next =
                    (state.inspector_color_shot_scroll as isize - steps as isize).clamp(0, maximum);
                state.inspector_color_shot_scroll = next as usize;
            }
        } else if mode == qicut_editor::QiCutDesktopInspectorMode::Blend {
            qicut_editor::qicut_scroll_selected_clip_blend_modes(-steps, visible_rows as usize);
        } else if mode == qicut_editor::QiCutDesktopInspectorMode::ColorActivity {
            if let Some(mut state) = qicut_editor::qicut_lock_state() {
                let maximum = state
                    .color_activity
                    .len()
                    .saturating_sub(visible_rows as usize);
                state.color_activity_scroll =
                    (state.color_activity_scroll as isize - steps as isize)
                        .clamp(0, maximum as isize) as usize;
            }
        } else if mode == qicut_editor::QiCutDesktopInspectorMode::ColorStyles {
            if let Some(mut state) = qicut_editor::qicut_lock_state() {
                let total = qicut_editor::qicut_color_style_catalog().len() + 1;
                let columns = qicut_editor::qicut_color_style_grid_columns(client.right - left);
                let maximum = qicut_editor::qicut_color_style_scroll_limit(
                    total,
                    visible_rows as usize,
                    columns,
                );
                let movement = steps as isize * columns as isize;
                state.color_style_scroll = (state.color_style_scroll as isize - movement)
                    .clamp(0, maximum as isize) as usize;
            }
        } else {
            qicut_editor::qicut_scroll_selected_clip_effects(-steps, visible_rows as usize);
        }
    }
    true
}

unsafe fn qicut_handle_key(hwnd: HWND, key: u32, key_repeat: bool) {
    if key == u32::from(VK_ESCAPE) && qicut_editor::qicut_cancel_color_shot_pick() {
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    let control_down = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let shift_down = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    let alt_down = unsafe { GetKeyState(VK_MENU as i32) } < 0;
    let canvas_open = qicut_editor::qicut_lock_state().is_some_and(|state| state.canvas_panel_open);
    if !canvas_open
        && control_down
        && shift_down
        && !alt_down
        && (key == u32::from(b'C') || key == u32::from(b'V'))
    {
        if !key_repeat {
            if key == u32::from(b'C') {
                if let Err(error) = qicut_editor::qicut_copy_selected_clip_attributes() {
                    qicut_set_status(error);
                }
            } else if let Err(error) = unsafe { qicut_show_clip_attribute_paste_menu(hwnd, None) } {
                qicut_set_status(error);
            }
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    if !canvas_open && !control_down && !shift_down && !alt_down && (key == 0xdb || key == 0xdd) {
        let direction = if key == 0xdb { -1 } else { 1 };
        if let Err(error) = qicut_timeline_selection::qicut_select_timeline_clips_side(direction) {
            qicut_set_status(error);
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    if !canvas_open && !control_down && shift_down && !alt_down && key == u32::from(b'Z') {
        qicut_timeline::qicut_fit_timeline();
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    if !canvas_open && !control_down && shift_down && !alt_down && key == u32::from(b'L') {
        if !key_repeat {
            qicut_editor::qicut_toggle_playback_loop();
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    if !canvas_open
        && !control_down
        && !shift_down
        && !alt_down
        && let Some(result) = qicut_timeline_navigation::qicut_shuttle_key(key as u8)
    {
        if let Err(error) = result {
            qicut_set_status(error);
        }
        return;
    }
    if !canvas_open && !control_down && !shift_down && !alt_down {
        let edge = if key == u32::from(VK_HOME) {
            Some(false)
        } else if key == u32::from(VK_END) {
            Some(true)
        } else {
            None
        };
        if let Some(edge) = edge {
            if let Err(error) = qicut_timeline_navigation::qicut_seek_sequence_edge(hwnd, edge) {
                qicut_set_status(error);
            }
            return;
        }
    }
    if !canvas_open
        && !control_down
        && !alt_down
        && shift_down
        && (key == u32::from(VK_LEFT) || key == u32::from(VK_RIGHT))
    {
        let direction = if key == u32::from(VK_LEFT) { -1 } else { 1 };
        if let Err(error) = qicut_timeline_navigation::qicut_step_frames(hwnd, direction, 10) {
            qicut_set_status(error);
        }
        return;
    }
    if canvas_open
        && !alt_down
        && ((control_down && key == u32::from(b'0'))
            || (!control_down && shift_down && key == u32::from(b'1')))
    {
        let mut client = RECT::default();
        unsafe { GetClientRect(hwnd, &mut client) };
        qicut_canvas_viewport::qicut_fit_canvas(client.right, client.bottom);
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    if canvas_open && shift_down && !control_down && !alt_down && key == u32::from(b'0') {
        let mut client = RECT::default();
        unsafe { GetClientRect(hwnd, &mut client) };
        let (center_x, center_y) =
            qicut_canvas_viewport::qicut_canvas_viewport_center(client.right, client.bottom);
        if let Err(error) = qicut_canvas_viewport::qicut_set_canvas_zoom_at(100, center_x, center_y)
        {
            qicut_set_status(error);
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    if canvas_open && control_down && !alt_down {
        let zoom_step = if key == VK_OEM_PLUS as u32 || key == 0x6b {
            Some(10_i32)
        } else if key == VK_OEM_MINUS as u32 || key == 0x6d {
            Some(-10_i32)
        } else {
            None
        };
        if let Some(zoom_step) = zoom_step {
            let mut client = RECT::default();
            unsafe { GetClientRect(hwnd, &mut client) };
            let (center_x, center_y) =
                qicut_canvas_viewport::qicut_canvas_viewport_center(client.right, client.bottom);
            let zoom = (i32::from(qicut_canvas_viewport::qicut_canvas_zoom_percent()) + zoom_step)
                .clamp(10, 400) as u16;
            if let Err(error) =
                qicut_canvas_viewport::qicut_set_canvas_zoom_at(zoom, center_x, center_y)
            {
                qicut_set_status(error);
            }
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return;
        }
    }
    if !control_down && !alt_down && key == u32::from(b'S') {
        if !key_repeat {
            qicut_editor::qicut_toggle_timeline_skimming();
            unsafe { InvalidateRect(hwnd, null(), 0) };
        }
        return;
    }
    if !control_down
        && !alt_down
        && ((!shift_down && key == u32::from(b'P')) || (shift_down && key == u32::from(b'N')))
    {
        if !key_repeat {
            qicut_editor::qicut_toggle_timeline_magnet();
            unsafe { qicut_sync_timeline_switch_controls(hwnd) };
            unsafe { InvalidateRect(hwnd, null(), 0) };
        }
        return;
    }
    if !control_down && !shift_down && !alt_down && key == u32::from(b'N') {
        if !key_repeat {
            qicut_editor::qicut_toggle_timeline_snap();
            unsafe { qicut_sync_timeline_switch_controls(hwnd) };
            unsafe { InvalidateRect(hwnd, null(), 0) };
        }
        return;
    }
    if !canvas_open && !control_down && shift_down && !alt_down && key == u32::from(b'E') {
        if !key_repeat && let Err(error) = qicut_editor::qicut_toggle_selected_clips_enabled() {
            qicut_set_status(error);
        }
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    if !control_down && !shift_down && (key == u32::from(VK_LEFT) || key == u32::from(VK_RIGHT)) {
        let direction = if key == u32::from(VK_LEFT) { -1 } else { 1 };
        match qicut_editor::qicut_navigate_color_shot(direction) {
            Ok(true) => {
                if let Err(error) = qicut_editor::qicut_spawn_preview(hwnd) {
                    qicut_set_status(format!("Color shot preview failed: {error}"));
                }
                return;
            }
            Ok(false) => {}
            Err(error) => {
                qicut_set_status(error);
                return;
            }
        }
    }
    if !canvas_open && !control_down && !shift_down && !alt_down {
        if (key == u32::from(VK_LEFT) || key == u32::from(VK_RIGHT))
            && qicut_editor::qicut_lock_state()
                .is_some_and(|state| state.selected_clip_id.is_none())
        {
            let direction = if key == u32::from(VK_LEFT) { -1 } else { 1 };
            if let Err(error) = qicut_timeline_navigation::qicut_step_frames(hwnd, direction, 1) {
                qicut_set_status(error);
            }
            return;
        }
        if (key == u32::from(VK_UP) || key == u32::from(VK_DOWN))
            && qicut_editor::qicut_lock_state()
                .is_some_and(|state| state.selected_clip_id.is_none())
        {
            let direction = if key == u32::from(VK_UP) { -1 } else { 1 };
            if let Err(error) = qicut_timeline_navigation::qicut_jump_to_cut(hwnd, direction) {
                qicut_set_status(error);
            }
            return;
        }
    }
    if !canvas_open
        && !control_down
        && shift_down
        && !alt_down
        && (key == u32::from(b'I') || key == u32::from(b'O'))
    {
        let end = key == u32::from(b'O');
        if let Err(error) = qicut_timeline_navigation::qicut_seek_marked_range_edge(hwnd, end) {
            qicut_set_status(error);
        }
        return;
    }
    if !canvas_open && !control_down && !shift_down && key == u32::from(b'X') {
        qicut_editor::qicut_clear_active_marked_timeline_range();
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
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
    if !control_down && !shift_down && key == u32::from(b'F') {
        if let Err(error) = qicut_editor::qicut_fill_selected_clip_gaps() {
            qicut_set_status(error);
        }
        return;
    }
    if !control_down && shift_down && key == u32::from(b'M') {
        if let Err(error) = qicut_editor::qicut_navigate_timeline_marker(1) {
            qicut_set_status(error);
        }
        return;
    }
    if !control_down && !shift_down && key == u32::from(b'M') {
        if let Err(error) = qicut_editor::qicut_add_timeline_marker() {
            qicut_set_status(format!("Add marker failed: {error}"));
        }
        return;
    }
    if !control_down && !shift_down && key == u32::from(b'Q') {
        if let Err(error) = qicut_editor::qicut_ripple_trim_selected_clip_to_playhead(
            qicut_core::QiCutRippleTrimEdge::Start,
        ) {
            qicut_set_status(error);
        }
        return;
    }
    if !control_down && !shift_down && key == u32::from(b'W') {
        if let Err(error) = qicut_editor::qicut_ripple_trim_selected_clip_to_playhead(
            qicut_core::QiCutRippleTrimEdge::End,
        ) {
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
    if !control_down && shift_down && !alt_down && key == u32::from(b'Z') {
        qicut_editor::qicut_clear_timeline_skim_preview();
        qicut_timeline::qicut_fit_timeline();
        return;
    }
    if control_down && key == u32::from(b'0') {
        qicut_editor::qicut_clear_timeline_skim_preview();
        qicut_timeline::qicut_fit_timeline();
        return;
    }
    if !alt_down && (key == VK_OEM_PLUS as u32 || key == 0x6b) {
        qicut_editor::qicut_clear_timeline_skim_preview();
        qicut_timeline::qicut_adjust_timeline_zoom_factor(1.6);
        return;
    }
    if !alt_down && (key == 0x6d || (key == VK_OEM_MINUS as u32 && !shift_down)) {
        qicut_editor::qicut_clear_timeline_skim_preview();
        qicut_timeline::qicut_adjust_timeline_zoom_factor(1.0 / 1.6);
        return;
    }
    if control_down && key == u32::from(b'Z') {
        let result = if shift_down {
            qicut_editor::qicut_redo()
        } else {
            qicut_editor::qicut_undo()
        };
        if let Err(error) = result {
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
    if control_down && !shift_down && key == u32::from(b'A') && canvas_open {
        if let Err(error) = qicut_editor::qicut_select_all_canvas_nodes() {
            qicut_set_status(error);
        }
        return;
    }
    if control_down && shift_down && key == u32::from(b'D') {
        if let Err(error) = qicut_editor::qicut_detach_selected_audio() {
            qicut_set_status(error);
        }
        return;
    }
    if control_down && shift_down && key == u32::from(b'X') {
        if let Err(error) = qicut_editor::qicut_cut_marked_timeline_range() {
            qicut_set_status(error);
        }
        return;
    }
    if control_down && !shift_down && key == u32::from(b'C') {
        let result = if canvas_open {
            qicut_editor::qicut_copy_selected_canvas_nodes().map(|_| ())
        } else {
            qicut_editor::qicut_copy_selected_timeline_clips().map(|_| ())
        };
        if let Err(error) = result {
            qicut_set_status(error);
        }
        return;
    }
    if control_down && !shift_down && key == u32::from(b'X') {
        let result = if canvas_open {
            qicut_editor::qicut_cut_selected_canvas_nodes().map(|_| ())
        } else {
            qicut_editor::qicut_cut_selected_timeline_clips()
        };
        if let Err(error) = result {
            qicut_set_status(error);
        }
        return;
    }
    if control_down && !shift_down && key == u32::from(b'V') {
        let result = if canvas_open {
            qicut_editor::qicut_paste_canvas_nodes().map(|_| ())
        } else {
            qicut_editor::qicut_paste_timeline_clips()
        };
        if let Err(error) = result {
            qicut_set_status(error);
        }
        return;
    }
    if control_down && key == u32::from(b'D') {
        let result = if canvas_open {
            qicut_editor::qicut_duplicate_selected_canvas_nodes().map(|_| ())
        } else {
            qicut_editor::qicut_duplicate_selected_clip()
        };
        if let Err(error) = result {
            qicut_set_status(error);
        }
        return;
    }
    if control_down && key == u32::from(b'G') {
        let result = if shift_down {
            qicut_editor::qicut_unlink_selected_clips()
        } else {
            qicut_editor::qicut_link_selected_clips()
        };
        if let Err(error) = result {
            qicut_set_status(error);
        }
        return;
    }
    if canvas_open && (key == VK_DELETE as u32 || key == VK_BACK as u32) {
        if let Err(error) = qicut_editor::qicut_delete_selected_canvas_nodes() {
            qicut_set_status(error);
        }
        return;
    }
    if !control_down && !shift_down && (key == VK_DELETE as u32 || key == VK_BACK as u32) {
        match qicut_editor::qicut_delete_selected_timeline_marker() {
            Ok(true) => return,
            Ok(false) => {}
            Err(error) => {
                qicut_set_status(format!("Remove marker failed: {error}"));
                return;
            }
        }
    }
    let nudge_selected_composition_layer = qicut_editor::qicut_lock_state().is_some_and(|state| {
        state.inspector_mode == qicut_editor::QiCutDesktopInspectorMode::Animation
    })
        && qicut_editor::qicut_selected_composition_layer_animation_target();
    let layer_nudge = match key {
        value if value == VK_LEFT as u32 => Some((-1.0, 0.0)),
        value if value == VK_RIGHT as u32 => Some((1.0, 0.0)),
        value if value == VK_UP as u32 => Some((0.0, -1.0)),
        value if value == VK_DOWN as u32 => Some((0.0, 1.0)),
        _ => None,
    };
    if nudge_selected_composition_layer && let Some((dx, dy)) = layer_nudge {
        if let Err(error) = qicut_editor::qicut_nudge_selected_composition_layer(
            dx,
            dy,
            QICUT_KEYFRAME_AUTO.load(Ordering::Relaxed),
        ) {
            qicut_set_status(error);
        }
        return;
    }
    let result = match key {
        value if (value == VK_DELETE as u32 || value == VK_BACK as u32) && shift_down => {
            qicut_editor::qicut_ripple_delete_selected_clip()
        }
        value if value == VK_DELETE as u32 || value == VK_BACK as u32 => {
            qicut_editor::qicut_delete_selected_clip()
        }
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
    if !hdc.is_null() && client.right > 0 && client.bottom > 0 {
        // Draw the complete workspace off screen, then present it in one operation.
        // Native child controls are excluded from the parent's paint region.
        let buffer = unsafe { CreateCompatibleDC(hdc) };
        let bitmap = if buffer.is_null() {
            null_mut()
        } else {
            unsafe { CreateCompatibleBitmap(hdc, client.right, client.bottom) }
        };
        if !buffer.is_null() && !bitmap.is_null() {
            let previous = unsafe { SelectObject(buffer, bitmap.cast()) };
            if !previous.is_null() {
                if let Some(state) = qicut_editor::qicut_lock_state() {
                    unsafe {
                        qicut_paint::qicut_draw_workspace(buffer, &client, &state);
                        BitBlt(
                            hdc,
                            0,
                            0,
                            client.right,
                            client.bottom,
                            buffer,
                            0,
                            0,
                            SRCCOPY,
                        );
                        SelectObject(buffer, previous);
                    }
                } else {
                    unsafe { SelectObject(buffer, previous) };
                }
            }
        } else if let Some(state) = qicut_editor::qicut_lock_state() {
            // Keep the window usable if GDI cannot allocate a back buffer.
            unsafe { qicut_paint::qicut_draw_workspace(hdc, &client, &state) };
        }
        unsafe {
            if !bitmap.is_null() {
                DeleteObject(bitmap.cast());
            }
            if !buffer.is_null() {
                DeleteDC(buffer);
            }
        }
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

fn qicut_ui_wide(value: &str) -> Vec<u16> {
    qicut_wide(qicut_localization::qicut_translate(value))
}

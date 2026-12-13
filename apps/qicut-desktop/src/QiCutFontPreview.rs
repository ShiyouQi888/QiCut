use std::{
    sync::{
        Condvar, Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use windows_sys::Win32::{
    Foundation::HWND, Graphics::Gdi::InvalidateRect, UI::WindowsAndMessaging::PostMessageW,
};

use qicut_core::QiCutProjectStore;
use qicut_project::{QiCutLayerContent, QiCutProject};

use crate::qicut_window::QICUT_WM_REFRESH;

const QICUT_FONT_PREVIEW_DEBOUNCE: Duration = Duration::from_millis(90);
static QICUT_FONT_PREVIEW_QUEUE: OnceLock<(Mutex<Option<QiCutFontPreviewRequest>>, Condvar)> =
    OnceLock::new();
static QICUT_FONT_PREVIEW_WORKER_ACTIVE: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, PartialEq, Eq)]
enum QiCutFontPreviewTarget {
    Composition {
        clip_id: String,
        layer_id: String,
    },
    Caption {
        track_id: String,
        caption_id: Option<String>,
    },
    CaptionStyles {
        track_id: String,
    },
}

pub(super) struct QiCutFontPreviewSession {
    generation: u64,
    original_preview: Option<super::QiCutPreviewFrame>,
    project_id: String,
    revision: u64,
    sequence_id: String,
    target: QiCutFontPreviewTarget,
    playhead_us: u64,
    origin_family: String,
}

struct QiCutFontPreviewRequest {
    hwnd_token: usize,
    store: QiCutProjectStore,
    project: QiCutProject,
    sequence_id: String,
    target: QiCutFontPreviewTarget,
    playhead_us: u64,
    generation: u64,
    output_relative: String,
}

struct QiCutFontPreviewOutputCleanup<'a> {
    store: &'a QiCutProjectStore,
    output_relative: &'a str,
}

impl Drop for QiCutFontPreviewOutputCleanup<'_> {
    fn drop(&mut self) {
        if let Ok(path) = self.store.resolve_export_path(self.output_relative) {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub(in crate::qicut_window) fn qicut_preview_composition_font_family(
    hwnd: HWND,
    family: &str,
) -> Result<(), String> {
    let family = family.trim().to_owned();
    if family.is_empty()
        || family.len() > 256
        || family.contains('\0')
        || family.contains('\n')
        || family.contains('\r')
    {
        return Err("Font family must be a single line of at most 256 characters".to_owned());
    }

    let (store, project, sequence_id, target, playhead_us, generation, output_relative) = {
        let mut state = super::qicut_lock_state()
            .ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }

        let store = state
            .store
            .clone()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let mut project = store.snapshot().map_err(|error| error.to_string())?;
        let loaded = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        if loaded.project_id != project.project_id || loaded.revision != project.revision {
            return Err("The project changed while the font menu was open".to_owned());
        }

        let sequence_id = state
            .selected_sequence_id
            .clone()
            .or_else(|| {
                project
                    .sequences
                    .first()
                    .map(|sequence| sequence.id.clone())
            })
            .ok_or_else(|| "The project has no sequences".to_owned())?;
        let clip_id = state
            .selected_clip_id
            .clone()
            .ok_or_else(|| "Select a composition text layer before previewing a font".to_owned())?;
        let layer_id = state
            .selected_composition_layer_id
            .clone()
            .ok_or_else(|| "Select a composition text layer before previewing a font".to_owned())?;
        let composition_id = super::qicut_selected_composition_in_project(&project, &clip_id)
            .map(|composition| composition.id.clone())
            .ok_or_else(|| "The selected clip is no longer a composition".to_owned())?;
        let current_family = project
            .compositions
            .iter()
            .find(|composition| composition.id == composition_id)
            .and_then(|composition| composition.layers.iter().find(|layer| layer.id == layer_id))
            .and_then(|layer| match &layer.content {
                QiCutLayerContent::Text { font_family, .. } => Some(font_family.clone()),
                _ => None,
            })
            .ok_or_else(|| "The selected composition layer is no longer text".to_owned())?;
        let target = QiCutFontPreviewTarget::Composition {
            clip_id: clip_id.clone(),
            layer_id: layer_id.clone(),
        };

        let same_session = state.font_preview_session.as_ref().is_some_and(|session| {
            session.project_id == project.project_id
                && session.revision == project.revision
                && session.sequence_id == sequence_id
                && session.target == target
                && session.playhead_us == state.playhead_us
        });
        if state.font_preview_session.is_some() && !same_session {
            qicut_discard_locked(&mut state, true);
        }

        let origin_family = state
            .font_preview_session
            .as_ref()
            .map(|session| session.origin_family.clone())
            .unwrap_or(current_family);
        if family.eq_ignore_ascii_case(&origin_family) {
            drop(state);
            qicut_cancel_font_preview(hwnd);
            return Ok(());
        }

        let composition = project
            .compositions
            .iter_mut()
            .find(|composition| composition.id == composition_id)
            .ok_or_else(|| "The selected composition no longer exists".to_owned())?;
        let layer = composition
            .layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| "The selected composition layer no longer exists".to_owned())?;
        let QiCutLayerContent::Text { font_family, .. } = &mut layer.content else {
            return Err("The selected composition layer is no longer text".to_owned());
        };
        *font_family = family;

        state.font_preview_generation = state.font_preview_generation.wrapping_add(1);
        let generation = state.font_preview_generation;
        let original_preview = state
            .font_preview_session
            .as_ref()
            .map(|session| session.original_preview.clone())
            .unwrap_or_else(|| state.preview.clone());
        state.font_preview_session = Some(QiCutFontPreviewSession {
            generation,
            original_preview,
            project_id: project.project_id.clone(),
            revision: project.revision,
            sequence_id: sequence_id.clone(),
            target: target.clone(),
            playhead_us: state.playhead_us,
            origin_family,
        });
        let playhead_us = state.playhead_us;
        let output_relative = format!(
            "exports/QiCut-font-preview-{}-{}.png",
            generation,
            super::qicut_timestamp()
        );
        (
            store,
            project,
            sequence_id,
            target,
            playhead_us,
            generation,
            output_relative,
        )
    };

    qicut_enqueue_font_preview(QiCutFontPreviewRequest {
        hwnd_token: hwnd as usize,
        store,
        project,
        sequence_id,
        target,
        playhead_us,
        generation,
        output_relative,
    });
    Ok(())
}

pub(in crate::qicut_window) fn qicut_preview_caption_font_family(
    hwnd: HWND,
    family: &str,
) -> Result<(), String> {
    let family = family.trim().to_owned();
    if family.is_empty()
        || family.len() > 256
        || family.contains('\0')
        || family.contains('\n')
        || family.contains('\r')
    {
        return Err("Font family must be a single line of at most 256 characters".to_owned());
    }

    let (store, project, sequence_id, target, playhead_us, generation, output_relative) = {
        let mut state = super::qicut_lock_state()
            .ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }

        let store = state
            .store
            .clone()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let mut project = store.snapshot().map_err(|error| error.to_string())?;
        let loaded = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        if loaded.project_id != project.project_id || loaded.revision != project.revision {
            return Err("The project changed while the font menu was open".to_owned());
        }

        let sequence_id = state
            .selected_sequence_id
            .clone()
            .or_else(|| {
                project
                    .sequences
                    .first()
                    .map(|sequence| sequence.id.clone())
            })
            .ok_or_else(|| "The project has no sequences".to_owned())?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
        let track = state
            .selected_caption_id
            .as_ref()
            .and_then(|caption_id| {
                sequence.tracks.iter().find(|track| {
                    track
                        .captions
                        .iter()
                        .any(|caption| &caption.id == caption_id)
                })
            })
            .or_else(|| {
                sequence
                    .tracks
                    .iter()
                    .find(|track| Some(&track.id) == state.selected_track_id.as_ref())
            })
            .filter(|track| track.kind == qicut_project::QiCutTrackKind::Captions)
            .ok_or_else(|| "Select a captions track or cue before previewing a font".to_owned())?;
        let selected_caption_id = state.selected_caption_id.clone().filter(|caption_id| {
            track
                .captions
                .iter()
                .any(|caption| &caption.id == caption_id)
        });
        let caption_id = if super::qicut_caption_style_apply_all() {
            None
        } else {
            Some(selected_caption_id.ok_or_else(|| {
                "Select a caption cue or switch the visual scope to all cues".to_owned()
            })?)
        };
        let target_track_id = track.id.clone();
        let target = QiCutFontPreviewTarget::Caption {
            track_id: target_track_id.clone(),
            caption_id: caption_id.clone(),
        };
        let current_family = caption_id
            .as_deref()
            .map_or_else(
                || qicut_project::qicut_caption_visual_style_from_styles(&track.caption_styles),
                |caption_id| {
                    qicut_project::qicut_caption_visual_style_for_cue(
                        &track.caption_styles,
                        caption_id,
                    )
                },
            )
            .font_family
            .unwrap_or_default();

        let same_session = state.font_preview_session.as_ref().is_some_and(|session| {
            session.project_id == project.project_id
                && session.revision == project.revision
                && session.sequence_id == sequence_id
                && session.target == target
                && session.playhead_us == state.playhead_us
        });
        if state.font_preview_session.is_some() && !same_session {
            qicut_discard_locked(&mut state, true);
        }
        let origin_family = state
            .font_preview_session
            .as_ref()
            .map(|session| session.origin_family.clone())
            .unwrap_or(current_family);
        if family.eq_ignore_ascii_case(&origin_family) {
            drop(state);
            qicut_cancel_font_preview(hwnd);
            return Ok(());
        }

        let sequence = project
            .sequences
            .iter_mut()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
        let track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == target_track_id)
            .ok_or_else(|| "The selected captions track no longer exists".to_owned())?;
        let mut visual = caption_id.as_deref().map_or_else(
            || qicut_project::qicut_caption_visual_style_from_styles(&track.caption_styles),
            |caption_id| {
                qicut_project::qicut_caption_visual_style_for_cue(&track.caption_styles, caption_id)
            },
        );
        visual.font_family = Some(family);
        if let Some(caption_id) = caption_id.as_deref() {
            let (cue, styles) = qicut_project::qicut_update_caption_visual_styles_for_cue(
                track, caption_id, &visual,
            )?;
            let selected = track
                .captions
                .iter_mut()
                .find(|caption| caption.id == caption_id)
                .ok_or_else(|| "The selected caption cue no longer exists".to_owned())?;
            *selected = cue;
            track.caption_styles = styles;
        } else {
            track.caption_styles =
                qicut_project::qicut_update_caption_visual_styles_for_track(track, &visual)?;
        }

        state.font_preview_generation = state.font_preview_generation.wrapping_add(1);
        let generation = state.font_preview_generation;
        let original_preview = state
            .font_preview_session
            .as_ref()
            .map(|session| session.original_preview.clone())
            .unwrap_or_else(|| state.preview.clone());
        state.font_preview_session = Some(QiCutFontPreviewSession {
            generation,
            original_preview,
            project_id: project.project_id.clone(),
            revision: project.revision,
            sequence_id: sequence_id.clone(),
            target: target.clone(),
            playhead_us: state.playhead_us,
            origin_family,
        });
        let playhead_us = state.playhead_us;
        let output_relative = format!(
            "exports/QiCut-font-preview-{}-{}.png",
            generation,
            super::qicut_timestamp()
        );
        (
            store,
            project,
            sequence_id,
            target,
            playhead_us,
            generation,
            output_relative,
        )
    };

    qicut_enqueue_font_preview(QiCutFontPreviewRequest {
        hwnd_token: hwnd as usize,
        store,
        project,
        sequence_id,
        target,
        playhead_us,
        generation,
        output_relative,
    });
    Ok(())
}

pub(in crate::qicut_window) fn qicut_preview_caption_styles(
    hwnd: HWND,
    css: &str,
) -> Result<(), String> {
    let styles = match super::qicut_caption_styles_from_css(css) {
        Ok(styles) => styles,
        Err(error) => {
            qicut_cancel_font_preview(hwnd);
            return Err(error);
        }
    };
    let (store, project, sequence_id, target, playhead_us, generation, output_relative) = {
        let mut state = super::qicut_lock_state()
            .ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let store = state
            .store
            .clone()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        let mut project = store.snapshot().map_err(|error| error.to_string())?;
        let loaded = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        if loaded.project_id != project.project_id || loaded.revision != project.revision {
            return Err("The project changed while the caption style editor was open".to_owned());
        }
        let sequence_id = state
            .selected_sequence_id
            .clone()
            .or_else(|| {
                project
                    .sequences
                    .first()
                    .map(|sequence| sequence.id.clone())
            })
            .ok_or_else(|| "The project has no sequences".to_owned())?;
        let sequence = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
        let track = state
            .selected_caption_id
            .as_ref()
            .and_then(|caption_id| {
                sequence.tracks.iter().find(|track| {
                    track
                        .captions
                        .iter()
                        .any(|caption| &caption.id == caption_id)
                })
            })
            .or_else(|| {
                sequence
                    .tracks
                    .iter()
                    .find(|track| Some(&track.id) == state.selected_track_id.as_ref())
            })
            .filter(|track| track.kind == qicut_project::QiCutTrackKind::Captions)
            .ok_or_else(|| "Select a captions track or cue before previewing CSS".to_owned())?;
        if styles == track.caption_styles {
            drop(state);
            qicut_cancel_font_preview(hwnd);
            return Ok(());
        }
        let target_track_id = track.id.clone();
        let target = QiCutFontPreviewTarget::CaptionStyles {
            track_id: target_track_id.clone(),
        };
        let same_session = state.font_preview_session.as_ref().is_some_and(|session| {
            session.project_id == project.project_id
                && session.revision == project.revision
                && session.sequence_id == sequence_id
                && session.target == target
                && session.playhead_us == state.playhead_us
        });
        if state.font_preview_session.is_some() && !same_session {
            qicut_discard_locked(&mut state, true);
        }
        let sequence = project
            .sequences
            .iter_mut()
            .find(|sequence| sequence.id == sequence_id)
            .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
        let track = sequence
            .tracks
            .iter_mut()
            .find(|track| track.id == target_track_id)
            .ok_or_else(|| "The selected captions track no longer exists".to_owned())?;
        track.caption_styles = styles;

        state.font_preview_generation = state.font_preview_generation.wrapping_add(1);
        let generation = state.font_preview_generation;
        let original_preview = state
            .font_preview_session
            .as_ref()
            .map(|session| session.original_preview.clone())
            .unwrap_or_else(|| state.preview.clone());
        state.font_preview_session = Some(QiCutFontPreviewSession {
            generation,
            original_preview,
            project_id: project.project_id.clone(),
            revision: project.revision,
            sequence_id: sequence_id.clone(),
            target: target.clone(),
            playhead_us: state.playhead_us,
            origin_family: String::new(),
        });
        let playhead_us = state.playhead_us;
        let output_relative = format!(
            "exports/QiCut-font-preview-{}-{}.png",
            generation,
            super::qicut_timestamp()
        );
        (
            store,
            project,
            sequence_id,
            target,
            playhead_us,
            generation,
            output_relative,
        )
    };

    qicut_enqueue_font_preview(QiCutFontPreviewRequest {
        hwnd_token: hwnd as usize,
        store,
        project,
        sequence_id,
        target,
        playhead_us,
        generation,
        output_relative,
    });
    Ok(())
}

pub(in crate::qicut_window) fn qicut_cancel_font_preview(hwnd: HWND) {
    let changed =
        super::qicut_lock_state().is_some_and(|mut state| qicut_discard_locked(&mut state, true));
    if changed {
        unsafe {
            PostMessageW(hwnd, QICUT_WM_REFRESH, 0, 0);
            InvalidateRect(hwnd, std::ptr::null(), 0);
        }
    }
}

pub(super) fn qicut_discard_locked(state: &mut super::QiCutDesktopState, restore: bool) -> bool {
    state.font_preview_generation = state.font_preview_generation.wrapping_add(1);
    let Some(session) = state.font_preview_session.take() else {
        return false;
    };
    if restore
        && state.project.as_ref().is_some_and(|project| {
            project.project_id == session.project_id && project.revision == session.revision
        })
    {
        state.preview = session.original_preview;
    }
    true
}

fn qicut_enqueue_font_preview(request: QiCutFontPreviewRequest) {
    let (pending, ready) =
        QICUT_FONT_PREVIEW_QUEUE.get_or_init(|| (Mutex::new(None), Condvar::new()));
    let mut slot = match pending.lock() {
        Ok(slot) => slot,
        Err(poisoned) => poisoned.into_inner(),
    };
    *slot = Some(request);
    ready.notify_one();
    if QICUT_FONT_PREVIEW_WORKER_ACTIVE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_ok()
    {
        thread::spawn(qicut_font_preview_worker_loop);
    }
}

fn qicut_font_preview_worker_loop() {
    loop {
        let request = qicut_take_debounced_font_preview();
        qicut_render_font_preview(request);

        let (pending, _) =
            QICUT_FONT_PREVIEW_QUEUE.get_or_init(|| (Mutex::new(None), Condvar::new()));
        let slot = match pending.lock() {
            Ok(slot) => slot,
            Err(poisoned) => poisoned.into_inner(),
        };
        if slot.is_some() {
            continue;
        }
        QICUT_FONT_PREVIEW_WORKER_ACTIVE.store(false, Ordering::Release);
        if slot.is_some()
            && QICUT_FONT_PREVIEW_WORKER_ACTIVE
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_ok()
        {
            continue;
        }
        return;
    }
}

fn qicut_take_debounced_font_preview() -> QiCutFontPreviewRequest {
    let (pending, ready) =
        QICUT_FONT_PREVIEW_QUEUE.get_or_init(|| (Mutex::new(None), Condvar::new()));
    let mut slot = match pending.lock() {
        Ok(slot) => slot,
        Err(poisoned) => poisoned.into_inner(),
    };
    while slot.is_none() {
        slot = match ready.wait(slot) {
            Ok(slot) => slot,
            Err(poisoned) => poisoned.into_inner(),
        };
    }

    let mut quiet_until = Instant::now() + QICUT_FONT_PREVIEW_DEBOUNCE;
    loop {
        let remaining = quiet_until.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let waited = ready.wait_timeout(slot, remaining);
        let (next_slot, result) = match waited {
            Ok(waited) => waited,
            Err(poisoned) => poisoned.into_inner(),
        };
        slot = next_slot;
        if result.timed_out() {
            break;
        }
        quiet_until = Instant::now() + QICUT_FONT_PREVIEW_DEBOUNCE;
    }
    slot.take()
        .expect("debounced font preview request must be present")
}

fn qicut_render_font_preview(request: QiCutFontPreviewRequest) {
    if !qicut_font_preview_request_is_current(&request) {
        return;
    }

    let cleanup = QiCutFontPreviewOutputCleanup {
        store: &request.store,
        output_relative: &request.output_relative,
    };
    let result = super::qicut_render_preview_frame(
        &request.store,
        &request.project,
        &request.sequence_id,
        request.playhead_us,
        &request.output_relative,
    );
    drop(cleanup);

    if let Ok((preview, _)) = result
        && let Some(mut state) = super::qicut_lock_state()
        && qicut_font_preview_state_matches(&state, &request)
    {
        state.preview = Some(preview);
    }
    unsafe {
        PostMessageW(request.hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0);
        InvalidateRect(request.hwnd_token as HWND, std::ptr::null(), 0);
    }
}

fn qicut_font_preview_request_is_current(request: &QiCutFontPreviewRequest) -> bool {
    super::qicut_lock_state().is_some_and(|state| qicut_font_preview_state_matches(&state, request))
}

fn qicut_font_preview_state_matches(
    state: &super::QiCutDesktopState,
    request: &QiCutFontPreviewRequest,
) -> bool {
    !state.busy
        && state.project.as_ref().is_some_and(|current| {
            current.project_id == request.project.project_id
                && current.revision == request.project.revision
        })
        && state.selected_sequence_id.as_deref().or_else(|| {
            request
                .project
                .sequences
                .first()
                .map(|sequence| sequence.id.as_str())
        }) == Some(request.sequence_id.as_str())
        && match &request.target {
            QiCutFontPreviewTarget::Composition { clip_id, layer_id } => {
                state.selected_clip_id.as_deref() == Some(clip_id.as_str())
                    && state.selected_composition_layer_id.as_deref() == Some(layer_id.as_str())
            }
            QiCutFontPreviewTarget::Caption {
                track_id,
                caption_id,
            } => state
                .project
                .as_ref()
                .and_then(|project| {
                    project
                        .sequences
                        .iter()
                        .find(|sequence| sequence.id == request.sequence_id)
                })
                .and_then(|sequence| sequence.tracks.iter().find(|track| track.id == *track_id))
                .is_some_and(|track| {
                    track.kind == qicut_project::QiCutTrackKind::Captions
                        && caption_id.as_ref().map_or_else(
                            || {
                                state.selected_track_id.as_deref() == Some(track_id.as_str())
                                    || state.selected_caption_id.as_ref().is_some_and(
                                        |caption_id| {
                                            track
                                                .captions
                                                .iter()
                                                .any(|caption| &caption.id == caption_id)
                                        },
                                    )
                            },
                            |caption_id| {
                                state.selected_caption_id.as_deref() == Some(caption_id.as_str())
                                    && track
                                        .captions
                                        .iter()
                                        .any(|caption| caption.id == *caption_id)
                            },
                        )
                }),
            QiCutFontPreviewTarget::CaptionStyles { track_id } => state
                .project
                .as_ref()
                .and_then(|project| {
                    project
                        .sequences
                        .iter()
                        .find(|sequence| sequence.id == request.sequence_id)
                })
                .and_then(|sequence| sequence.tracks.iter().find(|track| track.id == *track_id))
                .is_some_and(|track| {
                    track.kind == qicut_project::QiCutTrackKind::Captions
                        && state.selected_caption_id.as_ref().map_or(
                            state.selected_track_id.as_deref() == Some(track_id.as_str()),
                            |caption_id| {
                                track
                                    .captions
                                    .iter()
                                    .any(|caption| caption.id == *caption_id)
                            },
                        )
                }),
        }
        && state.playhead_us == request.playhead_us
        && state.font_preview_session.as_ref().is_some_and(|session| {
            session.generation == request.generation
                && session.project_id == request.project.project_id
                && session.revision == request.project.revision
                && session.sequence_id == request.sequence_id
                && session.target == request.target
                && session.playhead_us == request.playhead_us
        })
}

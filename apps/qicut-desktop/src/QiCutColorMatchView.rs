//! Native desktop entrypoint and bounded worker for matching two selected clips.

use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

use qicut_core::{QiCutEditCommand, QiCutProjectStore};
use qicut_project::{
    QiCutAssetKind, QiCutClip, QiCutClipSource, QiCutEffect, QiCutProject, QiCutSequence,
    QiCutTrack, QiCutTrackKind,
};
use qicut_render::{QiCutColorMatchReference, QiCutRenderEngine};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

use crate::qicut_window::QICUT_WM_REFRESH;

use super::qicut_editor;

const QICUT_DESKTOP_COLOR_MATCH_EDGE: u32 = 640;
static QICUT_COLOR_MATCH_RUNNING: AtomicBool = AtomicBool::new(false);

struct QiCutColorMatchJob {
    hwnd: usize,
    manifest_path: PathBuf,
    store: QiCutProjectStore,
    project: QiCutProject,
    sequence_id: String,
    source_clip_id: String,
    reference: QiCutDesktopColorMatchReference,
}

#[derive(Clone, Debug)]
enum QiCutDesktopColorMatchReference {
    Clip(String),
    ImageAsset(String),
}

impl QiCutDesktopColorMatchReference {
    fn qicut_label(&self) -> String {
        match self {
            Self::Clip(id) => format!("clip {id}"),
            Self::ImageAsset(id) => format!("image {id}"),
        }
    }
}

pub(super) fn qicut_color_match_pending() -> bool {
    QICUT_COLOR_MATCH_RUNNING.load(Ordering::Acquire)
}

pub(super) fn qicut_color_match_selection_available(
    state: &qicut_editor::QiCutDesktopState,
) -> bool {
    if state.busy || state.project.is_none() {
        return false;
    }
    let selected_clip_count = if state.selected_clip_ids.is_empty() {
        usize::from(state.selected_clip_id.is_some())
    } else {
        state.selected_clip_ids.len()
    };
    if selected_clip_count == 2 {
        return true;
    }
    selected_clip_count == 1 && qicut_selected_still_image_asset_id(state).is_some()
}

fn qicut_selected_still_image_asset_id(state: &qicut_editor::QiCutDesktopState) -> Option<String> {
    let selected_asset_ids = if state.selected_asset_ids.is_empty() {
        state.selected_asset_id.iter().cloned().collect::<Vec<_>>()
    } else {
        state.selected_asset_ids.clone()
    };
    if selected_asset_ids.len() != 1 {
        return None;
    }
    let asset_id = selected_asset_ids.first()?;
    state
        .project
        .as_ref()?
        .assets
        .iter()
        .find(|asset| asset.id == *asset_id && asset.kind == QiCutAssetKind::Image)
        .map(|asset| asset.id.clone())
}

pub(super) fn qicut_request_color_match(hwnd: HWND) {
    if QICUT_COLOR_MATCH_RUNNING
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        qicut_set_color_match_status(None, "A color match is already running".to_owned());
        return;
    }
    let job = match qicut_prepare_color_match_job(hwnd) {
        Ok(job) => job,
        Err(error) => {
            QICUT_COLOR_MATCH_RUNNING.store(false, Ordering::Release);
            qicut_set_color_match_status(None, error);
            return;
        }
    };
    qicut_set_color_match_status(
        Some(&job.manifest_path),
        format!(
            "Matching {} to {}…",
            job.source_clip_id,
            job.reference.qicut_label()
        ),
    );
    let hwnd_token = hwnd as usize;
    if let Err(error) = thread::Builder::new()
        .name("qicut-color-match".to_owned())
        .spawn(move || qicut_run_color_match(job))
    {
        QICUT_COLOR_MATCH_RUNNING.store(false, Ordering::Release);
        qicut_set_color_match_status(None, format!("Could not start color match: {error}"));
        unsafe { PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0) };
    }
}

fn qicut_prepare_color_match_job(hwnd: HWND) -> Result<QiCutColorMatchJob, String> {
    let mut state = qicut_editor::qicut_lock_state()
        .ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let selected_clip_ids = if state.selected_clip_ids.is_empty() {
        state.selected_clip_id.iter().cloned().collect::<Vec<_>>()
    } else {
        state.selected_clip_ids.clone()
    };
    let source_clip_id = state
        .selected_clip_id
        .as_ref()
        .filter(|id| selected_clip_ids.contains(id))
        .cloned()
        .or_else(|| selected_clip_ids.last().cloned())
        .ok_or_else(|| "Select a source clip before matching color".to_owned())?;
    let reference = if selected_clip_ids.len() == 2 && selected_clip_ids[0] != selected_clip_ids[1]
    {
        let reference_clip_id = selected_clip_ids
            .iter()
            .find(|id| **id != source_clip_id)
            .cloned()
            .ok_or_else(|| "The reference clip is no longer selected".to_owned())?;
        QiCutDesktopColorMatchReference::Clip(reference_clip_id)
    } else if selected_clip_ids.len() == 1
        && let Some(reference_asset_id) = qicut_selected_still_image_asset_id(&state)
    {
        QiCutDesktopColorMatchReference::ImageAsset(reference_asset_id)
    } else {
        return Err(
            "Select two video clips, or one video clip and one still image asset, then choose Match"
                .to_owned(),
        );
    };
    let project = state
        .project
        .clone()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let store = state
        .store
        .clone()
        .ok_or_else(|| "Project editing is unavailable".to_owned())?;
    let manifest_path = state
        .manifest_path
        .clone()
        .ok_or_else(|| "The open project has no manifest path".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence first".to_owned())?;
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == sequence_id)
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let (source_track, source_clip) = qicut_find_color_match_clip(sequence, &source_clip_id)
        .ok_or_else(|| "The selected source clip is not in the current sequence".to_owned())?;
    let valid_reference = match &reference {
        QiCutDesktopColorMatchReference::Clip(reference_clip_id) => {
            qicut_find_color_match_clip(sequence, reference_clip_id).is_some_and(
                |(reference_track, reference_clip)| {
                    matches!(
                        reference_track.kind,
                        QiCutTrackKind::Video | QiCutTrackKind::Overlay
                    ) && qicut_color_match_clip_has_picture(&project, reference_clip)
                },
            )
        }
        QiCutDesktopColorMatchReference::ImageAsset(reference_asset_id) => project
            .assets
            .iter()
            .any(|asset| asset.id == *reference_asset_id && asset.kind == QiCutAssetKind::Image),
    };
    if !matches!(
        source_track.kind,
        QiCutTrackKind::Video | QiCutTrackKind::Overlay
    ) || !qicut_color_match_clip_has_picture(&project, source_clip)
        || !valid_reference
    {
        return Err(
            "Color matching requires registered picture clips on video or overlay tracks"
                .to_owned(),
        );
    }
    if source_track.locked {
        return Err("The source clip's track is locked".to_owned());
    }
    let non_match_effect_count = source_clip
        .visual
        .effects
        .iter()
        .filter(|effect| !matches!(effect, QiCutEffect::ColorMatch { .. }))
        .count();
    if non_match_effect_count >= 64 {
        return Err("The source clip already has 64 non-match effects".to_owned());
    }
    state.status = "Preparing color match…".to_owned();
    Ok(QiCutColorMatchJob {
        hwnd: hwnd as usize,
        manifest_path,
        store,
        project,
        sequence_id,
        source_clip_id,
        reference,
    })
}

fn qicut_find_color_match_clip<'a>(
    sequence: &'a QiCutSequence,
    clip_id: &str,
) -> Option<(&'a QiCutTrack, &'a QiCutClip)> {
    sequence.tracks.iter().find_map(|track| {
        track
            .clips
            .iter()
            .find(|clip| clip.id == clip_id)
            .map(|clip| (track, clip))
    })
}

fn qicut_color_match_clip_has_picture(project: &QiCutProject, clip: &QiCutClip) -> bool {
    match &clip.source {
        QiCutClipSource::Asset { asset_id } => project
            .assets
            .iter()
            .find(|asset| asset.id == *asset_id)
            .is_some_and(|asset| asset.kind != QiCutAssetKind::Audio),
        QiCutClipSource::Composition { .. } => true,
    }
}

fn qicut_run_color_match(job: QiCutColorMatchJob) {
    let result = qicut_analyze_and_apply_color_match(&job);
    if let Err(error) = result {
        qicut_set_color_match_status(
            Some(&job.manifest_path),
            format!("Color match failed: {error}"),
        );
    }
    QICUT_COLOR_MATCH_RUNNING.store(false, Ordering::Release);
    unsafe { PostMessageW(job.hwnd as HWND, QICUT_WM_REFRESH, 0, 0) };
}

fn qicut_analyze_and_apply_color_match(job: &QiCutColorMatchJob) -> Result<(), String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not start the render runtime: {error}"))?;
    let engine = QiCutRenderEngine::from_environment();
    let analysis = runtime
        .block_on(engine.match_clip_color(
            &job.store,
            &job.project,
            &job.sequence_id,
            &job.source_clip_id,
            match &job.reference {
                QiCutDesktopColorMatchReference::Clip(id) => QiCutColorMatchReference::Clip(id),
                QiCutDesktopColorMatchReference::ImageAsset(id) => {
                    QiCutColorMatchReference::ImageAsset(id)
                }
            },
            Some(QICUT_DESKTOP_COLOR_MATCH_EDGE),
        ))
        .map_err(|error| error.to_string())?;

    let sequence = job
        .project
        .sequences
        .iter()
        .find(|sequence| sequence.id == job.sequence_id)
        .ok_or_else(|| "The source sequence was removed".to_owned())?;
    let (_, source_clip) = qicut_find_color_match_clip(sequence, &job.source_clip_id)
        .ok_or_else(|| "The source clip was removed".to_owned())?;
    let mut effects: Vec<_> = source_clip
        .visual
        .effects
        .iter()
        .filter(|effect| !matches!(effect, QiCutEffect::ColorMatch { .. }))
        .cloned()
        .collect();
    effects.push(QiCutEffect::ColorMatch {
        reference_clip_id: match &job.reference {
            QiCutDesktopColorMatchReference::Clip(id) => Some(id.clone()),
            QiCutDesktopColorMatchReference::ImageAsset(_) => None,
        },
        reference_asset_id: match &job.reference {
            QiCutDesktopColorMatchReference::Clip(_) => None,
            QiCutDesktopColorMatchReference::ImageAsset(id) => Some(id.clone()),
        },
        slope: analysis.grade.slope,
        offset: analysis.grade.offset,
    });
    let command = QiCutEditCommand::SetClipEffects {
        clip_id: job.source_clip_id.clone(),
        effects,
    };
    qicut_editor::qicut_apply_command_for_project_at_revision(
        &job.manifest_path,
        command,
        format!(
            "Matched {} to {} (QiCut SDR color match)",
            job.source_clip_id,
            job.reference.qicut_label()
        ),
        job.project.revision,
        "desktop_color_match",
    )
}

fn qicut_set_color_match_status(manifest_path: Option<&PathBuf>, message: String) {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    if manifest_path.is_none_or(|path| state.manifest_path.as_ref() == Some(path)) {
        state.status = message;
    }
}

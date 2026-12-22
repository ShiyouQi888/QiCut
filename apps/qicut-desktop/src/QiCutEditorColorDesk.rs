//! Native ColorDesk project operations and user interaction state.

use super::*;

pub(in crate::qicut_window) fn qicut_toggle_color_shot_pick(
    mode: QiCutDesktopColorShotPickMode,
) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    if state
        .color_shot_pick
        .as_ref()
        .is_some_and(|(active, _)| *active == mode)
    {
        state.color_shot_pick = None;
        state.status = "Color shot picking cancelled".to_owned();
        return Ok(());
    }
    let existing_source_clip_id = state
        .color_shot_pick
        .as_ref()
        .map(|(_, source_clip_id)| source_clip_id.clone());
    if existing_source_clip_id.is_none() && state.selected_clip_ids.len() > 1 {
        return Err("Choose one source shot before Match To or Copy To".to_owned());
    }
    let source_clip_id = existing_source_clip_id
        .or_else(|| state.selected_clip_id.clone())
        .ok_or_else(|| "Select one source shot before Match To or Copy To".to_owned())?;
    let source = qicut_color_shots(&state)
        .into_iter()
        .find(|shot| shot.clip_id == source_clip_id)
        .ok_or_else(|| "The selected clip is not a visual shot in this sequence".to_owned())?;
    qicut_stop_playback_locked(&mut state);
    state.color_shot_pick = Some((mode, source_clip_id));
    state.status = format!(
        "{} · {} · choose a different shot in the filmstrip · Esc cancels",
        match mode {
            QiCutDesktopColorShotPickMode::Match => "MATCH TO",
            QiCutDesktopColorShotPickMode::Copy => "COPY TO",
        },
        source.name
    );
    Ok(())
}

pub(in crate::qicut_window) fn qicut_cancel_color_shot_pick() -> bool {
    let Some(mut state) = qicut_lock_state() else {
        return false;
    };
    if state.color_shot_pick.take().is_none() {
        return false;
    }
    state.status = "Color shot picking cancelled".to_owned();
    true
}

pub(in crate::qicut_window) fn qicut_complete_color_shot_pick(
    target_clip_id: &str,
) -> Result<QiCutDesktopColorShotPickOutcome, String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let Some((mode, source_clip_id)) = state.color_shot_pick.clone() else {
        return Ok(QiCutDesktopColorShotPickOutcome::NotPicking);
    };
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let shots = qicut_color_shots(&state);
    let source = shots
        .iter()
        .find(|shot| shot.clip_id == source_clip_id)
        .ok_or_else(|| "The source shot is no longer available".to_owned())?;
    let target = shots
        .iter()
        .find(|shot| shot.clip_id == target_clip_id)
        .ok_or_else(|| "The target is not a visual shot in the selected sequence".to_owned())?;
    if source_clip_id == target_clip_id {
        state.status = "Choose a different shot as the target".to_owned();
        return Ok(QiCutDesktopColorShotPickOutcome::SameShot);
    }
    qicut_stop_playback_locked(&mut state);
    state.selected_track_id = Some(source.track_id.clone());
    state.selected_clip_id = Some(source_clip_id.clone());
    state.selected_clip_ids = vec![source_clip_id, target.clip_id.clone()];
    state.selected_caption_id = None;
    state.selected_timeline_caption_ids.clear();
    state.timeline_selected_keyframes.clear();
    state.timeline_drag = None;
    state.timeline_caption_drag = None;
    state.timeline_fade_drag = None;
    state.timeline_audio_gain_drag = None;
    state.timeline_keyframe_drag = None;
    state.timeline_marquee = None;
    state.timeline_scrub = None;
    if mode == QiCutDesktopColorShotPickMode::Match {
        state.color_shot_pick = None;
    }
    state.status = match mode {
        QiCutDesktopColorShotPickMode::Match => "Matching selected shots".to_owned(),
        QiCutDesktopColorShotPickMode::Copy => "Copying color grade to selected shot".to_owned(),
    };
    Ok(match mode {
        QiCutDesktopColorShotPickMode::Match => QiCutDesktopColorShotPickOutcome::Match,
        QiCutDesktopColorShotPickMode::Copy => QiCutDesktopColorShotPickOutcome::Copy,
    })
}

pub(in crate::qicut_window) fn qicut_prepare_color_shot_copy_all() -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    let Some((QiCutDesktopColorShotPickMode::Copy, source_clip_id)) = state.color_shot_pick.clone()
    else {
        return Err("Start Copy To before copying the grade to all shots".to_owned());
    };
    let shots = qicut_color_shots(&state);
    let source = shots
        .iter()
        .find(|shot| shot.clip_id == source_clip_id)
        .ok_or_else(|| "The source shot is no longer available".to_owned())?;
    let target_clip_ids = shots
        .iter()
        .filter(|shot| shot.clip_id != source_clip_id)
        .map(|shot| shot.clip_id.clone())
        .collect::<Vec<_>>();
    if target_clip_ids.is_empty() {
        return Err("There are no other visual shots in this sequence".to_owned());
    }
    if target_clip_ids.len() > 1_024 {
        return Err("Copy To supports at most 1,024 target shots at once".to_owned());
    }

    qicut_stop_playback_locked(&mut state);
    state.selected_track_id = Some(source.track_id.clone());
    state.selected_clip_id = Some(source_clip_id.clone());
    state.selected_clip_ids = std::iter::once(source_clip_id)
        .chain(target_clip_ids.iter().cloned())
        .collect();
    state.selected_caption_id = None;
    state.selected_timeline_caption_ids.clear();
    state.timeline_selected_keyframes.clear();
    state.timeline_drag = None;
    state.timeline_caption_drag = None;
    state.timeline_fade_drag = None;
    state.timeline_audio_gain_drag = None;
    state.timeline_keyframe_drag = None;
    state.timeline_marquee = None;
    state.timeline_scrub = None;
    state.status = format!("Copying color grade to {} shots", target_clip_ids.len());
    Ok(())
}

pub(in crate::qicut_window) fn qicut_finish_color_shot_copy_all() {
    if let Some(mut state) = qicut_lock_state()
        && state
            .color_shot_pick
            .as_ref()
            .is_some_and(|(mode, _)| *mode == QiCutDesktopColorShotPickMode::Copy)
    {
        state.color_shot_pick = None;
    }
}

pub(in crate::qicut_window) fn qicut_selected_color_clip_ids(active_clip_id: &str) -> Vec<String> {
    let mut clip_ids = qicut_lock_state()
        .map(|state| state.selected_clip_ids.clone())
        .unwrap_or_default();
    if !clip_ids.iter().any(|clip_id| clip_id == active_clip_id) {
        clip_ids.push(active_clip_id.to_owned());
    }
    clip_ids
}

pub(in crate::qicut_window) fn qicut_select_color_shot(
    clip_id: String,
    additive: bool,
) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let shots = qicut_color_shots(&state);
    let shot_index = shots
        .iter()
        .position(|shot| shot.clip_id == clip_id)
        .ok_or_else(|| "The selected sequence no longer contains this visual shot".to_owned())?;
    let shot = shots[shot_index].clone();
    let strip_visible_count = qicut_color_shot_strip_visible_count(390, 670).max(1);
    let maximum_strip_start = shots.len().saturating_sub(strip_visible_count);
    let current_strip_start = state
        .inspector_color_shot_strip_scroll
        .min(maximum_strip_start);
    state.inspector_color_shot_strip_scroll = if shot_index < current_strip_start {
        shot_index
    } else if shot_index >= current_strip_start.saturating_add(strip_visible_count) {
        shot_index
            .saturating_add(1)
            .saturating_sub(strip_visible_count)
    } else {
        current_strip_start
    }
    .min(maximum_strip_start);
    if additive
        && !state.selected_clip_ids.iter().any(|id| id == &clip_id)
        && state.selected_clip_ids.len() >= QICUT_DESKTOP_TIMELINE_CLIP_SELECTION_LIMIT
    {
        return Err(format!(
            "Select at most {} shots for one color operation",
            QICUT_DESKTOP_TIMELINE_CLIP_SELECTION_LIMIT
        ));
    }
    qicut_stop_playback_locked(&mut state);
    state.selected_track_id = Some(shot.track_id);
    state.selected_clip_id = Some(clip_id.clone());
    if additive {
        if !state.selected_clip_ids.iter().any(|id| id == &clip_id) {
            state.selected_clip_ids.push(clip_id);
        }
    } else {
        state.selected_clip_ids = vec![clip_id];
    }
    state.selected_caption_id = None;
    state.selected_timeline_caption_ids.clear();
    state.timeline_selected_keyframes.clear();
    state.timeline_drag = None;
    state.timeline_caption_drag = None;
    state.timeline_fade_drag = None;
    state.timeline_audio_gain_drag = None;
    state.timeline_keyframe_drag = None;
    state.timeline_marquee = None;
    state.timeline_scrub = None;
    state.playhead_us = shot.start_us.saturating_add(shot.duration_us / 2);
    state.status = format!("Selected color shot · {} · {}", shot.name, shot.track_name);
    Ok(())
}

pub(in crate::qicut_window) fn qicut_navigate_color_shot(direction: i32) -> Result<bool, String> {
    let target_clip_id = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.inspector_mode != QiCutDesktopInspectorMode::ColorShots {
            return Ok(false);
        }
        let shots = qicut_color_shots(&state);
        if shots.is_empty() {
            return Ok(false);
        }
        let selected_index = state
            .selected_clip_id
            .as_ref()
            .and_then(|selected| shots.iter().position(|shot| &shot.clip_id == selected));
        let target_index = match selected_index {
            Some(index) if direction < 0 => index.saturating_sub(1),
            Some(index) => index.saturating_add(1).min(shots.len() - 1),
            None if direction < 0 => shots.len() - 1,
            None => 0,
        };
        let target = shots[target_index].clip_id.clone();
        if state.selected_clip_id.as_deref() == Some(target.as_str()) {
            return Ok(true);
        }
        target
    };
    qicut_select_color_shot(target_clip_id, false)?;
    Ok(true)
}

pub(in crate::qicut_window) fn qicut_set_color_reference_from_selected() -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let project_id = state
        .project
        .as_ref()
        .map(|project| project.project_id.clone())
        .ok_or_else(|| "Open a project before choosing a reference shot".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before choosing a reference shot".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select a source shot before setting the reference".to_owned())?;
    let shot = qicut_color_shots(&state)
        .into_iter()
        .find(|shot| shot.clip_id == clip_id)
        .ok_or_else(|| "The selected clip is not a visual shot in this sequence".to_owned())?;
    state.inspector_color_reference = Some((project_id, sequence_id, clip_id));
    state.status = format!("Color reference set · {}", shot.name);
    Ok(())
}

pub(in crate::qicut_window) fn qicut_clear_color_reference() {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_color_reference = None;
        state.status = "Color reference cleared".to_owned();
    }
}

pub(in crate::qicut_window) fn qicut_inspector_shared_color_grade_layer(
    state: &QiCutDesktopState,
) -> Option<&QiCutColorGradeLayer> {
    let layer_id = state.inspector_color_grade_layer_id.as_deref()?;
    state
        .project
        .as_ref()?
        .color_grade_layers
        .iter()
        .find(|layer| layer.id == layer_id)
}

pub(in crate::qicut_window) fn qicut_inspector_color_effects(
    state: &QiCutDesktopState,
) -> Vec<QiCutEffect> {
    if let Some(layer) = qicut_inspector_shared_color_grade_layer(state) {
        return layer.grade.color_effects.clone();
    }
    let Some(project) = state.project.as_ref() else {
        return Vec::new();
    };
    let Some(clip_id) = state.selected_clip_id.as_deref() else {
        return Vec::new();
    };
    project
        .sequences
        .iter()
        .flat_map(|sequence| &sequence.tracks)
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == clip_id)
        .map_or_else(Vec::new, |clip| clip.visual.effects.clone())
}

pub(in crate::qicut_window) fn qicut_active_shared_color_grade_layer()
-> Option<QiCutColorGradeLayer> {
    let state = qicut_lock_state()?;
    qicut_inspector_shared_color_grade_layer(&state).cloned()
}

pub(in crate::qicut_window) fn qicut_color_style_catalog()
-> &'static [QiCutOpenFilmFilterSearchResult] {
    QICUT_COLOR_STYLE_CATALOG
        .get_or_init(qicut_openfilm_filter_catalog)
        .as_slice()
}

pub(in crate::qicut_window) fn qicut_color_style_hover_preview_playback_allowed(
    state: &QiCutDesktopState,
) -> bool {
    state.playback.is_none()
}
pub(in crate::qicut_window) fn qicut_inspector_panel_width(client_width: i32) -> i32 {
    let wide = QICUT_WIDE_COLOR_STYLES_PANEL_ACTIVE.load(Ordering::Relaxed)
        || super::super::QICUT_CAPTION_VISUAL_EDITOR_OPEN.load(Ordering::Relaxed);
    let preferred_width = (client_width
        * super::super::qicut_workspace_splitters::qicut_workspace_inspector_panel_percent_tenths(
            wide,
        )
        / 1_000)
        .clamp(if wide { 400 } else { 280 }, if wide { 540 } else { 600 });
    preferred_width.min(client_width.saturating_sub(390).max(0))
}

pub(in crate::qicut_window) fn qicut_inspector_is_wide() -> bool {
    QICUT_WIDE_COLOR_STYLES_PANEL_ACTIVE.load(Ordering::Relaxed)
        || super::super::QICUT_CAPTION_VISUAL_EDITOR_OPEN.load(Ordering::Relaxed)
}

pub(in crate::qicut_window) fn qicut_color_style_grid_columns(panel_width: i32) -> usize {
    let content_width = (panel_width - QICUT_INSPECTOR_COLOR_STYLE_HORIZONTAL_PADDING * 2).max(0);
    ((content_width + QICUT_INSPECTOR_COLOR_STYLE_COLUMN_GAP)
        / (QICUT_INSPECTOR_COLOR_STYLE_TILE_MIN_WIDTH + QICUT_INSPECTOR_COLOR_STYLE_COLUMN_GAP))
        .max(1) as usize
}

pub(in crate::qicut_window) fn qicut_color_style_grid_tile_width(panel_width: i32) -> i32 {
    let columns = qicut_color_style_grid_columns(panel_width) as i32;
    let content_width = (panel_width - QICUT_INSPECTOR_COLOR_STYLE_HORIZONTAL_PADDING * 2).max(0);
    (content_width - QICUT_INSPECTOR_COLOR_STYLE_COLUMN_GAP * (columns - 1)) / columns
}

pub(in crate::qicut_window) fn qicut_color_style_tile_height(panel_width: i32) -> i32 {
    (qicut_color_style_grid_tile_width(panel_width) * 9 / 16 + 28).max(1)
}

pub(in crate::qicut_window) fn qicut_color_style_visible_rows(
    bottom: i32,
    panel_width: i32,
) -> usize {
    ((bottom - 10 - QICUT_INSPECTOR_COLOR_STYLE_LIST_TOP).max(0)
        / qicut_color_style_tile_height(panel_width)) as usize
}

pub(in crate::qicut_window) fn qicut_color_style_visible_count(
    bottom: i32,
    panel_width: i32,
) -> usize {
    qicut_color_style_visible_rows(bottom, panel_width)
        * qicut_color_style_grid_columns(panel_width)
}

pub(in crate::qicut_window) fn qicut_color_style_scroll_offset(
    scroll: usize,
    total_count: usize,
    visible_rows: usize,
    columns: usize,
) -> usize {
    let columns = columns.max(1);
    qicut_color_style_scroll_limit(total_count, visible_rows, columns)
        .min(scroll / columns * columns)
}

pub(in crate::qicut_window) fn qicut_color_style_scroll_limit(
    total_count: usize,
    visible_rows: usize,
    columns: usize,
) -> usize {
    let columns = columns.max(1);
    total_count
        .div_ceil(columns)
        .saturating_sub(visible_rows)
        .saturating_mul(columns)
}

pub(in crate::qicut_window) fn qicut_color_style_current(
    state: &QiCutDesktopState,
) -> Option<(String, f64)> {
    qicut_inspector_color_effects(state)
        .into_iter()
        .rev()
        .find_map(|effect| match effect {
            QiCutEffect::OpenFilmFilter {
                filter_id, amount, ..
            } => Some((filter_id, amount)),
            _ => None,
        })
}

pub(in crate::qicut_window) fn qicut_replace_openfilm_filter_effect(
    effects: &mut Vec<QiCutEffect>,
    selected_effect: Option<QiCutEffect>,
) -> bool {
    let insertion_index = effects
        .iter()
        .position(|effect| matches!(effect, QiCutEffect::OpenFilmFilter { .. }))
        .unwrap_or(effects.len());
    effects.retain(|effect| !matches!(effect, QiCutEffect::OpenFilmFilter { .. }));
    if let Some(effect) = selected_effect {
        if effects.len() >= 64 {
            return false;
        }
        effects.insert(insertion_index.min(effects.len()), effect);
    }
    true
}
pub(in crate::qicut_window) fn qicut_clear_color_style_hover_preview_locked(
    state: &mut QiCutDesktopState,
) -> bool {
    if state.color_style_hover_target.is_none()
        && state.color_style_hover_preview.is_none()
        && state.color_style_hover_error.is_none()
    {
        return false;
    }
    state.color_style_hover_target = None;
    state.color_style_hover_preview = None;
    state.color_style_hover_error = None;
    state.color_style_hover_generation = state.color_style_hover_generation.wrapping_add(1);
    true
}

pub(in crate::qicut_window) fn qicut_clear_color_style_hover_preview() -> bool {
    qicut_lock_state()
        .is_some_and(|mut state| qicut_clear_color_style_hover_preview_locked(&mut state))
}

pub(in crate::qicut_window) fn qicut_update_color_style_hover_preview(
    hwnd: HWND,
    target: Option<(Option<String>, u8)>,
) -> bool {
    let target = {
        let Some(mut state) = qicut_lock_state() else {
            return false;
        };
        let target = target.filter(|_| {
            state.inspector_mode == QiCutDesktopInspectorMode::ColorStyles
                && !state.busy
                && state.playback.is_none()
                && state.project.is_some()
                && state.selected_sequence_id.is_some()
                && state.selected_clip_id.is_some()
                && (qicut_inspector_shared_color_grade_layer(&state).is_some()
                    || state.selected_clip_ids.len() <= 1)
        });
        if state.color_style_hover_target == target {
            return false;
        }
        state.color_style_hover_target = target.clone();
        state.color_style_hover_preview = None;
        state.color_style_hover_error = None;
        state.color_style_hover_generation = state.color_style_hover_generation.wrapping_add(1);
        target
    };
    if target.is_some() {
        qicut_start_color_style_preview_worker(hwnd);
    }
    true
}
pub(in crate::qicut_window) fn qicut_apply_color_style_to_project(
    project: &mut QiCutProject,
    sequence_id: &str,
    clip_id: &str,
    layer_id: Option<&str>,
    filter_id: Option<&str>,
    amount: f64,
) -> Result<(), String> {
    let selected_effect = filter_id
        .map(|filter_id| qicut_openfilm_filter_effect(filter_id, amount))
        .transpose()
        .map_err(|error| error.to_string())?;
    if let Some(layer_id) = layer_id {
        let layer = project
            .color_grade_layers
            .iter_mut()
            .find(|layer| layer.id == layer_id)
            .ok_or_else(|| "The selected shared color grade no longer exists".to_owned())?;
        if !qicut_replace_openfilm_filter_effect(&mut layer.grade.color_effects, selected_effect) {
            return Err("The shared color grade effect stack is full".to_owned());
        }
        return Ok(());
    }
    let clip = project
        .sequences
        .iter_mut()
        .find(|sequence| sequence.id == sequence_id)
        .and_then(|sequence| {
            sequence
                .tracks
                .iter_mut()
                .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
        })
        .and_then(|track| track.clips.iter_mut().find(|clip| clip.id == clip_id))
        .ok_or_else(|| "The selected shot no longer exists".to_owned())?;
    if !qicut_replace_openfilm_filter_effect(&mut clip.visual.effects, selected_effect) {
        return Err("The selected shot effect stack is full".to_owned());
    }
    Ok(())
}

pub(in crate::qicut_window) fn qicut_start_color_style_preview_worker(hwnd: HWND) {
    if QICUT_COLOR_STYLE_PREVIEW_WORKER_ACTIVE
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let hwnd_token = hwnd as usize;
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(70));
        let job = qicut_lock_state().and_then(|state| {
            if state.inspector_mode != QiCutDesktopInspectorMode::ColorStyles
                || state.busy
                || state.playback.is_some()
                || state.selected_clip_ids.len() > 1
                    && qicut_inspector_shared_color_grade_layer(&state).is_none()
            {
                return None;
            }
            let target = state.color_style_hover_target.clone()?;
            let store = state.store.clone()?;
            let project = state.project.clone()?;
            let sequence_id = state.selected_sequence_id.clone()?;
            let clip_id = state.selected_clip_id.clone()?;
            if !project.sequences.iter().any(|sequence| {
                sequence.id == sequence_id
                    && sequence
                        .tracks
                        .iter()
                        .any(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            }) {
                return None;
            }
            let layer_id = state
                .inspector_color_grade_layer_id
                .as_deref()
                .filter(|layer_id| {
                    project
                        .color_grade_layers
                        .iter()
                        .any(|layer| layer.id == **layer_id)
                })
                .map(str::to_owned);
            Some((
                state.color_style_hover_generation,
                target,
                store,
                project,
                sequence_id,
                clip_id,
                layer_id,
                state.playhead_us,
            ))
        });
        let Some((generation, target, store, project, sequence_id, clip_id, layer_id, time_us)) =
            job
        else {
            QICUT_COLOR_STYLE_PREVIEW_WORKER_ACTIVE.store(false, Ordering::Release);
            let restart = qicut_lock_state().is_some_and(|state| {
                state.inspector_mode == QiCutDesktopInspectorMode::ColorStyles
                    && state.color_style_hover_target.is_some()
                    && !state.busy
                    && state.playback.is_none()
                    && (state.selected_clip_ids.len() <= 1
                        || qicut_inspector_shared_color_grade_layer(&state).is_some())
            });
            if restart {
                qicut_start_color_style_preview_worker(hwnd_token as HWND);
            }
            return;
        };
        let mut preview_project = project.clone();
        let result = qicut_apply_color_style_to_project(
            &mut preview_project,
            &sequence_id,
            &clip_id,
            layer_id.as_deref(),
            target.0.as_deref(),
            f64::from(target.1) / 100.0,
        )
        .and_then(|()| {
            let output_path = format!(
                "exports/qicut-color-style-preview-{:x}-{:x}.png",
                qicut_timestamp(),
                generation
            );
            qicut_render_color_style_preview_frame(
                &store,
                &preview_project,
                &sequence_id,
                time_us,
                &output_path,
            )
        });
        let restart = {
            let Some(mut state) = qicut_lock_state() else {
                QICUT_COLOR_STYLE_PREVIEW_WORKER_ACTIVE.store(false, Ordering::Release);
                return;
            };
            let is_current = state.inspector_mode == QiCutDesktopInspectorMode::ColorStyles
                && !state.busy
                && state.playback.is_none()
                && state.color_style_hover_target.as_ref() == Some(&target)
                && state.color_style_hover_generation == generation
                && state.selected_sequence_id.as_deref() == Some(sequence_id.as_str())
                && state.selected_clip_id.as_deref() == Some(clip_id.as_str())
                && state.playhead_us == time_us
                && state.project.as_ref().is_some_and(|current| {
                    current.project_id == project.project_id && current.revision == project.revision
                });
            if is_current {
                match result {
                    Ok(preview) => state.color_style_hover_preview = Some(preview),
                    Err(error) => state.color_style_hover_error = Some(error),
                }
            }
            !is_current
                && state.color_style_hover_target.is_some()
                && state.inspector_mode == QiCutDesktopInspectorMode::ColorStyles
                && !state.busy
                && state.playback.is_none()
        };
        QICUT_COLOR_STYLE_PREVIEW_WORKER_ACTIVE.store(false, Ordering::Release);
        unsafe { PostMessageW(hwnd_token as HWND, QICUT_WM_REFRESH, 0, 0) };
        if restart {
            qicut_start_color_style_preview_worker(hwnd_token as HWND);
        }
    });
}
pub(in crate::qicut_window) fn qicut_begin_color_style_strength_drag(
    hwnd: HWND,
    cursor_x: i32,
    left: i32,
    right: i32,
) -> Result<bool, String> {
    if right <= left {
        return Err("Color style strength track has no usable width".to_owned());
    }
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy || state.playback.is_some() {
        return Err(
            "Pause playback and wait for other operations before adjusting a style".to_owned(),
        );
    }
    if state.inspector_mode != QiCutDesktopInspectorMode::ColorStyles {
        return Ok(false);
    }
    if state.color_style_strength_drag.is_some() {
        return Err("A color style strength drag is already active".to_owned());
    }
    let layer_id = qicut_inspector_shared_color_grade_layer(&state).map(|layer| layer.id.clone());
    if layer_id.is_none() && state.selected_clip_ids.len() > 1 {
        return Err("Choose one shot before adjusting a local color style".to_owned());
    }
    let (filter_id, original_amount) = qicut_color_style_current(&state)
        .ok_or_else(|| "Choose a color style before adjusting its strength".to_owned())?;
    let project = state
        .project
        .as_ref()
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before adjusting a color style".to_owned())?;
    let clip_id = state
        .selected_clip_id
        .clone()
        .ok_or_else(|| "Select one shot before adjusting a color style".to_owned())?;
    if layer_id.is_none() {
        let track = project
            .sequences
            .iter()
            .find(|sequence| sequence.id == sequence_id)
            .and_then(|sequence| {
                sequence
                    .tracks
                    .iter()
                    .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
            })
            .ok_or_else(|| "The selected shot no longer exists".to_owned())?;
        if track.locked {
            return Err("Unlock the selected shot's track before adjusting its style".to_owned());
        }
        if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
            return Err("Color style strength requires a video or overlay shot".to_owned());
        }
    }
    state.color_style_strength_drag = Some(QiCutColorStyleStrengthDrag {
        filter_id,
        original_amount,
        preview_amount: original_amount,
        expected_revision: project.revision,
        sequence_id,
        clip_id,
        layer_id,
        left,
        right,
    });
    drop(state);
    qicut_update_color_style_strength_drag(hwnd, cursor_x)?;
    Ok(true)
}

pub(in crate::qicut_window) fn qicut_update_color_style_strength_drag(
    hwnd: HWND,
    cursor_x: i32,
) -> Result<bool, String> {
    let (changed, target) = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let mut drag = state
            .color_style_strength_drag
            .take()
            .ok_or_else(|| "No color style strength drag is active".to_owned())?;
        let current_layer_id =
            qicut_inspector_shared_color_grade_layer(&state).map(|layer| layer.id.as_str());
        let valid = !state.busy
            && state.playback.is_none()
            && state.inspector_mode == QiCutDesktopInspectorMode::ColorStyles
            && state.selected_sequence_id.as_deref() == Some(drag.sequence_id.as_str())
            && state.selected_clip_id.as_deref() == Some(drag.clip_id.as_str())
            && current_layer_id == drag.layer_id.as_deref()
            && (drag.layer_id.is_some() || state.selected_clip_ids.len() <= 1)
            && state
                .project
                .as_ref()
                .is_some_and(|project| project.revision == drag.expected_revision);
        if !valid {
            qicut_clear_color_style_hover_preview_locked(&mut state);
            return Err("Selection or project changed while adjusting the color style".to_owned());
        }
        let fraction = (f64::from(cursor_x - drag.left)
            / f64::from((drag.right - drag.left).max(1)))
        .clamp(0.0, 1.0);
        let amount = (fraction * 100.0).round() / 100.0;
        let changed = (amount - drag.preview_amount).abs() >= f64::EPSILON;
        drag.preview_amount = amount;
        let target = if (amount - drag.original_amount).abs() < f64::EPSILON {
            None
        } else {
            Some((Some(drag.filter_id.clone()), (amount * 100.0).round() as u8))
        };
        state.status = format!(
            "Style strength · {:>3}% · release to apply",
            (amount * 100.0).round() as u8
        );
        state.color_style_strength_drag = Some(drag);
        (changed, target)
    };
    if changed {
        qicut_update_color_style_hover_preview(hwnd, target);
    }
    Ok(changed)
}

pub(in crate::qicut_window) fn qicut_color_style_strength_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.color_style_strength_drag.is_some())
}

pub(in crate::qicut_window) fn qicut_cancel_color_style_strength_drag() -> bool {
    qicut_lock_state().is_some_and(|mut state| {
        if state.color_style_strength_drag.take().is_none() {
            return false;
        }
        qicut_clear_color_style_hover_preview_locked(&mut state);
        state.status = "Cancelled color style adjustment".to_owned();
        true
    })
}

pub(in crate::qicut_window) fn qicut_finish_color_style_strength_drag() -> Result<bool, String> {
    let drag = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        let drag = state
            .color_style_strength_drag
            .take()
            .ok_or_else(|| "No color style strength drag is active".to_owned())?;
        let current_layer_id =
            qicut_inspector_shared_color_grade_layer(&state).map(|layer| layer.id.as_str());
        let valid = !state.busy
            && state.playback.is_none()
            && state.inspector_mode == QiCutDesktopInspectorMode::ColorStyles
            && state.selected_sequence_id.as_deref() == Some(drag.sequence_id.as_str())
            && state.selected_clip_id.as_deref() == Some(drag.clip_id.as_str())
            && current_layer_id == drag.layer_id.as_deref()
            && (drag.layer_id.is_some() || state.selected_clip_ids.len() <= 1)
            && state
                .project
                .as_ref()
                .is_some_and(|project| project.revision == drag.expected_revision);
        if !valid {
            qicut_clear_color_style_hover_preview_locked(&mut state);
            return Err("Selection or project changed while adjusting the color style".to_owned());
        }
        drag
    };
    qicut_clear_color_style_hover_preview();
    if (drag.preview_amount - drag.original_amount).abs() < f64::EPSILON {
        return Ok(false);
    }
    qicut_set_color_style_strength_at_revision(
        &drag.filter_id,
        drag.preview_amount,
        drag.expected_revision,
        &drag.sequence_id,
        &drag.clip_id,
        drag.layer_id.as_deref(),
    )?;
    Ok(true)
}
pub(in crate::qicut_window) fn qicut_set_selected_color_style(
    filter_id: Option<&str>,
    amount: f64,
) -> Result<(), String> {
    qicut_set_selected_color_style_at_revision(filter_id, amount, None, None)
}

pub(in crate::qicut_window) fn qicut_set_selected_color_style_at_revision(
    filter_id: Option<&str>,
    amount: f64,
    expected_revision: Option<u64>,
    expected_target: Option<(&str, &str, Option<&str>)>,
) -> Result<(), String> {
    qicut_clear_color_style_hover_preview();
    let selected_effect = filter_id
        .map(|filter_id| qicut_openfilm_filter_effect(filter_id, amount))
        .transpose()
        .map_err(|error| error.to_string())?;
    let (command, status) = {
        let state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        if state.busy {
            return Err("Wait for the current render or import to finish".to_owned());
        }
        let project = state
            .project
            .as_ref()
            .ok_or_else(|| "Create or open a project first".to_owned())?;
        if expected_revision.is_some_and(|expected| project.revision != expected) {
            return Err("Project changed while adjusting the color style".to_owned());
        }
        if let Some((expected_sequence, expected_clip, expected_layer)) = expected_target {
            let current_layer =
                qicut_inspector_shared_color_grade_layer(&state).map(|layer| layer.id.as_str());
            if state.selected_sequence_id.as_deref() != Some(expected_sequence)
                || state.selected_clip_id.as_deref() != Some(expected_clip)
                || current_layer != expected_layer
                || (expected_layer.is_none() && state.selected_clip_ids.len() > 1)
            {
                return Err("Selection changed while adjusting the color style".to_owned());
            }
        }
        if let Some(layer_id) = state.inspector_color_grade_layer_id.as_deref()
            && let Some(mut layer) = project
                .color_grade_layers
                .iter()
                .find(|layer| layer.id == layer_id)
                .cloned()
        {
            let current = layer.grade.color_effects.clone();
            if !qicut_replace_openfilm_filter_effect(
                &mut layer.grade.color_effects,
                selected_effect.clone(),
            ) {
                return Err("A shared color grade can contain at most 64 color effects".to_owned());
            }
            if layer.grade.color_effects == current {
                return Ok(());
            }
            let label = filter_id.unwrap_or("No Filter");
            (
                QiCutEditCommand::SetColorGradeLayer { layer },
                format!("Set shared color style · {label}"),
            )
        } else {
            if state.selected_clip_ids.len() > 1 {
                return Err("Choose one shot before setting a color style".to_owned());
            }
            let sequence_id = state
                .selected_sequence_id
                .as_deref()
                .ok_or_else(|| "Select a sequence before setting a color style".to_owned())?;
            let clip_id = state
                .selected_clip_id
                .as_deref()
                .ok_or_else(|| "Select one shot before setting a color style".to_owned())?;
            let sequence = project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
                .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
            let track = sequence
                .tracks
                .iter()
                .find(|track| track.clips.iter().any(|clip| clip.id == clip_id))
                .ok_or_else(|| "The selected shot no longer exists".to_owned())?;
            if track.locked {
                return Err("Unlock the selected shot's track before applying a style".to_owned());
            }
            if !matches!(track.kind, QiCutTrackKind::Video | QiCutTrackKind::Overlay) {
                return Err("Color styles require a video or overlay shot".to_owned());
            }
            let clip = track
                .clips
                .iter()
                .find(|clip| clip.id == clip_id)
                .ok_or_else(|| "The selected shot no longer exists".to_owned())?;
            let mut effects = clip.visual.effects.clone();
            if !qicut_replace_openfilm_filter_effect(&mut effects, selected_effect) {
                return Err("The selected shot already has 64 effects".to_owned());
            }
            if effects == clip.visual.effects {
                return Ok(());
            }
            let label = filter_id.unwrap_or("No Filter");
            (
                QiCutEditCommand::SetClipEffects {
                    clip_id: clip_id.to_owned(),
                    effects,
                },
                format!("Set color style · {label}"),
            )
        }
    };
    if let Some(expected_revision) = expected_revision {
        qicut_apply_command_at_revision(command, status, expected_revision)
    } else {
        qicut_apply_command(command, status)
    }
}

pub(in crate::qicut_window) fn qicut_set_color_style_strength_at_revision(
    filter_id: &str,
    amount: f64,
    expected_revision: u64,
    sequence_id: &str,
    clip_id: &str,
    layer_id: Option<&str>,
) -> Result<(), String> {
    if !amount.is_finite() {
        return Err("Style strength must be a finite value".to_owned());
    }
    let amount = (amount.clamp(0.0, 1.0) * 100.0).round() / 100.0;
    qicut_set_selected_color_style_at_revision(
        Some(filter_id),
        amount,
        Some(expected_revision),
        Some((sequence_id, clip_id, layer_id)),
    )
}
pub(in crate::qicut_window) fn qicut_select_inspector_color_grade_layer(
    layer_id: Option<String>,
) -> Result<(), String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if let Some(layer_id) = layer_id.as_deref()
        && !state.project.as_ref().is_some_and(|project| {
            project
                .color_grade_layers
                .iter()
                .any(|layer| layer.id == layer_id)
        })
    {
        return Err("The selected shared color grade no longer exists".to_owned());
    }
    state.inspector_color_grade_layer_id = layer_id;
    state.inspector_curve_effect_index = None;
    state.inspector_curve_graph_drag = None;
    Ok(())
}

pub(in crate::qicut_window) fn qicut_add_shared_color_grade_layer() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let (layer_count, project_revision) = qicut_lock_state()
        .and_then(|state| {
            state
                .project
                .as_ref()
                .map(|project| (project.color_grade_layers.len(), project.revision))
        })
        .ok_or_else(|| "Create or open a project first".to_owned())?;
    let stamp = qicut_timestamp();
    let layer = QiCutColorGradeLayer {
        id: format!("qicut-grade-{project_revision:x}-{stamp:x}"),
        name: format!("Shared Grade {}", layer_count + 1),
        grade: QiCutClipColorGrade::default(),
    };
    qicut_apply_command(
        QiCutEditCommand::CreateColorGradeLayerAndAttach {
            layer: layer.clone(),
            clip_ids: qicut_selected_color_clip_ids(&clip.id),
        },
        format!("Created and attached {}", layer.name),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_color_grade_layer_id = Some(layer.id);
    }
    Ok(())
}

pub(in crate::qicut_window) fn qicut_toggle_selected_color_grade_layer_attachment()
-> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let layer_id = qicut_lock_state()
        .and_then(|state| state.inspector_color_grade_layer_id.clone())
        .ok_or_else(|| "Select a shared grade layer first".to_owned())?;
    let clip_ids = qicut_selected_color_clip_ids(&clip.id);
    let all_attached = qicut_lock_state().is_some_and(|state| {
        let Some(project) = state.project.as_ref() else {
            return false;
        };
        clip_ids.iter().all(|clip_id| {
            project
                .sequences
                .iter()
                .flat_map(|sequence| &sequence.tracks)
                .flat_map(|track| &track.clips)
                .find(|candidate| candidate.id == *clip_id)
                .is_some_and(|candidate| {
                    candidate
                        .visual
                        .color_grade_layer_ids
                        .iter()
                        .any(|id| id == &layer_id)
                })
        })
    });
    if all_attached {
        qicut_apply_command(
            QiCutEditCommand::DetachColorGradeLayerPreserving {
                clip_ids: clip_ids.clone(),
                layer_id,
            },
            format!("Detached shared grade from {} clip(s)", clip_ids.len()),
        )
    } else {
        qicut_apply_command(
            QiCutEditCommand::SetClipsColorGradeLayer {
                clip_ids: clip_ids.clone(),
                layer_id,
                attached: true,
            },
            format!("Attached shared grade to {} clip(s)", clip_ids.len()),
        )
    }
}

pub(in crate::qicut_window) fn qicut_remove_inspector_color_grade_layer() -> Result<(), String> {
    let layer_id = qicut_lock_state()
        .and_then(|state| state.inspector_color_grade_layer_id.clone())
        .ok_or_else(|| "Select a shared grade layer first".to_owned())?;
    qicut_apply_command(
        QiCutEditCommand::RemoveColorGradeLayer {
            layer_id: layer_id.clone(),
        },
        "Removed unused shared color grade".to_owned(),
    )?;
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_color_grade_layer_id = None;
    }
    Ok(())
}

pub(in crate::qicut_window) fn qicut_set_color_wheel_zone(zone: QiCutDesktopColorWheelZone) {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_color_wheel_zone = zone;
    }
}

pub(in crate::qicut_window) fn qicut_adjust_selected_clip_color_wheel_master(
    zone: QiCutDesktopColorWheelZone,
    direction: i32,
) -> Result<(), String> {
    if direction == 0 {
        return Ok(());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let shared_layer = qicut_active_shared_color_grade_layer();
    let mut color_wheels = shared_layer.as_ref().map_or_else(
        || *clip.visual.color_wheels,
        |layer| layer.grade.color_wheels,
    );
    let wheel = match zone {
        QiCutDesktopColorWheelZone::Shadows => color_wheels.shadows,
        QiCutDesktopColorWheelZone::Midtones => color_wheels.midtones,
        QiCutDesktopColorWheelZone::Highlights => color_wheels.highlights,
    };
    let (minimum, maximum) = match zone {
        QiCutDesktopColorWheelZone::Midtones => (0.1, 1.9),
        QiCutDesktopColorWheelZone::Shadows | QiCutDesktopColorWheelZone::Highlights => (0.2, 1.8),
    };
    let next = (wheel.master + f64::from(direction.signum()) * 0.02).clamp(minimum, maximum);
    if (next - wheel.master).abs() < f64::EPSILON {
        return Ok(());
    }
    let mut updated_wheel = wheel;
    updated_wheel.master = next;
    match zone {
        QiCutDesktopColorWheelZone::Shadows => color_wheels.shadows = updated_wheel,
        QiCutDesktopColorWheelZone::Midtones => color_wheels.midtones = updated_wheel,
        QiCutDesktopColorWheelZone::Highlights => color_wheels.highlights = updated_wheel,
    }
    if let Some(mut layer) = shared_layer {
        layer.grade.color_wheels = color_wheels;
        return qicut_apply_command(
            QiCutEditCommand::SetColorGradeLayer { layer },
            format!(
                "Set shared {} master wheel to {next:.2}",
                zone.qicut_label()
            ),
        );
    }
    let changes = QiCutColorWheelPatch {
        red: Some(wheel.red),
        green: Some(wheel.green),
        blue: Some(wheel.blue),
        master: Some(next),
    };
    let mut patch = QiCutColorWheelsPatch::default();
    match zone {
        QiCutDesktopColorWheelZone::Shadows => patch.shadows = Some(changes),
        QiCutDesktopColorWheelZone::Midtones => patch.midtones = Some(changes),
        QiCutDesktopColorWheelZone::Highlights => patch.highlights = Some(changes),
    }
    qicut_apply_command(
        QiCutEditCommand::PatchClipsColorWheels {
            clip_ids: qicut_selected_color_clip_ids(&clip.id),
            patch,
        },
        format!("Set {} master wheel to {next:.2}", zone.qicut_label()),
    )
}
pub(in crate::qicut_window) fn qicut_set_selected_clip_color_wheel_puck(
    zone: QiCutDesktopColorWheelZone,
    hue: f64,
    far: f64,
) -> Result<(), String> {
    if !hue.is_finite() || !far.is_finite() {
        return Err("Color wheel position must be finite".to_owned());
    }
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    let shared_layer = qicut_active_shared_color_grade_layer();
    let mut color_wheels = shared_layer.as_ref().map_or_else(
        || *clip.visual.color_wheels,
        |layer| layer.grade.color_wheels,
    );
    let wheel = match zone {
        QiCutDesktopColorWheelZone::Shadows => color_wheels.shadows,
        QiCutDesktopColorWheelZone::Midtones => color_wheels.midtones,
        QiCutDesktopColorWheelZone::Highlights => color_wheels.highlights,
    };
    let mean = (wheel.red + wheel.green + wheel.blue) / 3.0;
    let angle = hue.rem_euclid(1.0) * std::f64::consts::TAU;
    let distance = far.clamp(0.0, 1.0) * 0.3 * (2.0 / 3.0);
    let (minimum, maximum) = if matches!(zone, QiCutDesktopColorWheelZone::Midtones) {
        (0.1, 1.9)
    } else {
        (0.2, 1.8)
    };
    let gain = |axis: f64| ((mean + axis * distance) * 100_000.0).round() / 100_000.0;
    let red = gain(angle.cos()).clamp(minimum, maximum);
    let green = gain((angle - 2.0 * std::f64::consts::PI / 3.0).cos()).clamp(minimum, maximum);
    let blue = gain((angle + 2.0 * std::f64::consts::PI / 3.0).cos()).clamp(minimum, maximum);
    if (wheel.red - red).abs() < f64::EPSILON
        && (wheel.green - green).abs() < f64::EPSILON
        && (wheel.blue - blue).abs() < f64::EPSILON
    {
        return Ok(());
    }
    let mut updated_wheel = wheel;
    updated_wheel.red = red;
    updated_wheel.green = green;
    updated_wheel.blue = blue;
    match zone {
        QiCutDesktopColorWheelZone::Shadows => color_wheels.shadows = updated_wheel,
        QiCutDesktopColorWheelZone::Midtones => color_wheels.midtones = updated_wheel,
        QiCutDesktopColorWheelZone::Highlights => color_wheels.highlights = updated_wheel,
    }
    if let Some(mut layer) = shared_layer {
        layer.grade.color_wheels = color_wheels;
        return qicut_apply_command(
            QiCutEditCommand::SetColorGradeLayer { layer },
            format!("Set shared {} color wheel position", zone.qicut_label()),
        );
    }
    let changes = QiCutColorWheelPatch {
        red: Some(red),
        green: Some(green),
        blue: Some(blue),
        master: Some(wheel.master),
    };
    let mut patch = QiCutColorWheelsPatch::default();
    match zone {
        QiCutDesktopColorWheelZone::Shadows => patch.shadows = Some(changes),
        QiCutDesktopColorWheelZone::Midtones => patch.midtones = Some(changes),
        QiCutDesktopColorWheelZone::Highlights => patch.highlights = Some(changes),
    }
    qicut_apply_command(
        QiCutEditCommand::PatchClipsColorWheels {
            clip_ids: qicut_selected_color_clip_ids(&clip.id),
            patch,
        },
        format!("Set {} color wheel position", zone.qicut_label()),
    )
}
pub(in crate::qicut_window) fn qicut_reset_selected_clip_color_wheels() -> Result<(), String> {
    let (clip, _, _, track_kind) = qicut_selected_clip_context()?;
    qicut_require_visual_track(track_kind)?;
    if let Some(mut layer) = qicut_active_shared_color_grade_layer() {
        let color_wheels = QiCutColorWheels::default();
        if layer.grade.color_wheels == color_wheels {
            return Ok(());
        }
        layer.grade.color_wheels = color_wheels;
        return qicut_apply_command(
            QiCutEditCommand::SetColorGradeLayer { layer },
            "Reset shared color wheels".to_owned(),
        );
    }
    let clip_ids = qicut_selected_color_clip_ids(&clip.id);
    let color_wheels = QiCutColorWheels::default();
    if clip_ids.len() == 1 && *clip.visual.color_wheels == color_wheels {
        return Ok(());
    }
    qicut_apply_command(
        QiCutEditCommand::SetClipsColorWheels {
            clip_ids,
            color_wheels,
        },
        "Reset selected color wheels".to_owned(),
    )
}

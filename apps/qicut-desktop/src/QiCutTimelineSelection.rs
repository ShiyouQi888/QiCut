use qicut_project::QiCutProject;

use super::qicut_editor::{self, QiCutDesktopState};

const QICUT_TIMELINE_MARQUEE_DRAG_THRESHOLD_PX: i32 = 5;

#[derive(Clone)]
pub(super) struct QiCutTimelineMarquee {
    pub(super) start_x: i32,
    pub(super) start_y: i32,
    pub(super) current_x: i32,
    pub(super) current_y: i32,
    pub(super) hit_clip_ids: Vec<String>,
    timeline_left: i32,
    timeline_width_px: f64,
    view_start_us: u64,
    view_duration_us: u64,
    sequence_duration_us: u64,
    track_area_top: i32,
    track_scroll: usize,
    motion_lane_expansion: Option<(String, usize)>,
    sequence_id: String,
    start_track_id: String,
    additive: bool,
    previous_track_id: Option<String>,
    previous_selected_clip_id: Option<String>,
    previous_selected_clip_ids: Vec<String>,
    previous_caption_id: Option<String>,
}

pub(super) struct QiCutTimelineMarqueeStart {
    pub(super) sequence_id: String,
    pub(super) track_id: String,
    pub(super) start_x: i32,
    pub(super) start_y: i32,
    pub(super) timeline_left: i32,
    pub(super) timeline_width_px: f64,
    pub(super) view_start_us: u64,
    pub(super) view_duration_us: u64,
    pub(super) sequence_duration_us: u64,
    pub(super) track_area_top: i32,
    pub(super) track_scroll: usize,
    pub(super) additive: bool,
}

fn qicut_marquee_time_us(marquee: &QiCutTimelineMarquee, x: i32) -> u64 {
    let fraction = (x - marquee.timeline_left).clamp(0, marquee.timeline_width_px as i32) as f64
        / marquee.timeline_width_px.max(1.0);
    marquee
        .view_start_us
        .saturating_add((fraction * marquee.view_duration_us as f64).round() as u64)
        .min(marquee.sequence_duration_us)
}

fn qicut_marquee_track_rows(
    marquee: &QiCutTimelineMarquee,
    project: &QiCutProject,
) -> Option<(usize, usize)> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == marquee.sequence_id)?;
    if sequence.tracks.is_empty() {
        return None;
    }

    let selection_top = marquee.start_y.min(marquee.current_y);
    let selection_bottom = marquee.start_y.max(marquee.current_y).saturating_add(1);
    let selection_top = (selection_top - marquee.track_area_top).max(0);
    let selection_bottom = (selection_bottom - marquee.track_area_top).clamp(
        0,
        super::qicut_timeline::qicut_timeline_track_viewport_height_px(),
    );
    let expansion = marquee
        .motion_lane_expansion
        .as_ref()
        .map(|(track_id, row_count)| (track_id.as_str(), *row_count));
    let selected_rows = super::qicut_timeline::qicut_visible_track_rows_with_lane_expansion(
        sequence,
        marquee.track_scroll,
        None,
        expansion,
    )
    .into_iter()
    .filter(|row| {
        row.y_offset < selection_bottom && row.y_offset + row.visible_height_px > selection_top
    })
    .map(|row| row.track_index)
    .collect::<Vec<_>>();
    Some((*selected_rows.first()?, *selected_rows.last()?))
}

fn qicut_marquee_hits(project: &QiCutProject, marquee: &QiCutTimelineMarquee) -> Vec<String> {
    let Some(sequence) = project
        .sequences
        .iter()
        .find(|sequence| sequence.id == marquee.sequence_id)
    else {
        return Vec::new();
    };
    let Some((first_row, last_row)) = qicut_marquee_track_rows(marquee, project) else {
        return Vec::new();
    };

    let start_us = qicut_marquee_time_us(marquee, marquee.start_x.min(marquee.current_x));
    let end_us = qicut_marquee_time_us(marquee, marquee.start_x.max(marquee.current_x));
    let (start_us, end_us) = if end_us <= start_us {
        (start_us, start_us.saturating_add(1))
    } else {
        (start_us, end_us)
    };

    sequence
        .tracks
        .iter()
        .enumerate()
        .filter(|(index, track)| *index >= first_row && *index <= last_row && !track.locked)
        .flat_map(|(_, track)| {
            track.clips.iter().filter_map(move |clip| {
                let clip_duration_us = clip.timeline_duration_us()?;
                let clip_end_us = clip.start_us.checked_add(clip_duration_us)?;
                (clip.start_us < end_us && clip_end_us > start_us).then(|| clip.id.clone())
            })
        })
        .collect()
}

fn qicut_marquee_dragged(marquee: &QiCutTimelineMarquee) -> bool {
    (marquee.current_x - marquee.start_x).abs() >= QICUT_TIMELINE_MARQUEE_DRAG_THRESHOLD_PX
        || (marquee.current_y - marquee.start_y).abs() >= QICUT_TIMELINE_MARQUEE_DRAG_THRESHOLD_PX
}

fn qicut_restore_previous_selection(state: &mut QiCutDesktopState, marquee: &QiCutTimelineMarquee) {
    state.selected_track_id = marquee.previous_track_id.clone();
    state.selected_clip_id = marquee.previous_selected_clip_id.clone();
    state.selected_clip_ids = marquee.previous_selected_clip_ids.clone();
    state.selected_caption_id = marquee.previous_caption_id.clone();
}

pub(super) fn qicut_begin_timeline_marquee(start: QiCutTimelineMarqueeStart) -> bool {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return false;
    };
    let Some(sequence) = state.project.as_ref().and_then(|project| {
        project
            .sequences
            .iter()
            .find(|item| item.id == start.sequence_id)
    }) else {
        return false;
    };
    if !sequence
        .tracks
        .iter()
        .any(|track| track.id == start.track_id)
    {
        return false;
    }
    if start.timeline_width_px <= 0.0 || start.view_duration_us == 0 {
        return false;
    }

    let motion_lane_expansion =
        super::qicut_timeline::qicut_motion_lane_expansion_for_state(&state, sequence);
    qicut_editor::qicut_stop_playback_locked(&mut state);
    state.timeline_selected_keyframes.clear();
    state.timeline_marquee = Some(QiCutTimelineMarquee {
        start_x: start.start_x,
        start_y: start.start_y,
        current_x: start.start_x,
        current_y: start.start_y,
        hit_clip_ids: Vec::new(),
        timeline_left: start.timeline_left,
        timeline_width_px: start.timeline_width_px,
        view_start_us: start.view_start_us,
        view_duration_us: start.view_duration_us,
        sequence_duration_us: start.sequence_duration_us.max(1),
        track_area_top: start.track_area_top,
        track_scroll: start.track_scroll,
        motion_lane_expansion,
        sequence_id: start.sequence_id,
        start_track_id: start.track_id,
        additive: start.additive,
        previous_track_id: state.selected_track_id.clone(),
        previous_selected_clip_id: state.selected_clip_id.clone(),
        previous_selected_clip_ids: state.selected_clip_ids.clone(),
        previous_caption_id: state.selected_caption_id.clone(),
    });
    true
}

pub(super) fn qicut_timeline_marquee_active() -> bool {
    qicut_editor::qicut_lock_state().is_some_and(|state| state.timeline_marquee.is_some())
}

pub(super) fn qicut_update_timeline_marquee(cursor_x: i32, cursor_y: i32) {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    let Some(marquee) = state.timeline_marquee.as_mut() else {
        return;
    };
    marquee.current_x = cursor_x;
    marquee.current_y = cursor_y;
    if !qicut_marquee_dragged(marquee) {
        marquee.hit_clip_ids.clear();
        return;
    }
    let marquee = marquee.clone();
    let Some(project) = state.project.as_ref() else {
        return;
    };
    let hits = qicut_marquee_hits(project, &marquee);
    if let Some(marquee) = state.timeline_marquee.as_mut() {
        marquee.hit_clip_ids = hits;
    }
}

pub(super) fn qicut_finish_timeline_marquee(cursor_x: i32, cursor_y: i32) {
    qicut_update_timeline_marquee(cursor_x, cursor_y);
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    let Some(marquee) = state.timeline_marquee.take() else {
        return;
    };
    if !qicut_marquee_dragged(&marquee) {
        if marquee.additive {
            qicut_restore_previous_selection(&mut state, &marquee);
            return;
        }
        state.selected_clip_id = None;
        state.selected_clip_ids.clear();
        state.selected_caption_id = None;
        state.selected_timeline_caption_ids.clear();
        let playhead_us = qicut_marquee_time_us(&marquee, cursor_x)
            .min(marquee.sequence_duration_us.saturating_sub(1));
        state.selected_track_id = Some(marquee.start_track_id.clone());
        drop(state);
        qicut_editor::qicut_set_playhead(playhead_us);
        return;
    }

    let mut selected_clip_ids = if marquee.additive {
        marquee.previous_selected_clip_ids.clone()
    } else {
        Vec::new()
    };
    for clip_id in &marquee.hit_clip_ids {
        if !selected_clip_ids.contains(clip_id) {
            selected_clip_ids.push(clip_id.clone());
        }
    }
    let primary_clip_id = selected_clip_ids.last().cloned();
    let primary_track_id = primary_clip_id.as_ref().and_then(|clip_id| {
        state.project.as_ref().and_then(|project| {
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == marquee.sequence_id)
                .and_then(|sequence| {
                    sequence
                        .tracks
                        .iter()
                        .find(|track| track.clips.iter().any(|clip| &clip.id == clip_id))
                })
                .map(|track| track.id.clone())
        })
    });
    state.selected_clip_id = primary_clip_id;
    state.selected_clip_ids = selected_clip_ids;
    state.selected_track_id = primary_track_id.or_else(|| {
        marquee
            .additive
            .then(|| marquee.previous_track_id.clone())
            .flatten()
            .or_else(|| Some(marquee.start_track_id.clone()))
    });
    if !marquee.additive || !state.selected_clip_ids.is_empty() {
        state.selected_caption_id = None;
        state.selected_timeline_caption_ids.clear();
    }
    state.status = if state.selected_clip_ids.is_empty() {
        "No clips in selection".to_owned()
    } else {
        format!(
            "Selected {} clips · drag to move · Ctrl/Shift-click to remove",
            state.selected_clip_ids.len()
        )
    };
}

pub(super) fn qicut_cancel_timeline_marquee() {
    let Some(mut state) = qicut_editor::qicut_lock_state() else {
        return;
    };
    if let Some(marquee) = state.timeline_marquee.take() {
        qicut_restore_previous_selection(&mut state, &marquee);
    }
}

pub(super) fn qicut_select_timeline_clips_side(direction: i8) -> Result<(), String> {
    if !matches!(direction, -1 | 1) {
        return Err("timeline selection direction must be -1 or 1".to_owned());
    }
    let mut state = qicut_editor::qicut_lock_state()
        .ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    let sequence_id = state
        .selected_sequence_id
        .clone()
        .ok_or_else(|| "Select a sequence before selecting timeline clips".to_owned())?;
    let sequence = state
        .project
        .as_ref()
        .and_then(|project| project.sequences.iter().find(|item| item.id == sequence_id))
        .ok_or_else(|| "The selected sequence no longer exists".to_owned())?;
    let playhead_us = state.playhead_us;
    let mut side_items = Vec::<(usize, u64, bool, String, String)>::new();
    for (track_index, track) in sequence.tracks.iter().enumerate() {
        if track.locked {
            continue;
        }
        for clip in &track.clips {
            let Some(duration_us) = clip.timeline_duration_us() else {
                continue;
            };
            let Some(end_us) = clip.start_us.checked_add(duration_us) else {
                continue;
            };
            let intersects_side = if direction < 0 {
                clip.start_us < playhead_us.saturating_sub(1_000)
            } else {
                end_us > playhead_us.saturating_add(1_000)
            };
            if intersects_side {
                side_items.push((
                    track_index,
                    clip.start_us,
                    false,
                    track.id.clone(),
                    clip.id.clone(),
                ));
            }
        }
        if track.kind == qicut_project::QiCutTrackKind::Captions {
            for cue in &track.captions {
                let intersects_side = if direction < 0 {
                    cue.start_us < playhead_us.saturating_sub(1_000)
                } else {
                    cue.end_us > playhead_us.saturating_add(1_000)
                };
                if intersects_side {
                    side_items.push((
                        track_index,
                        cue.start_us,
                        true,
                        track.id.clone(),
                        cue.id.clone(),
                    ));
                }
            }
        }
    }
    side_items.sort_by_key(|(track_index, start_us, is_caption, _, _)| {
        (*track_index, *start_us, *is_caption)
    });
    let clip_ids = side_items
        .iter()
        .filter(|(_, _, is_caption, _, _)| !is_caption)
        .map(|(_, _, _, _, id)| id.clone())
        .collect::<Vec<_>>();
    let caption_ids = side_items
        .iter()
        .filter(|(_, _, is_caption, _, _)| *is_caption)
        .map(|(_, _, _, track_id, caption_id)| (track_id.clone(), caption_id.clone()))
        .collect::<Vec<_>>();
    let primary_clip_id = clip_ids.last().cloned();
    let primary_clip_track_id = side_items
        .iter()
        .rev()
        .find(|(_, _, is_caption, _, _)| !is_caption)
        .map(|(_, _, _, track_id, _)| track_id.clone());
    let primary_caption = caption_ids.last();
    let caption_batch: Option<(String, String, Vec<String>)> =
        if clip_ids.is_empty() && caption_ids.len() > 1 {
            let first_track_id = &caption_ids[0].0;
            caption_ids
                .iter()
                .all(|(track_id, _)| track_id == first_track_id)
                .then(|| {
                    (
                        sequence_id.clone(),
                        first_track_id.clone(),
                        caption_ids
                            .iter()
                            .map(|(_, caption_id)| caption_id.clone())
                            .collect::<Vec<_>>(),
                    )
                })
        } else {
            None
        };
    let primary_track_id = primary_clip_track_id.or_else(|| {
        caption_batch
            .as_ref()
            .map(|(_, track_id, _)| track_id.clone())
            .or_else(|| primary_caption.map(|(track_id, _)| track_id.clone()))
    });
    let primary_caption_id = if clip_ids.is_empty() {
        caption_batch
            .as_ref()
            .and_then(|(_, _, caption_ids)| caption_ids.first().cloned())
            .or_else(|| primary_caption.map(|(_, caption_id)| caption_id.clone()))
    } else {
        None
    };
    let clip_count = clip_ids.len();
    let caption_count = caption_ids.len();
    let total_count = clip_count + caption_count;
    qicut_editor::qicut_stop_playback_locked(&mut state);
    state.selected_timeline_transition_id = None;
    state.selected_clip_ids = clip_ids;
    state.selected_clip_id = primary_clip_id;
    state.selected_track_id = primary_track_id;
    state.selected_caption_id = primary_caption_id;
    state.selected_caption_batch = caption_batch;
    state.selected_timeline_caption_ids = caption_ids;
    state.timeline_speed_mode_clip_id = None;
    state.timeline_drag = None;
    state.timeline_caption_drag = None;
    state.timeline_keyframe_drag = None;
    state.timeline_selected_keyframes.clear();
    state.timeline_marquee = None;
    state.timeline_snap_guide_us = None;
    let side_name = if direction < 0 { "before" } else { "after" };
    state.status = match (clip_count, caption_count) {
        (0, 0) => format!("No clips or captions {side_name} the playhead"),
        (1, 0) => format!("Selected the clip {side_name} the playhead"),
        (count, 0) => format!("Selected {count} clips {side_name} the playhead"),
        (0, 1) => format!("Selected the caption {side_name} the playhead"),
        (0, count) => format!("Selected {count} captions {side_name} the playhead"),
        _ => format!(
            "Selected {total_count} timeline items ({clip_count} clips, {caption_count} captions) {side_name} the playhead"
        ),
    };
    Ok(())
}

//! Deterministic native equivalents of OpenFilm's clip In, Out, and Loop motions.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutBezierCurve, QiCutClip, QiCutEasing,
    QiCutKeyframe, QiCutValue,
};

const QICUT_CLIP_MOTION_MIN_DURATION_US: u64 = 100_000;
const QICUT_CLIP_MOTION_MAX_LOOP_US: u64 = 10_000_000;
const QICUT_CLIP_MOTION_KEYFRAME_LIMIT: usize = 2_048;
const QICUT_CLIP_MOTION_TIME_QUANTUM_US: u64 = 1_000;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutClipMotionSlot {
    In,
    Out,
    Loop,
}

/// Original keyframes replaced by one generated motion property's bounded time interval.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutClipMotionPropertySnapshot {
    pub property: QiCutAnimatedProperty,
    pub start_us: u64,
    pub end_us: u64,
    pub previous_keyframes: Vec<QiCutKeyframe>,
}

/// Persisted editor state for one replaceable OpenFilm-compatible clip motion slot.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutClipMotionSlotState {
    pub slot: QiCutClipMotionSlot,
    pub preset_id: String,
    pub duration_us: u64,
    pub properties: Vec<QiCutClipMotionPropertySnapshot>,
}

#[derive(Clone, Copy, Debug, Serialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutClipMotionPresetDescriptor {
    pub id: &'static str,
    pub slot: QiCutClipMotionSlot,
    pub name: &'static str,
    pub default_duration_us: u64,
    pub properties: &'static [QiCutAnimatedProperty],
}

const POSITION: &[QiCutAnimatedProperty] = &[QiCutAnimatedProperty::Position];
const SCALE: &[QiCutAnimatedProperty] = &[QiCutAnimatedProperty::Scale];
const ROTATION: &[QiCutAnimatedProperty] = &[QiCutAnimatedProperty::RotationDeg];
const OPACITY: &[QiCutAnimatedProperty] = &[QiCutAnimatedProperty::Opacity];
const SCALE_OPACITY: &[QiCutAnimatedProperty] =
    &[QiCutAnimatedProperty::Scale, QiCutAnimatedProperty::Opacity];
const POSITION_OPACITY: &[QiCutAnimatedProperty] = &[
    QiCutAnimatedProperty::Position,
    QiCutAnimatedProperty::Opacity,
];
const ROTATION_POSITION_OPACITY: &[QiCutAnimatedProperty] = &[
    QiCutAnimatedProperty::RotationDeg,
    QiCutAnimatedProperty::Position,
    QiCutAnimatedProperty::Opacity,
];
const ROTATION_SCALE_OPACITY: &[QiCutAnimatedProperty] = &[
    QiCutAnimatedProperty::RotationDeg,
    QiCutAnimatedProperty::Scale,
    QiCutAnimatedProperty::Opacity,
];
const BLUR_OPACITY: &[QiCutAnimatedProperty] = &[
    QiCutAnimatedProperty::FilterBlurPx,
    QiCutAnimatedProperty::Opacity,
];
const POSITION_BLUR_OPACITY: &[QiCutAnimatedProperty] = &[
    QiCutAnimatedProperty::Position,
    QiCutAnimatedProperty::FilterBlurPx,
    QiCutAnimatedProperty::Opacity,
];
const IN_PRESETS: &[QiCutClipMotionPresetDescriptor] = &[
    desc(
        "motions/in-fade",
        QiCutClipMotionSlot::In,
        "Fade in",
        500_000,
        OPACITY,
    ),
    desc(
        "motions/in-zoom",
        QiCutClipMotionSlot::In,
        "Zoom in",
        500_000,
        SCALE_OPACITY,
    ),
    desc(
        "motions/in-zoom-down",
        QiCutClipMotionSlot::In,
        "Shrink in",
        500_000,
        SCALE_OPACITY,
    ),
    desc(
        "motions/in-pop",
        QiCutClipMotionSlot::In,
        "Pop",
        550_000,
        SCALE_OPACITY,
    ),
    desc(
        "motions/in-slide-left",
        QiCutClipMotionSlot::In,
        "Slide from right",
        500_000,
        POSITION,
    ),
    desc(
        "motions/in-slide-right",
        QiCutClipMotionSlot::In,
        "Slide from left",
        500_000,
        POSITION,
    ),
    desc(
        "motions/in-rise",
        QiCutClipMotionSlot::In,
        "Rise",
        500_000,
        POSITION_OPACITY,
    ),
    desc(
        "motions/in-drop",
        QiCutClipMotionSlot::In,
        "Drop",
        600_000,
        POSITION_OPACITY,
    ),
    desc(
        "motions/in-spin",
        QiCutClipMotionSlot::In,
        "Spin in",
        600_000,
        ROTATION_SCALE_OPACITY,
    ),
    desc(
        "motions/in-blur",
        QiCutClipMotionSlot::In,
        "Blur in",
        600_000,
        BLUR_OPACITY,
    ),
    desc(
        "motions/in-whip",
        QiCutClipMotionSlot::In,
        "Whip in",
        400_000,
        POSITION_BLUR_OPACITY,
    ),
    desc(
        "motions/in-swing",
        QiCutClipMotionSlot::In,
        "Swing in",
        700_000,
        ROTATION_POSITION_OPACITY,
    ),
];
const OUT_PRESETS: &[QiCutClipMotionPresetDescriptor] = &[
    desc(
        "motions/out-fade",
        QiCutClipMotionSlot::Out,
        "Fade out",
        500_000,
        OPACITY,
    ),
    desc(
        "motions/out-zoom",
        QiCutClipMotionSlot::Out,
        "Zoom out",
        500_000,
        SCALE_OPACITY,
    ),
    desc(
        "motions/out-zoom-up",
        QiCutClipMotionSlot::Out,
        "Grow out",
        500_000,
        SCALE_OPACITY,
    ),
    desc(
        "motions/out-slide-left",
        QiCutClipMotionSlot::Out,
        "Slide out left",
        500_000,
        POSITION,
    ),
    desc(
        "motions/out-slide-right",
        QiCutClipMotionSlot::Out,
        "Slide out right",
        500_000,
        POSITION,
    ),
    desc(
        "motions/out-sink",
        QiCutClipMotionSlot::Out,
        "Sink",
        500_000,
        POSITION_OPACITY,
    ),
    desc(
        "motions/out-spin",
        QiCutClipMotionSlot::Out,
        "Spin out",
        600_000,
        ROTATION_SCALE_OPACITY,
    ),
    desc(
        "motions/out-blur",
        QiCutClipMotionSlot::Out,
        "Blur out",
        600_000,
        BLUR_OPACITY,
    ),
];
const LOOP_PRESETS: &[QiCutClipMotionPresetDescriptor] = &[
    desc(
        "motions/loop-pulse",
        QiCutClipMotionSlot::Loop,
        "Pulse",
        1_600_000,
        SCALE,
    ),
    desc(
        "motions/loop-float",
        QiCutClipMotionSlot::Loop,
        "Float",
        2_400_000,
        POSITION,
    ),
    desc(
        "motions/loop-swing",
        QiCutClipMotionSlot::Loop,
        "Sway",
        2_000_000,
        ROTATION,
    ),
    desc(
        "motions/loop-shake",
        QiCutClipMotionSlot::Loop,
        "Shake",
        400_000,
        POSITION,
    ),
    desc(
        "motions/loop-beat",
        QiCutClipMotionSlot::Loop,
        "Heartbeat",
        1_000_000,
        SCALE,
    ),
    desc(
        "motions/loop-flicker",
        QiCutClipMotionSlot::Loop,
        "Flicker",
        1_200_000,
        OPACITY,
    ),
    desc(
        "motions/loop-ken-burns",
        QiCutClipMotionSlot::Loop,
        "Slow push",
        8_000_000,
        SCALE,
    ),
];

const fn desc(
    id: &'static str,
    slot: QiCutClipMotionSlot,
    name: &'static str,
    default_duration_us: u64,
    properties: &'static [QiCutAnimatedProperty],
) -> QiCutClipMotionPresetDescriptor {
    QiCutClipMotionPresetDescriptor {
        id,
        slot,
        name,
        default_duration_us,
        properties,
    }
}

pub fn qicut_clip_motion_preset_catalog() -> Vec<QiCutClipMotionPresetDescriptor> {
    IN_PRESETS
        .iter()
        .chain(OUT_PRESETS)
        .chain(LOOP_PRESETS)
        .copied()
        .collect()
}

#[derive(Clone, Copy, Default)]
struct QiCutMotionOffset {
    translate_x: f64,
    translate_y: f64,
    scale: f64,
    rotation_deg: f64,
    opacity: f64,
    blur_px: f64,
}

impl QiCutMotionOffset {
    const fn neutral() -> Self {
        Self {
            translate_x: 0.0,
            translate_y: 0.0,
            scale: 1.0,
            rotation_deg: 0.0,
            opacity: 1.0,
            blur_px: 0.0,
        }
    }
}

#[derive(Clone, Copy)]
struct QiCutMotionStop {
    percent: u16,
    offset: QiCutMotionOffset,
}

/// Apply one catalog motion as ordinary clip-local keyframes. Existing keys outside the generated
/// property intervals remain intact, so split, preview, export, and MCP sampling share one model.
pub fn qicut_apply_clip_motion_preset(
    clip: &mut QiCutClip,
    preset_id: &str,
    requested_duration_us: Option<u64>,
    stage_width: u32,
    stage_height: u32,
) -> Result<Vec<(QiCutAnimatedProperty, usize)>, String> {
    let descriptor = qicut_motion_descriptor(preset_id)
        .ok_or_else(|| format!("unknown clip motion preset: {preset_id}"))?;
    if stage_width == 0 || stage_height == 0 {
        return Err("clip motion requires positive sequence dimensions".to_owned());
    }
    let clip_duration_us = clip
        .timeline_duration_us()
        .ok_or_else(|| "clip has an invalid timeline duration".to_owned())?;
    let animation_end_us = clip
        .animation_offset_us
        .checked_add(clip_duration_us)
        .ok_or_else(|| "clip motion timeline range exceeds the supported time range".to_owned())?;
    let duration_us = match requested_duration_us {
        Some(duration_us) => duration_us,
        None if descriptor.slot != QiCutClipMotionSlot::Loop => {
            descriptor.default_duration_us.min(clip_duration_us)
        }
        None => descriptor.default_duration_us,
    };
    if duration_us < QICUT_CLIP_MOTION_MIN_DURATION_US {
        return Err("clip motion duration must be at least 100 milliseconds".to_owned());
    }
    if descriptor.slot == QiCutClipMotionSlot::Loop {
        if duration_us > QICUT_CLIP_MOTION_MAX_LOOP_US {
            return Err("loop motion period must not exceed 10 seconds".to_owned());
        }
    } else if duration_us > clip_duration_us {
        return Err("clip motion duration cannot exceed the clip duration".to_owned());
    }

    let mut staged_clip = clip.clone();
    qicut_clear_clip_motion_preset(&mut staged_clip, descriptor.slot)?;
    let mut generated = match descriptor.slot {
        QiCutClipMotionSlot::In => qicut_generate_clip_motion_edge(
            &staged_clip,
            descriptor,
            clip.animation_offset_us,
            clip.animation_offset_us + duration_us,
            stage_width,
            stage_height,
        )?,
        QiCutClipMotionSlot::Out => qicut_generate_clip_motion_edge(
            &staged_clip,
            descriptor,
            animation_end_us - duration_us,
            animation_end_us,
            stage_width,
            stage_height,
        )?,
        QiCutClipMotionSlot::Loop => qicut_generate_clip_motion_loop(
            &staged_clip,
            descriptor,
            duration_us,
            animation_end_us,
            stage_width,
            stage_height,
        )?,
    };
    for track in &mut generated {
        for keyframe in &mut track.keyframes {
            keyframe.at_us = keyframe.at_us.min(animation_end_us);
        }
    }
    let snapshots = qicut_capture_motion_snapshots(&staged_clip, &generated)?;
    for snapshot in &snapshots {
        for active in &staged_clip.motion_presets {
            if active.properties.iter().any(|existing| {
                existing.property == snapshot.property
                    && existing.start_us <= snapshot.end_us
                    && snapshot.start_us <= existing.end_us
            }) {
                return Err(format!(
                    "clip motion slot {:?} overlaps active preset {} on {:?}; clear or shorten one motion first",
                    active.slot, active.preset_id, snapshot.property
                ));
            }
        }
    }
    let changed = qicut_merge_clip_motion_tracks(&mut staged_clip, generated)?;
    staged_clip.motion_presets.push(QiCutClipMotionSlotState {
        slot: descriptor.slot,
        preset_id: descriptor.id.to_owned(),
        duration_us,
        properties: snapshots,
    });
    *clip = staged_clip;
    Ok(changed)
}

/// Restore and remove one In, Out, or Loop slot without disturbing keys beyond its overwrite window.
/// Returns `false` when the requested slot is already empty.
pub fn qicut_clear_clip_motion_preset(
    clip: &mut QiCutClip,
    slot: QiCutClipMotionSlot,
) -> Result<bool, String> {
    let Some(index) = clip
        .motion_presets
        .iter()
        .position(|state| state.slot == slot)
    else {
        return Ok(false);
    };
    let state = clip.motion_presets.remove(index);
    for snapshot in state.properties {
        if let Some(track_index) = clip
            .animations
            .iter()
            .position(|track| track.property == snapshot.property)
        {
            let track = &mut clip.animations[track_index];
            track.keyframes.retain(|keyframe| {
                keyframe.at_us < snapshot.start_us || keyframe.at_us > snapshot.end_us
            });
            track.keyframes.extend(snapshot.previous_keyframes);
            track.keyframes.sort_by_key(|keyframe| keyframe.at_us);
            if track.keyframes.is_empty() {
                clip.animations.remove(track_index);
            }
        } else if !snapshot.previous_keyframes.is_empty() {
            clip.animations.push(QiCutAnimationTrack {
                property: snapshot.property,
                keyframes: snapshot.previous_keyframes,
            });
        }
    }
    Ok(true)
}

/// Detach hand-edited properties from active slot snapshots so later clears cannot erase edits.
pub fn qicut_forget_clip_motion_properties(
    clip: &mut QiCutClip,
    properties: &[QiCutAnimatedProperty],
) {
    for state in &mut clip.motion_presets {
        state
            .properties
            .retain(|snapshot| !properties.contains(&snapshot.property));
    }
    clip.motion_presets
        .retain(|state| !state.properties.is_empty());
}

/// Check that serialized slot snapshots refer to supported, unique catalog properties and bounded
/// keyframes. This keeps project files safe to edit even when loaded from an older or hand-written source.
pub fn qicut_validate_clip_motion_states(clip: &QiCutClip) -> Result<(), String> {
    if clip.motion_presets.len() > 3 {
        return Err("a clip may persist at most three motion slots".to_owned());
    }
    for (index, state) in clip.motion_presets.iter().enumerate() {
        if clip.motion_presets[..index]
            .iter()
            .any(|previous| previous.slot == state.slot)
        {
            return Err(format!("duplicate {:?} clip motion slot", state.slot));
        }
        let descriptor = qicut_motion_descriptor(&state.preset_id)
            .ok_or_else(|| format!("unknown stored clip motion preset: {}", state.preset_id))?;
        if descriptor.slot != state.slot || state.duration_us < QICUT_CLIP_MOTION_MIN_DURATION_US {
            return Err(format!(
                "invalid stored clip motion slot {}",
                state.preset_id
            ));
        }
        let clip_duration_us = clip
            .timeline_duration_us()
            .ok_or_else(|| "stored clip motion belongs to an invalid clip range".to_owned())?;
        if (state.slot == QiCutClipMotionSlot::Loop
            && state.duration_us > QICUT_CLIP_MOTION_MAX_LOOP_US)
            || (state.slot != QiCutClipMotionSlot::Loop && state.duration_us > clip_duration_us)
        {
            return Err(format!(
                "invalid duration for stored clip motion {}",
                state.preset_id
            ));
        }
        let animation_end_us = clip
            .animation_offset_us
            .checked_add(clip_duration_us)
            .ok_or_else(|| "stored clip motion exceeds the clip animation range".to_owned())?;
        let (generated_start_us, generated_end_us) = match state.slot {
            QiCutClipMotionSlot::In => (
                qicut_motion_keyframe_time_us(clip.animation_offset_us).min(animation_end_us),
                qicut_motion_keyframe_time_us(
                    clip.animation_offset_us
                        .checked_add(state.duration_us)
                        .ok_or_else(|| "stored In motion range overflows".to_owned())?,
                )
                .min(animation_end_us),
            ),
            QiCutClipMotionSlot::Out => (
                qicut_motion_keyframe_time_us(animation_end_us - state.duration_us)
                    .min(animation_end_us),
                qicut_motion_keyframe_time_us(animation_end_us).min(animation_end_us),
            ),
            QiCutClipMotionSlot::Loop => (
                qicut_motion_keyframe_time_us(clip.animation_offset_us).min(animation_end_us),
                qicut_motion_keyframe_time_us(animation_end_us).min(animation_end_us),
            ),
        };
        let expected_snapshot_start_us =
            generated_start_us.saturating_sub(QICUT_CLIP_MOTION_TIME_QUANTUM_US);
        let expected_snapshot_end_us =
            generated_end_us.saturating_add(QICUT_CLIP_MOTION_TIME_QUANTUM_US);
        for (property_index, snapshot) in state.properties.iter().enumerate() {
            if !descriptor.properties.contains(&snapshot.property)
                || state.properties[..property_index]
                    .iter()
                    .any(|previous| previous.property == snapshot.property)
                || snapshot.start_us != expected_snapshot_start_us
                || snapshot.end_us != expected_snapshot_end_us
            {
                return Err(format!(
                    "invalid stored property snapshot in clip motion {}",
                    state.preset_id
                ));
            }
            if clip.motion_presets[..index]
                .iter()
                .flat_map(|previous| &previous.properties)
                .any(|previous| {
                    previous.property == snapshot.property
                        && previous.start_us <= snapshot.end_us
                        && snapshot.start_us <= previous.end_us
                })
            {
                return Err(format!(
                    "overlapping stored snapshots for {:?}",
                    snapshot.property
                ));
            }
            let mut previous_time = None;
            if snapshot.previous_keyframes.len() > QICUT_CLIP_MOTION_KEYFRAME_LIMIT {
                return Err(format!(
                    "original keyframe snapshot exceeds the limit in clip motion {}",
                    state.preset_id
                ));
            }
            for keyframe in &snapshot.previous_keyframes {
                if keyframe.at_us < snapshot.start_us
                    || keyframe.at_us > snapshot.end_us
                    || previous_time.is_some_and(|time| keyframe.at_us <= time)
                {
                    return Err(format!(
                        "invalid original keyframe snapshot in clip motion {}",
                        state.preset_id
                    ));
                }
                previous_time = Some(keyframe.at_us);
            }
        }
        if state.properties.is_empty() {
            return Err(format!("empty stored clip motion slot {}", state.preset_id));
        }
    }
    Ok(())
}

fn qicut_capture_motion_snapshots(
    clip: &QiCutClip,
    generated: &[QiCutAnimationTrack],
) -> Result<Vec<QiCutClipMotionPropertySnapshot>, String> {
    generated
        .iter()
        .map(|generated_track| {
            let first_us = generated_track
                .keyframes
                .first()
                .map(|keyframe| keyframe.at_us)
                .ok_or_else(|| "clip motion generated an empty property track".to_owned())?;
            let last_us = generated_track
                .keyframes
                .last()
                .map(|keyframe| keyframe.at_us)
                .ok_or_else(|| "clip motion generated an empty property track".to_owned())?;
            let start_us = first_us.saturating_sub(QICUT_CLIP_MOTION_TIME_QUANTUM_US);
            let end_us = last_us.saturating_add(QICUT_CLIP_MOTION_TIME_QUANTUM_US);
            let previous_keyframes = clip
                .animations
                .iter()
                .find(|track| track.property == generated_track.property)
                .map(|track| {
                    track
                        .keyframes
                        .iter()
                        .filter(|keyframe| keyframe.at_us >= start_us && keyframe.at_us <= end_us)
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();
            Ok(QiCutClipMotionPropertySnapshot {
                property: generated_track.property,
                start_us,
                end_us,
                previous_keyframes,
            })
        })
        .collect()
}

fn qicut_motion_descriptor(preset_id: &str) -> Option<&'static QiCutClipMotionPresetDescriptor> {
    let canonical_id = if preset_id.starts_with("motions/") {
        preset_id
    } else {
        // Accept the catalog slug for clients that already strip the library's namespace.
        return qicut_motion_descriptor(&format!("motions/{preset_id}"));
    };
    IN_PRESETS
        .iter()
        .chain(OUT_PRESETS)
        .chain(LOOP_PRESETS)
        .find(|descriptor| descriptor.id == canonical_id)
}

fn qicut_generate_clip_motion_edge(
    clip: &QiCutClip,
    descriptor: &QiCutClipMotionPresetDescriptor,
    start_us: u64,
    end_us: u64,
    stage_width: u32,
    stage_height: u32,
) -> Result<Vec<QiCutAnimationTrack>, String> {
    let (from, to, curve, middle) = qicut_edge_motion(descriptor.id, stage_width, stage_height);
    let mut generated = Vec::with_capacity(descriptor.properties.len());
    for property in descriptor.properties {
        let from_value = qicut_motion_property_value(clip, *property, start_us, from);
        let to_value = qicut_motion_property_value(clip, *property, end_us, to);
        let mut keyframes = Vec::with_capacity(if middle.is_some() { 3 } else { 2 });
        if descriptor.slot == QiCutClipMotionSlot::In {
            keyframes.push(qicut_motion_key(start_us, from_value, curve));
            if let Some((percent, offset)) = middle {
                let at_us = start_us + (end_us - start_us) * u64::from(percent) / 100;
                keyframes.push(qicut_motion_key(
                    at_us,
                    qicut_motion_property_value(clip, *property, at_us, offset),
                    Some(qicut_curve(0.34, 1.0, 0.64, 1.0)),
                ));
            }
            keyframes.push(qicut_motion_key(end_us, to_value, None));
        } else {
            keyframes.push(qicut_motion_key(start_us, from_value, curve));
            if let Some((percent, offset)) = middle {
                let at_us = start_us + (end_us - start_us) * u64::from(percent) / 100;
                keyframes.push(qicut_motion_key(
                    at_us,
                    qicut_motion_property_value(clip, *property, at_us, offset),
                    curve,
                ));
            }
            keyframes.push(qicut_motion_key(end_us, to_value, None));
        }
        generated.push(QiCutAnimationTrack {
            property: *property,
            keyframes,
        });
    }
    Ok(generated)
}

fn qicut_generate_clip_motion_loop(
    clip: &QiCutClip,
    descriptor: &QiCutClipMotionPresetDescriptor,
    period_us: u64,
    end_us: u64,
    stage_width: u32,
    stage_height: u32,
) -> Result<Vec<QiCutAnimationTrack>, String> {
    let start_us = clip.animation_offset_us;
    let stops = qicut_loop_stops(descriptor.id, stage_width, stage_height);
    if stops.len() < 2 {
        return Err("loop motion catalog entry must contain at least two stops".to_owned());
    }
    let cycle_count = end_us.saturating_sub(start_us).div_ceil(period_us);
    let estimated_keyframes = usize::try_from(cycle_count)
        .ok()
        .and_then(|cycles| cycles.checked_mul(stops.len()))
        .ok_or_else(|| "loop motion keyframe count exceeds the supported range".to_owned())?;
    if estimated_keyframes > QICUT_CLIP_MOTION_KEYFRAME_LIMIT {
        return Err(format!(
            "loop motion would exceed {QICUT_CLIP_MOTION_KEYFRAME_LIMIT} keyframes per property; shorten the clip or use a longer loop period"
        ));
    }
    let curve = qicut_loop_curve(descriptor.id);
    let mut keyframes_by_property = descriptor
        .properties
        .iter()
        .copied()
        .map(|property| (property, Vec::new()))
        .collect::<Vec<_>>();
    let mut cycle_start = start_us;
    while cycle_start < end_us {
        for stop in &stops {
            let at_us =
                cycle_start.saturating_add(period_us.saturating_mul(u64::from(stop.percent)) / 100);
            if at_us > end_us {
                break;
            }
            if stop.percent == 100 && at_us < end_us {
                // The next iteration's 0% value owns this exact boundary (notably Ken Burns resets here).
                continue;
            }
            for (property, keyframes) in &mut keyframes_by_property {
                keyframes.push(qicut_motion_key(
                    at_us,
                    qicut_motion_property_value(clip, *property, at_us, stop.offset),
                    (at_us < end_us).then_some(curve),
                ));
            }
        }
        let Some(next_start) = cycle_start.checked_add(period_us) else {
            return Err("loop motion cycle time exceeds the supported range".to_owned());
        };
        if next_start <= cycle_start {
            return Err("loop motion period must advance time".to_owned());
        }
        cycle_start = next_start;
    }
    let last_cycle_start = cycle_start.saturating_sub(period_us);
    let final_elapsed_us = end_us.saturating_sub(last_cycle_start);
    let final_offset = if final_elapsed_us.is_multiple_of(period_us) {
        stops.last().expect("loop stops were checked").offset
    } else {
        let phase_percent = (u128::from(final_elapsed_us) * 100 / u128::from(period_us)) as u16;
        qicut_motion_offset_at_percent(&stops, phase_percent.min(100), curve)
    };
    for (property, keyframes) in &mut keyframes_by_property {
        if keyframes
            .last()
            .is_some_and(|keyframe| keyframe.at_us < end_us)
        {
            keyframes.push(qicut_motion_key(
                end_us,
                qicut_motion_property_value(clip, *property, end_us, final_offset),
                None,
            ));
        }
        if keyframes.len() > QICUT_CLIP_MOTION_KEYFRAME_LIMIT {
            return Err(format!(
                "loop motion would exceed {QICUT_CLIP_MOTION_KEYFRAME_LIMIT} keyframes for {property:?}; shorten the clip or use a longer loop period"
            ));
        }
    }
    Ok(keyframes_by_property
        .into_iter()
        .map(|(property, keyframes)| QiCutAnimationTrack {
            property,
            keyframes,
        })
        .collect())
}

fn qicut_motion_offset_at_percent(
    stops: &[QiCutMotionStop],
    percent: u16,
    curve: QiCutBezierCurve,
) -> QiCutMotionOffset {
    let right_index = stops.partition_point(|stop| stop.percent < percent);
    if right_index == 0 {
        return stops[0].offset;
    }
    if right_index >= stops.len() {
        return stops[stops.len() - 1].offset;
    }
    let left = stops[right_index - 1];
    let right = stops[right_index];
    let span = u32::from(right.percent.saturating_sub(left.percent));
    if span == 0 {
        return right.offset;
    }
    let linear = f64::from(percent.saturating_sub(left.percent)) / f64::from(span);
    let progress = curve.sample(linear).clamp(0.0, 1.0);
    let interpolate = |from: f64, to: f64| from + (to - from) * progress;
    QiCutMotionOffset {
        translate_x: interpolate(left.offset.translate_x, right.offset.translate_x),
        translate_y: interpolate(left.offset.translate_y, right.offset.translate_y),
        scale: interpolate(left.offset.scale, right.offset.scale),
        rotation_deg: interpolate(left.offset.rotation_deg, right.offset.rotation_deg),
        opacity: interpolate(left.offset.opacity, right.offset.opacity),
        blur_px: interpolate(left.offset.blur_px, right.offset.blur_px),
    }
}

fn qicut_motion_property_value(
    clip: &QiCutClip,
    property: QiCutAnimatedProperty,
    at_us: u64,
    offset: QiCutMotionOffset,
) -> QiCutValue {
    let base = clip
        .animations
        .iter()
        .find(|track| track.property == property)
        .and_then(|track| track.sample(at_us));
    match property {
        QiCutAnimatedProperty::Position => {
            let (x, y) = match base {
                Some(QiCutValue::Vector2 { x, y }) => (x, y),
                _ => (clip.visual.x_px, clip.visual.y_px),
            };
            QiCutValue::Vector2 {
                x: x + offset.translate_x,
                y: y + offset.translate_y,
            }
        }
        QiCutAnimatedProperty::Scale => {
            let (x, y) = match base {
                Some(QiCutValue::Vector2 { x, y }) => (x, y),
                _ => (1.0, 1.0),
            };
            QiCutValue::Vector2 {
                x: x * offset.scale,
                y: y * offset.scale,
            }
        }
        QiCutAnimatedProperty::RotationDeg => {
            let value = match base {
                Some(QiCutValue::Scalar { value }) => value,
                _ => clip.visual.rotation_deg,
            };
            QiCutValue::Scalar {
                value: value + offset.rotation_deg,
            }
        }
        QiCutAnimatedProperty::Opacity => {
            let value = match base {
                Some(QiCutValue::Scalar { value }) => value,
                _ => clip.visual.opacity,
            };
            QiCutValue::Scalar {
                value: value * offset.opacity,
            }
        }
        QiCutAnimatedProperty::FilterBlurPx => {
            let value = match base {
                Some(QiCutValue::Scalar { value }) => value,
                _ => 0.0,
            };
            QiCutValue::Scalar {
                value: value + offset.blur_px,
            }
        }
        _ => unreachable!("clip motion presets only declare supported visual properties"),
    }
}

fn qicut_merge_clip_motion_tracks(
    clip: &mut QiCutClip,
    generated: Vec<QiCutAnimationTrack>,
) -> Result<Vec<(QiCutAnimatedProperty, usize)>, String> {
    let mut prepared = Vec::with_capacity(generated.len());
    let mut seen_properties = Vec::with_capacity(generated.len());
    for mut generated_track in generated {
        let property = generated_track.property;
        if seen_properties.contains(&property) {
            return Err(format!(
                "clip motion generated duplicate tracks for {property:?}"
            ));
        }
        seen_properties.push(property);
        generated_track
            .keyframes
            .sort_by_key(|keyframe| keyframe.at_us);
        generated_track
            .keyframes
            .dedup_by_key(|keyframe| keyframe.at_us);
        let first_us = generated_track
            .keyframes
            .first()
            .map(|keyframe| keyframe.at_us)
            .ok_or_else(|| "clip motion generated an empty property track".to_owned())?;
        let last_us = generated_track
            .keyframes
            .last()
            .map(|keyframe| keyframe.at_us)
            .unwrap_or(first_us);
        let track_index = clip
            .animations
            .iter()
            .position(|track| track.property == property);
        let mut merged = track_index
            .map(|index| {
                clip.animations[index]
                    .keyframes
                    .iter()
                    .filter(|keyframe| {
                        keyframe
                            .at_us
                            .saturating_add(QICUT_CLIP_MOTION_TIME_QUANTUM_US)
                            < first_us
                            || keyframe.at_us
                                > last_us.saturating_add(QICUT_CLIP_MOTION_TIME_QUANTUM_US)
                    })
                    .cloned()
                    .map(|keyframe| (keyframe.at_us, keyframe))
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        for keyframe in generated_track.keyframes {
            merged.insert(keyframe.at_us, keyframe);
        }
        if merged.len() > QICUT_CLIP_MOTION_KEYFRAME_LIMIT {
            return Err(format!(
                "clip motion would create more than {QICUT_CLIP_MOTION_KEYFRAME_LIMIT} keyframes for {property:?}"
            ));
        }
        prepared.push((
            property,
            merged.into_values().collect::<Vec<_>>(),
            track_index,
        ));
    }
    let mut updated = Vec::with_capacity(prepared.len());
    for (property, keyframes, track_index) in prepared {
        if let Some(index) = track_index {
            clip.animations[index].keyframes = keyframes;
        } else {
            clip.animations.push(QiCutAnimationTrack {
                property,
                keyframes,
            });
        }
        let count = clip
            .animations
            .iter()
            .find(|track| track.property == property)
            .map_or(0, |track| track.keyframes.len());
        updated.push((property, count));
    }
    Ok(updated)
}

macro_rules! offset {
    ($($field:ident = $value:expr),+ $(,)?) => {{
        let mut value = QiCutMotionOffset::neutral();
        $(value.$field = $value;)+
        value
    }};
}

fn qicut_edge_motion(
    id: &str,
    stage_width: u32,
    stage_height: u32,
) -> (
    QiCutMotionOffset,
    QiCutMotionOffset,
    Option<QiCutBezierCurve>,
    Option<(u16, QiCutMotionOffset)>,
) {
    let neutral = QiCutMotionOffset::neutral();
    let width = f64::from(stage_width);
    let height = f64::from(stage_height);
    let (motion, curve, middle) = match id {
        "motions/in-fade" => (offset!(opacity = 0.0), qicut_ease_out(), None),
        "motions/in-zoom" => (
            offset!(scale = 0.6, opacity = 0.0),
            qicut_curve(0.0, 0.55, 0.45, 1.0),
            None,
        ),
        "motions/in-zoom-down" => (
            offset!(scale = 1.4, opacity = 0.0),
            qicut_curve(0.0, 0.55, 0.45, 1.0),
            None,
        ),
        "motions/in-pop" => (
            offset!(scale = 0.2, opacity = 0.0),
            qicut_curve(0.34, 1.0, 0.64, 1.0),
            Some((75, offset!(scale = 1.08, opacity = 0.92))),
        ),
        "motions/in-slide-left" => (
            offset!(translate_x = width),
            qicut_curve(0.0, 0.55, 0.45, 1.0),
            None,
        ),
        "motions/in-slide-right" => (
            offset!(translate_x = -width),
            qicut_curve(0.0, 0.55, 0.45, 1.0),
            None,
        ),
        "motions/in-rise" => (
            offset!(translate_y = height * 0.30, opacity = 0.0),
            qicut_curve(0.0, 0.55, 0.45, 1.0),
            None,
        ),
        "motions/in-drop" => (
            offset!(translate_y = -height * 0.40, opacity = 0.0),
            qicut_curve(0.34, 1.0, 0.64, 1.0),
            None,
        ),
        "motions/in-spin" => (
            offset!(rotation_deg = -120.0, scale = 0.3, opacity = 0.0),
            qicut_curve(0.0, 0.55, 0.45, 1.0),
            None,
        ),
        "motions/in-blur" => (
            offset!(blur_px = 24.0, opacity = 0.0),
            qicut_ease_out(),
            None,
        ),
        "motions/in-whip" => (
            offset!(translate_x = -width * 0.30, blur_px = 18.0, opacity = 0.0),
            qicut_curve(0.0, 0.55, 0.45, 1.0),
            None,
        ),
        "motions/in-swing" => (
            offset!(
                rotation_deg = 18.0,
                translate_y = height * 0.10,
                opacity = 0.0
            ),
            qicut_curve(0.34, 1.0, 0.64, 1.0),
            None,
        ),
        "motions/out-fade" => (offset!(opacity = 0.0), qicut_ease_in(), None),
        "motions/out-zoom" => (
            offset!(scale = 0.6, opacity = 0.0),
            qicut_curve(0.55, 0.0, 1.0, 0.45),
            None,
        ),
        "motions/out-zoom-up" => (
            offset!(scale = 1.4, opacity = 0.0),
            qicut_curve(0.55, 0.0, 1.0, 0.45),
            None,
        ),
        "motions/out-slide-left" => (
            offset!(translate_x = -width),
            qicut_curve(0.55, 0.0, 1.0, 0.45),
            None,
        ),
        "motions/out-slide-right" => (
            offset!(translate_x = width),
            qicut_curve(0.55, 0.0, 1.0, 0.45),
            None,
        ),
        "motions/out-sink" => (
            offset!(translate_y = height * 0.30, opacity = 0.0),
            qicut_curve(0.55, 0.0, 1.0, 0.45),
            None,
        ),
        "motions/out-spin" => (
            offset!(rotation_deg = 120.0, scale = 0.3, opacity = 0.0),
            qicut_curve(0.55, 0.0, 1.0, 0.45),
            None,
        ),
        "motions/out-blur" => (
            offset!(blur_px = 24.0, opacity = 0.0),
            qicut_ease_in(),
            None,
        ),
        _ => (neutral, qicut_curve(0.0, 0.0, 1.0, 1.0), None),
    };
    if id.starts_with("motions/in-") {
        (motion, neutral, Some(curve), middle)
    } else {
        (neutral, motion, Some(curve), middle)
    }
}

fn qicut_loop_stops(id: &str, stage_width: u32, stage_height: u32) -> Vec<QiCutMotionStop> {
    let width = f64::from(stage_width);
    let height = f64::from(stage_height);
    match id {
        "motions/loop-pulse" => vec![
            stop(0, offset!(scale = 1.0)),
            stop(50, offset!(scale = 1.05)),
            stop(100, offset!(scale = 1.0)),
        ],
        "motions/loop-float" => vec![
            stop(0, offset!(translate_y = 0.0)),
            stop(50, offset!(translate_y = -height * 0.025)),
            stop(100, offset!(translate_y = 0.0)),
        ],
        "motions/loop-swing" => vec![
            stop(0, offset!(rotation_deg = -3.0)),
            stop(50, offset!(rotation_deg = 3.0)),
            stop(100, offset!(rotation_deg = -3.0)),
        ],
        "motions/loop-shake" => vec![
            stop(0, QiCutMotionOffset::neutral()),
            stop(
                20,
                offset!(translate_x = -width * 0.012, translate_y = height * 0.006),
            ),
            stop(
                40,
                offset!(translate_x = width * 0.010, translate_y = -height * 0.008),
            ),
            stop(
                60,
                offset!(translate_x = -width * 0.008, translate_y = -height * 0.004),
            ),
            stop(
                80,
                offset!(translate_x = width * 0.006, translate_y = height * 0.008),
            ),
            stop(100, QiCutMotionOffset::neutral()),
        ],
        "motions/loop-beat" => vec![
            stop(0, offset!(scale = 1.0)),
            stop(14, offset!(scale = 1.08)),
            stop(28, offset!(scale = 1.0)),
            stop(42, offset!(scale = 1.06)),
            stop(70, offset!(scale = 1.0)),
            stop(100, offset!(scale = 1.0)),
        ],
        "motions/loop-flicker" => vec![
            stop(0, offset!(opacity = 1.0)),
            stop(46, offset!(opacity = 1.0)),
            stop(48, offset!(opacity = 0.4)),
            stop(50, offset!(opacity = 1.0)),
            stop(70, offset!(opacity = 0.7)),
            stop(72, offset!(opacity = 1.0)),
            stop(100, offset!(opacity = 1.0)),
        ],
        "motions/loop-ken-burns" => vec![
            stop(0, offset!(scale = 1.0)),
            stop(100, offset!(scale = 1.12)),
        ],
        _ => Vec::new(),
    }
}

fn qicut_motion_key(
    at_us: u64,
    value: QiCutValue,
    bezier: Option<QiCutBezierCurve>,
) -> QiCutKeyframe {
    QiCutKeyframe {
        at_us: qicut_motion_keyframe_time_us(at_us),
        value,
        easing: if bezier.is_some() {
            QiCutEasing::Bezier
        } else {
            QiCutEasing::Linear
        },
        bezier,
    }
}

fn qicut_motion_keyframe_time_us(at_us: u64) -> u64 {
    at_us.saturating_add(QICUT_CLIP_MOTION_TIME_QUANTUM_US / 2) / QICUT_CLIP_MOTION_TIME_QUANTUM_US
        * QICUT_CLIP_MOTION_TIME_QUANTUM_US
}

fn qicut_ease_in() -> QiCutBezierCurve {
    qicut_curve(0.42, 0.0, 1.0, 1.0)
}

fn qicut_ease_out() -> QiCutBezierCurve {
    qicut_curve(0.0, 0.0, 0.58, 1.0)
}

fn qicut_loop_curve(id: &str) -> QiCutBezierCurve {
    match id {
        "motions/loop-shake" | "motions/loop-flicker" => qicut_curve(0.0, 0.0, 1.0, 1.0),
        "motions/loop-beat" => qicut_ease_out(),
        _ => qicut_curve(0.42, 0.0, 0.58, 1.0),
    }
}

const fn qicut_curve(x1: f64, y1: f64, x2: f64, y2: f64) -> QiCutBezierCurve {
    QiCutBezierCurve { x1, y1, x2, y2 }
}

const fn stop(percent: u16, offset: QiCutMotionOffset) -> QiCutMotionStop {
    QiCutMotionStop { percent, offset }
}

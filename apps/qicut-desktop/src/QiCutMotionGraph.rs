use qicut_core::QiCutEditCommand;
use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutBezierCurve, QiCutClipSource, QiCutEasing,
    QiCutKeyframe, QiCutProject, QiCutRational, QiCutValue,
};
use windows_sys::Win32::Foundation::RECT;

use super::{
    QiCutDesktopState, qicut_animation_time_at_playhead,
    qicut_apply_command_for_project_at_revision, qicut_lock_state, qicut_snap_timeline_time_us,
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum QiCutMotionGraphTarget {
    Clip {
        track_id: String,
        clip_id: String,
    },
    Layer {
        composition_id: String,
        layer_id: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QiCutMotionGraphSelection {
    target: QiCutMotionGraphTarget,
    property: QiCutAnimatedProperty,
    at_us: u64,
}

#[derive(Clone, Debug)]
struct QiCutMotionGraphContext {
    target: QiCutMotionGraphTarget,
    tracks: Vec<QiCutAnimationTrack>,
    minimum_time_us: u64,
    maximum_time_us: u64,
    frame_rate: QiCutRational,
    playhead_time_us: Option<u64>,
}

pub struct QiCutMotionGraphDrag {
    pub property: QiCutAnimatedProperty,
    target: QiCutMotionGraphTarget,
    expected_revision: u64,
    manifest_path: std::path::PathBuf,
    original_keyframes: Vec<QiCutKeyframe>,
    preview_keyframes: Vec<QiCutKeyframe>,
    original_at_us: u64,
    pub keyframe_index: usize,
    pub component: usize,
    pub handle_index: Option<usize>,
    minimum_time_us: u64,
    maximum_time_us: u64,
    component_range: (f64, f64),
    frame_rate: QiCutRational,
    plot: RECT,
    dragged: bool,
}

#[derive(Clone)]
pub struct QiCutMotionGraphView {
    pub selected_property: QiCutAnimatedProperty,
    pub curves: Vec<QiCutMotionGraphCurveView>,
    pub plot: RECT,
    pub minimum_time_us: u64,
    pub maximum_time_us: u64,
    pub playhead_time_us: Option<u64>,
    pub selected_keys: Vec<(QiCutAnimatedProperty, u64)>,
}

#[derive(Clone)]
pub struct QiCutMotionGraphCurveView {
    pub property: QiCutAnimatedProperty,
    pub track: QiCutAnimationTrack,
    pub component_ranges: Vec<Option<(f64, f64)>>,
}

impl QiCutMotionGraphCurveView {
    pub fn component_count(&self) -> usize {
        self.track.keyframes.first().map_or(0, |keyframe| {
            qicut_motion_graph_component_count(&keyframe.value)
        })
    }

    pub fn point_for_keyframe(
        &self,
        keyframe: &QiCutKeyframe,
        component: usize,
        view: &QiCutMotionGraphView,
    ) -> Option<(i32, i32)> {
        let value = qicut_motion_value_component(&keyframe.value, component)?;
        let y = self.y_for_value(value, component, view.plot)?;
        Some((view.x_for_time(keyframe.at_us), y))
    }

    pub fn handle_point(
        &self,
        segment_index: usize,
        component: usize,
        handle_index: usize,
        view: &QiCutMotionGraphView,
    ) -> Option<(i32, i32)> {
        if matches!(
            self.property,
            QiCutAnimatedProperty::FaceRetouch { .. }
                | QiCutAnimatedProperty::FaceRetouchColor { .. }
        ) {
            return None;
        }
        let start = self.track.keyframes.get(segment_index)?;
        let end = self.track.keyframes.get(segment_index + 1)?;
        let controls = qicut_motion_graph_bezier(start)?;
        let start_value = qicut_motion_value_component(&start.value, component)?;
        let end_value = qicut_motion_value_component(&end.value, component)?;
        if (end_value - start_value).abs() <= 1e-9 {
            return None;
        }
        let (time_progress, value_progress) = match handle_index {
            0 => (controls.x1, controls.y1),
            1 => (controls.x2, controls.y2),
            _ => return None,
        };
        let segment_duration = end.at_us.saturating_sub(start.at_us);
        let time_us = start.at_us.saturating_add(
            (segment_duration as f64 * time_progress)
                .round()
                .clamp(0.0, segment_duration as f64) as u64,
        );
        let value = start_value + (end_value - start_value) * value_progress;
        Some((
            view.x_for_time(time_us),
            self.y_for_value(value, component, view.plot)?,
        ))
    }

    pub fn component_shows_segment(&self, segment_index: usize, component: usize) -> bool {
        let Some(start) = self.track.keyframes.get(segment_index) else {
            return false;
        };
        let Some(end) = self.track.keyframes.get(segment_index + 1) else {
            return false;
        };
        if !matches!(&start.value, QiCutValue::Vector2 { .. }) {
            return qicut_motion_value_component(&start.value, component)
                .zip(qicut_motion_value_component(&end.value, component))
                .is_some_and(|(left, right)| (right - left).abs() > 1e-6);
        }
        let Some(start_x) = qicut_motion_value_component(&start.value, 0) else {
            return false;
        };
        let Some(end_x) = qicut_motion_value_component(&end.value, 0) else {
            return false;
        };
        let Some(start_y) = qicut_motion_value_component(&start.value, 1) else {
            return false;
        };
        let Some(end_y) = qicut_motion_value_component(&end.value, 1) else {
            return false;
        };
        let delta = [(end_x - start_x).abs(), (end_y - start_y).abs()];
        delta[component.min(1)] >= delta[1 - component.min(1)] && delta[component.min(1)] > 1e-6
    }

    pub fn y_for_value(&self, value: f64, component: usize, plot: RECT) -> Option<i32> {
        let (minimum_value, maximum_value) =
            self.component_ranges.get(component).copied().flatten()?;
        let span = (maximum_value - minimum_value).max(f64::EPSILON);
        let progress = ((value - minimum_value) / span).clamp(0.0, 1.0);
        Some(plot.bottom - (progress * f64::from(plot.bottom - plot.top)).round() as i32)
    }

    pub fn sample_component(&self, time_us: u64, component: usize) -> Option<f64> {
        qicut_motion_value_component(&self.track.sample(time_us)?, component)
    }
}

fn qicut_motion_graph_bezier(keyframe: &QiCutKeyframe) -> Option<QiCutBezierCurve> {
    match keyframe.easing {
        QiCutEasing::Hold => None,
        QiCutEasing::Linear => Some(QiCutBezierCurve {
            x1: 1.0 / 3.0,
            y1: 1.0 / 3.0,
            x2: 2.0 / 3.0,
            y2: 2.0 / 3.0,
        }),
        QiCutEasing::Bezier => Some(keyframe.bezier.unwrap_or_default()),
    }
}

impl QiCutMotionGraphView {
    pub fn x_for_time(&self, time_us: u64) -> i32 {
        let span = self
            .maximum_time_us
            .saturating_sub(self.minimum_time_us)
            .max(1);
        let progress = time_us.saturating_sub(self.minimum_time_us).min(span) as f64 / span as f64;
        self.plot.left + (progress * f64::from(self.plot.right - self.plot.left)).round() as i32
    }

    pub fn time_for_x(&self, x: i32) -> u64 {
        let width = f64::from((self.plot.right - self.plot.left).max(1));
        let progress = (f64::from(x - self.plot.left) / width).clamp(0.0, 1.0);
        self.minimum_time_us.saturating_add(
            (progress * self.maximum_time_us.saturating_sub(self.minimum_time_us) as f64).round()
                as u64,
        )
    }
}

fn qicut_motion_value_component(value: &QiCutValue, component: usize) -> Option<f64> {
    match (value, component) {
        (QiCutValue::Scalar { value }, 0) => Some(*value),
        (QiCutValue::Vector2 { x, .. }, 0) => Some(*x),
        (QiCutValue::Vector2 { y, .. }, 1) => Some(*y),
        (QiCutValue::CornerRadii { value }, 0) => Some(value.top_left.x_percent),
        (QiCutValue::CornerRadii { value }, 1) => Some(value.top_left.y_percent),
        (QiCutValue::CornerRadii { value }, 2) => Some(value.top_right.x_percent),
        (QiCutValue::CornerRadii { value }, 3) => Some(value.top_right.y_percent),
        (QiCutValue::CornerRadii { value }, 4) => Some(value.bottom_right.x_percent),
        (QiCutValue::CornerRadii { value }, 5) => Some(value.bottom_right.y_percent),
        (QiCutValue::CornerRadii { value }, 6) => Some(value.bottom_left.x_percent),
        (QiCutValue::CornerRadii { value }, 7) => Some(value.bottom_left.y_percent),
        (QiCutValue::DropShadow { offset_x_px, .. }, 0) => Some(*offset_x_px),
        (QiCutValue::DropShadow { offset_y_px, .. }, 1) => Some(*offset_y_px),
        (QiCutValue::DropShadow { sigma_px, .. }, 2) => Some(*sigma_px),
        (QiCutValue::DropShadow { red, .. }, 3) => Some(*red),
        (QiCutValue::DropShadow { green, .. }, 4) => Some(*green),
        (QiCutValue::DropShadow { blue, .. }, 5) => Some(*blue),
        (QiCutValue::DropShadow { alpha, .. }, 6) => Some(*alpha),
        (QiCutValue::DropShadow { spread_px, .. }, 7) => Some(*spread_px),
        (QiCutValue::Color { value }, 0..=2) => {
            qicut_motion_graph_color_channels(value).map(|channels| channels[component])
        }
        _ => None,
    }
}

fn qicut_motion_graph_color_channels(value: &str) -> Option<[f64; 3]> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    Some([
        u8::from_str_radix(&hex[0..2], 16).ok()? as f64,
        u8::from_str_radix(&hex[2..4], 16).ok()? as f64,
        u8::from_str_radix(&hex[4..6], 16).ok()? as f64,
    ])
}

fn qicut_motion_graph_component_count(value: &QiCutValue) -> usize {
    match value {
        QiCutValue::Scalar { .. } => 1,
        QiCutValue::Vector2 { .. } => 2,
        QiCutValue::CornerRadii { .. } => 8,
        QiCutValue::DropShadow { .. } => 8,
        QiCutValue::Color { .. } => 3,
        QiCutValue::Text { .. } | QiCutValue::CustomMaskCss { .. } => 0,
    }
}

fn qicut_motion_graph_value_kind(value: &QiCutValue) -> u8 {
    match value {
        QiCutValue::Scalar { .. } => 1,
        QiCutValue::Vector2 { .. } => 2,
        QiCutValue::CornerRadii { .. } => 3,
        QiCutValue::DropShadow { .. } => 4,
        QiCutValue::Text { .. } => 5,
        QiCutValue::CustomMaskCss { .. } => 6,
        QiCutValue::Color { .. } => 7,
    }
}

fn qicut_set_motion_value_component(value: &mut QiCutValue, component: usize, next: f64) -> bool {
    match value {
        QiCutValue::Scalar { value } if component == 0 => *value = next,
        QiCutValue::Vector2 { x, .. } if component == 0 => *x = next,
        QiCutValue::Vector2 { y, .. } if component == 1 => *y = next,
        QiCutValue::CornerRadii { value } => match component {
            0 => value.top_left.x_percent = next,
            1 => value.top_left.y_percent = next,
            2 => value.top_right.x_percent = next,
            3 => value.top_right.y_percent = next,
            4 => value.bottom_right.x_percent = next,
            5 => value.bottom_right.y_percent = next,
            6 => value.bottom_left.x_percent = next,
            7 => value.bottom_left.y_percent = next,
            _ => return false,
        },
        QiCutValue::DropShadow {
            offset_x_px,
            offset_y_px,
            sigma_px,
            red,
            green,
            blue,
            alpha,
            spread_px,
            ..
        } => match component {
            0 => *offset_x_px = next,
            1 => *offset_y_px = next,
            2 => *sigma_px = next,
            3 => *red = next,
            4 => *green = next,
            5 => *blue = next,
            6 => *alpha = next,
            7 => *spread_px = next,
            _ => return false,
        },
        QiCutValue::Color { value } => {
            let Some(mut channels) = qicut_motion_graph_color_channels(value) else {
                return false;
            };
            if component > 2 {
                return false;
            }
            channels[component] = next.round().clamp(0.0, 255.0);
            *value = format!(
                "#{:02X}{:02X}{:02X}",
                channels[0] as u8, channels[1] as u8, channels[2] as u8
            );
        }
        _ => return false,
    }
    true
}

fn qicut_motion_graph_component_label(
    property: QiCutAnimatedProperty,
    component: usize,
) -> &'static str {
    match property {
        QiCutAnimatedProperty::BorderRadiusPercent
        | QiCutAnimatedProperty::MaskCornerRadiiPercent => [
            "top-left X",
            "top-left Y",
            "top-right X",
            "top-right Y",
            "bottom-right X",
            "bottom-right Y",
            "bottom-left X",
            "bottom-left Y",
        ]
        .get(component)
        .copied()
        .unwrap_or("value"),
        QiCutAnimatedProperty::FilterDropShadow
        | QiCutAnimatedProperty::FilterDropShadowAt { .. } => [
            "offset X", "offset Y", "blur", "red", "green", "blue", "alpha", "spread",
        ]
        .get(component)
        .copied()
        .unwrap_or("value"),
        _ => match component {
            0 => "X / value",
            1 => "Y",
            _ => "value",
        },
    }
}

fn qicut_motion_graph_component_edit_bounds(
    value: &QiCutValue,
    property: QiCutAnimatedProperty,
    component: usize,
    graph_range: (f64, f64),
) -> (f64, f64) {
    if matches!(
        property,
        QiCutAnimatedProperty::BorderRadiusPercent | QiCutAnimatedProperty::MaskCornerRadiiPercent
    ) && let QiCutValue::CornerRadii { .. } = value
    {
        let adjacent_component = match component {
            0 => 2,
            1 => 7,
            2 => 0,
            3 => 5,
            4 => 6,
            5 => 3,
            6 => 4,
            7 => 1,
            _ => return graph_range,
        };
        if let Some(adjacent_value) = qicut_motion_value_component(value, adjacent_component) {
            return (
                graph_range.0.max(0.0),
                graph_range.1.min((100.0 - adjacent_value).max(0.0)),
            );
        }
    }
    let Some((minimum, maximum)) = qicut_motion_graph_property_bounds(property, component) else {
        return graph_range;
    };
    (graph_range.0.max(minimum), graph_range.1.min(maximum))
}

fn qicut_motion_graph_context(
    state: &QiCutDesktopState,
    project: &QiCutProject,
) -> Option<QiCutMotionGraphContext> {
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(sequence.id.as_str()) == state.selected_sequence_id.as_deref())?;
    let (timeline_track, clip) = sequence.tracks.iter().find_map(|track| {
        track
            .clips
            .iter()
            .find(|clip| Some(clip.id.as_str()) == state.selected_clip_id.as_deref())
            .map(|clip| (track, clip))
    })?;
    let (target, tracks, minimum_time_us, maximum_time_us, playhead_time_us) = if state
        .composition_layer_animation_target
    {
        let QiCutClipSource::Composition { composition_id } = &clip.source else {
            return None;
        };
        let composition = project
            .compositions
            .iter()
            .find(|composition| composition.id == *composition_id)?;
        let layer = composition
            .layers
            .iter()
            .find(|layer| Some(layer.id.as_str()) == state.selected_composition_layer_id.as_deref())
            .or_else(|| composition.layers.first())?;
        let tracks = layer.animations.clone();
        (
            QiCutMotionGraphTarget::Layer {
                composition_id: composition_id.clone(),
                layer_id: layer.id.clone(),
            },
            tracks,
            0,
            composition.duration_us.max(1),
            qicut_animation_time_at_playhead(
                clip,
                state.playhead_us,
                state.composition_layer_animation_target,
            ),
        )
    } else {
        let tracks = clip.animations.clone();
        let minimum_time_us = clip.animation_offset_us;
        let maximum_time_us = minimum_time_us
            .checked_add(clip.timeline_duration_us()?)?
            .max(minimum_time_us.saturating_add(1));
        (
            QiCutMotionGraphTarget::Clip {
                track_id: timeline_track.id.clone(),
                clip_id: clip.id.clone(),
            },
            tracks,
            minimum_time_us,
            maximum_time_us,
            qicut_animation_time_at_playhead(
                clip,
                state.playhead_us,
                state.composition_layer_animation_target,
            ),
        )
    };
    let tracks = tracks
        .into_iter()
        .filter(|track| {
            !track.keyframes.is_empty() && qicut_motion_graph_values_are_supported(&track.keyframes)
        })
        .collect::<Vec<_>>();
    if tracks.is_empty() {
        return None;
    }
    Some(QiCutMotionGraphContext {
        target,
        tracks,
        minimum_time_us,
        maximum_time_us: maximum_time_us.max(minimum_time_us.saturating_add(1)),
        frame_rate: sequence.frame_rate,
        playhead_time_us,
    })
}

fn qicut_motion_graph_values_are_supported(keyframes: &[QiCutKeyframe]) -> bool {
    let Some(first) = keyframes.first() else {
        return false;
    };
    let value_kind = qicut_motion_graph_value_kind(&first.value);
    let component_count = qicut_motion_graph_component_count(&first.value);
    if !(1..=7).contains(&value_kind) || component_count == 0 {
        return false;
    }
    keyframes.iter().all(|keyframe| {
        qicut_motion_graph_value_kind(&keyframe.value) == value_kind
            && (0..component_count).all(|component| {
                qicut_motion_value_component(&keyframe.value, component).is_some_and(f64::is_finite)
            })
    })
}

fn qicut_motion_graph_property_bounds(
    property: QiCutAnimatedProperty,
    component: usize,
) -> Option<(f64, f64)> {
    match property {
        QiCutAnimatedProperty::Position => Some((f64::MIN, f64::MAX)),
        QiCutAnimatedProperty::Scale => Some((f64::from_bits(1), f64::MAX)),
        QiCutAnimatedProperty::Anchor => Some((-65_536.0, 65_536.0)),
        QiCutAnimatedProperty::AnchorX | QiCutAnimatedProperty::AnchorY => {
            Some((-65_536.0, 65_536.0))
        }
        QiCutAnimatedProperty::StrokeTrimPercent => Some((0.0, 100.0)),
        QiCutAnimatedProperty::RotationDeg => Some((f64::MIN, f64::MAX)),
        QiCutAnimatedProperty::DepthPx => Some((-65_536.0, 65_536.0)),
        QiCutAnimatedProperty::PerspectiveStrength => Some((0.0, 1.0)),
        QiCutAnimatedProperty::RotationXDeg | QiCutAnimatedProperty::RotationYDeg => {
            Some((-36_000.0, 36_000.0))
        }
        QiCutAnimatedProperty::Opacity => Some((0.0, 1.0)),
        QiCutAnimatedProperty::AudioGain => Some((0.0, 100.0)),
        QiCutAnimatedProperty::AudioPan => Some((-1.0, 1.0)),
        QiCutAnimatedProperty::MaskPosition => Some((-500.0, 600.0)),
        QiCutAnimatedProperty::MaskSize => Some((0.5, 1_000.0)),
        QiCutAnimatedProperty::TextGradientPosition => Some((-10_000.0, 10_000.0)),
        QiCutAnimatedProperty::TextGradientSize => Some((0.01, 10_000.0)),
        QiCutAnimatedProperty::TextLetterSpacingPx => Some((
            qicut_project::QICUT_TEXT_LETTER_SPACING_ANIMATION_RANGE_PX[0],
            qicut_project::QICUT_TEXT_LETTER_SPACING_ANIMATION_RANGE_PX[1],
        )),
        QiCutAnimatedProperty::TextColor
        | QiCutAnimatedProperty::ShapeColor
        | QiCutAnimatedProperty::BackgroundGradientStopColorAt { .. }
        | QiCutAnimatedProperty::TextGradientStopColorAt { .. } => None,
        QiCutAnimatedProperty::BackgroundGradientPosition => Some((-10_000.0, 10_000.0)),
        QiCutAnimatedProperty::BackgroundImagePosition => Some((-10_000.0, 10_000.0)),
        QiCutAnimatedProperty::BackgroundImageSize => Some((0.01, 10_000.0)),
        QiCutAnimatedProperty::BackgroundGradientSize => Some((0.01, 10_000.0)),
        QiCutAnimatedProperty::MaskRotationDeg => Some((-180.0, 180.0)),
        QiCutAnimatedProperty::MaskFeatherPercent
        | QiCutAnimatedProperty::MaskRadiusPercent
        | QiCutAnimatedProperty::MaskCornerRadiiPercent
        | QiCutAnimatedProperty::BorderRadiusPercent => Some((0.0, 100.0)),
        QiCutAnimatedProperty::FilterBrightness | QiCutAnimatedProperty::FilterContrast => {
            Some((0.0, 4.0))
        }
        QiCutAnimatedProperty::FilterSaturation => Some((0.0, 3.0)),
        QiCutAnimatedProperty::FilterHueDeg => Some((-36_000.0, 36_000.0)),
        QiCutAnimatedProperty::FilterGrayscale
        | QiCutAnimatedProperty::FilterSepia
        | QiCutAnimatedProperty::FilterInvert => Some((0.0, 1.0)),
        QiCutAnimatedProperty::FilterBlurPx | QiCutAnimatedProperty::FilterGlowPx => {
            Some((0.0, 64.0))
        }
        QiCutAnimatedProperty::FilterDropShadow
        | QiCutAnimatedProperty::FilterDropShadowAt { .. } => match component {
            0 | 1 => Some((-4_096.0, 4_096.0)),
            2 => Some((0.0, 64.0)),
            3..=5 => Some((0.0, 255.0)),
            6 => Some((0.0, 1.0)),
            7 => Some((-256.0, 256.0)),
            _ => None,
        },
        QiCutAnimatedProperty::FaceRetouch { parameter } => Some(parameter.bounds()),
        QiCutAnimatedProperty::FaceRetouchColor { .. } => Some((0.0, 255.0)),
        QiCutAnimatedProperty::Text | QiCutAnimatedProperty::CustomMaskCss => None,
    }
}

fn qicut_motion_graph_component_bounds(
    property: QiCutAnimatedProperty,
    track: &QiCutAnimationTrack,
    component: usize,
) -> Option<(f64, f64)> {
    let mut minimum = f64::INFINITY;
    let mut maximum = f64::NEG_INFINITY;
    for (index, keyframe) in track.keyframes.iter().enumerate() {
        if let Some(value) = qicut_motion_value_component(&keyframe.value, component) {
            minimum = minimum.min(value);
            maximum = maximum.max(value);
        }
        let Some(next) = track.keyframes.get(index + 1) else {
            continue;
        };
        let span = next.at_us.saturating_sub(keyframe.at_us);
        for step in 1..24 {
            let time_us = keyframe
                .at_us
                .saturating_add(span.saturating_mul(step) / 24);
            if let Some(value) = track
                .sample(time_us)
                .and_then(|value| qicut_motion_value_component(&value, component))
            {
                minimum = minimum.min(value);
                maximum = maximum.max(value);
            }
        }
    }
    let (minimum, maximum) = if !minimum.is_finite() || !maximum.is_finite() {
        return None;
    } else if maximum - minimum <= 1e-6 {
        Some((minimum - 1.0, maximum + 1.0))
    } else {
        Some((minimum, maximum))
    }?;
    let (property_minimum, property_maximum) =
        qicut_motion_graph_property_bounds(property, component)?;
    let minimum = minimum.max(property_minimum);
    let maximum = maximum.min(property_maximum);
    (minimum <= maximum).then_some((minimum, maximum))
}

pub fn qicut_motion_graph_view_for_inspector_state(
    state: &QiCutDesktopState,
    property: QiCutAnimatedProperty,
    plot: RECT,
) -> Option<QiCutMotionGraphView> {
    let project = state.project.as_ref()?;
    let context = qicut_motion_graph_context(state, project)?;
    let curves = context
        .tracks
        .into_iter()
        .map(|mut track| {
            if let Some(drag) = state
                .inspector_motion_graph_drag
                .as_ref()
                .filter(|drag| drag.property == track.property)
            {
                track.keyframes.clone_from(&drag.preview_keyframes);
            }
            let component_count = track.keyframes.first().map_or(0, |keyframe| {
                qicut_motion_graph_component_count(&keyframe.value)
            });
            let mut component_ranges = (0..component_count)
                .map(|component| {
                    qicut_motion_graph_component_bounds(track.property, &track, component)
                })
                .collect::<Vec<_>>();
            if let Some(drag) = state
                .inspector_motion_graph_drag
                .as_ref()
                .filter(|drag| drag.property == track.property)
            {
                component_ranges[drag.component] = Some(drag.component_range);
            }
            QiCutMotionGraphCurveView {
                property: track.property,
                track,
                component_ranges,
            }
        })
        .filter(|curve| curve.component_count() > 0)
        .collect::<Vec<_>>();
    if curves.is_empty() {
        return None;
    }
    let mut selected_keys = match &context.target {
        QiCutMotionGraphTarget::Clip { track_id, clip_id } => state
            .timeline_selected_keyframes
            .iter()
            .filter(|selected| selected.track_id == *track_id && selected.clip_id == *clip_id)
            .map(|selected| (selected.property, selected.at_us))
            .filter(|(selected_property, at_us)| {
                curves.iter().any(|curve| {
                    curve.property == *selected_property
                        && curve
                            .track
                            .keyframes
                            .iter()
                            .any(|keyframe| keyframe.at_us == *at_us)
                })
            })
            .collect::<Vec<_>>(),
        QiCutMotionGraphTarget::Layer { .. } => Vec::new(),
    };
    if selected_keys.is_empty()
        && let Some(selection) = state
            .inspector_motion_graph_selection
            .as_ref()
            .filter(|selection| selection.target == context.target)
        && curves.iter().any(|curve| {
            curve.property == selection.property
                && curve
                    .track
                    .keyframes
                    .iter()
                    .any(|keyframe| keyframe.at_us == selection.at_us)
        })
    {
        selected_keys.push((selection.property, selection.at_us));
    }
    Some(QiCutMotionGraphView {
        selected_property: property,
        curves,
        plot,
        minimum_time_us: context.minimum_time_us,
        maximum_time_us: context.maximum_time_us,
        playhead_time_us: context.playhead_time_us,
        selected_keys,
    })
}

pub fn qicut_begin_motion_graph_drag(
    property: QiCutAnimatedProperty,
    x: i32,
    y: i32,
    plot: RECT,
) -> Result<bool, String> {
    let mut state =
        qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
    if state.busy {
        return Err("Wait for the current render or import to finish".to_owned());
    }
    if state.inspector_motion_graph_drag.is_some() {
        return Ok(true);
    }
    if x < plot.left || x >= plot.right || y < plot.top || y >= plot.bottom {
        return Ok(false);
    }
    let manifest_path = state
        .manifest_path
        .clone()
        .ok_or_else(|| "The open project has no manifest path".to_owned())?;
    let store = state
        .store
        .clone()
        .ok_or_else(|| "Project editing is unavailable".to_owned())?;
    let project = store.snapshot().map_err(|error| error.to_string())?;
    if state
        .project
        .as_ref()
        .is_none_or(|current| current.revision != project.revision)
    {
        return Err(
            "The project changed; refresh the animation inspector and try again".to_owned(),
        );
    }
    let sequence = project
        .sequences
        .iter()
        .find(|sequence| Some(sequence.id.as_str()) == state.selected_sequence_id.as_deref())
        .ok_or_else(|| "Select a sequence before editing animation".to_owned())?;
    let clip = sequence
        .tracks
        .iter()
        .find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| Some(clip.id.as_str()) == state.selected_clip_id.as_deref())
                .map(|clip| (track, clip))
        })
        .ok_or_else(|| "Select a clip before editing animation".to_owned())?;
    if clip.0.locked {
        return Err("The selected clip's track is locked".to_owned());
    }
    if !matches!(
        clip.0.kind,
        qicut_project::QiCutTrackKind::Video | qicut_project::QiCutTrackKind::Overlay
    ) {
        return Err("Animation graphs require a video or overlay clip".to_owned());
    }
    let context = qicut_motion_graph_context(&state, &project)
        .ok_or_else(|| "Select a clip with editable numeric animation keyframes".to_owned())?;
    let view = qicut_motion_graph_view_for_inspector_state(&state, property, plot)
        .ok_or_else(|| "The animation tracks cannot be graphed".to_owned())?;
    let mut nearest_handle: Option<(QiCutAnimatedProperty, usize, usize, usize, u64, u8, i32)> =
        None;
    for curve in &view.curves {
        for (selected_property, selected_at_us) in &view.selected_keys {
            if curve.property != *selected_property {
                continue;
            }
            let Some(selected_index) = curve
                .track
                .keyframes
                .iter()
                .position(|keyframe| keyframe.at_us == *selected_at_us)
            else {
                continue;
            };
            for (segment_index, handle_index) in [
                (Some(selected_index), 0),
                (selected_index.checked_sub(1), 1),
            ] {
                let Some(segment_index) = segment_index else {
                    continue;
                };
                for component in 0..curve.component_count() {
                    if !curve.component_shows_segment(segment_index, component) {
                        continue;
                    }
                    let Some((handle_x, handle_y)) =
                        curve.handle_point(segment_index, component, handle_index, &view)
                    else {
                        continue;
                    };
                    let delta_x = handle_x - x;
                    let delta_y = handle_y - y;
                    let distance = delta_x.pow(2) + delta_y.pow(2);
                    let priority = u8::from(curve.property != property);
                    if distance <= 100
                        && nearest_handle.is_none_or(
                            |(_, _, _, _, _, nearest_priority, nearest_distance)| {
                                (priority, distance) < (nearest_priority, nearest_distance)
                            },
                        )
                    {
                        nearest_handle = Some((
                            curve.property,
                            segment_index,
                            component,
                            handle_index,
                            *selected_at_us,
                            priority,
                            distance,
                        ));
                    }
                }
            }
        }
    }
    let drag_target =
        if let Some((property, segment_index, component, handle_index, selected_at_us, _, _)) =
            nearest_handle
        {
            if !view.curves.iter().any(|curve| {
                curve.property == property && curve.track.keyframes.get(segment_index).is_some()
            }) {
                return Err("The selected Bézier segment no longer exists".to_owned());
            }
            (
                property,
                segment_index,
                component,
                Some(handle_index),
                selected_at_us,
            )
        } else {
            let mut nearest: Option<(QiCutAnimatedProperty, usize, usize, u8, i32)> = None;
            for curve in &view.curves {
                for (keyframe_index, keyframe) in curve.track.keyframes.iter().enumerate() {
                    for component in 0..curve.component_count() {
                        let Some((point_x, point_y)) =
                            curve.point_for_keyframe(keyframe, component, &view)
                        else {
                            continue;
                        };
                        let delta_x = (point_x - x).abs();
                        let delta_y = (point_y - y).abs();
                        let hit = if component == 0 {
                            delta_x <= 4 && delta_y <= 4
                        } else {
                            delta_x + delta_y <= 7
                        };
                        let distance = delta_x.pow(2) + delta_y.pow(2);
                        let selected_priority = u8::from(curve.property != property);
                        if hit
                            && nearest.is_none_or(
                                |(_, _, _, nearest_priority, nearest_distance)| {
                                    (selected_priority, distance)
                                        < (nearest_priority, nearest_distance)
                                },
                            )
                        {
                            nearest = Some((
                                curve.property,
                                keyframe_index,
                                component,
                                selected_priority,
                                distance,
                            ));
                        }
                    }
                }
            }
            let Some((property, keyframe_index, component, _, _)) = nearest else {
                return Ok(false);
            };
            let keyframe = view
                .curves
                .iter()
                .find(|curve| curve.property == property)
                .and_then(|curve| curve.track.keyframes.get(keyframe_index))
                .ok_or_else(|| "The selected animation keyframe no longer exists".to_owned())?;
            (property, keyframe_index, component, None, keyframe.at_us)
        };
    let (property, keyframe_index, component, handle_index, original_at_us) = drag_target;
    let track = context
        .tracks
        .iter()
        .find(|track| track.property == property)
        .ok_or_else(|| "The selected animation property no longer exists".to_owned())?;
    let curve = view
        .curves
        .iter()
        .find(|curve| curve.property == property)
        .ok_or_else(|| "The selected animation curve no longer exists".to_owned())?;
    let original_keyframes = track.keyframes.clone();
    let (minimum_value, maximum_value) = curve.component_ranges[component]
        .ok_or_else(|| "The selected animation component cannot be graphed".to_owned())?;
    state.inspector_keyframe_property = Some(property);
    state.inspector_keyframe_curve_editing = false;
    state.inspector_motion_graph_selection = Some(QiCutMotionGraphSelection {
        target: context.target.clone(),
        property,
        at_us: original_at_us,
    });
    if handle_index.is_none()
        && let QiCutMotionGraphTarget::Clip { track_id, clip_id } = &context.target
        && let Some(sequence_id) = state.selected_sequence_id.clone()
        && !state.timeline_selected_keyframes.iter().any(|selected| {
            selected.sequence_id == sequence_id
                && selected.track_id == *track_id
                && selected.clip_id == *clip_id
                && selected.property == property
                && selected.at_us == original_at_us
        })
    {
        state.timeline_selected_keyframes.clear();
        state
            .timeline_selected_keyframes
            .push(super::QiCutTimelineKeyframeSelection {
                sequence_id,
                track_id: track_id.clone(),
                clip_id: clip_id.clone(),
                property,
                at_us: original_at_us,
            });
    }
    state.inspector_motion_graph_drag = Some(QiCutMotionGraphDrag {
        property,
        target: context.target.clone(),
        expected_revision: project.revision,
        manifest_path,
        original_keyframes: original_keyframes.clone(),
        preview_keyframes: original_keyframes,
        original_at_us,
        keyframe_index,
        component,
        handle_index,
        minimum_time_us: context.minimum_time_us,
        maximum_time_us: context.maximum_time_us,
        component_range: (minimum_value, maximum_value),
        frame_rate: context.frame_rate,
        plot,
        dragged: false,
    });
    state.status = if handle_index.is_some() {
        "Drag a curve handle to shape the selected segment · release to commit".to_owned()
    } else {
        "Drag a graph keyframe to change its time or value · release to commit".to_owned()
    };
    Ok(true)
}

pub fn qicut_motion_graph_drag_active() -> bool {
    qicut_lock_state().is_some_and(|state| state.inspector_motion_graph_drag.is_some())
}

pub fn qicut_motion_graph_drag_property() -> Option<QiCutAnimatedProperty> {
    qicut_lock_state().and_then(|state| {
        state
            .inspector_motion_graph_drag
            .as_ref()
            .map(|drag| drag.property)
    })
}

fn qicut_update_motion_graph_handle_drag(
    drag: &mut QiCutMotionGraphDrag,
    x: i32,
    y: i32,
) -> Option<String> {
    let handle_index = drag.handle_index?;
    let segment_index = drag.keyframe_index;
    let start = drag.preview_keyframes.get(segment_index)?.clone();
    let end = drag.preview_keyframes.get(segment_index + 1)?.clone();
    let start_value = qicut_motion_value_component(&start.value, drag.component)?;
    let end_value = qicut_motion_value_component(&end.value, drag.component)?;
    let value_span = end_value - start_value;
    let time_span = end.at_us.saturating_sub(start.at_us);
    if value_span.abs() <= 1e-9 || time_span == 0 {
        return None;
    }
    let plot_width = f64::from((drag.plot.right - drag.plot.left).max(1));
    let time_progress = (f64::from(x - drag.plot.left) / plot_width).clamp(0.0, 1.0);
    let time_us = drag.minimum_time_us.saturating_add(
        (time_progress * drag.maximum_time_us.saturating_sub(drag.minimum_time_us) as f64).round()
            as u64,
    );
    let x_control = (time_us.saturating_sub(start.at_us) as f64 / time_span as f64).clamp(0.0, 1.0);
    let plot_height = f64::from((drag.plot.bottom - drag.plot.top).max(1));
    let value_progress = (1.0 - f64::from(y - drag.plot.top) / plot_height).clamp(0.0, 1.0);
    let (minimum_value, maximum_value) = drag.component_range;
    let value = minimum_value + (maximum_value - minimum_value) * value_progress;
    let y_control = ((value - start_value) / value_span).clamp(0.0, 1.0);
    let round = |value: f64| (value * 1000.0).round() / 1000.0;
    let mut controls = qicut_motion_graph_bezier(&start)?;
    if handle_index == 0 {
        controls.x1 = round(x_control);
        controls.y1 = round(y_control);
    } else {
        controls.x2 = round(x_control);
        controls.y2 = round(y_control);
    }
    let keyframe = drag.preview_keyframes.get_mut(segment_index)?;
    keyframe.easing = QiCutEasing::Bezier;
    keyframe.bezier = Some(controls);
    drag.dragged = drag.preview_keyframes != drag.original_keyframes;
    Some(format!(
        "Motion graph · {} · Bézier {:.3}, {:.3}, {:.3}, {:.3}",
        qicut_motion_graph_component_label(drag.property, drag.component),
        controls.x1,
        controls.y1,
        controls.x2,
        controls.y2
    ))
}

pub fn qicut_update_motion_graph_drag(x: i32, y: i32) {
    let Some(mut state) = qicut_lock_state() else {
        return;
    };
    let Some(drag) = state.inspector_motion_graph_drag.as_mut() else {
        return;
    };
    if drag.handle_index.is_some() {
        let status = qicut_update_motion_graph_handle_drag(drag, x, y);
        if let Some(status) = status {
            state.status = status;
        }
        return;
    }
    if drag.keyframe_index >= drag.preview_keyframes.len() {
        return;
    }
    let current_index = drag.keyframe_index;
    let lower_bound = if current_index == 0 {
        drag.minimum_time_us
    } else {
        drag.preview_keyframes[current_index - 1]
            .at_us
            .saturating_add(1)
    };
    let upper_bound = if current_index + 1 >= drag.preview_keyframes.len() {
        drag.maximum_time_us
    } else {
        drag.preview_keyframes[current_index + 1]
            .at_us
            .saturating_sub(1)
    };
    let time_span = drag
        .maximum_time_us
        .saturating_sub(drag.minimum_time_us)
        .max(1);
    let plot_width = f64::from((drag.plot.right - drag.plot.left).max(1));
    let progress = (f64::from(x - drag.plot.left) / plot_width).clamp(0.0, 1.0);
    let raw_time = drag
        .minimum_time_us
        .saturating_add((progress * time_span as f64).round() as u64);
    let snapped_time = qicut_snap_timeline_time_us(raw_time, drag.frame_rate, drag.maximum_time_us)
        .clamp(lower_bound.min(upper_bound), upper_bound.max(lower_bound));
    let plot_height = f64::from((drag.plot.bottom - drag.plot.top).max(1));
    let value_progress = (1.0 - f64::from(y - drag.plot.top) / plot_height).clamp(0.0, 1.0);
    let keyframe = &mut drag.preview_keyframes[current_index];
    let edit_range = qicut_motion_graph_component_edit_bounds(
        &keyframe.value,
        drag.property,
        drag.component,
        drag.component_range,
    );
    let (minimum_value, maximum_value) = edit_range;
    let raw_value = minimum_value + (maximum_value - minimum_value) * value_progress;
    let value = (raw_value * 1000.0).round() / 1000.0;
    keyframe.at_us = snapped_time;
    if !qicut_set_motion_value_component(&mut keyframe.value, drag.component, value) {
        return;
    }
    drag.preview_keyframes
        .sort_by_key(|keyframe| keyframe.at_us);
    drag.keyframe_index = drag
        .preview_keyframes
        .iter()
        .position(|keyframe| keyframe.at_us == snapped_time)
        .unwrap_or(current_index);
    drag.dragged = drag.preview_keyframes != drag.original_keyframes;
    let time_seconds = snapped_time as f64 / 1_000_000.0;
    state.status = format!(
        "Motion graph · {} · {time_seconds:.3}s · {value:.3}",
        qicut_motion_graph_component_label(drag.property, drag.component)
    );
}

pub fn qicut_cancel_motion_graph_drag() {
    if let Some(mut state) = qicut_lock_state() {
        state.inspector_motion_graph_drag = None;
    }
}

pub fn qicut_finish_motion_graph_drag() -> Result<(), String> {
    let drag = {
        let mut state =
            qicut_lock_state().ok_or_else(|| "QiCut editor state is unavailable".to_owned())?;
        state.inspector_motion_graph_drag.take()
    };
    let Some(drag) = drag else {
        return Ok(());
    };
    if !drag.dragged {
        return Ok(());
    }
    let selected_at_us = if drag.handle_index.is_some() {
        drag.original_at_us
    } else {
        drag.preview_keyframes
            .get(drag.keyframe_index)
            .map_or(drag.original_at_us, |keyframe| keyframe.at_us)
    };
    let command = match drag.target.clone() {
        QiCutMotionGraphTarget::Clip { clip_id, .. } => QiCutEditCommand::SetClipKeyframes {
            clip_id,
            property: drag.property,
            keyframes: drag.preview_keyframes.clone(),
        },
        QiCutMotionGraphTarget::Layer {
            composition_id,
            layer_id,
        } => QiCutEditCommand::SetKeyframes {
            composition_id,
            layer_id,
            property: drag.property,
            keyframes: drag.preview_keyframes,
        },
    };
    let description = if drag.handle_index.is_some() {
        format!("Edited {:?} motion graph curve", drag.property)
    } else {
        format!("Edited {:?} motion graph keyframe", drag.property)
    };
    let result = qicut_apply_command_for_project_at_revision(
        &drag.manifest_path,
        command,
        description,
        drag.expected_revision,
        "desktop_motion_graph",
    );
    if result.is_ok()
        && let Some(mut state) = qicut_lock_state()
    {
        state.inspector_motion_graph_selection = Some(QiCutMotionGraphSelection {
            target: drag.target.clone(),
            property: drag.property,
            at_us: selected_at_us,
        });
        if let QiCutMotionGraphTarget::Clip { track_id, clip_id } = &drag.target {
            for selected in &mut state.timeline_selected_keyframes {
                if selected.track_id == *track_id
                    && selected.clip_id == *clip_id
                    && selected.property == drag.property
                    && selected.at_us == drag.original_at_us
                    && drag.handle_index.is_none()
                {
                    selected.at_us = selected_at_us;
                }
            }
        }
    }
    result
}

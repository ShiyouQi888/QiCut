//! Bounded, deterministic QiCut equivalents for OpenFilm's native layer motion presets.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutBezierCurve, QiCutEasing, QiCutKeyframe,
    QiCutLayer, QiCutValue,
};

const QICUT_PRESET_MIN_SPAN_US: u64 = 50_000;
const QICUT_PRESET_KEYFRAME_LIMIT: usize = 2_048;
const QICUT_PRESET_TIME_QUANTUM_US: u64 = 1_000;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum QiCutLayerAnimationPreset {
    FadeIn,
    RiseIn,
    PopIn,
    SlideIn,
    SpinIn,
    FadeOut,
    SinkOut,
    ShrinkOut,
    PushIn,
    Pulse,
    Wiggle,
    Float,
}

impl QiCutLayerAnimationPreset {
    pub const ALL: [Self; 12] = [
        Self::FadeIn,
        Self::RiseIn,
        Self::PopIn,
        Self::SlideIn,
        Self::SpinIn,
        Self::FadeOut,
        Self::SinkOut,
        Self::ShrinkOut,
        Self::PushIn,
        Self::Pulse,
        Self::Wiggle,
        Self::Float,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::FadeIn => "fadeIn",
            Self::RiseIn => "riseIn",
            Self::PopIn => "popIn",
            Self::SlideIn => "slideIn",
            Self::SpinIn => "spinIn",
            Self::FadeOut => "fadeOut",
            Self::SinkOut => "sinkOut",
            Self::ShrinkOut => "shrinkOut",
            Self::PushIn => "pushIn",
            Self::Pulse => "pulse",
            Self::Wiggle => "wiggle",
            Self::Float => "float",
        }
    }

    pub const fn group(self) -> &'static str {
        match self {
            Self::FadeIn | Self::RiseIn | Self::PopIn | Self::SlideIn | Self::SpinIn => "in",
            Self::FadeOut | Self::SinkOut | Self::ShrinkOut => "out",
            Self::PushIn | Self::Pulse | Self::Wiggle | Self::Float => "along",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::FadeIn => "Fade In",
            Self::RiseIn => "Rise In",
            Self::PopIn => "Pop In",
            Self::SlideIn => "Slide In",
            Self::SpinIn => "Spin In",
            Self::FadeOut => "Fade Out",
            Self::SinkOut => "Sink Out",
            Self::ShrinkOut => "Shrink Out",
            Self::PushIn => "Push In",
            Self::Pulse => "Pulse",
            Self::Wiggle => "Wiggle",
            Self::Float => "Float",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::FadeIn => "Fade the layer from transparent to its current opacity.",
            Self::RiseIn => "Move the layer up from below while it fades in.",
            Self::PopIn => "Scale the layer up from a small size with a brief overshoot.",
            Self::SlideIn => "Move the layer in from the left while it fades in.",
            Self::SpinIn => "Rotate and scale the layer into its current pose while fading in.",
            Self::FadeOut => "Fade the layer from its current opacity to transparent.",
            Self::SinkOut => "Move the layer down as it fades out.",
            Self::ShrinkOut => "Shrink the layer as it fades out.",
            Self::PushIn => "Scale the layer up gradually across its selected span.",
            Self::Pulse => "Pulse the layer scale across its selected span.",
            Self::Wiggle => "Rotate the layer back and forth across its selected span.",
            Self::Float => "Move the layer gently up and down across its selected span.",
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, JsonSchema, PartialEq, Eq)]
pub struct QiCutLayerAnimationPresetDescriptor {
    pub id: &'static str,
    pub group: &'static str,
    pub name: &'static str,
    pub description: &'static str,
}

pub fn qicut_layer_animation_preset_catalog() -> Vec<QiCutLayerAnimationPresetDescriptor> {
    QiCutLayerAnimationPreset::ALL
        .into_iter()
        .map(|preset| QiCutLayerAnimationPresetDescriptor {
            id: preset.id(),
            group: preset.group(),
            name: preset.label(),
            description: preset.description(),
        })
        .collect()
}

/// Apply one built-in motion preset to a layer's composition-local animation tracks.
/// Existing keyframes outside each generated property interval are preserved.
pub fn qicut_apply_layer_animation_preset(
    layer: &mut QiCutLayer,
    preset: QiCutLayerAnimationPreset,
    start_us: u64,
    end_us: u64,
    composition_duration_us: u64,
    stage_width: u32,
    stage_height: u32,
) -> Result<Vec<(QiCutAnimatedProperty, usize)>, String> {
    if stage_width == 0
        || stage_height == 0
        || start_us >= end_us
        || end_us > composition_duration_us
    {
        return Err(
            "animation preset span must be inside a composition with positive dimensions"
                .to_owned(),
        );
    }
    let span_us = end_us - start_us;
    if span_us < QICUT_PRESET_MIN_SPAN_US {
        return Err("animation preset span must be at least 50 milliseconds".to_owned());
    }

    let mut generated = Vec::new();
    let in_us = 600_000_u64.min(span_us / 2);
    let out_us = 500_000_u64.min(span_us / 2);
    let x = layer.visual.x_px;
    let y = layer.visual.y_px;
    let scale = 1.0;
    let rotation = layer.visual.rotation_deg;
    let opacity = layer.visual.opacity;
    match preset {
        QiCutLayerAnimationPreset::FadeIn => qicut_push_track(
            &mut generated,
            QiCutAnimatedProperty::Opacity,
            vec![
                qicut_key(start_us, qicut_scalar(0.0), Some(qicut_ease_out())),
                qicut_key(start_us + in_us, qicut_scalar(opacity), None),
            ],
        ),
        QiCutLayerAnimationPreset::RiseIn => {
            qicut_push_track(
                &mut generated,
                QiCutAnimatedProperty::Position,
                vec![
                    qicut_key(
                        start_us,
                        qicut_vector(x, y + f64::from(stage_height) * 0.08),
                        Some(qicut_curve(0.2, 0.8, 0.2, 1.0)),
                    ),
                    qicut_key(start_us + in_us, qicut_vector(x, y), None),
                ],
            );
            qicut_push_track(
                &mut generated,
                QiCutAnimatedProperty::Opacity,
                vec![
                    qicut_key(start_us, qicut_scalar(0.0), Some(qicut_ease_out())),
                    qicut_key(start_us + in_us, qicut_scalar(opacity), None),
                ],
            );
        }
        QiCutLayerAnimationPreset::PopIn => {
            qicut_push_track(
                &mut generated,
                QiCutAnimatedProperty::Scale,
                vec![
                    qicut_key(
                        start_us,
                        qicut_vector(scale * 0.6, scale * 0.6),
                        Some(qicut_ease_out()),
                    ),
                    qicut_key(
                        start_us + in_us * 7 / 10,
                        qicut_vector(scale * 1.06, scale * 1.06),
                        Some(qicut_ease_in_out()),
                    ),
                    qicut_key(start_us + in_us, qicut_vector(scale, scale), None),
                ],
            );
            qicut_push_track(
                &mut generated,
                QiCutAnimatedProperty::Opacity,
                vec![
                    qicut_key(start_us, qicut_scalar(0.0), Some(qicut_ease_out())),
                    qicut_key(start_us + in_us / 2, qicut_scalar(opacity), None),
                ],
            );
        }
        QiCutLayerAnimationPreset::SlideIn => {
            qicut_push_track(
                &mut generated,
                QiCutAnimatedProperty::Position,
                vec![
                    qicut_key(
                        start_us,
                        qicut_vector(x - f64::from(stage_width) * 0.3, y),
                        Some(qicut_curve(0.2, 0.8, 0.2, 1.0)),
                    ),
                    qicut_key(start_us + in_us, qicut_vector(x, y), None),
                ],
            );
            qicut_push_track(
                &mut generated,
                QiCutAnimatedProperty::Opacity,
                vec![
                    qicut_key(start_us, qicut_scalar(0.0), Some(qicut_ease_out())),
                    qicut_key(start_us + in_us, qicut_scalar(opacity), None),
                ],
            );
        }
        QiCutLayerAnimationPreset::SpinIn => {
            qicut_push_track(
                &mut generated,
                QiCutAnimatedProperty::RotationDeg,
                vec![
                    qicut_key(
                        start_us,
                        qicut_scalar(rotation - 90.0),
                        Some(qicut_curve(0.2, 0.8, 0.2, 1.0)),
                    ),
                    qicut_key(start_us + in_us, qicut_scalar(rotation), None),
                ],
            );
            qicut_push_track(
                &mut generated,
                QiCutAnimatedProperty::Scale,
                vec![
                    qicut_key(
                        start_us,
                        qicut_vector(scale * 0.4, scale * 0.4),
                        Some(qicut_curve(0.2, 0.8, 0.2, 1.0)),
                    ),
                    qicut_key(start_us + in_us, qicut_vector(scale, scale), None),
                ],
            );
            qicut_push_track(
                &mut generated,
                QiCutAnimatedProperty::Opacity,
                vec![
                    qicut_key(start_us, qicut_scalar(0.0), Some(qicut_ease_out())),
                    qicut_key(start_us + in_us, qicut_scalar(opacity), None),
                ],
            );
        }
        QiCutLayerAnimationPreset::FadeOut => qicut_push_track(
            &mut generated,
            QiCutAnimatedProperty::Opacity,
            vec![
                qicut_key(
                    end_us - out_us,
                    qicut_scalar(opacity),
                    Some(qicut_ease_in()),
                ),
                qicut_key(end_us, qicut_scalar(0.0), None),
            ],
        ),
        QiCutLayerAnimationPreset::SinkOut => {
            qicut_push_track(
                &mut generated,
                QiCutAnimatedProperty::Position,
                vec![
                    qicut_key(end_us - out_us, qicut_vector(x, y), Some(qicut_ease_in())),
                    qicut_key(
                        end_us,
                        qicut_vector(x, y + f64::from(stage_height) * 0.08),
                        None,
                    ),
                ],
            );
            qicut_push_track(
                &mut generated,
                QiCutAnimatedProperty::Opacity,
                vec![
                    qicut_key(
                        end_us - out_us,
                        qicut_scalar(opacity),
                        Some(qicut_ease_in()),
                    ),
                    qicut_key(end_us, qicut_scalar(0.0), None),
                ],
            );
        }
        QiCutLayerAnimationPreset::ShrinkOut => {
            qicut_push_track(
                &mut generated,
                QiCutAnimatedProperty::Scale,
                vec![
                    qicut_key(
                        end_us - out_us,
                        qicut_vector(scale, scale),
                        Some(qicut_ease_in()),
                    ),
                    qicut_key(end_us, qicut_vector(scale * 0.5, scale * 0.5), None),
                ],
            );
            qicut_push_track(
                &mut generated,
                QiCutAnimatedProperty::Opacity,
                vec![
                    qicut_key(
                        end_us - out_us,
                        qicut_scalar(opacity),
                        Some(qicut_ease_in()),
                    ),
                    qicut_key(end_us, qicut_scalar(0.0), None),
                ],
            );
        }
        QiCutLayerAnimationPreset::PushIn => qicut_push_track(
            &mut generated,
            QiCutAnimatedProperty::Scale,
            vec![
                qicut_key(
                    start_us,
                    qicut_vector(scale, scale),
                    Some(qicut_ease_in_out()),
                ),
                qicut_key(end_us, qicut_vector(scale * 1.15, scale * 1.15), None),
            ],
        ),
        QiCutLayerAnimationPreset::Pulse => qicut_add_oscillation(
            &mut generated,
            &layer.animations,
            QiCutAnimatedProperty::Scale,
            start_us,
            end_us,
            1_200_000,
            |index| {
                let value = if index == 0 { scale } else { scale * 1.06 };
                qicut_vector(value, value)
            },
        )?,
        QiCutLayerAnimationPreset::Wiggle => qicut_add_oscillation(
            &mut generated,
            &layer.animations,
            QiCutAnimatedProperty::RotationDeg,
            start_us,
            end_us,
            800_000,
            |index| {
                let delta = if index == 0 {
                    0.0
                } else if index % 4 == 1 {
                    4.0
                } else if index % 4 == 3 {
                    -4.0
                } else {
                    0.0
                };
                qicut_scalar(rotation + delta)
            },
        )?,
        QiCutLayerAnimationPreset::Float => qicut_add_oscillation(
            &mut generated,
            &layer.animations,
            QiCutAnimatedProperty::Position,
            start_us,
            end_us,
            2_000_000,
            |index| {
                qicut_vector(
                    x,
                    if index == 0 {
                        y
                    } else {
                        y - f64::from(stage_height) * 0.02
                    },
                )
            },
        )?,
    }

    if generated.is_empty() {
        return Err("animation preset did not produce any keyframes".to_owned());
    }
    let mut updated = Vec::with_capacity(generated.len());
    for (property, keyframes) in generated {
        let mut normalized = std::collections::BTreeMap::new();
        for mut keyframe in keyframes {
            keyframe.at_us = keyframe.at_us.min(end_us);
            normalized.insert(keyframe.at_us, keyframe);
        }
        let keyframes = normalized.into_values().collect::<Vec<_>>();
        let first_us = keyframes.first().map(|key| key.at_us).unwrap_or_default();
        let last_us = keyframes.last().map(|key| key.at_us).unwrap_or_default();
        let track = if let Some(track) = layer
            .animations
            .iter_mut()
            .find(|track| track.property == property)
        {
            track
        } else {
            layer.animations.push(QiCutAnimationTrack {
                property,
                keyframes: Vec::new(),
            });
            layer
                .animations
                .last_mut()
                .expect("new animation track was appended")
        };
        let mut merged = track
            .keyframes
            .drain(..)
            .filter(|key| {
                key.at_us.saturating_add(QICUT_PRESET_TIME_QUANTUM_US) < first_us
                    || key.at_us > last_us.saturating_add(QICUT_PRESET_TIME_QUANTUM_US)
            })
            .map(|key| (key.at_us, key))
            .collect::<std::collections::BTreeMap<_, _>>();
        for keyframe in keyframes {
            merged.insert(keyframe.at_us, keyframe);
        }
        if merged.len() > QICUT_PRESET_KEYFRAME_LIMIT {
            return Err(format!(
                "animation preset would create more than {QICUT_PRESET_KEYFRAME_LIMIT} keyframes for {:?}",
                property
            ));
        }
        track.keyframes = merged.into_values().collect();
        updated.push((property, track.keyframes.len()));
    }
    Ok(updated)
}

fn qicut_add_oscillation(
    generated: &mut Vec<(QiCutAnimatedProperty, Vec<QiCutKeyframe>)>,
    existing: &[QiCutAnimationTrack],
    property: QiCutAnimatedProperty,
    start_us: u64,
    end_us: u64,
    every_us: u64,
    value_at: impl Fn(usize) -> QiCutValue,
) -> Result<(), String> {
    let midpoint = start_us + (end_us - start_us) / 2;
    let existing_times = existing
        .iter()
        .find(|track| track.property == property)
        .map(|track| {
            track
                .keyframes
                .iter()
                .map(|key| key.at_us)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let from = existing_times
        .iter()
        .copied()
        .filter(|time| *time <= midpoint && *time >= start_us)
        .max()
        .unwrap_or(start_us);
    let to = existing_times
        .iter()
        .copied()
        .filter(|time| *time > midpoint && *time <= end_us)
        .min()
        .unwrap_or(end_us);
    let oscillation_span = to.saturating_sub(from);
    if oscillation_span < QICUT_PRESET_MIN_SPAN_US {
        return Err(
            "existing keyframes leave less than 50 milliseconds for this oscillation preset"
                .to_owned(),
        );
    }
    let count = (oscillation_span as f64 / every_us as f64).round().max(1.0) as usize;
    if count > (QICUT_PRESET_KEYFRAME_LIMIT - 1) / 2 {
        return Err(format!(
            "animation span needs more than {QICUT_PRESET_KEYFRAME_LIMIT} keyframes; shorten the selected range"
        ));
    }
    let keyframes = (0..=count * 2)
        .map(|index| {
            let at_us =
                from + (oscillation_span as u128 * index as u128 / (count * 2) as u128) as u64;
            qicut_key(
                at_us,
                value_at(index),
                (index < count * 2).then_some(qicut_ease_in_out()),
            )
        })
        .collect();
    qicut_push_track(generated, property, keyframes);
    Ok(())
}

fn qicut_push_track(
    generated: &mut Vec<(QiCutAnimatedProperty, Vec<QiCutKeyframe>)>,
    property: QiCutAnimatedProperty,
    keyframes: Vec<QiCutKeyframe>,
) {
    generated.push((property, keyframes));
}

fn qicut_key(at_us: u64, value: QiCutValue, bezier: Option<QiCutBezierCurve>) -> QiCutKeyframe {
    let at_us = at_us.saturating_add(QICUT_PRESET_TIME_QUANTUM_US / 2)
        / QICUT_PRESET_TIME_QUANTUM_US
        * QICUT_PRESET_TIME_QUANTUM_US;
    QiCutKeyframe {
        at_us,
        value,
        easing: if bezier.is_some() {
            QiCutEasing::Bezier
        } else {
            QiCutEasing::Linear
        },
        bezier,
    }
}

fn qicut_scalar(value: f64) -> QiCutValue {
    QiCutValue::Scalar { value }
}

fn qicut_vector(x: f64, y: f64) -> QiCutValue {
    QiCutValue::Vector2 { x, y }
}

fn qicut_curve(x1: f64, y1: f64, x2: f64, y2: f64) -> QiCutBezierCurve {
    QiCutBezierCurve { x1, y1, x2, y2 }
}

fn qicut_ease_in() -> QiCutBezierCurve {
    qicut_curve(0.42, 0.0, 1.0, 1.0)
}

fn qicut_ease_out() -> QiCutBezierCurve {
    qicut_curve(0.0, 0.0, 0.58, 1.0)
}

fn qicut_ease_in_out() -> QiCutBezierCurve {
    qicut_curve(0.42, 0.0, 0.58, 1.0)
}

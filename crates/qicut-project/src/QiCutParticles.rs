//! Editable deterministic particles in composition pixel coordinates.
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A particle starts at a normalized position and wraps vertically.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutParticle {
    pub x: f64,
    pub y: f64,
    pub radius_px: f64,
    pub fall_per_second: f64,
    pub sway_px: f64,
    pub phase: f64,
    pub opacity: f64,
    #[serde(default)]
    pub blur_sigma_px: f64,
    #[serde(default)]
    pub drift_x_px_per_cycle: f64,
    #[serde(default)]
    pub streak: Option<QiCutParticleStreak>,
}

/// A tapered, rotated streak painted along the particle's local vertical axis.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutParticleStreak {
    pub width_px: f64,
    pub height_px: f64,
    pub rotation_deg: f64,
}

/// A field uses source-pixel radii and sway, and normalized vertical travel.
#[derive(Clone, Debug, Serialize, Deserialize, JsonSchema, PartialEq)]
pub struct QiCutParticleField {
    pub width: u32,
    pub height: u32,
    pub color: String,
    pub sway_frequency: f64,
    pub vertical_padding_px: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vertical_range_px: Option<(f64, f64)>,
    #[serde(default)]
    pub wrap_x: bool,
    #[serde(default)]
    pub fade_in_seconds: f64,
    #[serde(default)]
    pub fade_out_seconds: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_end_seconds: Option<f64>,
    pub particles: Vec<QiCutParticle>,
}

impl QiCutParticleField {
    pub fn validate(&self) -> Result<(), String> {
        if self.width == 0
            || self.height == 0
            || self.width > 16384
            || self.height > 16384
            || u64::from(self.width) * u64::from(self.height) > 16_777_216
            || self.vertical_range_px.is_some_and(|(start, span)| {
                !start.is_finite()
                    || start.abs() > 65536.0
                    || !span.is_finite()
                    || !(1.0..=65536.0).contains(&span)
            })
            || self.particles.len() > 4096
            || !self
                .color
                .strip_prefix('#')
                .is_some_and(|s| s.len() == 6 && s.bytes().all(|c| c.is_ascii_hexdigit()))
            || !self.sway_frequency.is_finite()
            || self.sway_frequency.abs() > 1000.0
            || self
                .fade_end_seconds
                .is_some_and(|v| !v.is_finite() || !(0.0..=3600.0).contains(&v))
            || !self.fade_in_seconds.is_finite()
            || !(0.0..=3600.0).contains(&self.fade_in_seconds)
            || !self.fade_out_seconds.is_finite()
            || !(0.0..=3600.0).contains(&self.fade_out_seconds)
            || !self.vertical_padding_px.is_finite()
            || !(0.0..=4096.0).contains(&self.vertical_padding_px)
        {
            return Err(
                "Invalid particle field dimensions, color, count or motion settings.".into(),
            );
        }
        for p in &self.particles {
            if ![
                p.x,
                p.y,
                p.radius_px,
                p.fall_per_second,
                p.sway_px,
                p.phase,
                p.opacity,
                p.blur_sigma_px,
                p.drift_x_px_per_cycle,
            ]
            .iter()
            .all(|v| v.is_finite())
                || !(0.0..=4.0).contains(&p.x)
                || p.drift_x_px_per_cycle.abs() > 65536.0
                || p.streak.as_ref().is_some_and(|s| {
                    !s.width_px.is_finite()
                        || !(0.1..=256.0).contains(&s.width_px)
                        || !s.height_px.is_finite()
                        || !(0.1..=4096.0).contains(&s.height_px)
                        || !s.rotation_deg.is_finite()
                        || s.rotation_deg.abs() > 360.0
                })
                || !(0.0..=1.0).contains(&p.y)
                || !(0.1..=256.0).contains(&p.radius_px)
                || p.fall_per_second.abs() > 100.0
                || p.sway_px.abs() > 4096.0
                || !(0.0..=1.0).contains(&p.opacity)
                || !(0.0..=64.0).contains(&p.blur_sigma_px)
            {
                return Err("Invalid particle parameters.".into());
            }
        }
        Ok(())
    }

    pub fn opacity_at(&self, time: f64, duration: f64) -> f64 {
        let ramp = |value: f64, seconds: f64| {
            if seconds > 0.0 {
                (value / seconds).clamp(0.0, 1.0)
            } else {
                1.0
            }
        };
        ramp(time, self.fade_in_seconds)
            * ramp(
                self.fade_end_seconds.unwrap_or(duration) - time,
                self.fade_out_seconds,
            )
    }

    pub fn position(&self, p: &QiCutParticle, time_seconds: f64) -> (f64, f64) {
        let y = (p.y + time_seconds * p.fall_per_second).rem_euclid(1.0);
        let x = p.x * f64::from(self.width)
            + (time_seconds * self.sway_frequency + p.phase).sin() * p.sway_px
            + y * p.drift_x_px_per_cycle;
        (
            if self.wrap_x {
                x.rem_euclid(f64::from(self.width))
            } else {
                x
            },
            if let Some((start, span)) = self.vertical_range_px {
                start + y * span
            } else {
                y * (f64::from(self.height) + 2.0 * self.vertical_padding_px)
                    - self.vertical_padding_px
            },
        )
    }
}

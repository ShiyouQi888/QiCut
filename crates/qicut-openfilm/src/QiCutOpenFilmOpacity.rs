//! Convert bounded OpenFilm opacity ramps to editable native keyframes.
use qicut_project::{QiCutEasing, QiCutKeyframe, QiCutValue};

pub(super) struct QiCutOpacityEnvelope {
    rise: Option<u64>,
    fall: Option<(u64, u64)>,
    inverse: bool,
}

fn qicut_seconds(raw: &str) -> Option<u64> {
    let seconds = raw.trim().parse::<f64>().ok()?;
    if !seconds.is_finite() || !(0.000001..=60.0).contains(&seconds) {
        return None;
    }
    Some((seconds * 1_000_000.0).round() as u64)
}

fn qicut_min(raw: &str) -> Option<&str> {
    raw.trim().strip_prefix("Math.min(1,")?.strip_suffix(')')
}

fn qicut_rise(raw: &str) -> Option<u64> {
    let (time, divisor) = qicut_min(raw)?.split_once('/')?;
    (time.trim() == "t").then_some(())?;
    qicut_seconds(divisor)
}

fn qicut_fall(raw: &str) -> Option<(u64, u64)> {
    let (remaining, divisor) = qicut_min(raw)?.split_once('/')?;
    let (end, time) = remaining
        .trim()
        .strip_prefix('(')?
        .strip_suffix(')')?
        .split_once('-')?;
    (time.trim() == "t").then_some(())?;
    Some((qicut_seconds(end)?, qicut_seconds(divisor)?))
}

impl QiCutOpacityEnvelope {
    pub(super) fn parse(raw: &str) -> Option<Self> {
        let raw = raw.trim();
        let (rise, fall, inverse) = if let Some((rise, fall)) = raw.split_once(" * ") {
            (Some(qicut_rise(rise)?), Some(qicut_fall(fall)?), false)
        } else if let Some(fall) = qicut_fall(raw) {
            (None, Some(fall), false)
        } else if let Some(rise) = raw.strip_prefix("1 - ") {
            (Some(qicut_rise(rise)?), None, true)
        } else {
            (Some(qicut_rise(raw)?), None, false)
        };
        Some(Self {
            rise,
            fall,
            inverse,
        })
    }

    pub(super) fn keyframes(&self, duration: u64) -> Vec<QiCutKeyframe> {
        let mut times = vec![0, duration];
        if let Some(rise) = self.rise {
            times.push(rise.min(duration));
        }
        if let Some((end, fall)) = self.fall {
            times.push(end.saturating_sub(fall).min(duration));
            times.push(end.min(duration));
            // The product of overlapping ramps is quadratic.
            if let Some(rise) = self.rise {
                let start = end.saturating_sub(fall);
                let stop = rise.min(end).min(duration);
                if start < stop {
                    let steps =
                        ((stop - start).saturating_mul(120).div_ceil(1_000_000)).clamp(1, 4096);
                    for step in 1..steps {
                        times.push(start + (stop - start) * step / steps);
                    }
                }
            }
        }
        times.sort_unstable();
        times.dedup();
        times
            .into_iter()
            .map(|at_us| {
                let rise = self
                    .rise
                    .map_or(1.0, |rise| (at_us as f64 / rise as f64).min(1.0));
                let rise = if self.inverse { 1.0 - rise } else { rise };
                let fall = self.fall.map_or(1.0, |(end, fall)| {
                    (end.saturating_sub(at_us) as f64 / fall as f64).min(1.0)
                });
                QiCutKeyframe {
                    at_us,
                    value: QiCutValue::Scalar {
                        value: (rise * fall).clamp(0.0, 1.0),
                    },
                    easing: QiCutEasing::Linear,
                    bezier: None,
                }
            })
            .collect()
    }
}

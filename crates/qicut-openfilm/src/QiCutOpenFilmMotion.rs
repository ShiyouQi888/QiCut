//! Translate bounded OpenFilm frame motion into native position keyframes.
use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutEasing, QiCutKeyframe, QiCutValue,
};

pub(super) fn qicut_translation(template: &str, duration_us: u64) -> Option<QiCutAnimationTrack> {
    let template = template.trim().strip_prefix('`')?.strip_suffix('`')?;
    let (axis, expression) = if let Some(value) = template.strip_prefix("translateX(${") {
        (0, value)
    } else {
        (1, template.strip_prefix("translateY(${")?)
    };
    let expression = expression.strip_suffix("}px)")?;
    let (progress, distance) = expression.rsplit_once(" * ")?;
    let distance = distance.trim().parse::<f64>().ok()?;
    if !distance.is_finite() || distance.abs() > 65_536.0 || duration_us == 0 {
        return None;
    }
    let progress = progress.trim().strip_prefix('(')?.strip_suffix(')')?;
    let (inverse, progress) = if let Some(rest) = progress.strip_prefix("1 - ") {
        (true, rest)
    } else {
        (false, progress)
    };
    let inner = progress
        .trim()
        .strip_prefix("Math.min(1,")?
        .strip_suffix(')')?;
    let (time, divisor) = inner.split_once('/')?;
    if time.trim() != "t" {
        return None;
    }
    let seconds = divisor.trim().parse::<f64>().ok()?;
    if !seconds.is_finite() || !(0.000001..=60.0).contains(&seconds) {
        return None;
    }
    let end = (seconds * 1_000_000.0).round() as u64;
    let last = end.min(duration_us);
    let keyframes = [0, last]
        .into_iter()
        .map(|at_us| {
            let progress = (at_us as f64 / end as f64).min(1.0);
            let offset = distance * if inverse { 1.0 - progress } else { progress };
            QiCutKeyframe {
                at_us,
                value: QiCutValue::Vector2 {
                    x: if axis == 0 { offset } else { 0.0 },
                    y: if axis == 1 { offset } else { 0.0 },
                },
                easing: QiCutEasing::Linear,
                bezier: None,
            }
        })
        .collect();
    Some(QiCutAnimationTrack {
        property: QiCutAnimatedProperty::Position,
        keyframes,
    })
}

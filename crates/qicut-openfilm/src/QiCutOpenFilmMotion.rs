//! Translate bounded OpenFilm frame motion into native position keyframes.
use super::QiCutOpenFilmNode;
use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutEasing, QiCutKeyframe, QiCutValue,
};

/// Convert OpenFilm's bounded end-credit roll expression into a native page-position track.
/// The importer recognizes the expression shape and resolves its two referenced layout boxes;
/// it never evaluates the source JavaScript.
pub(super) fn qicut_apply_credits_roll_motion(
    script: &str,
    nodes: &mut [QiCutOpenFilmNode],
    styles: &[Vec<(String, String)>],
    viewport: (u32, u32),
    duration_us: u64,
) -> bool {
    if script.len() > 1024 * 1024 || duration_us == 0 || viewport.1 == 0 {
        return false;
    }
    let compact: String = script
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    if !compact.contains("constroll=document.querySelector('.roll')")
        || !compact.contains("constlast=document.querySelector('.t9')")
        || !compact.contains("draws.push((t)=>{constvh=innerHeight/100;conststart=92*vh;constend=innerHeight/2-(last.offsetTop+last.offsetHeight/2);roll.style.transform=`translateY(${Math.max(end,start-t*15*vh)}px)`;});")
    {
        return false;
    }
    let find_class = |class_name: &str| {
        let mut found = nodes.iter().enumerate().filter(|(_, node)| {
            node.element.attrs.get("class").is_some_and(|classes| {
                classes
                    .split_ascii_whitespace()
                    .any(|class| class == class_name)
            })
        });
        let (index, _) = found.next()?;
        found.next().is_none().then_some(index)
    };
    let Some(roll_index) = find_class("roll") else {
        return false;
    };
    let Some(last_index) = find_class("t9") else {
        return false;
    };
    if nodes.get(last_index).and_then(|node| node.parent) != Some(roll_index)
        || nodes[roll_index]
            .script_animations
            .iter()
            .any(|track| track.property == QiCutAnimatedProperty::Position)
    {
        return false;
    }
    let Some((_, roll_y, _, _)) =
        super::qicut_page_resolve_layout_box(roll_index, nodes, styles, viewport, None, None)
    else {
        return false;
    };
    let Some((_, last_y, _, last_height)) =
        super::qicut_page_resolve_layout_box(last_index, nodes, styles, viewport, None, None)
    else {
        return false;
    };
    let start = f64::from(viewport.1) * 0.92;
    let end = f64::from(viewport.1) / 2.0 - (last_y - roll_y + f64::from(last_height) / 2.0);
    let speed = f64::from(viewport.1) * 0.15;
    if !start.is_finite()
        || !end.is_finite()
        || !speed.is_finite()
        || speed <= 0.0
        || start.abs() > 65_536.0
        || end.abs() > 65_536.0
    {
        return false;
    }
    let initial = start.max(end);
    let stop_seconds = ((start - end).max(0.0) / speed).min(3600.0);
    let stop_us = (stop_seconds * 1_000_000.0).round() as u64;
    let move_until_us = stop_us.min(duration_us);
    let move_until = if stop_us <= duration_us {
        end
    } else {
        (start - speed * duration_us as f64 / 1_000_000.0).max(end)
    };
    let make_keyframe = |at_us, y| QiCutKeyframe {
        at_us,
        value: QiCutValue::Vector2 { x: 0.0, y },
        easing: QiCutEasing::Linear,
        bezier: None,
    };
    let mut keyframes = vec![make_keyframe(0, initial)];
    if move_until_us > 0 {
        keyframes.push(make_keyframe(move_until_us, move_until));
    }
    if move_until_us < duration_us {
        keyframes.push(make_keyframe(duration_us, end));
    }
    if keyframes.len() == 1 {
        keyframes.push(make_keyframe(duration_us, initial));
    }
    nodes[roll_index]
        .script_animations
        .push(QiCutAnimationTrack {
            property: QiCutAnimatedProperty::Position,
            keyframes,
        });
    true
}

/// Compose frame assignments on a node and its ancestors in page coordinates.
pub(super) fn qicut_script_tracks(
    nodes: &[QiCutOpenFilmNode],
    index: usize,
    duration: u64,
) -> Vec<QiCutAnimationTrack> {
    let mut chain = Vec::new();
    let mut current = Some(index);
    while let Some(node) = current.and_then(|i| nodes.get(i)) {
        chain.extend(node.script_animations.iter());
        current = node.parent;
    }
    let mut result = Vec::new();
    for property in [
        QiCutAnimatedProperty::Position,
        QiCutAnimatedProperty::Opacity,
    ] {
        let tracks: Vec<_> = chain
            .iter()
            .copied()
            .filter(|t| t.property == property)
            .collect();
        if tracks.is_empty() {
            continue;
        }
        let mut times = vec![0, duration];
        times.extend(
            tracks
                .iter()
                .flat_map(|t| t.keyframes.iter().map(|k| k.at_us.min(duration))),
        );
        if property == QiCutAnimatedProperty::Opacity && tracks.len() > 1 {
            let steps = duration
                .saturating_mul(120)
                .div_ceil(1_000_000)
                .clamp(1, 4096);
            for step in 1..steps {
                times.push((u128::from(duration) * u128::from(step) / u128::from(steps)) as u64);
            }
        }
        times.sort_unstable();
        times.dedup();
        let keyframes = times
            .into_iter()
            .map(|at_us| {
                let value = if property == QiCutAnimatedProperty::Position {
                    let (mut x, mut y) = (0.0, 0.0);
                    for track in &tracks {
                        if let Some(QiCutValue::Vector2 { x: dx, y: dy }) = track.sample(at_us) {
                            x += dx;
                            y += dy;
                        }
                    }
                    QiCutValue::Vector2 { x, y }
                } else {
                    let value = tracks
                        .iter()
                        .filter_map(|track| match track.sample(at_us) {
                            Some(QiCutValue::Scalar { value }) => Some(value),
                            _ => None,
                        })
                        .product::<f64>();
                    QiCutValue::Scalar {
                        value: value.clamp(0.0, 1.0),
                    }
                };
                QiCutKeyframe {
                    at_us,
                    value,
                    easing: QiCutEasing::Linear,
                    bezier: None,
                }
            })
            .collect();
        result.push(QiCutAnimationTrack {
            property,
            keyframes,
        });
    }
    result
}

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

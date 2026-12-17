//! Bounded arithmetic for recognized OpenFilm frame expressions.
use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutEasing, QiCutKeyframe, QiCutValue,
};
use std::collections::HashMap;

struct Parser<'a> {
    input: &'a [u8],
    variables: &'a HashMap<String, f64>,
    depth: usize,
}

impl Parser<'_> {
    fn consume(&mut self, token: &[u8]) -> bool {
        self.input = self.input.trim_ascii_start();
        if let Some(rest) = self.input.strip_prefix(token) {
            self.input = rest;
            true
        } else {
            false
        }
    }

    fn expression(&mut self) -> Option<f64> {
        let mut value = self.term()?;
        loop {
            if self.consume(b"+") {
                value += self.term()?;
            } else if self.consume(b"-") {
                value -= self.term()?;
            } else {
                return Some(value);
            }
        }
    }

    fn term(&mut self) -> Option<f64> {
        let mut value = self.factor()?;
        loop {
            if self.consume(b"*") {
                value *= self.factor()?;
            } else if self.consume(b"/") {
                value /= self.factor()?;
            } else {
                return Some(value);
            }
        }
    }

    fn factor(&mut self) -> Option<f64> {
        if self.depth >= 32 {
            return None;
        }
        self.depth += 1;
        let result = self.factor_inner();
        self.depth -= 1;
        result
    }

    fn factor_inner(&mut self) -> Option<f64> {
        if self.consume(b"-") {
            return Some(-self.factor()?);
        }
        if self.consume(b"+") {
            return self.factor();
        }
        if self.consume(b"(") {
            let value = self.expression()?;
            return self.consume(b")").then_some(value);
        }
        self.input = self.input.trim_ascii_start();
        let length = self
            .input
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.'))
            .count();
        if length == 0 {
            return None;
        }
        let name = std::str::from_utf8(&self.input[..length]).ok()?;
        self.input = &self.input[length..];
        if let Ok(value) = name.parse::<f64>() {
            return Some(value);
        }
        if self.consume(b"(") {
            let first = self.expression()?;
            let second = if self.consume(b",") {
                Some(self.expression()?)
            } else {
                None
            };
            if !self.consume(b")") {
                return None;
            }
            return match (name, second) {
                ("clamp", None) => Some(first.clamp(0.0, 1.0)),
                ("out3", None) => Some(1.0 - (1.0 - first.clamp(0.0, 1.0)).powi(3)),
                ("Math.min", Some(b)) => Some(first.min(b)),
                ("Math.max", Some(b)) => Some(first.max(b)),
                ("Math.pow", Some(b)) => Some(first.powf(b)),
                _ => None,
            };
        }
        self.variables.get(name).copied()
    }
}

pub(super) fn qicut_evaluate(expression: &str, variables: &HashMap<String, f64>) -> Option<f64> {
    if expression.len() > 2048 {
        return None;
    }
    let mut parser = Parser {
        input: expression.as_bytes(),
        variables,
        depth: 0,
    };
    let value = parser.expression()?;
    (parser.input.trim_ascii().is_empty() && value.is_finite()).then_some(value)
}

/// Sample a recognized arithmetic expression into editable native keyframes.
pub(super) fn qicut_sample(
    expression: &str,
    declarations: &[(String, String)],
    property: QiCutAnimatedProperty,
    duration: u64,
) -> Option<QiCutAnimationTrack> {
    if duration == 0 || duration > 60_000_000 {
        return None;
    }
    let (expression, axis) = match property {
        QiCutAnimatedProperty::Opacity => (
            expression
                .trim()
                .strip_prefix("String(")?
                .strip_suffix(')')?,
            None,
        ),
        QiCutAnimatedProperty::Position => {
            let template = expression.trim().strip_prefix('`')?.strip_suffix('`')?;
            let (axis, rest) = if let Some(rest) = template.strip_prefix("translateX(${ ") {
                (0, rest)
            } else if let Some(rest) = template.strip_prefix("translateX(${") {
                (0, rest)
            } else if let Some(rest) = template.strip_prefix("translateY(${ ") {
                (1, rest)
            } else {
                (1, template.strip_prefix("translateY(${")?)
            };
            (rest.strip_suffix("}px)")?, Some(axis))
        }
        _ => return None,
    };
    let steps = duration
        .saturating_mul(120)
        .div_ceil(1_000_000)
        .clamp(1, 4096);
    let mut keyframes = Vec::with_capacity(steps as usize + 1);
    for step in 0..=steps {
        let at_us = (u128::from(duration) * u128::from(step) / u128::from(steps)) as u64;
        let mut variables = HashMap::from([("t".to_owned(), at_us as f64 / 1_000_000.0)]);
        for (name, expr) in declarations {
            variables.insert(name.clone(), qicut_evaluate(expr, &variables)?);
        }
        let value = qicut_evaluate(expression, &variables)?;
        let value = match axis {
            Some(axis) if value.abs() <= 65_536.0 => QiCutValue::Vector2 {
                x: if axis == 0 { value } else { 0.0 },
                y: if axis == 1 { value } else { 0.0 },
            },
            Some(_) => return None,
            None => QiCutValue::Scalar {
                value: value.clamp(0.0, 1.0),
            },
        };
        if keyframes
            .last()
            .is_some_and(|k: &QiCutKeyframe| k.at_us == at_us)
        {
            continue;
        }
        keyframes.push(QiCutKeyframe {
            at_us,
            value,
            easing: QiCutEasing::Linear,
            bezier: None,
        });
    }
    Some(QiCutAnimationTrack {
        property,
        keyframes,
    })
}

/// Convert a bounded numeric `toFixed` display into discrete text keyframes.
pub(super) fn qicut_text_counter(
    expression: &str,
    declarations: &[(String, String)],
    duration: u64,
) -> Option<QiCutAnimationTrack> {
    let (expression, precision) = expression.trim().rsplit_once(".toFixed(")?;
    let expression = expression.trim().strip_prefix('(')?.strip_suffix(')')?;
    let precision: usize = precision.strip_suffix(')')?.trim().parse().ok()?;
    if precision > 4 || duration == 0 || duration > 60_000_000 {
        return None;
    }
    let steps = duration
        .saturating_mul(60)
        .div_ceil(1_000_000)
        .clamp(1, 500);
    let mut keyframes: Vec<QiCutKeyframe> = Vec::new();
    for step in 0..=steps {
        let at_us = (u128::from(duration) * u128::from(step) / u128::from(steps)) as u64;
        let mut variables = HashMap::from([("t".to_owned(), at_us as f64 / 1_000_000.0)]);
        for (name, expr) in declarations {
            variables.insert(name.clone(), qicut_evaluate(expr, &variables)?);
        }
        let value = qicut_evaluate(expression, &variables)?;
        if value.abs() > 1_000_000_000.0 {
            return None;
        }
        let text = format!("{value:.precision$}");
        let value = QiCutValue::Text { value: text };
        if keyframes.last().is_some_and(|frame| frame.value == value) {
            continue;
        }
        keyframes.push(QiCutKeyframe {
            at_us,
            value,
            easing: QiCutEasing::Hold,
            bezier: None,
        });
    }
    Some(QiCutAnimationTrack {
        property: QiCutAnimatedProperty::Text,
        keyframes,
    })
}

/// Convert a path-length-relative dash offset into a native trim percentage.
pub(super) fn qicut_stroke_trim(
    expression: &str,
    declarations: &[(String, String)],
    duration: u64,
) -> Option<QiCutAnimationTrack> {
    let expression = expression
        .trim()
        .strip_prefix("String(")?
        .strip_suffix(')')?;
    let (_, remainder) = expression.split_once(" * ")?;
    let progress = remainder.trim().strip_prefix("(1 - ")?.strip_suffix(')')?;
    let sampled = qicut_sample(
        &format!("String({progress})"),
        declarations,
        QiCutAnimatedProperty::Opacity,
        duration,
    )?;
    Some(QiCutAnimationTrack {
        property: QiCutAnimatedProperty::StrokeTrimPercent,
        keyframes: sampled
            .keyframes
            .into_iter()
            .map(|mut frame| {
                if let QiCutValue::Scalar { value } = &mut frame.value {
                    *value *= 100.0;
                }
                frame
            })
            .collect(),
    })
}

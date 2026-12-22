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
            } else if self.consume(b"%") {
                value %= self.factor()?;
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
        let mut length = 0;
        while let Some(byte) = self.input.get(length) {
            let exponent_sign = matches!(*byte, b'+' | b'-')
                && length > 0
                && matches!(self.input[length - 1], b'e' | b'E');
            if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'.') || exponent_sign {
                length += 1;
            } else {
                break;
            }
        }
        if length == 0 {
            return None;
        }
        let name = std::str::from_utf8(&self.input[..length]).ok()?;
        self.input = &self.input[length..];
        if let Ok(value) = name.parse::<f64>() {
            return Some(value);
        }
        if self.consume(b"(") {
            let mut arguments = Vec::with_capacity(4);
            loop {
                if arguments.len() >= 16 {
                    return None;
                }
                arguments.push(self.expression()?);
                if self.consume(b",") {
                    continue;
                }
                if !self.consume(b")") {
                    return None;
                }
                break;
            }
            return qicut_math_function(name, &arguments);
        }
        match name {
            "Math.E" => Some(std::f64::consts::E),
            "Math.LN10" => Some(std::f64::consts::LN_10),
            "Math.LN2" => Some(std::f64::consts::LN_2),
            "Math.LOG10E" => Some(std::f64::consts::LOG10_E),
            "Math.LOG2E" => Some(std::f64::consts::LOG2_E),
            "Math.PI" => Some(std::f64::consts::PI),
            "Math.SQRT1_2" => Some(std::f64::consts::FRAC_1_SQRT_2),
            "Math.SQRT2" => Some(std::f64::consts::SQRT_2),
            _ => self.variables.get(name).copied(),
        }
    }
}

fn qicut_math_function(name: &str, arguments: &[f64]) -> Option<f64> {
    let unary = match (name, arguments) {
        ("Math.abs", [value]) => Some(value.abs()),
        ("Math.acos", [value]) => Some(value.acos()),
        ("Math.asin", [value]) => Some(value.asin()),
        ("Math.atan", [value]) => Some(value.atan()),
        ("Math.cbrt", [value]) => Some(value.cbrt()),
        ("Math.ceil", [value]) => Some(value.ceil()),
        ("Math.cos", [value]) => Some(value.cos()),
        ("Math.exp", [value]) => Some(value.exp()),
        ("Math.expm1", [value]) => Some(value.exp_m1()),
        ("Math.floor", [value]) => Some(value.floor()),
        ("Math.log", [value]) => Some(value.ln()),
        ("Math.log10", [value]) => Some(value.log10()),
        ("Math.log1p", [value]) => Some(value.ln_1p()),
        ("Math.log2", [value]) => Some(value.log2()),
        ("Math.round", [value]) => Some(qicut_math_round(*value)),
        ("Math.sign", [value]) => Some(if *value == 0.0 {
            *value
        } else {
            value.signum()
        }),
        ("Math.fround", [value]) => Some((*value as f32) as f64),
        ("Math.clz32", [value]) => Some(qicut_to_u32(*value).leading_zeros() as f64),
        ("Math.sin", [value]) => Some(value.sin()),
        ("Math.sqrt", [value]) => Some(value.sqrt()),
        ("Math.tan", [value]) => Some(value.tan()),
        ("Math.trunc", [value]) => Some(value.trunc()),
        ("clamp", [value]) => Some(value.clamp(0.0, 1.0)),
        ("out3", [value]) => Some(1.0 - (1.0 - value.clamp(0.0, 1.0)).powi(3)),
        ("Math.atan2", [y, x]) => Some(y.atan2(*x)),
        ("Math.pow", [base, exponent]) => Some(base.powf(*exponent)),
        ("Math.imul", [left, right]) => {
            Some((qicut_to_u32(*left).wrapping_mul(qicut_to_u32(*right)) as i32) as f64)
        }
        ("Math.min", [first, rest @ ..]) => Some(rest.iter().fold(*first, |minimum, value| {
            if minimum.is_nan() || value.is_nan() {
                f64::NAN
            } else if minimum == 0.0 && *value == 0.0 {
                if minimum.is_sign_negative() || value.is_sign_negative() {
                    -0.0
                } else {
                    0.0
                }
            } else {
                minimum.min(*value)
            }
        })),
        ("Math.max", [first, rest @ ..]) => Some(rest.iter().fold(*first, |maximum, value| {
            if maximum.is_nan() || value.is_nan() {
                f64::NAN
            } else if maximum == 0.0 && *value == 0.0 {
                if maximum.is_sign_positive() || value.is_sign_positive() {
                    0.0
                } else {
                    -0.0
                }
            } else {
                maximum.max(*value)
            }
        })),
        ("Math.hypot", [first, rest @ ..]) => Some(
            rest.iter()
                .fold(first.abs(), |length, value| length.hypot(*value)),
        ),
        _ => None,
    };
    unary.filter(|value| value.is_finite())
}

fn qicut_math_round(value: f64) -> f64 {
    if value == 0.0 {
        value
    } else if (-0.5..0.0).contains(&value) {
        -0.0
    } else {
        (value + 0.5).floor()
    }
}

fn qicut_to_u32(value: f64) -> u32 {
    if !value.is_finite() || value == 0.0 {
        return 0;
    }
    value.trunc().rem_euclid(4_294_967_296.0) as u32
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
        QiCutAnimatedProperty::Scale => {
            let template = expression.trim().strip_prefix('`')?.strip_suffix('`')?;
            let (axis, value) = if let Some(value) = template.strip_prefix("scaleX(${ ") {
                (Some(0), value)
            } else if let Some(value) = template.strip_prefix("scaleX(${") {
                (Some(0), value)
            } else if let Some(value) = template.strip_prefix("scaleY(${ ") {
                (Some(1), value)
            } else if let Some(value) = template.strip_prefix("scaleY(${") {
                (Some(1), value)
            } else if let Some(value) = template.strip_prefix("scale(${ ") {
                (None, value)
            } else {
                (None, template.strip_prefix("scale(${")?)
            };
            (value.strip_suffix("})")?, axis)
        }
        QiCutAnimatedProperty::RotationDeg => {
            let template = expression.trim().strip_prefix('`')?.strip_suffix('`')?;
            (
                template
                    .strip_prefix("rotate(${ ")
                    .or_else(|| template.strip_prefix("rotate(${"))?
                    .strip_suffix("}deg)")?,
                None,
            )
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
        let value = match (property, axis) {
            (QiCutAnimatedProperty::Position, Some(axis)) if value.abs() <= 65_536.0 => {
                QiCutValue::Vector2 {
                    x: if axis == 0 { value } else { 0.0 },
                    y: if axis == 1 { value } else { 0.0 },
                }
            }
            (QiCutAnimatedProperty::Scale, Some(axis)) if value >= 0.0 => QiCutValue::Vector2 {
                x: if axis == 0 { value } else { 1.0 },
                y: if axis == 1 { value } else { 1.0 },
            },
            (QiCutAnimatedProperty::Scale, None) if value >= 0.0 => {
                QiCutValue::Vector2 { x: value, y: value }
            }
            (QiCutAnimatedProperty::RotationDeg, None) => QiCutValue::Scalar { value },
            (QiCutAnimatedProperty::Opacity, None) => QiCutValue::Scalar {
                value: value.clamp(0.0, 1.0),
            },
            _ => return None,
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

/// Sample transform templates containing interpolated axis translation, scale, and rotation.
pub(super) fn qicut_sample_transform(
    expression: &str,
    declarations: &[(String, String)],
    duration: u64,
) -> Option<Vec<QiCutAnimationTrack>> {
    let template = expression.trim().strip_prefix('`')?.strip_suffix('`')?;
    let mut remaining = template.trim();
    let mut tracks: Vec<QiCutAnimationTrack> = Vec::with_capacity(3);
    let mut seen_functions: Vec<(QiCutAnimatedProperty, Option<usize>)> = Vec::new();
    while !remaining.is_empty() {
        let (property, axis, rest) = if let Some(rest) = remaining
            .strip_prefix("translateX(${ ")
            .or_else(|| remaining.strip_prefix("translateX(${"))
        {
            (QiCutAnimatedProperty::Position, Some(0), rest)
        } else if let Some(rest) = remaining
            .strip_prefix("translateY(${ ")
            .or_else(|| remaining.strip_prefix("translateY(${"))
        {
            (QiCutAnimatedProperty::Position, Some(1), rest)
        } else if let Some(rest) = remaining.strip_prefix("scaleX(${ ") {
            (QiCutAnimatedProperty::Scale, Some(0), rest)
        } else if let Some(rest) = remaining.strip_prefix("scaleX(${") {
            (QiCutAnimatedProperty::Scale, Some(0), rest)
        } else if let Some(rest) = remaining.strip_prefix("scaleY(${ ") {
            (QiCutAnimatedProperty::Scale, Some(1), rest)
        } else if let Some(rest) = remaining.strip_prefix("scaleY(${") {
            (QiCutAnimatedProperty::Scale, Some(1), rest)
        } else if let Some(rest) = remaining.strip_prefix("scale(${ ") {
            (QiCutAnimatedProperty::Scale, None, rest)
        } else if let Some(rest) = remaining.strip_prefix("scale(${") {
            (QiCutAnimatedProperty::Scale, None, rest)
        } else {
            let rest = remaining
                .strip_prefix("rotate(${ ")
                .or_else(|| remaining.strip_prefix("rotate(${"))?;
            (QiCutAnimatedProperty::RotationDeg, None, rest)
        };
        if seen_functions.contains(&(property, axis)) {
            return None;
        }
        seen_functions.push((property, axis));
        let end = rest.find('}')?;
        let value_expression = rest[..end].trim();
        if value_expression.is_empty() {
            return None;
        }
        let after_value = rest[end + 1..].trim_start();
        let (sample_expression, after_function) = match property {
            QiCutAnimatedProperty::Position => {
                let after = after_value.strip_prefix("px)")?;
                let name = if axis == Some(0) {
                    "translateX"
                } else {
                    "translateY"
                };
                (
                    ["`", name, "(${", value_expression, "}px)`"].concat(),
                    after,
                )
            }
            QiCutAnimatedProperty::Scale => {
                let after = after_value.strip_prefix(')')?;
                let name = match axis {
                    Some(0) => "scaleX",
                    Some(1) => "scaleY",
                    _ => "scale",
                };
                (["`", name, "(${", value_expression, "})`"].concat(), after)
            }
            QiCutAnimatedProperty::RotationDeg => {
                let close = after_value.find(')')?;
                let unit = after_value[..close].trim();
                let multiplier = match unit {
                    "deg" => 1.0,
                    "rad" => 180.0 / std::f64::consts::PI,
                    "turn" => 360.0,
                    "grad" => 0.9,
                    _ => return None,
                };
                let angle = if multiplier == 1.0 {
                    value_expression.to_owned()
                } else {
                    format!("({value_expression})*{multiplier}")
                };
                (
                    ["`rotate(${", &angle, "}deg)`"].concat(),
                    &after_value[close + 1..],
                )
            }
            _ => return None,
        };
        let sampled_track = qicut_sample(&sample_expression, declarations, property, duration)?;
        if let Some(existing) = tracks.iter_mut().find(|track| track.property == property) {
            qicut_merge_frame_transform_track(existing, sampled_track)?;
        } else {
            tracks.push(sampled_track);
        }
        remaining = after_function.trim_start();
    }
    (!tracks.is_empty()).then_some(tracks)
}

fn qicut_merge_frame_transform_track(
    existing: &mut QiCutAnimationTrack,
    incoming: QiCutAnimationTrack,
) -> Option<()> {
    if existing.property != incoming.property
        || existing.keyframes.len() != incoming.keyframes.len()
    {
        return None;
    }
    for (left, right) in existing.keyframes.iter_mut().zip(incoming.keyframes) {
        if left.at_us != right.at_us {
            return None;
        }
        left.value = match (existing.property, &left.value, right.value) {
            (
                QiCutAnimatedProperty::Position,
                QiCutValue::Vector2 {
                    x: left_x,
                    y: left_y,
                },
                QiCutValue::Vector2 {
                    x: right_x,
                    y: right_y,
                },
            ) => {
                let x = left_x + right_x;
                let y = left_y + right_y;
                (x.is_finite() && y.is_finite() && x.abs() <= 65_536.0 && y.abs() <= 65_536.0)
                    .then_some(QiCutValue::Vector2 { x, y })?
            }
            (
                QiCutAnimatedProperty::Scale,
                QiCutValue::Vector2 {
                    x: left_x,
                    y: left_y,
                },
                QiCutValue::Vector2 {
                    x: right_x,
                    y: right_y,
                },
            ) => {
                let x = left_x * right_x;
                let y = left_y * right_y;
                (x.is_finite() && y.is_finite()).then_some(QiCutValue::Vector2 { x, y })?
            }
            (
                QiCutAnimatedProperty::RotationDeg,
                QiCutValue::Scalar { value: left_value },
                QiCutValue::Scalar { value: right_value },
            ) => {
                let value = left_value + right_value;
                value.is_finite().then_some(QiCutValue::Scalar { value })?
            }
            _ => return None,
        };
    }
    Some(())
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

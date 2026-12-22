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
        let condition = self.sum()?;
        if !self.consume(b"?") {
            return Some(condition);
        }
        if self.depth >= 32 {
            return None;
        }
        self.depth += 1;
        let when_true = self.expression()?;
        if !self.consume(b":") {
            return None;
        }
        let when_false = self.expression()?;
        self.depth -= 1;
        Some(if condition == 0.0 {
            when_false
        } else {
            when_true
        })
    }

    fn sum(&mut self) -> Option<f64> {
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
            if !self.consume(b")") {
                return None;
            }
            return self.power_suffix(value);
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
            return self.power_suffix(value);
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
            return self.power_suffix(qicut_math_function(name, &arguments)?);
        }
        let value = match name {
            "Math.E" => Some(std::f64::consts::E),
            "Math.LN10" => Some(std::f64::consts::LN_10),
            "Math.LN2" => Some(std::f64::consts::LN_2),
            "Math.LOG10E" => Some(std::f64::consts::LOG10_E),
            "Math.LOG2E" => Some(std::f64::consts::LOG2_E),
            "Math.PI" => Some(std::f64::consts::PI),
            "Math.SQRT1_2" => Some(std::f64::consts::FRAC_1_SQRT_2),
            "Math.SQRT2" => Some(std::f64::consts::SQRT_2),
            _ => self.variables.get(name).copied(),
        }?;
        self.power_suffix(value)
    }

    fn power_suffix(&mut self, base: f64) -> Option<f64> {
        if self.consume(b"**") {
            Some(base.powf(self.factor()?))
        } else {
            Some(base)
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
        ("clamp", [value]) => Some(qicut_clamp(*value, 0.0, 1.0)),
        ("clamp", [value, minimum]) => Some(qicut_clamp(*value, *minimum, 1.0)),
        ("clamp", [value, minimum, maximum]) => Some(qicut_clamp(*value, *minimum, *maximum)),
        ("out3", [value]) => Some(1.0 - (1.0 - value.clamp(0.0, 1.0)).powi(3)),
        ("prog", [time, at, length]) => Some(qicut_clamp((time - at) / length, 0.0, 1.0)),
        ("easeOut", [value]) => Some(1.0 - (1.0 - value).powi(3)),
        ("easeBack", [value]) => Some(qicut_ease_back(*value, 1.9)),
        ("easeBack", [value, overshoot]) => Some(qicut_ease_back(*value, *overshoot)),
        ("inQuad", [value]) => Some(value.powi(2)),
        ("outQuad", [value]) => Some(1.0 - (1.0 - value).powi(2)),
        ("inCubic", [value]) => Some(value.powi(3)),
        ("outCubic", [value]) => Some(1.0 - (1.0 - value).powi(3)),
        ("inOut", [value]) => Some(if *value < 0.5 {
            4.0 * value.powi(3)
        } else {
            1.0 - (-2.0 * value + 2.0).powi(3) / 2.0
        }),
        ("inOutQuart", [value]) => Some(if *value < 0.5 {
            8.0 * value.powi(4)
        } else {
            1.0 - (-2.0 * value + 2.0).powi(4) / 2.0
        }),
        ("inExpo", [value]) => Some(if *value <= 0.0 {
            0.0
        } else {
            2.0_f64.powf(10.0 * value - 10.0)
        }),
        ("outBack", [value]) => {
            let shifted = value - 1.0;
            Some(1.0 + 2.70158 * shifted.powi(3) + 1.70158 * shifted.powi(2))
        }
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

fn qicut_clamp(value: f64, minimum: f64, maximum: f64) -> f64 {
    if value.is_nan() || minimum.is_nan() || maximum.is_nan() {
        f64::NAN
    } else {
        maximum.min(minimum.max(value))
    }
}

fn qicut_ease_back(value: f64, overshoot: f64) -> f64 {
    if value <= 0.0 {
        0.0
    } else if value >= 1.0 {
        1.0
    } else {
        let shifted = value - 1.0;
        1.0 + (overshoot + 1.0) * shifted.powi(3) + overshoot * shifted.powi(2)
    }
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
    stage_dimensions: (u32, u32),
) -> Option<Vec<QiCutAnimationTrack>> {
    if expression.len() > 2048 || duration == 0 || duration > 60_000_000 {
        return None;
    }
    let template = expression.trim().strip_prefix('`')?.strip_suffix('`')?;
    let mut remaining = template.trim();
    let mut functions: Vec<(QiCutAnimatedProperty, String, String, String)> = Vec::new();
    let mut properties = Vec::with_capacity(3);
    while !remaining.is_empty() {
        if let Some(rest) = remaining
            .strip_prefix("translate(${ ")
            .or_else(|| remaining.strip_prefix("translate(${"))
        {
            if functions.len() >= 16 {
                return None;
            }
            let x_end = rest.find('}')?;
            let x_expression = rest[..x_end].trim();
            if x_expression.is_empty() {
                return None;
            }
            let after_x = rest[x_end + 1..].trim_start();
            let x_separator = after_x.find([',', ')'])?;
            let x_unit = qicut_frame_translation_unit(&after_x[..x_separator])?;
            let mut after_function = &after_x[x_separator + 1..];
            if after_x.as_bytes()[x_separator] == b',' {
                if functions.len() >= 15 {
                    return None;
                }
                let y_template = after_function.trim_start();
                let y_rest = y_template
                    .strip_prefix("${ ")
                    .or_else(|| y_template.strip_prefix("${"))?;
                let y_end = y_rest.find('}')?;
                let y_expression = y_rest[..y_end].trim();
                if y_expression.is_empty() {
                    return None;
                }
                let after_y = y_rest[y_end + 1..].trim_start();
                let y_close = after_y.find(')')?;
                let y_unit = qicut_frame_translation_unit(&after_y[..y_close])?;
                functions.push((
                    QiCutAnimatedProperty::Position,
                    "translateX".to_owned(),
                    x_expression.to_owned(),
                    x_unit,
                ));
                functions.push((
                    QiCutAnimatedProperty::Position,
                    "translateY".to_owned(),
                    y_expression.to_owned(),
                    y_unit,
                ));
                after_function = &after_y[y_close + 1..];
            } else {
                functions.push((
                    QiCutAnimatedProperty::Position,
                    "translateX".to_owned(),
                    x_expression.to_owned(),
                    x_unit,
                ));
            }
            if !properties.contains(&QiCutAnimatedProperty::Position) {
                properties.push(QiCutAnimatedProperty::Position);
            }
            remaining = after_function.trim_start();
            continue;
        }
        if functions.len() >= 16 {
            return None;
        }
        let (property, name, rest) = if let Some(rest) = remaining
            .strip_prefix("translateX(${ ")
            .or_else(|| remaining.strip_prefix("translateX(${"))
        {
            (QiCutAnimatedProperty::Position, "translateX", rest)
        } else if let Some(rest) = remaining
            .strip_prefix("translateY(${ ")
            .or_else(|| remaining.strip_prefix("translateY(${"))
        {
            (QiCutAnimatedProperty::Position, "translateY", rest)
        } else if let Some(rest) = remaining.strip_prefix("scaleX(${ ") {
            (QiCutAnimatedProperty::Scale, "scaleX", rest)
        } else if let Some(rest) = remaining.strip_prefix("scaleX(${") {
            (QiCutAnimatedProperty::Scale, "scaleX", rest)
        } else if let Some(rest) = remaining.strip_prefix("scaleY(${ ") {
            (QiCutAnimatedProperty::Scale, "scaleY", rest)
        } else if let Some(rest) = remaining.strip_prefix("scaleY(${") {
            (QiCutAnimatedProperty::Scale, "scaleY", rest)
        } else if let Some(rest) = remaining.strip_prefix("scale(${ ") {
            (QiCutAnimatedProperty::Scale, "scale", rest)
        } else if let Some(rest) = remaining.strip_prefix("scale(${") {
            (QiCutAnimatedProperty::Scale, "scale", rest)
        } else {
            let rest = remaining
                .strip_prefix("rotate(${ ")
                .or_else(|| remaining.strip_prefix("rotate(${"))?;
            (QiCutAnimatedProperty::RotationDeg, "rotate", rest)
        };
        let end = rest.find('}')?;
        let value_expression = rest[..end].trim();
        if value_expression.is_empty() {
            return None;
        }
        let after_value = rest[end + 1..].trim_start();
        let (unit, after_function): (String, &str) = match property {
            QiCutAnimatedProperty::Position => {
                let close = after_value.find(')')?;
                let unit = qicut_frame_translation_unit(&after_value[..close])?;
                (unit, &after_value[close + 1..])
            }
            QiCutAnimatedProperty::Scale => (String::new(), after_value.strip_prefix(')')?),
            QiCutAnimatedProperty::RotationDeg => {
                let close = after_value.find(')')?;
                let unit = after_value[..close].trim().to_ascii_lowercase();
                if !matches!(unit.as_str(), "deg" | "rad" | "turn" | "grad") {
                    return None;
                }
                (unit, &after_value[close + 1..])
            }
            _ => return None,
        };
        if !properties.contains(&property) {
            properties.push(property);
        }
        functions.push((property, name.to_owned(), value_expression.to_owned(), unit));
        remaining = after_function.trim_start();
    }
    if functions.is_empty() {
        return None;
    }

    let steps = duration
        .saturating_mul(120)
        .div_ceil(1_000_000)
        .clamp(1, 4096);
    let mut tracks = properties
        .into_iter()
        .map(|property| QiCutAnimationTrack {
            property,
            keyframes: Vec::with_capacity(steps as usize + 1),
        })
        .collect::<Vec<_>>();
    for step in 0..=steps {
        let at_us = (u128::from(duration) * u128::from(step) / u128::from(steps)) as u64;
        let mut variables = HashMap::from([("t".to_owned(), at_us as f64 / 1_000_000.0)]);
        for (name, expression) in declarations {
            variables.insert(name.clone(), qicut_evaluate(expression, &variables)?);
        }
        let mut transform_expression = String::with_capacity(template.len());
        for (_, name, expression, unit) in &functions {
            let value = qicut_evaluate(expression, &variables)?;
            transform_expression.push_str(name);
            transform_expression.push('(');
            transform_expression.push_str(&value.to_string());
            transform_expression.push_str(unit);
            transform_expression.push_str(") ");
        }
        let transform =
            super::qicut_parse_css_animation_transform_with_reference_dimensions_and_font_size(
                &transform_expression,
                stage_dimensions,
                stage_dimensions,
                16.0,
            )
            .ok()?;
        for track in &mut tracks {
            let value = match track.property {
                QiCutAnimatedProperty::Position => QiCutValue::Vector2 {
                    x: transform.translate_x_px,
                    y: transform.translate_y_px,
                },
                QiCutAnimatedProperty::Scale => QiCutValue::Vector2 {
                    x: transform.scale_x,
                    y: transform.scale_y,
                },
                QiCutAnimatedProperty::RotationDeg => QiCutValue::Scalar {
                    value: transform.rotation_deg,
                },
                _ => return None,
            };
            track.keyframes.push(QiCutKeyframe {
                at_us,
                value,
                easing: QiCutEasing::Linear,
                bezier: None,
            });
        }
    }
    Some(tracks)
}

fn qicut_frame_translation_unit(value: &str) -> Option<String> {
    let unit = value.trim().to_ascii_lowercase();
    matches!(unit.as_str(), "px" | "vw" | "vh" | "vmin" | "vmax").then_some(unit)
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

//! Bounded conversion of decomposable CSS 2D transforms into native animation values.

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct QiCutOpenFilmTransform {
    pub(super) translate_x_px: f64,
    pub(super) translate_y_px: f64,
    pub(super) scale_x: f64,
    pub(super) scale_y: f64,
    pub(super) rotation_deg: f64,
}

#[derive(Clone, Copy)]
struct QiCutOpenFilmTransformMatrix {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    e: f64,
    f: f64,
}

impl QiCutOpenFilmTransformMatrix {
    const IDENTITY: Self = Self {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };

    fn qicut_multiply(self, other: Self) -> Self {
        Self {
            a: self.a * other.a + self.c * other.b,
            b: self.b * other.a + self.d * other.b,
            c: self.a * other.c + self.c * other.d,
            d: self.b * other.c + self.d * other.d,
            e: self.a * other.e + self.c * other.f + self.e,
            f: self.b * other.e + self.d * other.f + self.f,
        }
    }
}

pub(super) fn qicut_parse_css_transform(
    value: &str,
    stage_dimensions: (u32, u32),
) -> Result<QiCutOpenFilmTransform, String> {
    qicut_parse_css_transform_with_reference_dimensions(value, stage_dimensions, stage_dimensions)
}

pub(super) fn qicut_parse_css_transform_with_reference_dimensions(
    value: &str,
    stage_dimensions: (u32, u32),
    reference_dimensions: (u32, u32),
) -> Result<QiCutOpenFilmTransform, String> {
    qicut_parse_css_transform_with_reference_dimensions_and_limits(
        value,
        stage_dimensions,
        reference_dimensions,
        4096,
        16,
    )
}

pub(super) fn qicut_parse_css_transform_with_reference_dimensions_and_limits(
    value: &str,
    stage_dimensions: (u32, u32),
    reference_dimensions: (u32, u32),
    maximum_bytes: usize,
    maximum_functions: usize,
) -> Result<QiCutOpenFilmTransform, String> {
    let value = value.trim();
    if value.eq_ignore_ascii_case("none") {
        return Ok(QiCutOpenFilmTransform {
            translate_x_px: 0.0,
            translate_y_px: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotation_deg: 0.0,
        });
    }
    if value.is_empty() || value.len() > maximum_bytes {
        return Err(format!(
            "transform must contain at most {maximum_bytes} CSS bytes"
        ));
    }

    let mut matrix = QiCutOpenFilmTransformMatrix::IDENTITY;
    let mut remaining = value;
    let mut function_count = 0_usize;
    while !remaining.trim().is_empty() {
        function_count += 1;
        if function_count > maximum_functions {
            return Err(format!(
                "transform lists are limited to {maximum_functions} functions"
            ));
        }
        remaining = remaining.trim_start();
        let open = remaining
            .find('(')
            .ok_or_else(|| "transform functions need parentheses".to_owned())?;
        let name = remaining[..open].trim().to_ascii_lowercase();
        if name.is_empty() || !name.bytes().all(|byte| byte.is_ascii_alphabetic()) {
            return Err("transform function names must use ASCII letters".to_owned());
        }
        let close = qicut_transform_function_close(remaining, open)?;
        let arguments = &remaining[open + 1..close];
        let function = qicut_parse_css_transform_function(
            &name,
            arguments,
            stage_dimensions,
            reference_dimensions,
        )?;
        matrix = matrix.qicut_multiply(function);
        remaining = &remaining[close + 1..];
    }

    qicut_decompose_css_transform(matrix)
}

fn qicut_transform_function_close(value: &str, open: usize) -> Result<usize, String> {
    let mut depth = 0_u8;
    for (offset, byte) in value.as_bytes().iter().copied().enumerate().skip(open) {
        match byte {
            b'(' => depth = depth.saturating_add(1),
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Ok(offset);
                }
            }
            _ => {}
        }
    }
    Err("transform function has no closing parenthesis".to_owned())
}

fn qicut_parse_css_transform_function(
    name: &str,
    arguments: &str,
    stage_dimensions: (u32, u32),
    reference_dimensions: (u32, u32),
) -> Result<QiCutOpenFilmTransformMatrix, String> {
    let values = qicut_transform_arguments(arguments);
    match name {
        "translate" => {
            if !(1..=2).contains(&values.len()) {
                return Err("translate() accepts one or two 2D lengths".to_owned());
            }
            let x = qicut_transform_translate_length(
                values[0],
                stage_dimensions,
                reference_dimensions.0,
            )?;
            let y = values.get(1).map_or(Ok(0.0), |value| {
                qicut_transform_translate_length(value, stage_dimensions, reference_dimensions.1)
            })?;
            Ok(QiCutOpenFilmTransformMatrix {
                e: x,
                f: y,
                ..QiCutOpenFilmTransformMatrix::IDENTITY
            })
        }
        "translatex" | "translatey" => {
            if values.len() != 1 {
                return Err(format!("{name}() accepts one 2D length"));
            }
            let reference_extent = if name == "translatex" {
                reference_dimensions.0
            } else {
                reference_dimensions.1
            };
            let amount =
                qicut_transform_translate_length(values[0], stage_dimensions, reference_extent)?;
            Ok(if name == "translatex" {
                QiCutOpenFilmTransformMatrix {
                    e: amount,
                    ..QiCutOpenFilmTransformMatrix::IDENTITY
                }
            } else {
                QiCutOpenFilmTransformMatrix {
                    f: amount,
                    ..QiCutOpenFilmTransformMatrix::IDENTITY
                }
            })
        }
        "scale" | "scalex" | "scaley" => {
            let (scale_x, scale_y) = match name {
                "scale" if (1..=2).contains(&values.len()) => {
                    let x = qicut_transform_scale(values[0])?;
                    let y = values
                        .get(1)
                        .map_or(Ok(x), |value| qicut_transform_scale(value))?;
                    (x, y)
                }
                "scalex" | "scaley" if values.len() == 1 => {
                    let scale = qicut_transform_scale(values[0])?;
                    if name == "scalex" {
                        (scale, 1.0)
                    } else {
                        (1.0, scale)
                    }
                }
                _ => return Err(format!("{name}() has an unsupported argument count")),
            };
            Ok(QiCutOpenFilmTransformMatrix {
                a: scale_x,
                d: scale_y,
                ..QiCutOpenFilmTransformMatrix::IDENTITY
            })
        }
        "rotate" | "rotatez" => {
            if values.len() != 1 {
                return Err(format!("{name}() accepts one angle"));
            }
            let radians = super::qicut_parse_css_angle(values[0])?.to_radians();
            let (sine, cosine) = radians.sin_cos();
            Ok(QiCutOpenFilmTransformMatrix {
                a: cosine,
                b: sine,
                c: -sine,
                d: cosine,
                ..QiCutOpenFilmTransformMatrix::IDENTITY
            })
        }
        "matrix" => {
            if values.len() != 6 {
                return Err("matrix() accepts exactly six 2D matrix values".to_owned());
            }
            let parsed = values
                .iter()
                .map(|value| {
                    value
                        .parse::<f64>()
                        .map_err(|_| "matrix() values must be numeric".to_owned())
                })
                .collect::<Result<Vec<_>, _>>()?;
            if parsed
                .iter()
                .any(|value| !value.is_finite() || value.abs() > 65_536.0)
            {
                return Err("matrix() values must be finite and bounded".to_owned());
            }
            Ok(QiCutOpenFilmTransformMatrix {
                a: parsed[0],
                b: parsed[1],
                c: parsed[2],
                d: parsed[3],
                e: parsed[4],
                f: parsed[5],
            })
        }
        _ => Err(format!(
            "{name}() is outside QiCut's supported 2D transform subset"
        )),
    }
}

fn qicut_transform_translate_length(
    value: &str,
    stage_dimensions: (u32, u32),
    reference_extent: u32,
) -> Result<f64, String> {
    let value = value.trim();
    let length = if let Some(percent) = value.strip_suffix('%') {
        let fraction = percent
            .trim()
            .parse::<f64>()
            .map_err(|_| "transform translate percentages must be numeric".to_owned())?
            / 100.0;
        fraction * f64::from(reference_extent)
    } else {
        super::qicut_parse_css_stage_length(value, stage_dimensions)?
    };
    if !length.is_finite() || length.abs() > 65_536.0 {
        return Err("transform translation must stay within ±65536 stage pixels".to_owned());
    }
    Ok(length)
}

fn qicut_transform_arguments(value: &str) -> Vec<&str> {
    let comma_parts = super::qicut_css_split_top_level(value, ',');
    if comma_parts.len() > 1 {
        comma_parts
    } else {
        super::qicut_css_whitespace_tokens(value)
    }
}

fn qicut_transform_scale(value: &str) -> Result<f64, String> {
    let scale = value
        .trim()
        .parse::<f64>()
        .map_err(|_| "scale factors must be numeric".to_owned())?;
    if !scale.is_finite() || !(0.01..=32.0).contains(&scale) {
        return Err("scale factors must be within 0.01..=32".to_owned());
    }
    Ok(scale)
}

fn qicut_decompose_css_transform(
    matrix: QiCutOpenFilmTransformMatrix,
) -> Result<QiCutOpenFilmTransform, String> {
    let scale_x = matrix.a.hypot(matrix.b);
    let determinant = matrix.a * matrix.d - matrix.b * matrix.c;
    let scale_y = determinant / scale_x;
    let orthogonality = matrix.a * matrix.c + matrix.b * matrix.d;
    if !scale_x.is_finite()
        || !scale_y.is_finite()
        || !(0.01..=32.0).contains(&scale_x)
        || !(0.01..=32.0).contains(&scale_y)
        || orthogonality.abs() > scale_x * scale_y * 1e-7
    {
        return Err("transform contains skew, reflection, or scale outside 0.01..=32".to_owned());
    }
    let rotation_deg = matrix.b.atan2(matrix.a).to_degrees();
    if !matrix.e.is_finite()
        || !matrix.f.is_finite()
        || matrix.e.abs() > 65_536.0
        || matrix.f.abs() > 65_536.0
    {
        return Err("transform translation exceeds ±65536 stage pixels".to_owned());
    }
    Ok(QiCutOpenFilmTransform {
        translate_x_px: matrix.e,
        translate_y_px: matrix.f,
        scale_x,
        scale_y,
        rotation_deg,
    })
}

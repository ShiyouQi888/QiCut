//! Bounded conversion of decomposable CSS 2D transforms into native animation values.

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct QiCutOpenFilmTransform {
    pub(super) translate_x_px: f64,
    pub(super) translate_y_px: f64,
    pub(super) scale_x: f64,
    pub(super) scale_y: f64,
    pub(super) rotation_deg: f64,
}

/// The CSS transform subset whose perspective matrix can be represented by QiCut's 3D layer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct QiCutOpenFilmCssPerspectiveTransform {
    pub(super) perspective_strength: f64,
    pub(super) rotation_x_deg: f64,
    pub(super) rotation_y_deg: f64,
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
    qicut_parse_css_transform_with_reference_dimensions_and_font_size(
        value,
        stage_dimensions,
        stage_dimensions,
        16.0,
    )
}

pub(super) fn qicut_parse_css_transform_with_reference_dimensions_and_font_size(
    value: &str,
    stage_dimensions: (u32, u32),
    reference_dimensions: (u32, u32),
    font_size_px: f64,
) -> Result<QiCutOpenFilmTransform, String> {
    qicut_parse_css_transform_with_reference_dimensions_and_limits_inner(
        value,
        stage_dimensions,
        reference_dimensions,
        4096,
        16,
        false,
        font_size_px,
    )
}

pub(super) fn qicut_parse_css_transform_with_reference_dimensions_and_limits_and_font_size(
    value: &str,
    stage_dimensions: (u32, u32),
    reference_dimensions: (u32, u32),
    maximum_bytes: usize,
    maximum_functions: usize,
    font_size_px: f64,
) -> Result<QiCutOpenFilmTransform, String> {
    qicut_parse_css_transform_with_reference_dimensions_and_limits_inner(
        value,
        stage_dimensions,
        reference_dimensions,
        maximum_bytes,
        maximum_functions,
        false,
        font_size_px,
    )
}

pub(super) fn qicut_parse_css_animation_transform_with_reference_dimensions_and_font_size(
    value: &str,
    stage_dimensions: (u32, u32),
    reference_dimensions: (u32, u32),
    font_size_px: f64,
) -> Result<QiCutOpenFilmTransform, String> {
    qicut_parse_css_transform_with_reference_dimensions_and_limits_inner(
        value,
        stage_dimensions,
        reference_dimensions,
        4096,
        16,
        true,
        font_size_px,
    )
}

/// Parse CSS's local perspective followed by a single X or Y rotation.
///
/// Keeping the accepted order explicit preserves CSS matrix multiplication semantics. The
/// perspective coefficient is `1 / distance`, so keyframes can interpolate to zero (no
/// perspective) without inventing an infinite camera distance.
pub(super) fn qicut_parse_css_perspective_transform(
    value: &str,
    stage_dimensions: (u32, u32),
) -> Result<Option<QiCutOpenFilmCssPerspectiveTransform>, String> {
    let value = value.trim();
    if value.len() > 4096 {
        return Err("perspective transforms are limited to 4096 CSS bytes".to_owned());
    }
    if !value.to_ascii_lowercase().contains("perspective(") {
        return Ok(None);
    }

    let mut functions = Vec::with_capacity(2);
    let mut remaining = value;
    while !remaining.trim().is_empty() {
        if functions.len() >= 2 {
            return Err(
                "local perspective currently supports perspective() followed by one rotateX() or rotateY() function"
                    .to_owned(),
            );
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
        functions.push((name, remaining[open + 1..close].trim().to_owned()));
        remaining = &remaining[close + 1..];
    }
    let [
        (perspective_name, perspective_value),
        (rotation_name, rotation_value),
    ] = functions.as_slice()
    else {
        return Err(
            "local perspective must be followed by one rotateX() or rotateY() function".to_owned(),
        );
    };
    if perspective_name != "perspective" {
        return Err("perspective() must precede the 3D rotation in transform order".to_owned());
    }
    let distance = super::qicut_parse_css_stage_length(perspective_value, stage_dimensions)?;
    if !(1.0..=65_536.0).contains(&distance) {
        return Err("perspective distance must be between 1 and 65536 stage pixels".to_owned());
    }
    let rotation = super::qicut_parse_css_angle(rotation_value)?;
    let (rotation_x_deg, rotation_y_deg) = match rotation_name.as_str() {
        "rotatex" => (rotation, 0.0),
        "rotatey" => (0.0, rotation),
        _ => {
            return Err(
                "local perspective must be followed by one rotateX() or rotateY() function"
                    .to_owned(),
            );
        }
    };
    Ok(Some(QiCutOpenFilmCssPerspectiveTransform {
        perspective_strength: 1.0 / distance,
        rotation_x_deg,
        rotation_y_deg,
    }))
}

fn qicut_parse_css_transform_with_reference_dimensions_and_limits_inner(
    value: &str,
    stage_dimensions: (u32, u32),
    reference_dimensions: (u32, u32),
    maximum_bytes: usize,
    maximum_functions: usize,
    allow_zero_scale: bool,
    font_size_px: f64,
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
    let mut zero_scale_rotation_hint_deg = 0.0;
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
        if allow_zero_scale && matches!(name.as_str(), "rotate" | "rotatez") {
            let values = qicut_transform_arguments(arguments);
            if let Some(angle) = values.first() {
                zero_scale_rotation_hint_deg += super::qicut_parse_css_angle(angle)?;
            }
        }
        let function = qicut_parse_css_transform_function(
            &name,
            arguments,
            stage_dimensions,
            reference_dimensions,
            allow_zero_scale,
            font_size_px,
        )?;
        matrix = matrix.qicut_multiply(function);
        remaining = &remaining[close + 1..];
    }

    let mut transform = qicut_decompose_css_transform(matrix, allow_zero_scale)?;
    if transform.scale_x == 0.0
        && transform.scale_y == 0.0
        && zero_scale_rotation_hint_deg.is_finite()
    {
        transform.rotation_deg = zero_scale_rotation_hint_deg;
    }
    Ok(transform)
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
    allow_zero_scale: bool,
    font_size_px: f64,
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
                font_size_px,
            )?;
            let y = values.get(1).map_or(Ok(0.0), |value| {
                qicut_transform_translate_length(
                    value,
                    stage_dimensions,
                    reference_dimensions.1,
                    font_size_px,
                )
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
            let amount = qicut_transform_translate_length(
                values[0],
                stage_dimensions,
                reference_extent,
                font_size_px,
            )?;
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
                    let x = qicut_transform_scale(values[0], allow_zero_scale)?;
                    let y = values.get(1).map_or(Ok(x), |value| {
                        qicut_transform_scale(value, allow_zero_scale)
                    })?;
                    (x, y)
                }
                "scalex" | "scaley" if values.len() == 1 => {
                    let scale = qicut_transform_scale(values[0], allow_zero_scale)?;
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
    font_size_px: f64,
) -> Result<f64, String> {
    let value = value.trim();
    let lower = value.to_ascii_lowercase();
    let length = if lower.starts_with("calc(") || lower.ends_with("em") || lower.ends_with("rem") {
        super::qicut_openfilm_page_box::qicut_page_css_length(
            value,
            reference_extent,
            stage_dimensions,
            font_size_px,
        )?
    } else if let Some(percent) = value.strip_suffix('%') {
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

fn qicut_transform_scale(value: &str, allow_zero_scale: bool) -> Result<f64, String> {
    let scale = value
        .trim()
        .parse::<f64>()
        .map_err(|_| "scale factors must be numeric".to_owned())?;
    let in_range = (0.01..=32.0).contains(&scale) || (allow_zero_scale && scale == 0.0);
    if !scale.is_finite() || !in_range {
        return Err(if allow_zero_scale {
            "scale factors must be zero or within 0.01..=32".to_owned()
        } else {
            "scale factors must be within 0.01..=32".to_owned()
        });
    }
    Ok(scale)
}

fn qicut_decompose_css_transform(
    matrix: QiCutOpenFilmTransformMatrix,
    allow_zero_scale: bool,
) -> Result<QiCutOpenFilmTransform, String> {
    let first_axis_length = matrix.a.hypot(matrix.b);
    let second_axis_length = matrix.c.hypot(matrix.d);
    let (scale_x, scale_y, rotation_deg) = if allow_zero_scale
        && first_axis_length <= f64::EPSILON
        && second_axis_length <= f64::EPSILON
    {
        (0.0, 0.0, 0.0)
    } else if allow_zero_scale && first_axis_length <= f64::EPSILON {
        (
            0.0,
            second_axis_length,
            (-matrix.c).atan2(matrix.d).to_degrees(),
        )
    } else if allow_zero_scale && second_axis_length <= f64::EPSILON {
        (
            first_axis_length,
            0.0,
            matrix.b.atan2(matrix.a).to_degrees(),
        )
    } else {
        let determinant = matrix.a * matrix.d - matrix.b * matrix.c;
        let scale_y = determinant / first_axis_length;
        let orthogonality = matrix.a * matrix.c + matrix.b * matrix.d;
        if !first_axis_length.is_finite()
            || !scale_y.is_finite()
            || !(0.01..=32.0).contains(&first_axis_length)
            || !(0.01..=32.0).contains(&scale_y)
            || orthogonality.abs() > first_axis_length * scale_y * 1e-7
        {
            return Err(
                "transform contains skew, reflection, or scale outside 0.01..=32".to_owned(),
            );
        }
        (
            first_axis_length,
            scale_y,
            matrix.b.atan2(matrix.a).to_degrees(),
        )
    };
    if !scale_x.is_finite()
        || !scale_y.is_finite()
        || !((0.01..=32.0).contains(&scale_x) || (allow_zero_scale && scale_x == 0.0))
        || !((0.01..=32.0).contains(&scale_y) || (allow_zero_scale && scale_y == 0.0))
        || !rotation_deg.is_finite()
    {
        return Err("transform contains skew, reflection, or scale outside 0.01..=32".to_owned());
    }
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

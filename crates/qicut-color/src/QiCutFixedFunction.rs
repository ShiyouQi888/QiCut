//! OpenColorIO CTF/CLF fixed-function kernels shared by QiCut's importer and renderer.
//!
//! The formulas follow OpenFilm's MIT-licensed `packages/openfilm/src/color/fixed-function.mjs`
//! port of OpenColorIO 2.6. ACES Output Transform 2.0 is intentionally compiled separately from
//! these scalar operators because its display model requires per-transform gamut tables.

use crate::{
    QiCutAcesOutputTransform, QiCutGradingHueCurveStyle, qicut_compile_aces_output_20,
    qicut_hsy_to_rgb, qicut_rgb_to_hsy,
};

const QICUT_PQ_M1: f32 = (0.25 * 2610.0) / 4096.0;
const QICUT_PQ_M2: f32 = (128.0 * 2523.0) / 4096.0;
const QICUT_PQ_C2: f32 = (32.0 * 2413.0) / 4096.0;
const QICUT_PQ_C3: f32 = (32.0 * 2392.0) / 4096.0;
const QICUT_PQ_C1: f32 = (32.0 * 2392.0) / 4096.0 - (32.0 * 2413.0) / 4096.0 + 1.0;
const QICUT_WHITE_U: f64 = 0.197_83_f32 as f64;
const QICUT_WHITE_V: f64 = 0.468_319_99_f32 as f64;

fn qicut_f32_pow(base: f32, exponent: f32) -> f32 {
    f64::from(base).powf(f64::from(exponent)) as f32
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QiCutFixedFunctionKind {
    GamutComp13Forward,
    GamutComp13Reverse,
    Rec2100SurroundForward,
    Rec2100SurroundReverse,
    RgbToHsv,
    HsvToRgb,
    RgbToHsy(QiCutGradingHueCurveStyle),
    HsyToRgb(QiCutGradingHueCurveStyle),
    XyzToXyY,
    XyYToXyz,
    XyzToUvY,
    UvYToXyz,
    XyzToLuv,
    LuvToXyz,
    LinearToPq,
    PqToLinear,
    AcesOutputTransform20(bool),
}

#[derive(Clone, Debug)]
pub struct QiCutFixedFunctionTransform {
    kind: QiCutFixedFunctionKind,
    parameters: Vec<f32>,
    aces: Option<Box<QiCutAcesOutputTransform>>,
}

/// Compile a CTF/CLF FixedFunction style and enforce the same parameter bounds as OpenFilm.
pub fn qicut_compile_fixed_function(
    style: &str,
    parameters: &[f64],
) -> Result<QiCutFixedFunctionTransform, String> {
    let normalized = style.to_ascii_lowercase();
    let (canonical, kind, expected) = match normalized.as_str() {
        "gamutcomp13fwd" => (
            "GamutComp13Fwd",
            QiCutFixedFunctionKind::GamutComp13Forward,
            7,
        ),
        "gamutcomp13rev" => (
            "GamutComp13Rev",
            QiCutFixedFunctionKind::GamutComp13Reverse,
            7,
        ),
        "rec2100surroundfwd" | "surround" => (
            "Rec2100SurroundFwd",
            QiCutFixedFunctionKind::Rec2100SurroundForward,
            1,
        ),
        "rec2100surroundrev" => (
            "Rec2100SurroundRev",
            QiCutFixedFunctionKind::Rec2100SurroundReverse,
            1,
        ),
        "rgb_to_hsv" => ("RGB_TO_HSV", QiCutFixedFunctionKind::RgbToHsv, 0),
        "hsv_to_rgb" => ("HSV_TO_RGB", QiCutFixedFunctionKind::HsvToRgb, 0),
        "rgb_to_hsy_lin" => (
            "RGB_TO_HSY_LIN",
            QiCutFixedFunctionKind::RgbToHsy(QiCutGradingHueCurveStyle::Linear),
            0,
        ),
        "rgb_to_hsy_log" => (
            "RGB_TO_HSY_LOG",
            QiCutFixedFunctionKind::RgbToHsy(QiCutGradingHueCurveStyle::Log),
            0,
        ),
        "rgb_to_hsy_vid" => (
            "RGB_TO_HSY_VID",
            QiCutFixedFunctionKind::RgbToHsy(QiCutGradingHueCurveStyle::Video),
            0,
        ),
        "hsy_lin_to_rgb" => (
            "HSY_LIN_TO_RGB",
            QiCutFixedFunctionKind::HsyToRgb(QiCutGradingHueCurveStyle::Linear),
            0,
        ),
        "hsy_log_to_rgb" => (
            "HSY_LOG_TO_RGB",
            QiCutFixedFunctionKind::HsyToRgb(QiCutGradingHueCurveStyle::Log),
            0,
        ),
        "hsy_vid_to_rgb" => (
            "HSY_VID_TO_RGB",
            QiCutFixedFunctionKind::HsyToRgb(QiCutGradingHueCurveStyle::Video),
            0,
        ),
        "xyz_to_xyy" => ("XYZ_TO_xyY", QiCutFixedFunctionKind::XyzToXyY, 0),
        "xyy_to_xyz" => ("xyY_TO_XYZ", QiCutFixedFunctionKind::XyYToXyz, 0),
        "xyz_to_uvy" => ("XYZ_TO_uvY", QiCutFixedFunctionKind::XyzToUvY, 0),
        "uvy_to_xyz" => ("uvY_TO_XYZ", QiCutFixedFunctionKind::UvYToXyz, 0),
        "xyz_to_luv" => ("XYZ_TO_LUV", QiCutFixedFunctionKind::XyzToLuv, 0),
        "luv_to_xyz" => ("LUV_TO_XYZ", QiCutFixedFunctionKind::LuvToXyz, 0),
        "lin_to_pq" => ("Lin_TO_PQ", QiCutFixedFunctionKind::LinearToPq, 0),
        "pq_to_lin" => ("PQ_TO_Lin", QiCutFixedFunctionKind::PqToLinear, 0),
        "acesoutputtransform20fwd" => (
            "ACESOutputTransform20Fwd",
            QiCutFixedFunctionKind::AcesOutputTransform20(false),
            9,
        ),
        "acesoutputtransform20inv" => (
            "ACESOutputTransform20Inv",
            QiCutFixedFunctionKind::AcesOutputTransform20(true),
            9,
        ),
        _ => return Err(format!("FixedFunction style '{style}' is not supported")),
    };

    if parameters.len() != expected {
        return Err(format!(
            "The style '{canonical}' must have {expected} parameters but {} found",
            parameters.len()
        ));
    }
    if let QiCutFixedFunctionKind::AcesOutputTransform20(_) = kind
        && (!(1.0..=10_000.0).contains(&parameters[0]) || parameters[0].fract() != 0.0)
    {
        return Err(format!(
            "Parameter peak_luminance {} must be a whole number from 1 to 10000",
            parameters[0]
        ));
    }
    match kind {
        QiCutFixedFunctionKind::GamutComp13Forward | QiCutFixedFunctionKind::GamutComp13Reverse => {
            qicut_check_parameter_range(&parameters[..3], "lim", 1.001, 65_504.0)?;
            qicut_check_parameter_range(&parameters[3..6], "thr", 0.0, 0.9995)?;
            qicut_check_parameter_range(&parameters[6..], "power", 1.0, 65_504.0)?;
        }
        QiCutFixedFunctionKind::Rec2100SurroundForward
        | QiCutFixedFunctionKind::Rec2100SurroundReverse => {
            qicut_check_parameter_range(parameters, "gamma", 0.01, 100.0)?;
        }
        _ => {}
    }
    let mut values = Vec::with_capacity(parameters.len());
    for (index, value) in parameters.iter().copied().enumerate() {
        let rounded = value as f32;
        if !value.is_finite() || !rounded.is_finite() {
            return Err(format!(
                "FixedFunction parameter {} must be a finite 32-bit float",
                index + 1
            ));
        }
        values.push(rounded);
    }

    let aces = if let QiCutFixedFunctionKind::AcesOutputTransform20(inverse) = kind {
        let aces_parameters: [f64; 9] = parameters
            .try_into()
            .map_err(|_| "ACES Output Transform 2.0 takes exactly 9 parameters".to_owned())?;
        Some(Box::new(qicut_compile_aces_output_20(
            &aces_parameters,
            inverse,
        )?))
    } else {
        None
    };

    Ok(QiCutFixedFunctionTransform {
        kind,
        parameters: values,
        aces,
    })
}

fn qicut_check_parameter_range(
    values: &[f64],
    name: &str,
    minimum: f64,
    maximum: f64,
) -> Result<(), String> {
    for value in values {
        if *value < minimum || *value > maximum {
            return Err(format!(
                "FixedFunction parameter {name} {} is outside [{minimum}, {maximum}]",
                value
            ));
        }
    }
    Ok(())
}

impl QiCutFixedFunctionTransform {
    /// Apply the compiled three-channel transform in place.
    pub fn apply(&self, color: &mut [f64; 3]) {
        match self.kind {
            QiCutFixedFunctionKind::GamutComp13Forward => {
                qicut_gamut_comp13(color, &self.parameters, false)
            }
            QiCutFixedFunctionKind::GamutComp13Reverse => {
                qicut_gamut_comp13(color, &self.parameters, true)
            }
            QiCutFixedFunctionKind::Rec2100SurroundForward => {
                qicut_rec2100_surround(color, self.parameters[0], false)
            }
            QiCutFixedFunctionKind::Rec2100SurroundReverse => {
                qicut_rec2100_surround(color, self.parameters[0], true)
            }
            QiCutFixedFunctionKind::RgbToHsv => qicut_rgb_to_hsv(color),
            QiCutFixedFunctionKind::HsvToRgb => qicut_hsv_to_rgb(color),
            QiCutFixedFunctionKind::RgbToHsy(style) => qicut_rgb_to_hsy(color, style),
            QiCutFixedFunctionKind::HsyToRgb(style) => qicut_hsy_to_rgb(color, style),
            QiCutFixedFunctionKind::XyzToXyY => qicut_xyz_to_xyy(color),
            QiCutFixedFunctionKind::XyYToXyz => qicut_xyy_to_xyz(color),
            QiCutFixedFunctionKind::XyzToUvY => qicut_xyz_to_uvy(color),
            QiCutFixedFunctionKind::UvYToXyz => qicut_uvy_to_xyz(color),
            QiCutFixedFunctionKind::XyzToLuv => qicut_xyz_to_luv(color),
            QiCutFixedFunctionKind::LuvToXyz => qicut_luv_to_xyz(color),
            QiCutFixedFunctionKind::LinearToPq => qicut_linear_to_pq(color),
            QiCutFixedFunctionKind::PqToLinear => qicut_pq_to_linear(color),
            QiCutFixedFunctionKind::AcesOutputTransform20(_) => self
                .aces
                .as_ref()
                .expect("compiled ACES transform parameters")
                .apply(color),
        }
    }
}

fn qicut_gamut_comp13(color: &mut [f64; 3], parameters: &[f32], inverse: bool) {
    let limits = &parameters[..3];
    let thresholds = &parameters[3..6];
    let power = parameters[6];
    let inverse_power = 1.0_f32 / power;
    let mut scales = [0.0_f32; 3];
    for channel in 0..3 {
        let limit = limits[channel];
        let threshold = thresholds[channel];
        let distance = limit - threshold;
        let ratio = (1.0_f32 - threshold) / distance;
        let raised = qicut_f32_pow(ratio, -power) - 1.0_f32;
        scales[channel] = distance / qicut_f32_pow(raised, inverse_power);
    }

    let achromatic = color[0].max(color[1]).max(color[2]) as f32;
    for channel in 0..3 {
        if achromatic == 0.0 {
            color[channel] = 0.0;
            continue;
        }
        let value = color[channel] as f32;
        let distance = (achromatic - value) / achromatic.abs();
        let threshold = thresholds[channel];
        if distance < threshold {
            continue;
        }
        let scale = scales[channel];
        let transformed = if inverse {
            if distance >= threshold + scale {
                distance
            } else {
                let p = qicut_f32_pow((distance - threshold) / scale, power);
                threshold + scale * qicut_f32_pow(-p / (p - 1.0), inverse_power)
            }
        } else {
            let normalized = (distance - threshold) / scale;
            threshold
                + (scale * normalized)
                    / qicut_f32_pow(1.0_f32 + qicut_f32_pow(normalized, power), inverse_power)
        };
        color[channel] = f64::from(achromatic - transformed * achromatic.abs());
    }
}

fn qicut_rec2100_surround(color: &mut [f64; 3], gamma: f32, inverse: bool) {
    let gamma = f64::from(gamma);
    let minimum = if inverse {
        f64::from(qicut_f32_pow(1.0e-4_f32, gamma as f32))
    } else {
        f64::from(1.0e-4_f32)
    };
    let exponent = (if inverse { 1.0 / gamma } else { gamma }) - 1.0;
    let luminance = (0.2627 * color[0] + 0.678 * color[1] + 0.0593 * color[2])
        .abs()
        .max(minimum);
    let gain = luminance.powf(exponent);
    for channel in color {
        *channel *= gain;
    }
}

fn qicut_rgb_to_hsv(color: &mut [f64; 3]) {
    let [red, green, blue] = *color;
    let minimum = red.min(green).min(blue);
    let maximum = red.max(green).max(blue);
    let mut value = maximum;
    let mut saturation = 0.0;
    let mut hue = 0.0;
    if minimum != maximum {
        let delta = maximum - minimum;
        if maximum != 0.0 {
            saturation = delta / maximum;
        }
        if red == maximum {
            hue = (green - blue) / delta;
        } else if green == maximum {
            hue = 2.0 + (blue - red) / delta;
        } else {
            hue = 4.0 + (red - green) / delta;
        }
        if hue < 0.0 {
            hue += 6.0;
        }
        hue /= 6.0;
    }
    if minimum < 0.0 {
        value += minimum;
    }
    if -minimum > maximum {
        saturation = (maximum - minimum) / -minimum;
    }
    *color = [hue, saturation, value];
}

fn qicut_hsv_to_rgb(color: &mut [f64; 3]) {
    let hue = (color[0] - color[0].floor()) * 6.0;
    let saturation = color[1].clamp(0.0, 1.999_f32 as f64);
    let value = color[2];
    let red = ((hue - 3.0).abs() - 1.0).clamp(0.0, 1.0);
    let green = (2.0 - (hue - 2.0).abs()).clamp(0.0, 1.0);
    let blue = (2.0 - (hue - 4.0).abs()).clamp(0.0, 1.0);
    let mut minimum = value * (1.0 - saturation);
    let mut maximum = value;
    if saturation > 1.0 {
        minimum = (value * (1.0 - saturation)) / (2.0 - saturation);
        maximum = value - minimum;
    }
    if value < 0.0 {
        minimum = value / (2.0 - saturation);
        maximum = value - minimum;
    }
    let delta = maximum - minimum;
    *color = [
        red * delta + minimum,
        green * delta + minimum,
        blue * delta + minimum,
    ];
}

fn qicut_xyz_to_xyy(color: &mut [f64; 3]) {
    let [x, y, z] = *color;
    let sum = x + y + z;
    let divisor = if sum == 0.0 { 0.0 } else { 1.0 / sum };
    *color = [x * divisor, y * divisor, y];
}

fn qicut_xyy_to_xyz(color: &mut [f64; 3]) {
    let [x, y, luminance] = *color;
    let divisor = if y == 0.0 { 0.0 } else { 1.0 / y };
    *color = [
        luminance * x * divisor,
        luminance,
        luminance * (1.0 - x - y) * divisor,
    ];
}

fn qicut_xyz_to_uvy(color: &mut [f64; 3]) {
    let [x, y, z] = *color;
    let sum = x + 15.0 * y + 3.0 * z;
    let divisor = if sum == 0.0 { 0.0 } else { 1.0 / sum };
    *color = [4.0 * x * divisor, 9.0 * y * divisor, y];
}

fn qicut_uvy_to_xyz(color: &mut [f64; 3]) {
    let [u, v, luminance] = *color;
    let divisor = if v == 0.0 { 0.0 } else { 1.0 / v };
    *color = [
        (9.0 / 4.0) * luminance * u * divisor,
        luminance,
        (3.0 / 4.0) * luminance * (4.0 - u - 6.666_666_666_666_667 * v) * divisor,
    ];
}

fn qicut_xyz_to_luv(color: &mut [f64; 3]) {
    let [x, y, z] = *color;
    let sum = x + 15.0 * y + 3.0 * z;
    let divisor = if sum == 0.0 { 0.0 } else { 1.0 / sum };
    let u = 4.0 * x * divisor;
    let v = 9.0 * y * divisor;
    let lightness = if y <= 0.008_856_451_679 {
        9.032_962_962_962_96 * y
    } else {
        1.16 * f64::from(y as f32).powf(f64::from(1.0_f32 / 3.0_f32)) - 0.16
    };
    *color = [
        lightness,
        13.0 * lightness * (u - QICUT_WHITE_U),
        13.0 * lightness * (v - QICUT_WHITE_V),
    ];
}

fn qicut_luv_to_xyz(color: &mut [f64; 3]) {
    let [lightness, us, vs] = *color;
    let divisor = if lightness == 0.0 {
        0.0
    } else {
        0.076_923_076_923_076_93 / lightness
    };
    let u = us * divisor + QICUT_WHITE_U;
    let v = vs * divisor + QICUT_WHITE_V;
    let temporary = (lightness + 0.16) * 0.862_068_965_517_241_4;
    let y = if lightness <= 0.08 {
        0.110_705_645_987_945_39 * lightness
    } else {
        temporary * temporary * temporary
    };
    let divisor = if v == 0.0 { 0.0 } else { 0.25 / v };
    *color = [
        9.0 * y * u * divisor,
        y,
        y * (12.0 - 3.0 * u - 20.0 * v) * divisor,
    ];
}

fn qicut_linear_to_pq(color: &mut [f64; 3]) {
    for value in color {
        let input = *value as f32;
        let luminance = qicut_f32_pow(input.abs() * 0.01_f32, QICUT_PQ_M1);
        let numerator = QICUT_PQ_C1 + QICUT_PQ_C2 * luminance;
        let denominator = 1.0_f32 + QICUT_PQ_C3 * luminance;
        let output = qicut_f32_pow(numerator / denominator, QICUT_PQ_M2);
        *value = if input.is_sign_negative() {
            -f64::from(output)
        } else {
            f64::from(output)
        };
    }
}

fn qicut_pq_to_linear(color: &mut [f64; 3]) {
    let inverse_m1 = 1.0_f32 / QICUT_PQ_M1;
    let inverse_m2 = 1.0_f32 / QICUT_PQ_M2;
    for value in color {
        let input = *value as f32;
        let x = qicut_f32_pow(input.abs(), inverse_m2);
        let numerator = (x - QICUT_PQ_C1).max(0.0);
        let denominator = QICUT_PQ_C2 - QICUT_PQ_C3 * x;
        let nits = qicut_f32_pow(numerator / denominator, inverse_m1);
        *value = if input.is_sign_negative() {
            -100.0 * f64::from(nits)
        } else {
            100.0 * f64::from(nits)
        };
    }
}

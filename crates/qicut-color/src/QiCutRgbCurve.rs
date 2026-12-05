//! OpenFilm's RGB B-spline fitting shared by CTF/CLF transforms and QiCut curve LUTs.
//!
//! Adapted from OpenFilm's `packages/openfilm/src/color/bspline.mjs` and
//! `packages/openfilm/src/color/grading.mjs` (Copyright 2026 OpenFilm contributors, MIT).
//! See QiCut-THIRD-PARTY-NOTICES.md for the full notice.

const QICUT_RGB_CURVE_LUT_SIZE: usize = 4096;
pub const QICUT_GRADING_RGB_CURVE_MAX_CONTROL_POINTS: usize = 120;
const QICUT_RGB_CURVE_MAX_KNOTS: usize = 120;
const QICUT_RGB_CURVE_MAX_COEFFICIENTS: usize = 360;
const QICUT_RGB_CURVE_MAX_EFFECT_CONTROL_POINTS: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QiCutGradingRgbCurveStyle {
    Linear,
    Log,
    Video,
}

#[derive(Clone, Debug, PartialEq)]
pub struct QiCutRgbCurve {
    pub points: Vec<[f64; 2]>,
    pub slopes: Vec<f64>,
}

#[derive(Clone, Debug)]
struct QiCutRgbCurveFit {
    knots: Vec<f64>,
    a: Vec<f64>,
    b: Vec<f64>,
    c: Vec<f64>,
}

pub struct QiCutGradingRgbCurveTransform {
    style: QiCutGradingRgbCurveStyle,
    inverse: bool,
    bypass_linear_to_log: bool,
    master: Option<QiCutRgbCurveFit>,
    red: Option<QiCutRgbCurveFit>,
    green: Option<QiCutRgbCurveFit>,
    blue: Option<QiCutRgbCurveFit>,
}

/// Evaluate an OpenColorIO RGB grading spline at normalized input positions.
///
/// The desktop curve inspector uses this same fitter as rendering so its graph
/// shows the curve that will be applied, rather than connecting control points
/// with straight lines.
pub fn qicut_sample_grading_rgb_curve_samples(
    curve: &QiCutRgbCurve,
    inputs: &[f64],
) -> Result<Vec<f64>, String> {
    if inputs.iter().any(|input| !input.is_finite()) {
        return Err("GradingRGBCurve sample positions must be finite".to_owned());
    }
    let fit = qicut_fit_rgb_curve(curve)?;
    Ok(inputs
        .iter()
        .map(|input| qicut_eval_rgb_curve(fit.as_ref(), *input))
        .collect())
}

pub fn qicut_rgb_curves_cube(
    master: &[[f64; 2]],
    red: &[[f64; 2]],
    green: &[[f64; 2]],
    blue: &[[f64; 2]],
) -> Result<String, String> {
    let total_points = [master, red, green, blue]
        .iter()
        .map(|curve| curve.len())
        .sum::<usize>();
    if total_points > QICUT_RGB_CURVE_MAX_EFFECT_CONTROL_POINTS {
        return Err("RGB curves exceed the supported control-point limit".to_owned());
    }
    let curve = |points: &[[f64; 2]]| QiCutRgbCurve {
        points: points.to_vec(),
        slopes: vec![0.0; points.len()],
    };
    let master_fit = qicut_fit_rgb_curve(&curve(master))?;
    let red_fit = qicut_fit_rgb_curve(&curve(red))?;
    let green_fit = qicut_fit_rgb_curve(&curve(green))?;
    let blue_fit = qicut_fit_rgb_curve(&curve(blue))?;
    let mut cube = String::with_capacity(QICUT_RGB_CURVE_LUT_SIZE * 56);
    cube.push_str(
        "TITLE \"QiCut RGB Curves\"\nLUT_1D_SIZE 4096\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n",
    );
    for index in 0..QICUT_RGB_CURVE_LUT_SIZE {
        let input = index as f64 / (QICUT_RGB_CURVE_LUT_SIZE - 1) as f64;
        let master_value = qicut_eval_rgb_curve(master_fit.as_ref(), input);
        let output_red = qicut_eval_rgb_curve(red_fit.as_ref(), master_value).clamp(0.0, 1.0);
        let output_green = qicut_eval_rgb_curve(green_fit.as_ref(), master_value).clamp(0.0, 1.0);
        let output_blue = qicut_eval_rgb_curve(blue_fit.as_ref(), master_value).clamp(0.0, 1.0);
        cube.push_str(&format!(
            "{output_red:.9} {output_green:.9} {output_blue:.9}\n"
        ));
    }
    Ok(cube)
}

fn qicut_f32(value: f64) -> f64 {
    f64::from(value as f32)
}

pub fn qicut_compile_grading_rgb_curve(
    style: QiCutGradingRgbCurveStyle,
    inverse: bool,
    bypass_linear_to_log: bool,
    master: &QiCutRgbCurve,
    red: &QiCutRgbCurve,
    green: &QiCutRgbCurve,
    blue: &QiCutRgbCurve,
) -> Result<QiCutGradingRgbCurveTransform, String> {
    let total_control_points = [master, red, green, blue]
        .iter()
        .map(|curve| curve.points.len())
        .sum::<usize>();
    if total_control_points > QICUT_GRADING_RGB_CURVE_MAX_CONTROL_POINTS {
        return Err(format!(
            "GradingRGBCurve exceeds the {} control-point limit",
            QICUT_GRADING_RGB_CURVE_MAX_CONTROL_POINTS
        ));
    }
    let master = qicut_fit_rgb_curve(master)?;
    let red = qicut_fit_rgb_curve(red)?;
    let green = qicut_fit_rgb_curve(green)?;
    let blue = qicut_fit_rgb_curve(blue)?;
    let fitted = [master.as_ref(), red.as_ref(), green.as_ref(), blue.as_ref()];
    let knot_count = fitted
        .iter()
        .filter_map(|fit| *fit)
        .map(|fit| fit.knots.len())
        .sum::<usize>();
    let coefficient_count = fitted
        .iter()
        .filter_map(|fit| *fit)
        .map(|fit| fit.a.len() * 3)
        .sum::<usize>();
    if knot_count > QICUT_RGB_CURVE_MAX_KNOTS
        || coefficient_count > QICUT_RGB_CURVE_MAX_COEFFICIENTS
    {
        return Err("GradingRGBCurve exceeds the supported spline complexity limit".to_owned());
    }
    Ok(QiCutGradingRgbCurveTransform {
        style,
        inverse,
        bypass_linear_to_log,
        master,
        red,
        green,
        blue,
    })
}

impl QiCutGradingRgbCurveTransform {
    pub fn apply(&self, color: &mut [f64; 3]) {
        let linear = self.style == QiCutGradingRgbCurveStyle::Linear && !self.bypass_linear_to_log;
        if linear {
            for value in color.iter_mut() {
                *value = super::qicut_linear_to_log(*value);
            }
        }
        let channels = [&self.red, &self.green, &self.blue];
        for (index, value) in color.iter_mut().enumerate() {
            *value = if self.inverse {
                let master_value = qicut_eval_rgb_curve_reverse(self.master.as_ref(), *value);
                qicut_eval_rgb_curve_reverse(channels[index].as_ref(), master_value)
            } else {
                let own_value = qicut_eval_rgb_curve(channels[index].as_ref(), *value);
                qicut_eval_rgb_curve(self.master.as_ref(), own_value)
            };
        }
        if linear {
            for value in color.iter_mut() {
                *value = super::qicut_log_to_linear(*value);
            }
        }
    }
}

fn qicut_fit_rgb_curve(curve: &QiCutRgbCurve) -> Result<Option<QiCutRgbCurveFit>, String> {
    let points = &curve.points;
    if points.len() < 2 {
        return Err("GradingRGBCurve needs at least two control points".to_owned());
    }
    if curve.slopes.len() != points.len() {
        return Err("GradingRGBCurve slopes must match its control points".to_owned());
    }
    if points
        .iter()
        .flatten()
        .chain(curve.slopes.iter())
        .any(|value| !value.is_finite())
    {
        return Err("GradingRGBCurve control points and slopes must be finite".to_owned());
    }
    for index in 1..points.len() {
        if points[index][0] < points[index - 1][0] {
            return Err("GradingRGBCurve x coordinates must be nondecreasing".to_owned());
        }
        if points[index][0] <= points[index - 1][0] {
            return Err(
                "GradingRGBCurve x coordinates must be distinct for spline fitting".to_owned(),
            );
        }
        if points[index][1] < points[index - 1][1] {
            return Err("GradingRGBCurve y coordinates must be nondecreasing".to_owned());
        }
    }
    if curve.slopes.iter().all(|slope| *slope == 0.0) && points.iter().all(|[x, y]| x == y) {
        return Ok(None);
    }

    let mut slopes = if curve.slopes.iter().any(|slope| *slope != 0.0) {
        curve.slopes.clone()
    } else {
        qicut_estimate_rgb_slopes(points)
    };
    let mut fit = qicut_fit_rgb_spline(points, &slopes);
    if qicut_adjust_rgb_slopes(points, &mut slopes, &fit.knots) {
        fit = qicut_fit_rgb_spline(points, &slopes);
    }
    if fit
        .knots
        .iter()
        .chain(fit.a.iter())
        .chain(fit.b.iter())
        .chain(fit.c.iter())
        .any(|value| !value.is_finite())
    {
        return Err("GradingRGBCurve produced non-finite spline coefficients".to_owned());
    }
    Ok(Some(fit))
}

fn qicut_estimate_rgb_slopes(points: &[[f64; 2]]) -> Vec<f64> {
    let count = points.len();
    let mut secant_slopes = Vec::with_capacity(count - 1);
    let mut secant_lengths = Vec::with_capacity(count - 1);
    for pair in points.windows(2) {
        let dx = qicut_f32(pair[1][0] - pair[0][0]);
        let dy = qicut_f32(pair[1][1] - pair[0][1]);
        secant_slopes.push(qicut_f32(dy / dx));
        secant_lengths.push(qicut_f32(qicut_f32(dx * dx + dy * dy).sqrt()));
    }
    if count == 2 {
        return vec![secant_slopes[0]; 2];
    }

    let mut index = 0;
    loop {
        let mut last = index;
        let mut total_length = secant_lengths[index];
        while last < count - 2
            && (secant_slopes[last + 1] - secant_slopes[last]).abs() < qicut_f32(1e-6)
        {
            total_length = qicut_f32(total_length + secant_lengths[last + 1]);
            last += 1;
        }
        for length in &mut secant_lengths[index..=last] {
            *length = total_length;
        }
        if last >= count - 3 {
            break;
        }
        index = last + 1;
    }

    let mut slopes = Vec::with_capacity(count);
    slopes.push(0.0);
    for index in 1..count - 1 {
        let numerator = qicut_f32(
            qicut_f32(secant_lengths[index] * secant_slopes[index])
                + qicut_f32(secant_lengths[index - 1] * secant_slopes[index - 1]),
        );
        slopes.push(qicut_f32(
            numerator / qicut_f32(secant_lengths[index] + secant_lengths[index - 1]),
        ));
    }
    let last = count - 2;
    slopes.push(
        qicut_f32(0.5 * qicut_f32(3.0 * secant_slopes[last] - slopes[count - 2]))
            .max(qicut_f32(0.01)),
    );
    slopes[0] = qicut_f32(0.5 * qicut_f32(3.0 * secant_slopes[0] - slopes[1])).max(qicut_f32(0.01));
    slopes
}

fn qicut_fit_rgb_spline(points: &[[f64; 2]], slopes: &[f64]) -> QiCutRgbCurveFit {
    let mut fit = QiCutRgbCurveFit {
        knots: vec![points[0][0]],
        a: Vec::new(),
        b: Vec::new(),
        c: Vec::new(),
    };
    for index in 0..points.len() - 1 {
        let [x0, y0] = points[index];
        let [x1, y1] = points[index + 1];
        let dx = qicut_f32(x1 - x0);
        let secant = qicut_f32(qicut_f32(y1 - y0) / dx);
        if (qicut_f32(slopes[index] + slopes[index + 1]) - qicut_f32(2.0 * secant)).abs()
            < qicut_f32(1e-6)
        {
            fit.c.push(y0);
            fit.b.push(slopes[index]);
            fit.a.push(qicut_f32(
                0.5 * qicut_f32(slopes[index + 1] - slopes[index]) / dx,
            ));
        } else {
            let aa = qicut_f32(slopes[index] - secant);
            let bb = qicut_f32(slopes[index + 1] - secant);
            let slope_delta = qicut_f32(slopes[index + 1] - slopes[index]);
            let ksi = if qicut_f32(aa * bb) >= 0.0 {
                qicut_f32(qicut_f32(x0 + x1) * 0.5)
            } else if aa.abs() > bb.abs() {
                qicut_f32(x1 + qicut_f32(qicut_f32(aa * dx) / slope_delta))
            } else {
                qicut_f32(x0 + qicut_f32(qicut_f32(bb * dx) / slope_delta))
            };
            let s_bar = qicut_f32(
                qicut_f32(2.0 * secant - slopes[index + 1])
                    + qicut_f32(qicut_f32(slope_delta * qicut_f32(ksi - x0)) / dx),
            );
            let eta = qicut_f32(qicut_f32(s_bar - slopes[index]) / qicut_f32(ksi - x0));
            let left_dx = qicut_f32(ksi - x0);
            fit.c.push(y0);
            fit.b.push(slopes[index]);
            fit.a.push(qicut_f32(0.5 * eta));
            fit.c.push(qicut_f32(
                y0 + qicut_f32(slopes[index] * left_dx)
                    + qicut_f32(qicut_f32(0.5 * eta) * qicut_f32(left_dx * left_dx)),
            ));
            fit.b.push(s_bar);
            fit.a.push(qicut_f32(
                0.5 * qicut_f32(slopes[index + 1] - s_bar) / qicut_f32(x1 - ksi),
            ));
            fit.knots.push(ksi);
        }
        fit.knots.push(x1);
    }
    fit
}

fn qicut_adjust_rgb_slopes(points: &[[f64; 2]], slopes: &mut [f64], knots: &[f64]) -> bool {
    let mut adjusted = false;
    let mut point_index = 0;
    for knot in knots {
        if points[point_index][0] == *knot {
            continue;
        }
        let [x0, y0] = points[point_index];
        let [x1, y1] = points[point_index + 1];
        let s_bar = qicut_f32(
            (qicut_f32(
                qicut_f32(2.0 * qicut_f32(y1 - y0))
                    - qicut_f32(qicut_f32(*knot - x0) * slopes[point_index]),
            ) - qicut_f32(qicut_f32(x1 - *knot) * slopes[point_index + 1]))
                / qicut_f32(x1 - x0),
        );
        if s_bar < 0.0 {
            adjusted = true;
            let secant = qicut_f32(qicut_f32(y1 - y0) / qicut_f32(x1 - x0));
            let blend = qicut_f32(
                qicut_f32(
                    qicut_f32(*knot - x0) * slopes[point_index]
                        + qicut_f32(x1 - *knot) * slopes[point_index + 1],
                ) / qicut_f32(x1 - x0),
            );
            let aim = qicut_f32(0.005 * qicut_f32(slopes[point_index] + slopes[point_index + 1]))
                .min(secant);
            let adjust = qicut_f32(qicut_f32(2.0 * secant - aim) / blend);
            slopes[point_index] = qicut_f32(slopes[point_index] * adjust);
            slopes[point_index + 1] = qicut_f32(slopes[point_index + 1] * adjust);
        }
        point_index += 1;
    }
    adjusted
}

fn qicut_eval_rgb_curve(fit: Option<&QiCutRgbCurveFit>, x: f64) -> f64 {
    let Some(fit) = fit else {
        return x;
    };
    let last = fit.knots.len() - 1;
    let count = fit.a.len();
    if x <= fit.knots[0] {
        return (x - fit.knots[0]) * fit.b[0] + fit.c[0];
    }
    if x >= fit.knots[last] {
        let segment_width = fit.knots[last] - fit.knots[last - 1];
        let slope = 2.0 * fit.a[count - 1] * segment_width + fit.b[count - 1];
        let value = (fit.a[count - 1] * segment_width + fit.b[count - 1]) * segment_width
            + fit.c[count - 1];
        return (x - fit.knots[last]) * slope + value;
    }
    let mut index = 0;
    while index < last - 1 && x >= fit.knots[index + 1] {
        index += 1;
    }
    let offset = x - fit.knots[index];
    (fit.a[index] * offset + fit.b[index]) * offset + fit.c[index]
}

fn qicut_eval_rgb_curve_reverse(fit: Option<&QiCutRgbCurveFit>, y: f64) -> f64 {
    let Some(fit) = fit else {
        return y;
    };
    let last = fit.knots.len() - 1;
    let count = fit.a.len();
    let end_offset = fit.knots[last] - fit.knots[last - 1];
    let end_y = (fit.a[count - 1] * end_offset + fit.b[count - 1]) * end_offset + fit.c[count - 1];
    if y <= fit.c[0] {
        return if fit.b[0].abs() < 1e-5 {
            fit.knots[0]
        } else {
            (y - fit.c[0]) / fit.b[0] + fit.knots[0]
        };
    }
    if y >= end_y {
        let slope = 2.0 * fit.a[count - 1] * end_offset + fit.b[count - 1];
        return if slope.abs() < 1e-5 {
            fit.knots[last]
        } else {
            (y - end_y) / slope + fit.knots[last]
        };
    }
    let mut index = 0;
    while index < last - 1 && y >= fit.c[index + 1] {
        index += 1;
    }
    let c0 = fit.c[index] - y;
    let discriminant = (fit.b[index] * fit.b[index] - 4.0 * fit.a[index] * c0).sqrt();
    let denominator = discriminant + fit.b[index];
    if denominator.abs() < 1e-5 {
        return if fit.b[index].abs() < 1e-5 {
            fit.knots[index]
        } else {
            fit.knots[index] - c0 / fit.b[index]
        };
    }
    fit.knots[index] + (-2.0 * c0) / denominator
}

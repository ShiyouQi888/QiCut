//! OpenFilm's OpenColorIO hue grading in QiCut's shared SDR preview/export graph.
//!
//! The spline fitting and HSY conversion follow OpenFilm's MIT-licensed ports of OpenColorIO 2.6:
//! `packages/openfilm/src/color/bspline.mjs`, `fixed-function.mjs`, and `grading.mjs`.

use qicut_project::QiCutHueCurves;

const QICUT_HUE_LUT_EDGE: usize = 33;

#[derive(Clone, Copy)]
enum QiCutHueSplineKind {
    Diagonal,
    HueHue,
    PeriodicOne,
    PeriodicZero,
    HorizontalOne,
}

#[derive(Clone, Debug)]
struct QiCutHueCurveFit {
    knots: Vec<f64>,
    a: Vec<f64>,
    b: Vec<f64>,
    c: Vec<f64>,
}

#[derive(Default)]
struct QiCutHueCurveFits {
    hue_hue: Option<QiCutHueCurveFit>,
    hue_sat: Option<QiCutHueCurveFit>,
    hue_lum: Option<QiCutHueCurveFit>,
    lum_sat: Option<QiCutHueCurveFit>,
    sat_sat: Option<QiCutHueCurveFit>,
    lum_lum: Option<QiCutHueCurveFit>,
    sat_lum: Option<QiCutHueCurveFit>,
    hue_fx: Option<QiCutHueCurveFit>,
}

pub(crate) fn qicut_hue_curves_cube(curves: &QiCutHueCurves) -> String {
    let fits = QiCutHueCurveFits {
        hue_hue: qicut_fit_hue_curve(&curves.hue_hue, QiCutHueSplineKind::HueHue),
        hue_sat: qicut_fit_hue_curve(&curves.hue_sat, QiCutHueSplineKind::PeriodicOne),
        hue_lum: qicut_fit_hue_curve(&curves.hue_lum, QiCutHueSplineKind::PeriodicOne),
        lum_sat: qicut_fit_hue_curve(&curves.lum_sat, QiCutHueSplineKind::HorizontalOne),
        sat_sat: qicut_fit_hue_curve(&curves.sat_sat, QiCutHueSplineKind::Diagonal),
        lum_lum: qicut_fit_hue_curve(&curves.lum_lum, QiCutHueSplineKind::Diagonal),
        sat_lum: qicut_fit_hue_curve(&curves.sat_lum, QiCutHueSplineKind::HorizontalOne),
        hue_fx: qicut_fit_hue_curve(&curves.hue_fx, QiCutHueSplineKind::PeriodicZero),
    };
    let mut cube = String::with_capacity(QICUT_HUE_LUT_EDGE.pow(3) * 52);
    cube.push_str(
        "TITLE \"QiCut OpenFilm Hue Curves\"\nLUT_3D_SIZE 33\nDOMAIN_MIN 0 0 0\nDOMAIN_MAX 1 1 1\n",
    );
    for blue_index in 0..QICUT_HUE_LUT_EDGE {
        for green_index in 0..QICUT_HUE_LUT_EDGE {
            for red_index in 0..QICUT_HUE_LUT_EDGE {
                let red = red_index as f64 / (QICUT_HUE_LUT_EDGE - 1) as f64;
                let green = green_index as f64 / (QICUT_HUE_LUT_EDGE - 1) as f64;
                let blue = blue_index as f64 / (QICUT_HUE_LUT_EDGE - 1) as f64;
                let (red, green, blue) = qicut_grade_srgb(red, green, blue, &fits);
                cube.push_str(&format!("{red:.9} {green:.9} {blue:.9}\n"));
            }
        }
    }
    cube
}

fn qicut_fit_hue_curve(points: &[[f64; 2]], kind: QiCutHueSplineKind) -> Option<QiCutHueCurveFit> {
    if qicut_hue_curve_is_identity(points, kind) {
        return None;
    }
    let periodic = matches!(
        kind,
        QiCutHueSplineKind::PeriodicOne
            | QiCutHueSplineKind::PeriodicZero
            | QiCutHueSplineKind::HueHue
    );
    let horizontal = !matches!(
        kind,
        QiCutHueSplineKind::Diagonal | QiCutHueSplineKind::HueHue
    );
    let fitted_points = qicut_prepare_hue_points(points, periodic, horizontal);
    let slopes = qicut_estimate_hue_slopes(
        &fitted_points,
        periodic,
        horizontal || matches!(kind, QiCutHueSplineKind::HueHue),
    );
    Some(qicut_fit_hue_spline(&fitted_points, &slopes))
}

fn qicut_hue_curve_is_identity(points: &[[f64; 2]], kind: QiCutHueSplineKind) -> bool {
    points.iter().all(|[x, y]| match kind {
        QiCutHueSplineKind::Diagonal | QiCutHueSplineKind::HueHue => x == y,
        QiCutHueSplineKind::PeriodicZero => *y == 0.0,
        _ => *y == 1.0,
    })
}

fn qicut_prepare_hue_points(
    points: &[[f64; 2]],
    periodic: bool,
    horizontal: bool,
) -> Vec<[f64; 2]> {
    let mut output = points
        .iter()
        .map(|[x, y]| {
            if periodic && *x < 0.0 {
                [
                    qicut_f32(*x + 1.0),
                    if horizontal { *y } else { qicut_f32(*y + 1.0) },
                ]
            } else if periodic && *x >= 1.0 {
                [
                    qicut_f32(*x - 1.0),
                    if horizontal { *y } else { qicut_f32(*y - 1.0) },
                ]
            } else {
                [*x, *y]
            }
        })
        .collect::<Vec<_>>();
    output.sort_by(|left, right| left[0].total_cmp(&right[0]));
    let tolerance = qicut_f32(2e-3);
    let span = qicut_f32(output[output.len() - 1][0] - output[0][0]);
    for index in 1..output.len() {
        if qicut_f32(output[index][0] - output[index - 1][0]) < qicut_f32(span * tolerance) {
            output[index][0] = qicut_f32(output[index - 1][0] + qicut_f32(span * tolerance));
        }
    }
    if !horizontal {
        let span = qicut_f32(output[output.len() - 1][1] - output[0][1]);
        for index in 1..output.len() {
            if qicut_f32(output[index][1] - output[index - 1][1]) < qicut_f32(span * tolerance) {
                output[index][1] = qicut_f32(output[index - 1][1] + qicut_f32(span * tolerance));
            }
        }
    }
    if periodic {
        let last = output[output.len() - 1];
        output.insert(
            0,
            [
                qicut_f32(last[0] - 1.0),
                if horizontal {
                    last[1]
                } else {
                    qicut_f32(last[1] - 1.0)
                },
            ],
        );
        let first = output[1];
        output.push([
            qicut_f32(first[0] + 1.0),
            if horizontal {
                first[1]
            } else {
                qicut_f32(first[1] + 1.0)
            },
        ]);
    }
    output
}

fn qicut_estimate_hue_slopes(points: &[[f64; 2]], periodic: bool, horizontal: bool) -> Vec<f64> {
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

    let mut slopes = vec![0.0];
    if horizontal {
        for index in 1..count - 1 {
            let denominator = qicut_f32(secant_slopes[index] + secant_slopes[index - 1]);
            let denominator = if denominator.abs() < qicut_f32(1e-3) {
                if denominator < 0.0 {
                    qicut_f32(-1e-3)
                } else {
                    qicut_f32(1e-3)
                }
            } else {
                denominator
            };
            let mut slope = qicut_f32(
                qicut_f32(2.0 * secant_slopes[index]) * secant_slopes[index - 1] / denominator,
            );
            if qicut_f32(secant_slopes[index] * secant_slopes[index - 1]) <= 0.0 {
                slope = 0.0;
            }
            slopes.push(slope);
        }
        let last = count - 2;
        slopes.push(qicut_f32(
            0.5 * qicut_f32(3.0 * secant_slopes[last] - slopes[count - 2]),
        ));
        slopes[0] = qicut_f32(0.5 * qicut_f32(3.0 * secant_slopes[0] - slopes[1]));
    } else {
        let mut index = 0;
        loop {
            let mut last = index;
            let mut total_length = secant_lengths[index];
            while last < count - 2
                && qicut_f32(secant_slopes[last + 1] - secant_slopes[last]).abs() < qicut_f32(1e-6)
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
        slopes[0] =
            qicut_f32(0.5 * qicut_f32(3.0 * secant_slopes[0] - slopes[1])).max(qicut_f32(0.01));
    }

    for index in 0..count - 1 {
        let mut weight = qicut_f32(0.2);
        if slopes[index].abs() > slopes[index + 1].abs() {
            weight = qicut_f32(1.0 - weight);
        }
        let near_minimum = qicut_f32(
            slopes[index] + qicut_f32(weight * qicut_f32(slopes[index + 1] - slopes[index])),
        );
        let mut scale = 1.0;
        if near_minimum != 0.0 {
            scale =
                qicut_f32(qicut_f32(qicut_f32(0.75 * 2.0) * secant_slopes[index]) / near_minimum);
        }
        if scale < 1.0 {
            slopes[index] = qicut_f32(scale * slopes[index]);
            slopes[index + 1] = qicut_f32(scale * slopes[index + 1]);
        }
    }
    if periodic {
        slopes[0] = slopes[count - 2];
        slopes[count - 1] = slopes[1];
    }
    slopes
}

fn qicut_calc_hue_middle_knot(index: usize, points: &[[f64; 2]], slopes: &[f64]) -> f64 {
    let [x0, y0] = points[index];
    let [x1, y1] = points[index + 1];
    let k = qicut_f32(0.2);
    let dx = qicut_f32(x1 - x0);
    let mut secant = qicut_f32(qicut_f32(y1 - y0) / dx);
    let mut m0 = slopes[index];
    let mut m1 = slopes[index + 1];
    if secant < 0.0 {
        m0 = -slopes[index];
        m1 = -slopes[index + 1];
        secant = -secant;
    }
    let midpoint = qicut_f32(x0 + qicut_f32(0.5 * dx));
    let left_bound = qicut_f32(x0 + qicut_f32(dx * k));
    let right_bound = qicut_f32(x1 - qicut_f32(dx * k));
    let mut top_bound = left_bound;
    let mut bottom_bound = right_bound;
    let mut minimum_slope = m0;
    let mut maximum_slope = m1;
    if m0 > m1 {
        maximum_slope = m0;
        minimum_slope = m1;
        top_bound = right_bound;
        bottom_bound = left_bound;
    }
    let slope_delta = qicut_f32(maximum_slope - minimum_slope);
    let b = qicut_f32(1.0 - qicut_f32(0.5 * k));
    let high_bound = qicut_f32(minimum_slope + qicut_f32(b * slope_delta));
    let low_bound = qicut_f32(minimum_slope + qicut_f32(qicut_f32(1.0 - b) * slope_delta));
    let high_slope = qicut_f32(maximum_slope * 4.0);
    let near_high_slope = qicut_f32(maximum_slope * qicut_f32(1.1));
    let relative_difference = qicut_f32(slope_delta / maximum_slope.max(qicut_f32(0.01)));
    let alpha = qicut_clamp(
        qicut_f32(relative_difference - qicut_f32(0.05)) / qicut_f32(0.75 - 0.05),
        0.0,
        1.0,
    );
    top_bound = qicut_f32(midpoint + qicut_f32(alpha * qicut_f32(top_bound - midpoint)));
    bottom_bound = qicut_f32(midpoint + qicut_f32(alpha * qicut_f32(bottom_bound - midpoint)));
    if secant >= high_slope {
        return midpoint;
    }
    if secant > near_high_slope {
        return qicut_f32(
            top_bound
                + qicut_f32(
                    qicut_f32(
                        qicut_f32(secant - near_high_slope)
                            / qicut_f32(high_slope - near_high_slope),
                    ) * qicut_f32(midpoint - top_bound),
                ),
        );
    }
    if secant >= high_bound {
        return top_bound;
    }
    if secant > low_bound && high_bound != low_bound {
        return qicut_f32(
            bottom_bound
                + qicut_f32(
                    qicut_f32(qicut_f32(secant - low_bound) / qicut_f32(high_bound - low_bound))
                        * qicut_f32(top_bound - bottom_bound),
                ),
        );
    }
    bottom_bound
}

fn qicut_fit_hue_spline(points: &[[f64; 2]], slopes: &[f64]) -> QiCutHueCurveFit {
    let mut fit = QiCutHueCurveFit {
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
        if qicut_f32(qicut_f32(slopes[index] + slopes[index + 1]) - qicut_f32(2.0 * secant)).abs()
            <= qicut_f32(1e-5)
        {
            fit.c.push(y0);
            fit.b.push(slopes[index]);
            fit.a.push(qicut_f32(
                qicut_f32(0.5 * qicut_f32(slopes[index + 1] - slopes[index])) / dx,
            ));
        } else {
            let middle = qicut_calc_hue_middle_knot(index, points, slopes);
            let m_bar = qicut_f32(
                qicut_f32(qicut_f32(2.0 * secant) - slopes[index + 1])
                    + qicut_f32(
                        qicut_f32(
                            qicut_f32(slopes[index + 1] - slopes[index]) * qicut_f32(middle - x0),
                        ) / qicut_f32(x1 - x0),
                    ),
            );
            let eta = qicut_f32(qicut_f32(m_bar - slopes[index]) / qicut_f32(middle - x0));
            let left_dx = qicut_f32(middle - x0);
            fit.c.push(y0);
            fit.b.push(slopes[index]);
            fit.a.push(qicut_f32(0.5 * eta));
            fit.c.push(qicut_f32(
                qicut_f32(y0 + qicut_f32(slopes[index] * left_dx))
                    + qicut_f32(qicut_f32(qicut_f32(0.5 * eta) * left_dx) * left_dx),
            ));
            fit.b.push(m_bar);
            fit.a.push(qicut_f32(
                qicut_f32(0.5 * qicut_f32(slopes[index + 1] - m_bar)) / qicut_f32(x1 - middle),
            ));
            fit.knots.push(middle);
        }
        fit.knots.push(x1);
    }
    fit
}

fn qicut_eval_hue_curve(fit: Option<&QiCutHueCurveFit>, input: f64, identity: f64) -> f64 {
    let Some(fit) = fit else {
        return identity;
    };
    let last = fit.knots.len() - 1;
    let count = fit.a.len();
    if input <= fit.knots[0] {
        return (input - fit.knots[0]) * fit.b[0] + fit.c[0];
    }
    if input >= fit.knots[last] {
        let width = fit.knots[last] - fit.knots[last - 1];
        let slope = 2.0 * fit.a[count - 1] * width + fit.b[count - 1];
        let value = (fit.a[count - 1] * width + fit.b[count - 1]) * width + fit.c[count - 1];
        return (input - fit.knots[last]) * slope + value;
    }
    let mut index = 0;
    while index < last - 1 && input >= fit.knots[index + 1] {
        index += 1;
    }
    let offset = input - fit.knots[index];
    (fit.a[index] * offset + fit.b[index]) * offset + fit.c[index]
}

fn qicut_grade_srgb(red: f64, green: f64, blue: f64, fits: &QiCutHueCurveFits) -> (f64, f64, f64) {
    let mut values = [
        qicut_srgb_to_acescct(red),
        qicut_srgb_to_acescct(green),
        qicut_srgb_to_acescct(blue),
    ];
    qicut_rgb_to_hsy(&mut values);
    let hue_saturation_gain = qicut_eval_hue_curve(fits.hue_sat.as_ref(), values[0], 1.0).max(0.0);
    let hue_luminance = qicut_eval_hue_curve(fits.hue_lum.as_ref(), values[0], 1.0).max(0.0);
    values[0] = qicut_eval_hue_curve(fits.hue_hue.as_ref(), values[0], values[0]);
    values[1] = qicut_eval_hue_curve(fits.sat_sat.as_ref(), values[1], values[1]).max(0.0);
    let luminance_saturation_gain =
        qicut_eval_hue_curve(fits.lum_sat.as_ref(), values[2], 1.0).max(0.0);
    values[1] *= luminance_saturation_gain * hue_saturation_gain;
    let saturation_luminance_gain =
        qicut_eval_hue_curve(fits.sat_lum.as_ref(), values[1], 1.0).max(0.0);
    values[2] = qicut_eval_hue_curve(fits.lum_lum.as_ref(), values[2], values[2]);
    let hue_luminance = 1.0 - (1.0 - hue_luminance) * values[1].min(1.0);
    values[2] += (hue_luminance + saturation_luminance_gain - 2.0) * 0.1;
    values[0] -= values[0].floor();
    values[0] += qicut_eval_hue_curve(fits.hue_fx.as_ref(), values[0], 0.0);
    qicut_hsy_to_rgb(&mut values);
    (
        qicut_acescct_to_srgb(values[0]),
        qicut_acescct_to_srgb(values[1]),
        qicut_acescct_to_srgb(values[2]),
    )
}

fn qicut_rgb_to_hsy(values: &mut [f64; 3]) {
    let [red, green, blue] = *values;
    let minimum = red.min(green).min(blue);
    let maximum = red.max(green).max(blue);
    let luminance = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    let distance = (red - luminance).abs() + (green - luminance).abs() + (blue - luminance).abs();
    let saturation = distance * 4.0;
    let mut hue = 0.0;
    if minimum != maximum {
        let delta = maximum - minimum;
        let sector = if red == maximum {
            1.0 + (green - blue) / delta
        } else if green == maximum {
            3.0 + (blue - red) / delta
        } else {
            5.0 + (red - green) / delta
        };
        hue = sector / 6.0;
    }
    *values = [hue, saturation, luminance];
}

fn qicut_hsy_to_rgb(values: &mut [f64; 3]) {
    let mut hue = values[0] - 1.0 / 6.0;
    let saturation = values[1];
    let luminance = values[2];
    if luminance < 0.0 {
        hue += 0.5;
    }
    hue = (hue - hue.floor()) * 6.0;
    let mut red = qicut_clamp((hue - 3.0).abs() - 1.0, 0.0, 1.0);
    let mut green = qicut_clamp(2.0 - (hue - 2.0).abs(), 0.0, 1.0);
    let mut blue = qicut_clamp(2.0 - (hue - 4.0).abs(), 0.0, 1.0);
    let current_luminance = 0.2126 * red + 0.7152 * green + 0.0722 * blue;
    if current_luminance <= 1e-10 {
        *values = [luminance, luminance, luminance];
        return;
    }
    red *= luminance / current_luminance;
    green *= luminance / current_luminance;
    blue *= luminance / current_luminance;
    let distance = (red - luminance).abs() + (green - luminance).abs() + (blue - luminance).abs();
    let gain = saturation / (distance * 4.0).max(1e-10);
    *values = [
        luminance + gain * (red - luminance),
        luminance + gain * (green - luminance),
        luminance + gain * (blue - luminance),
    ];
}

fn qicut_srgb_to_acescct(value: f64) -> f64 {
    let value = value.clamp(0.0, 1.0);
    let linear = if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    };
    if linear <= 0.0078125 {
        10.540_237_741_654_5 * linear + 0.072_905_534_195_835_5
    } else {
        (linear.log2() + 9.72) / 17.52
    }
}

fn qicut_acescct_to_srgb(value: f64) -> f64 {
    let linear = if value <= 0.155_251_141_552_511 {
        (value - 0.072_905_534_195_835_5) / 10.540_237_741_654_5
    } else {
        (value * 17.52 - 9.72).exp2().min(65_504.0)
    }
    .max(0.0);
    let value = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    value.clamp(0.0, 1.0)
}

fn qicut_clamp(value: f64, minimum: f64, maximum: f64) -> f64 {
    if value > minimum {
        if value < maximum { value } else { maximum }
    } else {
        minimum
    }
}

fn qicut_f32(value: f64) -> f64 {
    f64::from(value as f32)
}

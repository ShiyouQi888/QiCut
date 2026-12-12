//! Shared OpenFilm grading and curve kernels for CTF/CLF chains and QiCut LUT paths.
//!
//! Adapted from OpenFilm's `packages/openfilm/src/color/grading.mjs` (Copyright 2026 OpenFilm
//! contributors, MIT). See QiCut-THIRD-PARTY-NOTICES.md for the full notice.

const QICUT_TONE_LUT_SIZE: usize = 4096;

#[path = "QiCutAcesOutput.rs"]
mod qicut_aces_output;
#[path = "QiCutFixedFunction.rs"]
mod qicut_fixed_function;
#[path = "QiCutHueCurve.rs"]
mod qicut_hue_curve;
#[path = "QiCutRgbCurve.rs"]
mod qicut_rgb_curve;
pub use qicut_aces_output::{QiCutAcesOutputTransform, qicut_compile_aces_output_20};
pub use qicut_fixed_function::{QiCutFixedFunctionTransform, qicut_compile_fixed_function};
pub use qicut_hue_curve::{
    QiCutGradingHueCurveStyle, QiCutGradingHueCurveTransform, qicut_compile_grading_hue_curve,
    qicut_hue_curves_cube, qicut_sample_grading_hue_curve_samples,
};
pub use qicut_rgb_curve::{
    QICUT_GRADING_RGB_CURVE_MAX_CONTROL_POINTS, QiCutGradingRgbCurveStyle,
    QiCutGradingRgbCurveTransform, QiCutRgbCurve, qicut_compile_grading_rgb_curve,
    qicut_rgb_curves_cube, qicut_sample_grading_rgb_curve_samples,
};

pub(crate) use qicut_hue_curve::{qicut_hsy_to_rgb, qicut_rgb_to_hsy};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QiCutGradingToneStyle {
    Linear,
    Log,
    Video,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QiCutGradingToneZone {
    pub rgbm: [f64; 4],
    pub start: f64,
    pub width: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QiCutGradingToneParameters {
    pub style: QiCutGradingToneStyle,
    pub blacks: QiCutGradingToneZone,
    pub shadows: QiCutGradingToneZone,
    pub midtones: QiCutGradingToneZone,
    pub highlights: QiCutGradingToneZone,
    pub whites: QiCutGradingToneZone,
    pub s_contrast: f64,
}

pub struct QiCutGradingToneTransform {
    grade: QiCutToneGrade,
    style: QiCutGradingToneStyle,
}

#[derive(Clone, Copy)]
struct QiCutToneZone {
    red: f64,
    green: f64,
    blue: f64,
    master: f64,
    start: f64,
    width: f64,
}

type QiCutToneCurve = Box<dyn Fn(f64) -> f64>;
type QiCutToneStage = [Option<QiCutToneCurve>; 4];

struct QiCutToneGrade {
    stages: Vec<QiCutToneStage>,
    s_contrast: Option<QiCutToneCurve>,
}

#[derive(Clone, Copy)]
struct QiCutToneCubic {
    x0: f64,
    x1: f64,
    x2: f64,
    y0: f64,
    y2: f64,
    m0: f64,
    m2: f64,
}

pub fn qicut_color_wheels_cube(wheels: [[f64; 4]; 3]) -> String {
    qicut_color_wheels_cube_for_domain(wheels, false)
}

/// Build the OpenFilm log-style wheel LUT for a clip whose input transform already emits ACEScct.
pub fn qicut_color_wheels_acescct_cube(wheels: [[f64; 4]; 3]) -> String {
    qicut_color_wheels_cube_for_domain(wheels, true)
}

fn qicut_color_wheels_cube_for_domain(wheels: [[f64; 4]; 3], acescct_input: bool) -> String {
    let parameters = QiCutGradingToneParameters {
        style: QiCutGradingToneStyle::Log,
        blacks: qicut_tone_zone([1.0; 4], 0.4, 0.4),
        shadows: qicut_tone_zone(wheels[0], 0.5, 0.0),
        midtones: qicut_tone_zone(wheels[1], 0.4, 0.6),
        highlights: qicut_tone_zone(wheels[2], 0.3, 1.0),
        whites: qicut_tone_zone([1.0; 4], 0.4, 0.5),
        s_contrast: 1.0,
    };
    let grade = qicut_compile_grading_tone(&parameters);
    let domain_min = if acescct_input { -0.25_f64 } else { 0.0 };
    let domain_max = if acescct_input { 1.5_f64 } else { 1.0 };
    let title = if acescct_input {
        "QiCut OpenFilm Color Wheels ACEScct"
    } else {
        "QiCut OpenFilm Color Wheels"
    };
    let mut cube = String::with_capacity(QICUT_TONE_LUT_SIZE * 56);
    cube.push_str(&format!(
        "TITLE \"{title}\"\nLUT_1D_SIZE {QICUT_TONE_LUT_SIZE}\nDOMAIN_MIN {domain_min} {domain_min} {domain_min}\nDOMAIN_MAX {domain_max} {domain_max} {domain_max}\n"
    ));
    for index in 0..QICUT_TONE_LUT_SIZE {
        let input = domain_min
            + (domain_max - domain_min) * index as f64 / (QICUT_TONE_LUT_SIZE - 1) as f64;
        let rgb: [f64; 3] = if acescct_input {
            let mut color = [input; 3];
            grade.apply(&mut color);
            color
        } else {
            std::array::from_fn(|channel| qicut_grade_srgb_channel(input, channel, &grade.grade))
        };
        cube.push_str(&format!("{:.9} {:.9} {:.9}\n", rgb[0], rgb[1], rgb[2]));
    }
    cube
}

fn qicut_tone_zone(rgbm: [f64; 4], start: f64, width: f64) -> QiCutGradingToneZone {
    QiCutGradingToneZone { rgbm, start, width }
}

pub fn qicut_compile_grading_tone(
    parameters: &QiCutGradingToneParameters,
) -> QiCutGradingToneTransform {
    let QiCutGradingToneParameters {
        style,
        blacks,
        shadows,
        midtones,
        highlights,
        whites,
        s_contrast,
    } = *parameters;
    let blacks = qicut_internal_tone_zone(blacks);
    let shadows = qicut_internal_tone_zone(shadows);
    let midtones = qicut_internal_tone_zone(midtones);
    let highlights = qicut_internal_tone_zone(highlights);
    let whites = qicut_internal_tone_zone(whites);
    let (top, top_s_contrast, bottom, pivot) = match style {
        QiCutGradingToneStyle::Linear => (7.5, 6.5, -5.5, 0.0),
        QiCutGradingToneStyle::Log => (1.0, 1.0, 0.0, qicut_f32(0.4)),
        QiCutGradingToneStyle::Video => (1.0, 1.0, 0.0, qicut_f32(0.4)),
    };

    let highlight_pivot = highlights.width;
    let highlight_start = if highlights.start > highlight_pivot - 0.01 {
        highlight_pivot - 0.01
    } else {
        highlights.start
    };
    let whites_start = qicut_highlight_forward(
        whites.start,
        highlight_start,
        highlight_pivot,
        highlights.master,
    );
    let whites_width = qicut_highlight_forward(
        whites.start + whites.width,
        highlight_start,
        highlight_pivot,
        highlights.master,
    ) - whites_start;
    let shadow_pivot = shadows.width;
    let shadow_start = if shadows.start < shadow_pivot + 0.01 {
        shadow_pivot + 0.01
    } else {
        shadows.start
    };
    let blacks_start =
        qicut_shadow_forward(blacks.start, shadow_pivot, shadow_start, shadows.master);
    let blacks_width = blacks_start
        - qicut_shadow_forward(
            blacks.start - blacks.width,
            shadow_pivot,
            shadow_start,
            shadows.master,
        );

    let stages = vec![
        std::array::from_fn(|channel| qicut_mids_curve(&midtones, channel, top, bottom)),
        std::array::from_fn(|channel| {
            qicut_highlight_shadow_curve(
                &highlights,
                channel,
                false,
                qicut_f32(highlight_start),
                qicut_f32(highlight_pivot),
            )
        }),
        std::array::from_fn(|channel| {
            qicut_white_black_curve(
                &whites,
                channel,
                false,
                qicut_f32(whites_start),
                qicut_f32(whites_width),
            )
        }),
        std::array::from_fn(|channel| {
            qicut_highlight_shadow_curve(
                &shadows,
                channel,
                true,
                qicut_f32(shadow_start),
                qicut_f32(shadow_pivot),
            )
        }),
        std::array::from_fn(|channel| {
            qicut_white_black_curve(
                &blacks,
                channel,
                true,
                qicut_f32(blacks_start),
                qicut_f32(blacks_width),
            )
        }),
    ];
    QiCutGradingToneTransform {
        grade: QiCutToneGrade {
            stages,
            s_contrast: qicut_s_contrast_curve(s_contrast, top_s_contrast, bottom, pivot),
        },
        style,
    }
}

fn qicut_internal_tone_zone(zone: QiCutGradingToneZone) -> QiCutToneZone {
    QiCutToneZone {
        red: zone.rgbm[0],
        green: zone.rgbm[1],
        blue: zone.rgbm[2],
        master: zone.rgbm[3],
        start: zone.start,
        width: zone.width,
    }
}

impl QiCutGradingToneTransform {
    pub fn apply(&self, color: &mut [f64; 3]) {
        let linear = self.style == QiCutGradingToneStyle::Linear;
        if linear {
            for value in color.iter_mut() {
                *value = qicut_linear_to_log(*value);
            }
        }
        for stage in &self.grade.stages {
            for (channel, value) in color.iter_mut().enumerate() {
                if let Some(curve) = &stage[channel] {
                    *value = curve(*value);
                }
                if let Some(master) = &stage[3] {
                    *value = master(*value);
                }
            }
        }
        if let Some(curve) = &self.grade.s_contrast {
            for value in color.iter_mut() {
                *value = curve(*value);
            }
        }
        for value in color.iter_mut() {
            *value = if linear {
                qicut_log_to_linear(*value).min(65_504.0)
            } else {
                value.min(65_504.0)
            };
        }
    }
}

fn qicut_grade_srgb_channel(input: f64, channel: usize, grade: &QiCutToneGrade) -> f64 {
    let srgb_linear = if input <= 0.04045 {
        input / 12.92
    } else {
        ((input + 0.055) / 1.055).powf(2.4)
    };
    let mut value = if srgb_linear <= 0.0078125 {
        10.540_237_741_654_5 * srgb_linear + 0.072_905_534_195_835_5
    } else {
        (srgb_linear.log2() + 9.72) / 17.52
    };
    for stage in &grade.stages {
        if let Some(curve) = &stage[channel] {
            value = curve(value);
        }
        if let Some(master) = &stage[3] {
            value = master(value);
        }
    }
    if let Some(curve) = &grade.s_contrast {
        value = curve(value);
    }
    let linear = if value <= 0.155_251_141_552_511 {
        (value - 0.072_905_534_195_835_5) / 10.540_237_741_654_5
    } else {
        (value * 17.52 - 9.72).exp2().min(65_504.0)
    }
    .max(0.0);
    let output = if linear <= 0.003_130_8 {
        linear * 12.92
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    output.clamp(0.0, 1.0)
}

fn qicut_channel_value(zone: &QiCutToneZone, channel: usize) -> f64 {
    match channel {
        0 => zone.red,
        1 => zone.green,
        2 => zone.blue,
        _ => zone.master,
    }
}

fn qicut_f32(value: f64) -> f64 {
    f64::from(value as f32)
}

pub(crate) fn qicut_linear_to_log(value: f64) -> f64 {
    let shift = qicut_f32(-0.000_157_849_851_665_374);
    let breakpoint = qicut_f32(0.004_131_837_473_948_395);
    let slope = qicut_f32(363.034_608_563);
    let scale = qicut_f32(1.0 / qicut_f32(0.18 + shift));
    if value < breakpoint {
        value * slope - 7.0
    } else {
        ((value + shift) * scale).log2()
    }
}

pub(crate) fn qicut_log_to_linear(value: f64) -> f64 {
    let shift = qicut_f32(-0.000_157_849_851_665_374);
    let slope = qicut_f32(363.034_608_563);
    let shift_018 = qicut_f32(0.18 + shift);
    if value < -5.5 {
        (value + 7.0) / slope
    } else {
        2.0_f64.powf(value) * shift_018 - shift
    }
}

fn qicut_clamp(value: f64, minimum: f64, maximum: f64) -> f64 {
    if value > minimum {
        if value < maximum { value } else { maximum }
    } else {
        minimum
    }
}

fn qicut_faux_cubic_forward(time: f64, curve: QiCutToneCubic) -> f64 {
    let QiCutToneCubic {
        x0,
        x1,
        x2,
        y0,
        y2,
        m0,
        m2,
    } = curve;
    let y1 = (0.5 / (x2 - x1 + (x1 - x0)))
        * ((2.0 * y0 + m0 * (x1 - x0)) * (x2 - x1) + (2.0 * y2 - m2 * (x2 - x1)) * (x1 - x0));
    let left_t = (time - x0) / (x1 - x0);
    let right_t = (time - x1) / (x2 - x1);
    let left = y0 * (1.0 - left_t * left_t)
        + y1 * left_t * left_t
        + m0 * (1.0 - left_t) * left_t * (x1 - x0);
    let right = y1 * (1.0 - right_t) * (1.0 - right_t)
        + y2 * (2.0 - right_t) * right_t
        + m2 * (right_t - 1.0) * right_t * (x2 - x1);
    if time < x0 {
        y0 + (time - x0) * m0
    } else if time > x2 {
        y2 + (time - x2) * m2
    } else if time < x1 {
        left
    } else {
        right
    }
}

fn qicut_faux_cubic_reverse(time: f64, curve: QiCutToneCubic) -> f64 {
    let QiCutToneCubic {
        x0,
        x1,
        x2,
        y0,
        y2,
        m0,
        m2,
    } = curve;
    let y1 = (0.5 / (x2 - x1 + (x1 - x0)))
        * ((2.0 * y0 + m0 * (x1 - x0)) * (x2 - x1) + (2.0 * y2 - m2 * (x2 - x1)) * (x1 - x0));
    let left_c = y0 - time;
    let left_b = m0 * (x1 - x0);
    let left_a = y1 - y0 - m0 * (x1 - x0);
    let output_left = ((2.0 * left_c)
        / (-((left_b * left_b - 4.0 * left_a * left_c).sqrt()) - left_b))
        * (x1 - x0)
        + x0;
    let right_c = y1 - time;
    let right_b = 2.0 * y2 - 2.0 * y1 - m2 * (x2 - x1);
    let right_a = y1 - y2 + m2 * (x2 - x1);
    let output_right = ((2.0 * right_c)
        / (-((right_b * right_b - 4.0 * right_a * right_c).sqrt()) - right_b))
        * (x2 - x1)
        + x1;
    if time < y0 {
        x0 + (time - y0) / m0
    } else if time > y2 {
        x2 + (time - y2) / m2
    } else if time < y1 {
        output_left
    } else {
        output_right
    }
}

fn qicut_highlight_forward(time: f64, start: f64, pivot: f64, value: f64) -> f64 {
    let middle = start + (pivot - start) * 0.5;
    let value = 2.0 - value;
    let cubic = |m0, m2| QiCutToneCubic {
        x0: start,
        x1: middle,
        x2: pivot,
        y0: start,
        y2: pivot,
        m0,
        m2,
    };
    if value <= 1.0 {
        qicut_faux_cubic_forward(time, cubic(1.0, value.max(0.01)))
    } else {
        qicut_faux_cubic_reverse(time, cubic(1.0, (2.0 - value).max(0.01)))
    }
}

fn qicut_shadow_forward(time: f64, start: f64, pivot: f64, value: f64) -> f64 {
    let middle = start + (pivot - start) * 0.5;
    let cubic = |m0, m2| QiCutToneCubic {
        x0: start,
        x1: middle,
        x2: pivot,
        y0: start,
        y2: pivot,
        m0,
        m2,
    };
    if value <= 1.0 {
        qicut_faux_cubic_forward(time, cubic(value.max(0.01), 1.0))
    } else {
        qicut_faux_cubic_reverse(time, cubic((2.0 - value).max(0.01), 1.0))
    }
}

fn qicut_mids_curve(
    zone: &QiCutToneZone,
    channel: usize,
    top: f64,
    bottom: f64,
) -> Option<QiCutToneCurve> {
    let mut adjustment = qicut_clamp(
        qicut_f32(qicut_channel_value(zone, channel)),
        qicut_f32(0.01),
        qicut_f32(1.99),
    );
    if adjustment == 1.0 {
        return None;
    }
    let halo = qicut_f32(0.4);
    let x0 = bottom;
    let x5 = top;
    let width = qicut_clamp(
        qicut_f32(zone.width),
        qicut_f32(0.01),
        qicut_f32(qicut_f32(x5 - x0) * qicut_f32(0.95)),
    );
    let center = qicut_clamp(
        qicut_f32(zone.start),
        qicut_f32(x0 + qicut_f32(width * qicut_f32(0.51))),
        qicut_f32(x5 - qicut_f32(width * qicut_f32(0.51))),
    );
    let x1 = qicut_f32(center - qicut_f32(width * 0.5));
    let x4 = qicut_f32(x1 + width);
    let x2 = qicut_f32(x1 + qicut_f32(qicut_f32(x4 - x1) * 0.25));
    let x3 = qicut_f32(x1 + qicut_f32(qicut_f32(x4 - x1) * 0.75));
    let y0 = x0;
    let m0 = 1.0;
    let m5 = 1.0;
    adjustment = qicut_f32(qicut_f32(adjustment - 1.0) * qicut_f32(1.0 - qicut_f32(0.1)));
    let m2 = qicut_f32(1.0 + adjustment);
    let m3 = qicut_f32(1.0 - adjustment);
    let mut m1 = qicut_f32(1.0 + qicut_f32(adjustment * halo));
    let mut m4 = qicut_f32(1.0 - qicut_f32(adjustment * halo));
    if center <= qicut_f32(qicut_f32(x5 + x0) * 0.5) {
        let area = qicut_f32(
            (x1 - x0) * (m1 - m0) * 0.5
                + (x2 - x1) * (m1 - m0 + (m2 - m1) * 0.5)
                + (center - x2) * (m2 - m0) * 0.5,
        );
        m4 = qicut_f32(
            (-0.5 * (x5 - x4) * m5
                + (x4 - x3) * (0.5 * m3 - m5)
                + (x3 - center) * (m3 - m5) * 0.5
                + area)
                / (-0.5 * (x5 - x3)),
        );
    } else {
        let area = qicut_f32(
            (x5 - x4) * (m4 - m5) * 0.5
                + (x4 - x3) * (m4 - m5 + (m3 - m4) * 0.5)
                + (x3 - center) * (m3 - m5) * 0.5,
        );
        m1 = qicut_f32(
            (-0.5 * (x1 - x0) * m0
                + (x2 - x1) * (0.5 * m2 - m0)
                + (center - x2) * (m2 - m0) * 0.5
                + area)
                / (-0.5 * (x2 - x0)),
        );
    }
    let y1 = qicut_f32(y0 + (m0 + m1) * (x1 - x0) * 0.5);
    let y2 = qicut_f32(y1 + (m1 + m2) * (x2 - x1) * 0.5);
    let y3 = qicut_f32(y2 + (m2 + m3) * (x3 - x2) * 0.5);
    let y4 = qicut_f32(y3 + (m3 + m4) * (x4 - x3) * 0.5);
    let y5 = qicut_f32(y4 + (m4 + m5) * (x5 - x4) * 0.5);
    Some(Box::new(move |time| {
        let piece = |time: f64, xa: f64, xb: f64, ya: f64, ma: f64, mb: f64| {
            let u = (time - xa) / (xb - xa);
            u * (xb - xa) * (u * 0.5 * (mb - ma) + ma) + ya
        };
        if time < x0 {
            y0 + (time - x0) * m0
        } else if time > x5 {
            y5 + (time - x5) * m5
        } else if time > x4 {
            piece(time, x4, x5, y4, m4, m5)
        } else if time > x3 {
            piece(time, x3, x4, y3, m3, m4)
        } else if time > x2 {
            piece(time, x2, x3, y2, m2, m3)
        } else if time < x1 {
            piece(time, x0, x1, y0, m0, m1)
        } else {
            piece(time, x1, x2, y1, m1, m2)
        }
    }))
}

fn qicut_highlight_shadow_curve(
    zone: &QiCutToneZone,
    channel: usize,
    is_shadow: bool,
    start: f64,
    pivot: f64,
) -> Option<QiCutToneCurve> {
    let mut value = qicut_f32(qicut_channel_value(zone, channel));
    if !is_shadow {
        value = qicut_f32(2.0 - value);
    }
    if value == 1.0 {
        return None;
    }
    let x0 = if is_shadow { pivot } else { start };
    let x2 = if is_shadow { start } else { pivot };
    let y0 = x0;
    let y2 = x2;
    let x1 = qicut_f32(x0 + qicut_f32(qicut_f32(x2 - x0) * 0.5));
    let soft = if value < 1.0 {
        value.max(0.01)
    } else {
        qicut_f32(2.0 - value).max(0.01)
    };
    let m0 = if is_shadow { soft } else { 1.0 };
    let m2 = if is_shadow { 1.0 } else { soft };
    let y1 = qicut_f32(
        (0.5 / (x2 - x0))
            * ((2.0 * y0 + m0 * (x1 - x0)) * (x2 - x1) + (2.0 * y2 - m2 * (x2 - x1)) * (x1 - x0)),
    );
    if value < 1.0 {
        Some(Box::new(move |time| {
            if time < x0 {
                (time - x0) * m0 + y0
            } else if time >= x2 {
                (time - x2) * m2 + y2
            } else if time < x1 {
                let t_left = (time - x0) / (x1 - x0);
                y0 * (1.0 - t_left * t_left)
                    + y1 * t_left * t_left
                    + m0 * (1.0 - t_left) * t_left * (x1 - x0)
            } else {
                let t_right = (time - x1) / (x2 - x1);
                y1 * (1.0 - t_right) * (1.0 - t_right)
                    + y2 * (2.0 - t_right) * t_right
                    + m2 * (t_right - 1.0) * t_right * (x2 - x1)
            }
        }))
    } else {
        let b_left = m0 * (x1 - x0);
        let a_left = y1 - y0 - m0 * (x1 - x0);
        let b_right = 2.0 * y2 - 2.0 * y1 - m2 * (x2 - x1);
        let a_right = y1 - y2 + m2 * (x2 - x1);
        Some(Box::new(move |time| {
            if time < y0 {
                (time - y0) / m0 + x0
            } else if time >= y2 {
                (time - y2) / m2 + x2
            } else if time < y1 {
                let c = y0 - time;
                ((-2.0 * c) / ((b_left * b_left - 4.0 * a_left * c).sqrt() + b_left)) * (x1 - x0)
                    + x0
            } else {
                let c = y1 - time;
                ((-2.0 * c) / ((b_right * b_right - 4.0 * a_right * c).sqrt() + b_right))
                    * (x2 - x1)
                    + x1
            }
        }))
    }
}

fn qicut_white_black_curve(
    zone: &QiCutToneZone,
    channel: usize,
    is_black: bool,
    start: f64,
    width: f64,
) -> Option<QiCutToneCurve> {
    let value = qicut_f32(qicut_channel_value(zone, channel));
    let x0 = if is_black {
        qicut_f32(start - width)
    } else {
        start
    };
    let x1 = if is_black {
        start
    } else {
        qicut_f32(x0 + width)
    };
    let measure = if is_black {
        qicut_f32(2.0 - value)
    } else {
        value
    };
    if measure < 1.0 {
        let (m0, m1, y0, y1) = if !is_black {
            let m0 = 1.0;
            let m1 = qicut_f32(0.01).max(value);
            let y0 = x0;
            let y1 = qicut_f32(y0 + (m0 + m1) * (x1 - x0) * 0.5);
            (m0, m1, y0, y1)
        } else {
            let m0 = qicut_f32(0.01).max(qicut_f32(2.0 - value));
            let m1 = 1.0;
            let y1 = x1;
            let y0 = qicut_f32(y1 - (m0 + m1) * (x1 - x0) * 0.5);
            (m0, m1, y0, y1)
        };
        return Some(Box::new(move |time| {
            if time < x0 {
                y0 + (time - x0) * m0
            } else if time >= x1 {
                y1 + (time - x1) * m1
            } else {
                let u = (time - x0) / (x1 - x0);
                u * (x1 - x0) * (u * 0.5 * (m1 - m0) + m0) + y0
            }
        }));
    }
    if measure <= 1.0 {
        return None;
    }
    let m0 = if is_black { value.max(0.01) } else { 1.0 };
    let m1 = if is_black {
        1.0
    } else {
        qicut_f32(2.0 - value).max(0.01)
    };
    let y1 = x1;
    let y0 = if is_black {
        qicut_f32(y1 - (m0 + m1) * (x1 - x0) * 0.5)
    } else {
        x0
    };
    let gain = qicut_f32((m0 + m1) * 0.5);
    let a = qicut_f32(0.5 * (m1 - m0) * (x1 - x0));
    let b = qicut_f32(m0 * (x1 - x0));
    let new_y1 = qicut_f32((x1 - x0) / gain + x0);
    let xd = qicut_f32(x0 + (x1 - x0) * qicut_f32(0.99));
    let md = qicut_f32(1.0 / qicut_f32(m0 + ((xd - x0) * (m1 - m0)) / (x1 - x0)));
    let aa = qicut_f32((0.5 * (1.0 / m1 - md)) / (x1 - xd));
    let bb = qicut_f32(1.0 / m1 - 2.0 * aa * x1);
    let cc = qicut_f32(new_y1 - bb * x1 - aa * x1 * x1);
    Some(Box::new(move |mut time| {
        time = if is_black {
            (time - x1) * gain + x1
        } else {
            (time - x0) * gain + x0
        };
        let c = y0 - time;
        let mut result = if time < y0 {
            x0 + (time - y0) / m0
        } else {
            ((-2.0 * c) / ((b * b - 4.0 * a * c).sqrt() + b)) * (x1 - x0) + x0
        };
        if !is_black {
            result = (result - x0) / gain + x0;
            let u = (time - x0) / gain + x0;
            if u >= x1 {
                result = (aa * u + bb) * u + cc;
            }
            return result;
        }
        if time >= y1 {
            result = x1 + (time - y1) / m1;
        }
        (result - x1) / gain + x1
    }))
}

fn qicut_s_contrast_curve(
    contrast: f64,
    top_s_contrast: f64,
    bottom: f64,
    pivot: f64,
) -> Option<QiCutToneCurve> {
    let contrast = qicut_f32(contrast);
    if contrast == 1.0 {
        return None;
    }
    let k = if contrast > 1.0 {
        qicut_f32(1.0 / qicut_f32(1.8125 - 0.8125 * contrast.min(qicut_f32(1.99))))
    } else {
        qicut_f32(0.28125 + 0.71875 * contrast.max(qicut_f32(0.01)))
    };
    let top_y0 = qicut_f32(pivot + (top_s_contrast - pivot) * 0.25);
    let top_x0 = qicut_f32(pivot + (top_y0 - pivot) / k);
    let top_min_width = qicut_f32((top_s_contrast - top_x0) * qicut_f32(0.3));
    let mut top_m3 = qicut_f32(1.0 / k);
    let top_center =
        qicut_f32((top_s_contrast - top_y0 - top_m3 * top_s_contrast + k * top_x0) / (k - top_m3));
    let mut top_x1 = top_x0;
    let mut top_x2 = qicut_f32(2.0 * top_center - top_x1);
    if top_x2 > top_s_contrast {
        top_x2 = top_s_contrast;
        top_x1 = qicut_f32(2.0 * top_center - top_x2);
    } else if top_x2 - top_x1 < top_min_width {
        top_x2 = qicut_f32(top_x1 + top_min_width);
        let new_center = qicut_f32((top_x2 + top_x1) * 0.5);
        top_m3 = qicut_f32(
            (top_s_contrast - top_y0 + k * top_x0 - new_center * k) / (top_s_contrast - new_center),
        );
    }
    let top_y1 = top_y0;
    let top_y2 = qicut_f32(top_y1 + (k + top_m3) * (top_x2 - top_x1) * 0.5);

    let bottom_y0 = bottom;
    let bottom_y3 = qicut_f32(pivot - (pivot - bottom_y0) * 0.25);
    let bottom_x3 = qicut_f32(pivot - (pivot - bottom_y3) / k);
    let bottom_min_width = qicut_f32((bottom_x3 - bottom) * qicut_f32(0.3));
    let mut bottom_m0 = qicut_f32(1.0 / k);
    let bottom_center =
        qicut_f32((bottom_y3 - bottom_y0 - k * bottom_x3 + bottom_m0 * bottom) / (bottom_m0 - k));
    let mut bottom_x2 = bottom_x3;
    let mut bottom_x1 = qicut_f32(2.0 * bottom_center - bottom_x2);
    if bottom_x1 < bottom {
        bottom_x1 = bottom;
        bottom_x2 = qicut_f32(2.0 * bottom_center - bottom_x1);
    } else if bottom_x2 - bottom_x1 < bottom_min_width {
        bottom_x1 = qicut_f32(bottom_x2 - bottom_min_width);
        let new_center = qicut_f32((bottom_x2 + bottom_x1) * 0.5);
        bottom_m0 = qicut_f32(
            (bottom_y3 - bottom_y0 - k * bottom_x3 + new_center * k) / (new_center - bottom),
        );
    }
    let bottom_y1 = qicut_f32(bottom_y3 - (bottom_m0 + k) * (bottom_x2 - bottom_x1) * 0.5);

    Some(Box::new(move |time| {
        let mut output = (time - pivot) * k + pivot;
        if time >= top_x1 {
            let u = (time - top_x1) / (top_x2 - top_x1);
            output = u * (top_x2 - top_x1) * (u * 0.5 * (top_m3 - k) + k) + top_y1;
        }
        if time >= top_x2 {
            output = top_y2 + (time - top_x2) * top_m3;
        }
        if time < bottom_x2 {
            let u = (time - bottom_x1) / (bottom_x2 - bottom_x1);
            output =
                u * (bottom_x2 - bottom_x1) * (u * 0.5 * (k - bottom_m0) + bottom_m0) + bottom_y1;
        }
        if time < bottom_x1 {
            output = bottom_y1 + (time - bottom_x1) * bottom_m0;
        }
        output
    }))
}

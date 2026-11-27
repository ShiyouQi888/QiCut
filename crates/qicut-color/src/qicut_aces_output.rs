//! ACES 2.0 Output Transform 2.0, ported from OpenFilm's OCIO 2.6 CPU renderer adaptation.
//!
//! Transform setup builds deterministic per-hue reach and display-gamut tables once. Pixel
//! evaluation then uses the same CAM16-derived JMh model, tone scale, chroma compression, and
//! gamut compression in forward and inverse directions.

const QICUT_ACES_PI: f64 = f32::from_bits(0x4049_0fdb) as f64;
const QICUT_ACES_HUE_LIMIT: f64 = 360.0;
const QICUT_ACES_DEG_TO_RAD: f64 = QICUT_ACES_PI / 180.0;
const QICUT_ACES_RAD_TO_DEG: f64 = 180.0 / QICUT_ACES_PI;
const QICUT_ACES_REFERENCE_LUMINANCE: f64 = 100.0;
const QICUT_ACES_L_A: f64 = 100.0;
const QICUT_ACES_Y_B: f64 = 20.0;
const QICUT_ACES_SURROUND: [f64; 3] = [0.9_f32 as f64, 0.59_f32 as f64, 0.9_f32 as f64];
const QICUT_ACES_J_SCALE_INV: f64 = 0.01_f32 as f64;
const QICUT_ACES_CAM_NL_OFFSET: f64 = (0.2713_f32 * 100.0_f32) as f64;
const QICUT_ACES_CAM_NL_SCALE: f64 = 400.0;
const QICUT_ACES_NL_EXP: f64 = 0.42_f32 as f64;
const QICUT_ACES_NL_EXP_INV: f64 = (1.0_f32 / 0.42_f32) as f64;
const QICUT_ACES_RA_MAX: f64 = 0.99_f32 as f64;
const QICUT_ACES_CHROMA_COMPRESS: f64 = 2.4_f32 as f64;
const QICUT_ACES_CHROMA_COMPRESS_FACT: f64 = 3.3_f32 as f64;
const QICUT_ACES_CHROMA_EXPAND: f64 = 1.3_f32 as f64;
const QICUT_ACES_CHROMA_EXPAND_FACT: f64 = 0.69_f32 as f64;
const QICUT_ACES_CHROMA_EXPAND_THR: f64 = 0.5_f32 as f64;
const QICUT_ACES_SMOOTH_CUSPS: f64 = 0.12_f32 as f64;
const QICUT_ACES_SMOOTH_M: f64 = 0.27_f32 as f64;
const QICUT_ACES_CUSP_MID_BLEND: f64 = 1.3_f32 as f64;
const QICUT_ACES_FOCUS_GAIN_BLEND: f64 = 0.3_f32 as f64;
const QICUT_ACES_FOCUS_DISTANCE: f64 = 1.35_f32 as f64;
const QICUT_ACES_FOCUS_DISTANCE_SCALING: f64 = 1.75_f32 as f64;
const QICUT_ACES_COMPRESSION_THRESHOLD: f64 = 0.75_f32 as f64;
const QICUT_ACES_TOE_LIMIT_OFFSET: f64 = 0.001_f32 as f64;
const QICUT_ACES_TOE_K2_MIN: f64 = 0.001_f32 as f64;
const QICUT_ACES_FOCUS_J_MIN: f64 = 0.0001_f32 as f64;
const QICUT_ACES_ONE_SIXTH: f64 = (1.0_f32 / 6.0_f32) as f64;
const QICUT_ACES_GAMMA_MAXIMUM: f64 = 5.0;
const QICUT_ACES_GAMMA_SEARCH_STEP: f64 = 0.4_f32 as f64;
const QICUT_ACES_GAMMA_ACCURACY: f64 = 1e-5_f32 as f64;
const QICUT_ACES_CUSP_CORNERS: usize = 6;
const QICUT_ACES_REACH_CUSP_TOLERANCE: f64 = 1e-3_f32 as f64;
const QICUT_ACES_DISPLAY_CUSP_TOLERANCE: f64 = 1e-7_f32 as f64;
const QICUT_ACES_REACH_SEARCH_TOLERANCE: f64 = 1e-2_f32 as f64;
const QICUT_ACES_GAMMA_TEST_POSITIONS: [f64; 5] = [0.01, 0.1, 0.5, 0.8, 0.99];
const QICUT_ACES_CHROMA_NORM_WEIGHTS: [f64; 7] = [
    11.340_72_f32 as f64,
    16.468_99_f32 as f64,
    7.883_8_f32 as f64,
    14.664_41_f32 as f64,
    -6.372_24_f32 as f64,
    9.193_64_f32 as f64,
    77.128_96_f32 as f64,
];
const QICUT_ACES_TABLE_SIZE: usize = 363;
const QICUT_ACES_FIRST: usize = 1;
const QICUT_ACES_UPPER_WRAP: usize = 361;
const QICUT_ACES_LAST: usize = 360;

type QiCutAcesMatrix = [f64; 9];

#[derive(Clone, Copy, Debug)]
struct QiCutAcesPrimaries {
    red: [f64; 2],
    green: [f64; 2],
    blue: [f64; 2],
    white: [f64; 2],
}

#[derive(Clone, Debug)]
struct QiCutAcesModel {
    to_cam: QiCutAcesMatrix,
    from_cam: QiCutAcesMatrix,
    to_aab: QiCutAcesMatrix,
    from_aab: QiCutAcesMatrix,
    fl_n: f64,
    cz: f64,
    inv_cz: f64,
    a_w_j: f64,
    inv_a_w_j: f64,
}

#[derive(Clone, Copy, Debug)]
struct QiCutAcesToneScale {
    n: f64,
    n_r: f64,
    g: f64,
    g_inv: f64,
    t_1: f64,
    c_t: f64,
    s_2: f64,
    m_2: f64,
    forward_limit: f64,
    inverse_limit: f64,
    log_peak: f64,
}

#[derive(Clone, Copy, Debug)]
struct QiCutAcesChromaCompress {
    sat: f64,
    sat_thr: f64,
    compr: f64,
    scale: f64,
}

#[derive(Clone, Debug)]
struct QiCutAcesGamutCompress {
    mid_j: f64,
    focus_dist: f64,
    lower_hull_gamma_inv: f64,
    hues: [f32; QICUT_ACES_TABLE_SIZE],
    cusp_j: [f32; QICUT_ACES_TABLE_SIZE],
    cusp_m: [f32; QICUT_ACES_TABLE_SIZE],
    gamma_inv: [f32; QICUT_ACES_TABLE_SIZE],
    search_low: i32,
    search_high: i32,
}

#[derive(Clone, Debug)]
struct QiCutAcesShared {
    limit_j_max: f64,
    model_gamma_inv: f64,
    reach_table: [f32; QICUT_ACES_TABLE_SIZE],
}

#[derive(Clone, Copy, Debug)]
struct QiCutAcesGamutBoundary {
    cusp_j: f64,
    cusp_m: f64,
    j_max: f64,
    gamma_top_inv: f64,
    gamma_bottom_inv: f64,
}

struct QiCutAcesGamutPass<'a> {
    reach_max_m: f64,
    shared: &'a QiCutAcesShared,
    gamut: &'a QiCutAcesGamutCompress,
    hue_params: [f64; 5],
    inverse: bool,
}

#[derive(Clone, Copy, Debug)]
struct QiCutAcesUpperHullSettings {
    peak: f64,
    limit_j_max: f64,
    mid_j: f64,
    focus_dist: f64,
    lower_hull_gamma_inv: f64,
}

/// A compiled transform for one display peak and set of limiting RGB primaries.
#[derive(Clone, Debug)]
pub struct QiCutAcesOutputTransform {
    input_model: QiCutAcesModel,
    output_model: QiCutAcesModel,
    tone_scale: QiCutAcesToneScale,
    chroma: QiCutAcesChromaCompress,
    gamut: QiCutAcesGamutCompress,
    shared: QiCutAcesShared,
    inverse: bool,
}

const QICUT_ACES_AP0: QiCutAcesPrimaries = QiCutAcesPrimaries {
    red: [0.7347, 0.2653],
    green: [0.0, 1.0],
    blue: [0.0001, -0.077],
    white: [0.32168, 0.33767],
};
const QICUT_ACES_AP1: QiCutAcesPrimaries = QiCutAcesPrimaries {
    red: [0.713, 0.293],
    green: [0.165, 0.83],
    blue: [0.128, 0.044],
    white: [0.32168, 0.33767],
};
const QICUT_ACES_CAM16: QiCutAcesPrimaries = QiCutAcesPrimaries {
    red: [0.8336, 0.1735],
    green: [2.3854, -1.4659],
    blue: [0.087, -0.125],
    white: [0.333, 0.333],
};

fn qicut_aces_f32(value: f64) -> f64 {
    f64::from(value as f32)
}

fn qicut_aces_f32_pow(base: f64, exponent: f64) -> f64 {
    qicut_aces_f32(base.powf(exponent))
}

fn qicut_aces_f32_sqrt(value: f64) -> f64 {
    qicut_aces_f32(value.sqrt())
}

/// Compile ACES Output Transform 2.0 from CTF's peak and limiting display primaries.
pub fn qicut_compile_aces_output_20(
    parameters: &[f64; 9],
    inverse: bool,
) -> Result<QiCutAcesOutputTransform, String> {
    if parameters.iter().any(|value| !value.is_finite()) {
        return Err("ACES Output Transform 2.0 parameters must be finite numbers".to_owned());
    }
    let peak = parameters[0];
    if !(1.0..=10_000.0).contains(&peak) || peak.fract() != 0.0 {
        return Err(format!(
            "ACES Output Transform 2.0 peak luminance must be a whole number from 1 to 10000, not {peak}"
        ));
    }
    let params = parameters.map(qicut_aces_f32);
    let limiting = QiCutAcesPrimaries {
        red: [params[1], params[2]],
        green: [params[3], params[4]],
        blue: [params[5], params[6]],
        white: [params[7], params[8]],
    };
    let input_model = qicut_aces_init_model(QICUT_ACES_AP0)?;
    let output_model = qicut_aces_init_model(limiting)?;
    let tone_scale = qicut_aces_init_tone_scale(params[0]);
    let reach_model = qicut_aces_init_model(QICUT_ACES_AP1)?;
    let limit_j_max = qicut_aces_y_to_j_f32(params[0], &input_model);
    let model_gamma_inv = qicut_aces_f32(1.0 / qicut_aces_model_gamma());
    let reach_table = qicut_aces_make_reach_m_table(&reach_model, limit_j_max);
    let chroma = qicut_aces_init_chroma_compress(params[0], &tone_scale);
    let gamut = qicut_aces_init_gamut_compress(
        params[0],
        &input_model,
        &output_model,
        &tone_scale,
        limit_j_max,
        &reach_model,
    );
    Ok(QiCutAcesOutputTransform {
        input_model,
        output_model,
        tone_scale,
        chroma,
        gamut,
        shared: QiCutAcesShared {
            limit_j_max,
            model_gamma_inv,
            reach_table,
        },
        inverse,
    })
}

impl QiCutAcesOutputTransform {
    /// Transform one RGB sample in place.
    pub fn apply(&self, color: &mut [f64; 3]) {
        if self.inverse {
            qicut_aces_inverse_pixel(
                color,
                &self.input_model,
                &self.output_model,
                &self.tone_scale,
                &self.chroma,
                &self.gamut,
                &self.shared,
            );
        } else {
            qicut_aces_forward_pixel(
                color,
                &self.input_model,
                &self.output_model,
                &self.tone_scale,
                &self.chroma,
                &self.gamut,
                &self.shared,
            );
        }
    }
}

fn qicut_aces_cone_forward(value: f64) -> f64 {
    let response = value.abs().powf(QICUT_ACES_NL_EXP);
    let adapted = response / (QICUT_ACES_CAM_NL_OFFSET + response);
    if value < 0.0 { -adapted } else { adapted }
}

fn qicut_aces_cone_inverse_abs(response: f64) -> f64 {
    let limited = QICUT_ACES_RA_MAX.min(response);
    ((QICUT_ACES_CAM_NL_OFFSET * limited) / (1.0 - limited)).powf(QICUT_ACES_NL_EXP_INV)
}

fn qicut_aces_cone_inverse(value: f64) -> f64 {
    let response = qicut_aces_cone_inverse_abs(value.abs());
    if value < 0.0 { -response } else { response }
}

fn qicut_aces_hue_from_radians(radians: f64) -> f64 {
    let hue = radians * QICUT_ACES_RAD_TO_DEG;
    if hue < 0.0 {
        hue + QICUT_ACES_HUE_LIMIT
    } else {
        hue
    }
}

fn qicut_aces_rgb_to_jmh(color: [f64; 3], model: &QiCutAcesModel) -> [f64; 3] {
    let cones = qicut_aces_mul_vec_double(&model.to_cam, color);
    let adapted = cones.map(qicut_aces_cone_forward);
    let achromatic = qicut_aces_dot_row(&model.to_aab, 0, adapted);
    if achromatic <= 0.0 {
        return [0.0; 3];
    }
    let a = qicut_aces_dot_row(&model.to_aab, 1, adapted);
    let b = qicut_aces_dot_row(&model.to_aab, 2, adapted);
    [
        100.0 * achromatic.powf(model.cz),
        (a * a + b * b).sqrt(),
        qicut_aces_hue_from_radians(b.atan2(a)),
    ]
}

fn qicut_aces_rgb_to_a(color: [f64; 3], model: &QiCutAcesModel) -> f64 {
    let cones = qicut_aces_mul_vec_double(&model.to_cam, color).map(qicut_aces_cone_forward);
    qicut_aces_dot_row(&model.to_aab, 0, cones)
}

fn qicut_aces_jmh_to_rgb(
    j: f64,
    m: f64,
    cosine: f64,
    sine: f64,
    model: &QiCutAcesModel,
) -> [f64; 3] {
    let achromatic = (j * QICUT_ACES_J_SCALE_INV).powf(model.inv_cz);
    let a = m * cosine;
    let b = m * sine;
    let cones = [
        qicut_aces_cone_inverse(qicut_aces_dot_components(
            model.from_aab[0],
            model.from_aab[1],
            model.from_aab[2],
            achromatic,
            a,
            b,
        )),
        qicut_aces_cone_inverse(qicut_aces_dot_components(
            model.from_aab[3],
            model.from_aab[4],
            model.from_aab[5],
            achromatic,
            a,
            b,
        )),
        qicut_aces_cone_inverse(qicut_aces_dot_components(
            model.from_aab[6],
            model.from_aab[7],
            model.from_aab[8],
            achromatic,
            a,
            b,
        )),
    ];
    qicut_aces_mul_vec_double(&model.from_cam, cones)
}

fn qicut_aces_jmh_to_rgb_at_hue(j: f64, m: f64, hue: f64, model: &QiCutAcesModel) -> [f64; 3] {
    let radians = hue * QICUT_ACES_DEG_TO_RAD;
    qicut_aces_jmh_to_rgb(j, m, radians.cos(), radians.sin(), model)
}

fn qicut_aces_a_to_y(achromatic: f64, model: &QiCutAcesModel) -> f64 {
    qicut_aces_cone_inverse_abs(model.a_w_j * achromatic) / model.fl_n
}

fn qicut_aces_j_to_y(abs_j: f64, model: &QiCutAcesModel) -> f64 {
    qicut_aces_a_to_y((abs_j * QICUT_ACES_J_SCALE_INV).powf(model.inv_cz), model)
}

fn qicut_aces_y_to_j_abs(abs_y: f64, model: &QiCutAcesModel) -> f64 {
    let response = (abs_y * model.fl_n).powf(QICUT_ACES_NL_EXP);
    let adapted = response / (QICUT_ACES_CAM_NL_OFFSET + response);
    100.0 * (adapted * model.inv_a_w_j).powf(model.cz)
}

fn qicut_aces_y_to_j_f32(y: f64, model: &QiCutAcesModel) -> f64 {
    let response = qicut_aces_f32_pow(qicut_aces_f32(y * model.fl_n), QICUT_ACES_NL_EXP);
    let adapted = qicut_aces_f32(response / qicut_aces_f32(QICUT_ACES_CAM_NL_OFFSET + response));
    qicut_aces_f32(100.0 * qicut_aces_f32(qicut_aces_f32(adapted * model.inv_a_w_j).powf(model.cz)))
}

fn qicut_aces_model_gamma() -> f64 {
    qicut_aces_f32(
        QICUT_ACES_SURROUND[1]
            * qicut_aces_f32(
                1.48 + qicut_aces_f32_sqrt(qicut_aces_f32(
                    QICUT_ACES_Y_B / QICUT_ACES_REFERENCE_LUMINANCE,
                )),
            ),
    )
}

fn qicut_aces_init_model(primaries: QiCutAcesPrimaries) -> Result<QiCutAcesModel, String> {
    let base = [
        2.0,
        1.0,
        1.0 / 20.0,
        1.0,
        -12.0 / 11.0,
        1.0 / 11.0,
        1.0 / 9.0,
        1.0 / 9.0,
        -2.0 / 9.0,
    ]
    .map(qicut_aces_f32);
    let xyz_to_cam16 = qicut_aces_xyz_to_rgb(QICUT_ACES_CAM16)?;
    let rgb_to_xyz = qicut_aces_rgb_to_xyz(primaries)?;
    let xyz_white = qicut_aces_mul_vec(&rgb_to_xyz, [QICUT_ACES_REFERENCE_LUMINANCE; 3]);
    let rgb_white = qicut_aces_mul_vec(&xyz_to_cam16, xyz_white);

    let k = qicut_aces_f32(1.0 / (5.0 * QICUT_ACES_L_A + 1.0));
    let k4 = qicut_aces_f32(qicut_aces_f32(qicut_aces_f32(k * k) * k) * k);
    let f_l = qicut_aces_f32(
        qicut_aces_f32(qicut_aces_f32(qicut_aces_f32(0.2) * k4) * (5.0 * QICUT_ACES_L_A))
            + qicut_aces_f32(
                qicut_aces_f32(qicut_aces_f32(0.1) * qicut_aces_f32((1.0 - k4).powi(2)))
                    * qicut_aces_f32((5.0 * QICUT_ACES_L_A).powf(qicut_aces_f32(1.0 / 3.0))),
            ),
    );
    let fl_n = qicut_aces_f32(f_l / QICUT_ACES_REFERENCE_LUMINANCE);
    let cz = qicut_aces_model_gamma();
    let inv_cz = qicut_aces_f32(1.0 / cz);
    let d_rgb = rgb_white.map(|white| qicut_aces_f32(qicut_aces_f32(fl_n * xyz_white[1]) / white));
    let rgb_aw: [f64; 3] = std::array::from_fn(|index| {
        qicut_aces_cone_forward(qicut_aces_f32(d_rgb[index] * rgb_white[index]))
    });
    let cone_to_aab = qicut_aces_mul_f(
        &qicut_aces_diag(
            QICUT_ACES_CAM_NL_SCALE,
            QICUT_ACES_CAM_NL_SCALE,
            QICUT_ACES_CAM_NL_SCALE,
        ),
        &base,
    );
    let a_w = qicut_aces_f32(
        qicut_aces_f32(
            qicut_aces_f32(cone_to_aab[0] * rgb_aw[0]) + qicut_aces_f32(cone_to_aab[1] * rgb_aw[1]),
        ) + qicut_aces_f32(cone_to_aab[2] * rgb_aw[2]),
    );
    let a_w_j = qicut_aces_f32(qicut_aces_cone_forward(f_l));
    let inv_a_w_j = qicut_aces_f32(1.0 / a_w_j);

    let rgb_to_cam_unadapted = qicut_aces_mul_f(
        &qicut_aces_mul_f(&xyz_to_cam16, &rgb_to_xyz),
        &qicut_aces_diag(
            QICUT_ACES_REFERENCE_LUMINANCE,
            QICUT_ACES_REFERENCE_LUMINANCE,
            QICUT_ACES_REFERENCE_LUMINANCE,
        ),
    );
    let to_cam = qicut_aces_mul_f(
        &qicut_aces_diag(d_rgb[0], d_rgb[1], d_rgb[2]),
        &rgb_to_cam_unadapted,
    );
    let mut to_aab = cone_to_aab;
    for (index, value) in to_aab.iter_mut().enumerate() {
        *value = if index < 3 {
            qicut_aces_f32(*value / a_w)
        } else {
            qicut_aces_f32(qicut_aces_f32(*value * 43.0) * QICUT_ACES_SURROUND[2])
        };
    }
    Ok(QiCutAcesModel {
        to_cam,
        from_cam: qicut_aces_invert_f(&to_cam)?,
        to_aab,
        from_aab: qicut_aces_invert_f(&to_aab)?,
        fl_n,
        cz,
        inv_cz,
        a_w_j,
        inv_a_w_j,
    })
}

fn qicut_aces_rgb_to_xyz_double(primaries: QiCutAcesPrimaries) -> Result<QiCutAcesMatrix, String> {
    let columns = [primaries.red, primaries.green, primaries.blue];
    let matrix = [
        columns[0][0],
        columns[1][0],
        columns[2][0],
        columns[0][1],
        columns[1][1],
        columns[2][1],
        1.0 - columns[0][0] - columns[0][1],
        1.0 - columns[1][0] - columns[1][1],
        1.0 - columns[2][0] - columns[2][1],
    ];
    let inverse = qicut_aces_invert_double(&matrix)?;
    let [white_x, white_y] = primaries.white;
    let white = [white_x / white_y, 1.0, (1.0 - white_x - white_y) / white_y];
    let gains: [f64; 3] = std::array::from_fn(|index| {
        white[0] * inverse[index * 3]
            + white[1] * inverse[index * 3 + 1]
            + white[2] * inverse[index * 3 + 2]
    });
    Ok(std::array::from_fn(|index| {
        gains[index % 3] * matrix[index]
    }))
}

fn qicut_aces_rgb_to_xyz(primaries: QiCutAcesPrimaries) -> Result<QiCutAcesMatrix, String> {
    Ok(qicut_aces_rgb_to_xyz_double(primaries)?.map(qicut_aces_f32))
}

fn qicut_aces_xyz_to_rgb(primaries: QiCutAcesPrimaries) -> Result<QiCutAcesMatrix, String> {
    Ok(qicut_aces_invert_double(&qicut_aces_rgb_to_xyz_double(primaries)?)?.map(qicut_aces_f32))
}

fn qicut_aces_invert_f(matrix: &QiCutAcesMatrix) -> Result<QiCutAcesMatrix, String> {
    Ok(qicut_aces_invert_double(matrix)?.map(qicut_aces_f32))
}

fn qicut_aces_invert_double(matrix: &QiCutAcesMatrix) -> Result<QiCutAcesMatrix, String> {
    let mut left = [
        [matrix[0], matrix[1], matrix[2]],
        [matrix[3], matrix[4], matrix[5]],
        [matrix[6], matrix[7], matrix[8]],
    ];
    let mut right = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for column in 0..3 {
        let mut pivot = column;
        let mut size = left[column][column].abs();
        let mut row = column + 1;
        while row < 3 {
            if left[row][column].abs() > size {
                pivot = row;
                size = left[row][column].abs();
            }
            row += 1;
        }
        if size == 0.0 || !size.is_finite() {
            return Err(
                "ACES 2.0: a singular matrix (are the limiting primaries distinct?)".to_owned(),
            );
        }
        if pivot != column {
            left.swap(column, pivot);
            right.swap(column, pivot);
        }
        let mut row = column + 1;
        while row < 3 {
            let factor = left[row][column] / left[column][column];
            for index in 0..3 {
                left[row][index] -= factor * left[column][index];
                right[row][index] -= factor * right[column][index];
            }
            row += 1;
        }
    }
    for row in (0..3).rev() {
        let diagonal = left[row][row];
        for index in 0..3 {
            left[row][index] /= diagonal;
            right[row][index] /= diagonal;
        }
        for above in 0..row {
            let factor = left[above][row];
            for index in 0..3 {
                left[above][index] -= factor * left[row][index];
                right[above][index] -= factor * right[row][index];
            }
        }
    }
    Ok([
        right[0][0],
        right[0][1],
        right[0][2],
        right[1][0],
        right[1][1],
        right[1][2],
        right[2][0],
        right[2][1],
        right[2][2],
    ])
}

fn qicut_aces_mul_f(a: &QiCutAcesMatrix, b: &QiCutAcesMatrix) -> QiCutAcesMatrix {
    std::array::from_fn(|index| {
        let row = index / 3;
        let column = index % 3;
        qicut_aces_f32(
            qicut_aces_f32(
                qicut_aces_f32(a[row * 3] * b[column])
                    + qicut_aces_f32(a[row * 3 + 1] * b[3 + column]),
            ) + qicut_aces_f32(a[row * 3 + 2] * b[6 + column]),
        )
    })
}

fn qicut_aces_mul_vec(matrix: &QiCutAcesMatrix, vector: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|row| {
        qicut_aces_f32(
            qicut_aces_f32(
                qicut_aces_f32(vector[0] * matrix[row * 3])
                    + qicut_aces_f32(vector[1] * matrix[row * 3 + 1]),
            ) + qicut_aces_f32(vector[2] * matrix[row * 3 + 2]),
        )
    })
}

fn qicut_aces_mul_vec_double(matrix: &QiCutAcesMatrix, vector: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|row| {
        matrix[row * 3] * vector[0]
            + matrix[row * 3 + 1] * vector[1]
            + matrix[row * 3 + 2] * vector[2]
    })
}

fn qicut_aces_diag(red: f64, green: f64, blue: f64) -> QiCutAcesMatrix {
    [red, 0.0, 0.0, 0.0, green, 0.0, 0.0, 0.0, blue]
}

fn qicut_aces_dot_row(matrix: &QiCutAcesMatrix, row: usize, vector: [f64; 3]) -> f64 {
    matrix[row * 3] * vector[0] + matrix[row * 3 + 1] * vector[1] + matrix[row * 3 + 2] * vector[2]
}

fn qicut_aces_dot_components(a: f64, b: f64, c: f64, x: f64, y: f64, z: f64) -> f64 {
    a * x + b * y + c * z
}

fn qicut_aces_init_tone_scale(n: f64) -> QiCutAcesToneScale {
    let n_r = 100.0;
    let g = 1.15_f32 as f64;
    let c = 0.18_f32 as f64;
    let c_d = 10.013_f32 as f64;
    let w_g = 0.14_f32 as f64;
    let t_1 = 0.04_f32 as f64;
    let logf = |value: f64| qicut_aces_f32(value.ln());
    let powf = |base: f64, exponent: f64| qicut_aces_f32(base.powf(exponent));
    let sqrtf = |value: f64| qicut_aces_f32_sqrt(value);
    let r_hit = qicut_aces_f32(
        128.0
            + qicut_aces_f32(
                768.0 * qicut_aces_f32(logf(qicut_aces_f32(n / n_r)) / logf(qicut_aces_f32(100.0))),
            ),
    );
    let m_0 = qicut_aces_f32(n / n_r);
    let m_1 = qicut_aces_f32(
        qicut_aces_f32(0.5)
            * qicut_aces_f32(
                m_0 + sqrtf(qicut_aces_f32(
                    m_0 * qicut_aces_f32(m_0 + qicut_aces_f32(4.0 * t_1)),
                )),
            ),
    );
    let rm = qicut_aces_f32(r_hit / m_1);
    let u = powf(qicut_aces_f32(rm / qicut_aces_f32(rm + 1.0)), g);
    let m = qicut_aces_f32(m_1 / u);
    let w_i = qicut_aces_f32(logf(qicut_aces_f32(n / 100.0)) / logf(qicut_aces_f32(2.0)));
    let c_t =
        qicut_aces_f32(qicut_aces_f32(c_d / n_r) * qicut_aces_f32(1.0 + qicut_aces_f32(w_i * w_g)));
    let g_ip = qicut_aces_f32(
        qicut_aces_f32(0.5)
            * qicut_aces_f32(
                c_t + sqrtf(qicut_aces_f32(
                    c_t * qicut_aces_f32(c_t + qicut_aces_f32(4.0 * t_1)),
                )),
            ),
    );
    let gm = powf(qicut_aces_f32(g_ip / m), qicut_aces_f32(1.0 / g));
    let g_ipp2 = qicut_aces_f32(-qicut_aces_f32(m_1 * gm) / qicut_aces_f32(gm - 1.0));
    let w_2 = qicut_aces_f32(c / g_ipp2);
    let s_2 = qicut_aces_f32(qicut_aces_f32(w_2 * m_1) * QICUT_ACES_REFERENCE_LUMINANCE);
    let u_2 = powf(qicut_aces_f32(rm / qicut_aces_f32(rm + w_2)), g);
    let m_2 = qicut_aces_f32(m_1 / u_2);
    let inverse_limit = qicut_aces_f32(n / qicut_aces_f32(u_2 * n_r));
    let forward_limit = qicut_aces_f32(8.0 * r_hit);
    let log_peak = qicut_aces_f32((n / n_r).log10());
    QiCutAcesToneScale {
        n,
        n_r,
        g,
        g_inv: qicut_aces_f32(1.0 / g),
        t_1,
        c_t,
        s_2,
        m_2,
        forward_limit,
        inverse_limit,
        log_peak,
    }
}

fn qicut_aces_tone_scale_forward(y: f64, tone: &QiCutAcesToneScale) -> f64 {
    let f = tone.m_2 * (y / (y + tone.s_2)).powf(tone.g);
    let output = (f * f) / (f + tone.t_1);
    (if output > 0.0 { output } else { 0.0 }) * tone.n_r
}

fn qicut_aces_tone_scale_inverse(y: f64, tone: &QiCutAcesToneScale) -> f64 {
    let n = y / QICUT_ACES_REFERENCE_LUMINANCE;
    let limit = if n < tone.inverse_limit {
        n
    } else {
        tone.inverse_limit
    };
    let z = if limit > 0.0 { limit } else { 0.0 };
    let f = (z + (z * (4.0 * tone.t_1 + z)).sqrt()) / 2.0;
    tone.s_2 / ((tone.m_2 / f).powf(tone.g_inv) - 1.0)
}

fn qicut_aces_tone_scale_a_to_j_forward(
    achromatic: f64,
    model: &QiCutAcesModel,
    tone: &QiCutAcesToneScale,
) -> f64 {
    let j = qicut_aces_y_to_j_abs(
        qicut_aces_tone_scale_forward(qicut_aces_a_to_y(achromatic, model), tone),
        model,
    );
    if achromatic < 0.0 { -j } else { j }
}

fn qicut_aces_tone_scale_inverse_j(
    j: f64,
    model: &QiCutAcesModel,
    tone: &QiCutAcesToneScale,
) -> f64 {
    let out = qicut_aces_y_to_j_abs(
        qicut_aces_tone_scale_inverse(qicut_aces_j_to_y(j.abs(), model), tone),
        model,
    );
    if j < 0.0 { -out } else { out }
}

fn qicut_aces_init_chroma_compress(
    peak: f64,
    tone: &QiCutAcesToneScale,
) -> QiCutAcesChromaCompress {
    let compr = qicut_aces_f32(
        QICUT_ACES_CHROMA_COMPRESS
            + qicut_aces_f32(
                qicut_aces_f32(QICUT_ACES_CHROMA_COMPRESS * QICUT_ACES_CHROMA_COMPRESS_FACT)
                    * tone.log_peak,
            ),
    );
    let s = qicut_aces_f32(
        QICUT_ACES_CHROMA_EXPAND
            - qicut_aces_f32(
                qicut_aces_f32(QICUT_ACES_CHROMA_EXPAND * QICUT_ACES_CHROMA_EXPAND_FACT)
                    * tone.log_peak,
            ),
    );
    let scale = qicut_aces_f32(
        qicut_aces_f32(qicut_aces_f32(0.03379) * peak).powf(qicut_aces_f32(0.30596))
            - qicut_aces_f32(0.45135),
    );
    QiCutAcesChromaCompress {
        sat: (0.2_f32 as f64).max(s),
        sat_thr: qicut_aces_f32(QICUT_ACES_CHROMA_EXPAND_THR / tone.n),
        compr,
        scale,
    }
}

fn qicut_aces_chroma_compress_norm(cosine: f64, sine: f64, scale: f64) -> f64 {
    let weights = QICUT_ACES_CHROMA_NORM_WEIGHTS;
    let c2 = 2.0 * cosine * cosine - 1.0;
    let s2 = 2.0 * cosine * sine;
    let c3 = 4.0 * cosine * cosine * cosine - 3.0 * cosine;
    let s3 = 3.0 * sine - 4.0 * sine * sine * sine;
    (weights[0] * cosine
        + weights[1] * c2
        + weights[2] * c3
        + weights[3] * sine
        + weights[4] * s2
        + weights[5] * s3
        + weights[6])
        * scale
}

fn qicut_aces_toe_forward(x: f64, limit: f64, k1_input: f64, k2_input: f64) -> f64 {
    if x > limit {
        return x;
    }
    let k2 = if k2_input < QICUT_ACES_TOE_K2_MIN {
        QICUT_ACES_TOE_K2_MIN
    } else {
        k2_input
    };
    let k1 = (k1_input * k1_input + k2 * k2).sqrt();
    let k3 = (limit + k1) / (limit + k2);
    let minus_b = k3 * x - k1;
    let minus_ac = k2 * k3 * x;
    0.5 * (minus_b + (minus_b * minus_b + 4.0 * minus_ac).sqrt())
}

fn qicut_aces_toe_inverse(x: f64, limit: f64, k1_input: f64, k2_input: f64) -> f64 {
    if x > limit {
        return x;
    }
    let k2 = if k2_input < QICUT_ACES_TOE_K2_MIN {
        QICUT_ACES_TOE_K2_MIN
    } else {
        k2_input
    };
    let k1 = (k1_input * k1_input + k2 * k2).sqrt();
    let k3 = (limit + k1) / (limit + k2);
    (x * x + k1 * x) / (k3 * (x + k2))
}

fn qicut_aces_chroma_compress_forward(
    j: f64,
    m: f64,
    j_tone: f64,
    m_norm: f64,
    reach_max_m: f64,
    shared: &QiCutAcesShared,
    chroma: &QiCutAcesChromaCompress,
) -> f64 {
    if m == 0.0 {
        return m;
    }
    let normalized_j = j_tone / shared.limit_j_max;
    let s = 1.0 - normalized_j;
    let sn_j = if s > 0.0 { s } else { 0.0 };
    let limit = normalized_j.powf(shared.model_gamma_inv) * reach_max_m / m_norm;
    let mut output = m * (j_tone / j).powf(shared.model_gamma_inv) / m_norm;
    output = limit
        - qicut_aces_toe_forward(
            limit - output,
            limit - QICUT_ACES_TOE_LIMIT_OFFSET,
            sn_j * chroma.sat,
            (normalized_j * normalized_j + chroma.sat_thr).sqrt(),
        );
    output = qicut_aces_toe_forward(output, limit, normalized_j * chroma.compr, sn_j);
    output * m_norm
}

fn qicut_aces_chroma_compress_inverse(
    j_tone: f64,
    m_compressed: f64,
    j: f64,
    m_norm: f64,
    reach_max_m: f64,
    shared: &QiCutAcesShared,
    chroma: &QiCutAcesChromaCompress,
) -> f64 {
    if m_compressed == 0.0 {
        return m_compressed;
    }
    let normalized_j = j_tone / shared.limit_j_max;
    let s = 1.0 - normalized_j;
    let sn_j = if s > 0.0 { s } else { 0.0 };
    let limit = normalized_j.powf(shared.model_gamma_inv) * reach_max_m / m_norm;
    let mut output = m_compressed / m_norm;
    output = qicut_aces_toe_inverse(output, limit, normalized_j * chroma.compr, sn_j);
    output = limit
        - qicut_aces_toe_inverse(
            limit - output,
            limit - QICUT_ACES_TOE_LIMIT_OFFSET,
            sn_j * chroma.sat,
            (normalized_j * normalized_j + chroma.sat_thr).sqrt(),
        );
    output *= m_norm;
    output * (j_tone / j).powf(-shared.model_gamma_inv)
}

fn qicut_aces_init_gamut_compress(
    peak: f64,
    _input_model: &QiCutAcesModel,
    output_model: &QiCutAcesModel,
    tone: &QiCutAcesToneScale,
    limit_j_max: f64,
    reach_model: &QiCutAcesModel,
) -> QiCutAcesGamutCompress {
    let mid_j = qicut_aces_y_to_j_f32(
        qicut_aces_f32(tone.c_t * QICUT_ACES_REFERENCE_LUMINANCE),
        _input_model,
    );
    let focus_dist = qicut_aces_f32(
        QICUT_ACES_FOCUS_DISTANCE
            + qicut_aces_f32(
                qicut_aces_f32(QICUT_ACES_FOCUS_DISTANCE * QICUT_ACES_FOCUS_DISTANCE_SCALING)
                    * tone.log_peak,
            ),
    );
    let lower_hull_gamma_inv = qicut_aces_f32(
        1.0 / qicut_aces_f32(
            qicut_aces_f32(1.14) + qicut_aces_f32(qicut_aces_f32(0.07) * tone.log_peak),
        ),
    );
    let mut hues = [0.0_f32; QICUT_ACES_TABLE_SIZE];
    let (cusp_j, cusp_m, mut gamma_inv) = qicut_aces_make_uniform_hue_gamut_table(
        reach_model,
        output_model,
        peak,
        tone.forward_limit,
        limit_j_max,
        &mut hues,
    );
    let (search_low, search_high) = qicut_aces_hue_linearity_search_range(&gamma_inv);
    qicut_aces_make_upper_hull_gamma(
        &hues,
        &cusp_j,
        &cusp_m,
        &mut gamma_inv,
        QiCutAcesUpperHullSettings {
            peak,
            limit_j_max,
            mid_j,
            focus_dist,
            lower_hull_gamma_inv,
        },
        output_model,
    );
    QiCutAcesGamutCompress {
        mid_j,
        focus_dist,
        lower_hull_gamma_inv,
        hues,
        cusp_j,
        cusp_m,
        gamma_inv,
        search_low,
        search_high,
    }
}

fn qicut_aces_lerp(a: f64, b: f64, t: f64) -> f64 {
    (b - a) * t + a
}

fn qicut_aces_reach_m_from_table(hue: f64, table: &[f32; QICUT_ACES_TABLE_SIZE]) -> f64 {
    let base = hue.trunc() as usize;
    let index = base + QICUT_ACES_FIRST;
    qicut_aces_lerp(
        f64::from(table[index]),
        f64::from(table[index + 1]),
        hue - base as f64,
    )
}

fn qicut_aces_lookup_hue_interval(hue: f64, gamut: &QiCutAcesGamutCompress) -> usize {
    let mut index = QICUT_ACES_FIRST + hue.trunc() as usize;
    let mut low = (index as i32 + gamut.search_low).max(0) as usize;
    let mut high = (index as i32 + gamut.search_high).min(QICUT_ACES_UPPER_WRAP as i32) as usize;
    while low + 1 < high {
        if hue > f64::from(gamut.hues[index]) {
            low = index;
        } else {
            high = index;
        }
        index = (low + high) >> 1;
    }
    high.max(1)
}

fn qicut_aces_focus_gain(j: f64, threshold: f64, limit_j_max: f64, focus_dist: f64) -> f64 {
    let mut gain = limit_j_max * focus_dist;
    if j > threshold {
        let distance = limit_j_max - j;
        let mut adjust = ((limit_j_max - threshold) / distance.max(QICUT_ACES_FOCUS_J_MIN)).log10();
        adjust = adjust * adjust + 1.0;
        gain *= adjust;
    }
    gain
}

fn qicut_aces_solve_j_intersection(
    j: f64,
    m: f64,
    focus_j: f64,
    max_j: f64,
    slope_gain: f64,
) -> f64 {
    let normalized_m = m / slope_gain;
    let a = normalized_m / focus_j;
    if j < focus_j {
        let b = 1.0 - normalized_m;
        let c = -j;
        let root = (b * b - 4.0 * a * c).sqrt();
        (-2.0 * c) / (b + root)
    } else {
        let b = -(1.0 + normalized_m + max_j * a);
        let c = max_j * normalized_m + j;
        let root = (b * b - 4.0 * a * c).sqrt();
        (-2.0 * c) / (b - root)
    }
}

fn qicut_aces_smin_scaled(a: f64, b: f64, reference: f64) -> f64 {
    let s = QICUT_ACES_SMOOTH_CUSPS * reference;
    let d = s - (a - b).abs();
    let h = if d < 0.0 { 0.0 } else { d } / s;
    b.min(a) - h * h * h * s * QICUT_ACES_ONE_SIXTH
}

fn qicut_aces_compression_vector_slope(
    intersect_j: f64,
    focus_j: f64,
    limit_j_max: f64,
    slope_gain: f64,
) -> f64 {
    let scaler = if intersect_j < focus_j {
        intersect_j
    } else {
        limit_j_max - intersect_j
    };
    (scaler * (intersect_j - focus_j)) / (focus_j * slope_gain)
}

fn qicut_aces_line_boundary_intersection_m(
    j_axis: f64,
    slope: f64,
    inverse_gamma: f64,
    j_max: f64,
    m_max: f64,
    j_ref: f64,
) -> f64 {
    let shifted = j_ref * (j_axis / j_ref).powf(inverse_gamma);
    (shifted * m_max) / (j_max - slope * m_max)
}

fn qicut_aces_gamut_boundary_intersection(
    boundary: QiCutAcesGamutBoundary,
    source_j: f64,
    slope: f64,
    cusp_source_j: f64,
) -> f64 {
    let lower = qicut_aces_line_boundary_intersection_m(
        source_j,
        slope,
        boundary.gamma_bottom_inv,
        boundary.cusp_j,
        boundary.cusp_m,
        cusp_source_j,
    );
    let upper = qicut_aces_line_boundary_intersection_m(
        boundary.j_max - source_j,
        -slope,
        boundary.gamma_top_inv,
        boundary.j_max - boundary.cusp_j,
        boundary.cusp_m,
        boundary.j_max - cusp_source_j,
    );
    qicut_aces_smin_scaled(lower, upper, boundary.cusp_m)
}

fn qicut_aces_remap_m(m: f64, gamut_m: f64, reach_m: f64, inverse: bool) -> f64 {
    let ratio = gamut_m / reach_m;
    let proportion = ratio.max(QICUT_ACES_COMPRESSION_THRESHOLD);
    let threshold = proportion * gamut_m;
    if m <= threshold || proportion >= 1.0 {
        return m;
    }
    let m_offset = m - threshold;
    let gamut_offset = gamut_m - threshold;
    let reach_offset = reach_m - threshold;
    let scale = reach_offset / (reach_offset / gamut_offset - 1.0);
    let normalized = m_offset / scale;
    if !inverse {
        threshold + scale * normalized / (1.0 + normalized)
    } else {
        threshold
            + if normalized >= 1.0 {
                scale
            } else {
                scale * -(normalized / (normalized - 1.0))
            }
    }
}

fn qicut_aces_hue_params(
    hue: f64,
    shared: &QiCutAcesShared,
    gamut: &QiCutAcesGamutCompress,
) -> [f64; 5] {
    let index = qicut_aces_lookup_hue_interval(hue, gamut);
    let t = (hue - f64::from(gamut.hues[index - 1]))
        / f64::from(gamut.hues[index] - gamut.hues[index - 1]);
    let cusp_j = qicut_aces_lerp(
        f64::from(gamut.cusp_j[index - 1]),
        f64::from(gamut.cusp_j[index]),
        t,
    );
    [
        cusp_j,
        qicut_aces_lerp(
            f64::from(gamut.cusp_m[index - 1]),
            f64::from(gamut.cusp_m[index]),
            t,
        ),
        qicut_aces_lerp(
            f64::from(gamut.gamma_inv[index - 1]),
            f64::from(gamut.gamma_inv[index]),
            t,
        ),
        qicut_aces_focus_j_of(cusp_j, gamut.mid_j, shared.limit_j_max),
        qicut_aces_lerp(cusp_j, shared.limit_j_max, QICUT_ACES_FOCUS_GAIN_BLEND),
    ]
}

fn qicut_aces_focus_j_of(cusp_j: f64, mid_j: f64, limit_j_max: f64) -> f64 {
    let weight = QICUT_ACES_CUSP_MID_BLEND - cusp_j / limit_j_max;
    qicut_aces_lerp(cusp_j, mid_j, weight.min(1.0))
}

fn qicut_aces_compress_gamut(j: f64, m: f64, jx: f64, pass: &QiCutAcesGamutPass<'_>) -> [f64; 2] {
    let [cusp_j, cusp_m, gamma_top_inv, focus_j, threshold] = pass.hue_params;
    let slope_gain = qicut_aces_focus_gain(
        jx,
        threshold,
        pass.shared.limit_j_max,
        pass.gamut.focus_dist,
    );
    let source_j =
        qicut_aces_solve_j_intersection(j, m, focus_j, pass.shared.limit_j_max, slope_gain);
    let slope =
        qicut_aces_compression_vector_slope(source_j, focus_j, pass.shared.limit_j_max, slope_gain);
    let cusp_source_j = qicut_aces_solve_j_intersection(
        cusp_j,
        cusp_m,
        focus_j,
        pass.shared.limit_j_max,
        slope_gain,
    );
    let gamut_m = qicut_aces_gamut_boundary_intersection(
        QiCutAcesGamutBoundary {
            cusp_j,
            cusp_m,
            j_max: pass.shared.limit_j_max,
            gamma_top_inv,
            gamma_bottom_inv: pass.gamut.lower_hull_gamma_inv,
        },
        source_j,
        slope,
        cusp_source_j,
    );
    if gamut_m <= 0.0 {
        return [j, 0.0];
    }
    let reach_m = qicut_aces_line_boundary_intersection_m(
        source_j,
        slope,
        pass.shared.model_gamma_inv,
        pass.shared.limit_j_max,
        pass.reach_max_m,
        pass.shared.limit_j_max,
    );
    let output_m = qicut_aces_remap_m(m, gamut_m, reach_m, pass.inverse);
    [source_j + output_m * slope, output_m]
}

fn qicut_aces_gamut_compress_forward(
    j: f64,
    m: f64,
    hue: f64,
    reach_max_m: f64,
    shared: &QiCutAcesShared,
    gamut: &QiCutAcesGamutCompress,
) -> [f64; 3] {
    if j <= 0.0 {
        return [0.0, 0.0, hue];
    }
    if m <= 0.0 || j > shared.limit_j_max {
        return [j, 0.0, hue];
    }
    let compressed = qicut_aces_compress_gamut(
        j,
        m,
        j,
        &QiCutAcesGamutPass {
            reach_max_m,
            shared,
            gamut,
            hue_params: qicut_aces_hue_params(hue, shared, gamut),
            inverse: false,
        },
    );
    [compressed[0], compressed[1], hue]
}

fn qicut_aces_gamut_compress_inverse(
    j: f64,
    m: f64,
    hue: f64,
    reach_max_m: f64,
    shared: &QiCutAcesShared,
    gamut: &QiCutAcesGamutCompress,
) -> [f64; 3] {
    if j <= 0.0 {
        return [0.0, 0.0, hue];
    }
    if m <= 0.0 || j > shared.limit_j_max {
        return [j, 0.0, hue];
    }
    let params = qicut_aces_hue_params(hue, shared, gamut);
    let pass = QiCutAcesGamutPass {
        reach_max_m,
        shared,
        gamut,
        hue_params: params,
        inverse: true,
    };
    let mut jx = j;
    if jx > params[4] {
        jx = qicut_aces_compress_gamut(j, m, jx, &pass)[0];
    }
    let output = qicut_aces_compress_gamut(j, m, jx, &pass);
    [output[0], output[1], hue]
}

fn qicut_aces_cube_corner(corner: usize) -> [f64; 3] {
    [
        f64::from((corner + 1) % QICUT_ACES_CUSP_CORNERS < 3),
        f64::from((corner + 5) % QICUT_ACES_CUSP_CORNERS < 3),
        f64::from((corner + 3) % QICUT_ACES_CUSP_CORNERS < 3),
    ]
}

fn qicut_aces_any_below_zero(rgb: [f64; 3]) -> bool {
    rgb[0] < 0.0 || rgb[1] < 0.0 || rgb[2] < 0.0
}

fn qicut_aces_make_reach_m_table(
    reach: &QiCutAcesModel,
    limit_j_max: f64,
) -> [f32; QICUT_ACES_TABLE_SIZE] {
    let mut table = [0.0_f32; QICUT_ACES_TABLE_SIZE];
    for degree in 0..360 {
        let hue = degree as f64;
        let mut low = 0.0;
        let mut high = 50.0;
        let mut outside = false;
        while !outside && high < 1300.0 {
            outside = qicut_aces_any_below_zero(qicut_aces_jmh_to_rgb_at_hue(
                limit_j_max,
                high,
                hue,
                reach,
            ));
            if !outside {
                low = high;
                high += 50.0;
            }
        }
        while high - low > QICUT_ACES_REACH_SEARCH_TOLERANCE {
            let m = qicut_aces_f32((high + low) / 2.0);
            if qicut_aces_any_below_zero(qicut_aces_jmh_to_rgb_at_hue(limit_j_max, m, hue, reach)) {
                high = m;
            } else {
                low = m;
            }
        }
        table[degree + QICUT_ACES_FIRST] = high as f32;
    }
    qicut_aces_wrap_table(&mut table);
    table
}

fn qicut_aces_wrap_table(table: &mut [f32; QICUT_ACES_TABLE_SIZE]) {
    table[0] = table[QICUT_ACES_LAST];
    table[QICUT_ACES_UPPER_WRAP] = table[QICUT_ACES_FIRST];
    table[QICUT_ACES_UPPER_WRAP + 1] = table[QICUT_ACES_FIRST + 1];
}

fn qicut_aces_cycle_corners(
    items: &[[f64; 3]; QICUT_ACES_CUSP_CORNERS],
    jmh: &[[f64; 3]; QICUT_ACES_CUSP_CORNERS],
) -> ([[f64; 3]; 8], [[f64; 3]; 8]) {
    let mut minimum = 0;
    for index in 1..QICUT_ACES_CUSP_CORNERS {
        if jmh[index][2] < jmh[minimum][2] {
            minimum = index;
        }
    }
    let rotate = |index: usize| (index + minimum) % QICUT_ACES_CUSP_CORNERS;
    let mut rotated_items = [[0.0; 3]; 8];
    let mut rotated_jmh = [[0.0; 3]; 8];
    rotated_items[0] = items[rotate(5)];
    rotated_jmh[0] = jmh[rotate(5)];
    for index in 0..QICUT_ACES_CUSP_CORNERS {
        rotated_items[index + 1] = items[rotate(index)];
        rotated_jmh[index + 1] = jmh[rotate(index)];
    }
    rotated_items[7] = items[rotate(0)];
    rotated_jmh[7] = jmh[rotate(0)];
    rotated_jmh[0][2] = qicut_aces_f32(rotated_jmh[0][2] - QICUT_ACES_HUE_LIMIT);
    rotated_jmh[7][2] = qicut_aces_f32(rotated_jmh[7][2] + QICUT_ACES_HUE_LIMIT);
    (rotated_items, rotated_jmh)
}

fn qicut_aces_jmh_f(rgb: [f64; 3], model: &QiCutAcesModel) -> [f64; 3] {
    qicut_aces_rgb_to_jmh(rgb, model).map(qicut_aces_f32)
}

fn qicut_aces_make_uniform_hue_gamut_table(
    reach: &QiCutAcesModel,
    limit: &QiCutAcesModel,
    peak: f64,
    forward_limit: f64,
    limit_j_max: f64,
    hues: &mut [f32; QICUT_ACES_TABLE_SIZE],
) -> (
    [f32; QICUT_ACES_TABLE_SIZE],
    [f32; QICUT_ACES_TABLE_SIZE],
    [f32; QICUT_ACES_TABLE_SIZE],
) {
    let limit_a = (limit_j_max * QICUT_ACES_J_SCALE_INV).powf(reach.inv_cz);
    let mut reach_jmh = [[0.0; 3]; QICUT_ACES_CUSP_CORNERS];
    for (index, value) in reach_jmh.iter_mut().enumerate() {
        let corner = qicut_aces_cube_corner(index);
        let mut low = 0.0;
        let mut high = forward_limit;
        while high - low > QICUT_ACES_REACH_CUSP_TOLERANCE {
            let test = qicut_aces_f32((low + high) / 2.0);
            let achromatic = qicut_aces_rgb_to_a(
                [test * corner[0], test * corner[1], test * corner[2]],
                reach,
            );
            if achromatic < limit_a {
                low = test;
            } else {
                high = test;
            }
            if achromatic == limit_a {
                break;
            }
        }
        *value = qicut_aces_jmh_f(
            [high * corner[0], high * corner[1], high * corner[2]],
            reach,
        );
    }
    let (_, reach_corners) = qicut_aces_cycle_corners(&reach_jmh, &reach_jmh);

    let scale = qicut_aces_f32(peak / QICUT_ACES_REFERENCE_LUMINANCE);
    let limit_rgb = std::array::from_fn(|index| {
        let corner = qicut_aces_cube_corner(index);
        [scale * corner[0], scale * corner[1], scale * corner[2]]
    });
    let limit_jmh = limit_rgb.map(|rgb| qicut_aces_jmh_f(rgb, limit));
    let (rgb_corners, jmh_corners) = qicut_aces_cycle_corners(&limit_rgb, &limit_jmh);

    let mut sorted = Vec::with_capacity(12);
    let mut reach_index = 1;
    let mut display_index = 1;
    while reach_index < QICUT_ACES_CUSP_CORNERS + 1 || display_index < QICUT_ACES_CUSP_CORNERS + 1 {
        let reach_hue = reach_corners[reach_index][2];
        let display_hue = jmh_corners[display_index][2];
        if reach_hue == display_hue {
            sorted.push(reach_hue);
            reach_index += 1;
            display_index += 1;
        } else if reach_hue < display_hue {
            sorted.push(reach_hue);
            reach_index += 1;
        } else {
            sorted.push(display_hue);
            display_index += 1;
        }
    }
    qicut_aces_build_hue_table(hues, &sorted);

    let mut cusp_j = [0.0_f32; QICUT_ACES_TABLE_SIZE];
    let mut cusp_m = [0.0_f32; QICUT_ACES_TABLE_SIZE];
    let mut gamma_inv = [0.0_f32; QICUT_ACES_TABLE_SIZE];
    let mut previous = [0.0; 2];
    let m_boost =
        qicut_aces_f32(1.0 + qicut_aces_f32(QICUT_ACES_SMOOTH_M * QICUT_ACES_SMOOTH_CUSPS));
    for index in QICUT_ACES_FIRST..QICUT_ACES_UPPER_WRAP {
        let (j, m) = qicut_aces_display_cusp_for_hue(
            f64::from(hues[index]),
            &rgb_corners,
            &jmh_corners,
            limit,
            &mut previous,
        );
        cusp_j[index] = j as f32;
        cusp_m[index] = qicut_aces_f32(m * m_boost) as f32;
        gamma_inv[index] = hues[index];
    }
    qicut_aces_wrap_table(&mut cusp_j);
    qicut_aces_wrap_table(&mut cusp_m);
    gamma_inv[0] = hues[0];
    gamma_inv[QICUT_ACES_UPPER_WRAP] = hues[QICUT_ACES_UPPER_WRAP];
    gamma_inv[QICUT_ACES_UPPER_WRAP + 1] = hues[QICUT_ACES_UPPER_WRAP + 1];
    (cusp_j, cusp_m, gamma_inv)
}

fn qicut_aces_build_hue_table(table: &mut [f32; QICUT_ACES_TABLE_SIZE], sorted: &[f64]) {
    let count = sorted.len();
    let mut counts = [0_i32; 2 * QICUT_ACES_CUSP_CORNERS + 2];
    let mut last_index = -1_i32;
    let mut min_index = if sorted[0] == 0.0 { 0_i32 } else { 1_i32 };
    for (index, hue) in sorted.iter().copied().enumerate() {
        let mut nominal = ((hue + 0.5).floor() as i32).max(min_index).min(359);
        if last_index == nominal {
            if index > 1 && counts[index - 2] != counts[index - 1] - 1 {
                counts[index - 1] -= 1;
            } else {
                nominal += 1;
            }
        }
        counts[index] = nominal.min(359);
        last_index = nominal;
        min_index = nominal;
    }
    let interval = |table: &mut [f32; QICUT_ACES_TABLE_SIZE],
                    samples: i32,
                    lower: f64,
                    upper: f64,
                    base: usize| {
        let delta = qicut_aces_f32(qicut_aces_f32(upper - lower) / f64::from(samples));
        for offset in 0..samples.max(0) as usize {
            table[base + offset] =
                qicut_aces_f32(lower + qicut_aces_f32(offset as f64 * delta)) as f32;
        }
    };
    let mut total = 0_i32;
    let mut index = 0;
    interval(table, counts[index], 0.0, sorted[index], total as usize + 1);
    total += counts[index];
    index += 1;
    while index != count {
        let samples = counts[index] - counts[index - 1];
        interval(
            table,
            samples,
            sorted[index - 1],
            sorted[index],
            total as usize + 1,
        );
        total += samples;
        index += 1;
    }
    interval(
        table,
        360 - total,
        sorted[index - 1],
        QICUT_ACES_HUE_LIMIT,
        total as usize + 1,
    );
    table[0] = qicut_aces_f32(f64::from(table[QICUT_ACES_LAST]) - QICUT_ACES_HUE_LIMIT) as f32;
    table[QICUT_ACES_UPPER_WRAP] =
        qicut_aces_f32(f64::from(table[QICUT_ACES_FIRST]) + QICUT_ACES_HUE_LIMIT) as f32;
    table[QICUT_ACES_UPPER_WRAP + 1] =
        qicut_aces_f32(f64::from(table[QICUT_ACES_FIRST + 1]) + QICUT_ACES_HUE_LIMIT) as f32;
}

fn qicut_aces_display_cusp_for_hue(
    hue: f64,
    rgb_corners: &[[f64; 3]; 8],
    jmh_corners: &[[f64; 3]; 8],
    model: &QiCutAcesModel,
    previous: &mut [f64; 2],
) -> (f64, f64) {
    let mut upper_corner = 1;
    for (index, corner) in jmh_corners
        .iter()
        .enumerate()
        .take(QICUT_ACES_CUSP_CORNERS + 2)
        .skip(1)
    {
        if corner[2] > hue {
            upper_corner = index;
            break;
        }
    }
    let lower_corner = upper_corner - 1;
    if jmh_corners[lower_corner][2] == hue {
        return (jmh_corners[lower_corner][0], jmh_corners[lower_corner][1]);
    }
    let lower_rgb = rgb_corners[lower_corner];
    let upper_rgb = rgb_corners[upper_corner];
    let lower_hue = jmh_corners[lower_corner][2];
    let upper_hue = jmh_corners[upper_corner][2];
    let sample = |t: f64| {
        std::array::from_fn(|index| {
            qicut_aces_f32(
                qicut_aces_f32(qicut_aces_f32(upper_rgb[index] - lower_rgb[index]) * t)
                    + lower_rgb[index],
            )
        })
    };
    let mut low = if upper_corner as f64 == previous[0] {
        previous[1]
    } else {
        0.0
    };
    let mut high = 1.0;
    while high - low > QICUT_ACES_DISPLAY_CUSP_TOLERANCE {
        let mid = qicut_aces_f32((low + high) / 2.0);
        let sample_hue = qicut_aces_jmh_f(sample(mid), model)[2];
        if sample_hue < lower_hue {
            high = mid;
        } else if sample_hue >= upper_hue {
            low = mid;
        } else if sample_hue > hue {
            high = mid;
        } else {
            low = mid;
        }
    }
    let sample_t = qicut_aces_f32((low + high) / 2.0);
    let jmh = qicut_aces_jmh_f(sample(sample_t), model);
    previous[0] = upper_corner as f64;
    previous[1] = sample_t;
    (jmh[0], jmh[1])
}

fn qicut_aces_hue_linearity_search_range(
    gamma_values: &[f32; QICUT_ACES_TABLE_SIZE],
) -> (i32, i32) {
    let mut low = 0_i32;
    let mut high = 1_i32;
    for (index, value) in gamma_values
        .iter()
        .enumerate()
        .take(QICUT_ACES_UPPER_WRAP)
        .skip(QICUT_ACES_FIRST)
    {
        let hue = f64::from(*value);
        let delta = index as i32 - (QICUT_ACES_FIRST as i32 + hue.trunc() as i32);
        low = low.min(delta);
        high = high.max(delta + 1);
    }
    (low, high)
}

fn qicut_aces_make_upper_hull_gamma(
    hues: &[f32; QICUT_ACES_TABLE_SIZE],
    cusp_j: &[f32; QICUT_ACES_TABLE_SIZE],
    cusp_m: &[f32; QICUT_ACES_TABLE_SIZE],
    gamma_inv: &mut [f32; QICUT_ACES_TABLE_SIZE],
    settings: QiCutAcesUpperHullSettings,
    limit: &QiCutAcesModel,
) {
    let luminance_limit = qicut_aces_f32(settings.peak / QICUT_ACES_REFERENCE_LUMINANCE);
    for index in QICUT_ACES_FIRST..QICUT_ACES_UPPER_WRAP {
        let hue = f64::from(hues[index]);
        let c_j = f64::from(cusp_j[index]);
        let c_m = f64::from(cusp_m[index]);
        let threshold = qicut_aces_f32(qicut_aces_lerp(
            c_j,
            settings.limit_j_max,
            QICUT_ACES_FOCUS_GAIN_BLEND,
        ));
        let focus_j = qicut_aces_f32(qicut_aces_focus_j_of(
            c_j,
            settings.mid_j,
            settings.limit_j_max,
        ));
        let tests = QICUT_ACES_GAMMA_TEST_POSITIONS.map(|position| {
            let test_j = qicut_aces_f32(qicut_aces_lerp(c_j, settings.limit_j_max, position));
            let gain = qicut_aces_f32(qicut_aces_focus_gain(
                test_j,
                threshold,
                settings.limit_j_max,
                settings.focus_dist,
            ));
            let source_j = qicut_aces_f32(qicut_aces_solve_j_intersection(
                test_j,
                c_m,
                focus_j,
                settings.limit_j_max,
                gain,
            ));
            [
                source_j,
                qicut_aces_f32(qicut_aces_compression_vector_slope(
                    source_j,
                    focus_j,
                    settings.limit_j_max,
                    gain,
                )),
                qicut_aces_f32(qicut_aces_solve_j_intersection(
                    c_j,
                    c_m,
                    focus_j,
                    settings.limit_j_max,
                    gain,
                )),
            ]
        });
        let fits = |gamma: f64| {
            let top_inv = qicut_aces_f32(1.0 / gamma);
            tests.iter().all(|test| {
                let m = qicut_aces_gamut_boundary_intersection(
                    QiCutAcesGamutBoundary {
                        cusp_j: c_j,
                        cusp_m: c_m,
                        j_max: settings.limit_j_max,
                        gamma_top_inv: top_inv,
                        gamma_bottom_inv: settings.lower_hull_gamma_inv,
                    },
                    test[0],
                    test[1],
                    test[2],
                );
                let j = test[0] + test[1] * m;
                let rgb = qicut_aces_jmh_to_rgb_at_hue(j, m, hue, limit);
                rgb[0] > luminance_limit || rgb[1] > luminance_limit || rgb[2] > luminance_limit
            })
        };
        let mut low = 0.0;
        let mut high = QICUT_ACES_GAMMA_SEARCH_STEP;
        let mut outside = false;
        while !outside && high < QICUT_ACES_GAMMA_MAXIMUM {
            if !fits(high) {
                low = high;
                high = qicut_aces_f32(high + QICUT_ACES_GAMMA_SEARCH_STEP);
            } else {
                outside = true;
            }
        }
        while high - low > QICUT_ACES_GAMMA_ACCURACY {
            let test = qicut_aces_f32((high + low) / 2.0);
            if fits(test) {
                high = test;
            } else {
                low = test;
            }
        }
        gamma_inv[index] = (1.0 / high) as f32;
    }
    gamma_inv[0] = gamma_inv[QICUT_ACES_LAST];
    gamma_inv[QICUT_ACES_UPPER_WRAP] = gamma_inv[QICUT_ACES_FIRST];
    gamma_inv[QICUT_ACES_UPPER_WRAP + 1] = gamma_inv[QICUT_ACES_FIRST + 1];
}

fn qicut_aces_forward_pixel(
    color: &mut [f64; 3],
    input_model: &QiCutAcesModel,
    output_model: &QiCutAcesModel,
    tone: &QiCutAcesToneScale,
    chroma: &QiCutAcesChromaCompress,
    gamut: &QiCutAcesGamutCompress,
    shared: &QiCutAcesShared,
) {
    let camera =
        qicut_aces_mul_vec_double(&input_model.to_cam, *color).map(qicut_aces_cone_forward);
    let achromatic = qicut_aces_dot_row(&input_model.to_aab, 0, camera);
    let a = qicut_aces_dot_row(&input_model.to_aab, 1, camera);
    let b = qicut_aces_dot_row(&input_model.to_aab, 2, camera);
    let [j, m, hue] = if achromatic > 0.0 {
        [
            100.0 * achromatic.powf(input_model.cz),
            (a * a + b * b).sqrt(),
            qicut_aces_hue_from_radians(b.atan2(a)),
        ]
    } else {
        [0.0, 0.0, 0.0]
    };
    let reach_max_m = qicut_aces_reach_m_from_table(hue, &shared.reach_table);
    let radians = hue * QICUT_ACES_DEG_TO_RAD;
    let cosine = radians.cos();
    let sine = radians.sin();
    let m_norm = qicut_aces_chroma_compress_norm(cosine, sine, chroma.scale);
    let j_tone = qicut_aces_tone_scale_a_to_j_forward(achromatic, input_model, tone);
    let m_compressed =
        qicut_aces_chroma_compress_forward(j, m, j_tone, m_norm, reach_max_m, shared, chroma);
    let [output_j, output_m, _] =
        qicut_aces_gamut_compress_forward(j_tone, m_compressed, hue, reach_max_m, shared, gamut);
    *color = qicut_aces_jmh_to_rgb(output_j, output_m, cosine, sine, output_model);
}

fn qicut_aces_inverse_pixel(
    color: &mut [f64; 3],
    input_model: &QiCutAcesModel,
    output_model: &QiCutAcesModel,
    tone: &QiCutAcesToneScale,
    chroma: &QiCutAcesChromaCompress,
    gamut: &QiCutAcesGamutCompress,
    shared: &QiCutAcesShared,
) {
    let [j_tone, m_compressed, hue] = qicut_aces_rgb_to_jmh(*color, output_model);
    let reach_max_m = qicut_aces_reach_m_from_table(hue, &shared.reach_table);
    let radians = hue * QICUT_ACES_DEG_TO_RAD;
    let cosine = radians.cos();
    let sine = radians.sin();
    let m_norm = qicut_aces_chroma_compress_norm(cosine, sine, chroma.scale);
    let [j_tone_uncompressed, m_compressed_uncompressed, _] =
        qicut_aces_gamut_compress_inverse(j_tone, m_compressed, hue, reach_max_m, shared, gamut);
    let j = qicut_aces_tone_scale_inverse_j(j_tone_uncompressed, input_model, tone);
    let m = qicut_aces_chroma_compress_inverse(
        j_tone_uncompressed,
        m_compressed_uncompressed,
        j,
        m_norm,
        reach_max_m,
        shared,
        chroma,
    );
    *color = qicut_aces_jmh_to_rgb(j, m, cosine, sine, input_model);
}

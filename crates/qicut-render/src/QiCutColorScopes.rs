//! Bounded color scopes and frame measurements for QiCut's native color workbench.

use serde::Serialize;

const QICUT_SCOPE_HISTOGRAM_BINS: usize = 256;
const QICUT_SCOPE_WAVEFORM_WIDTH: usize = 512;
const QICUT_SCOPE_WAVEFORM_HEIGHT: usize = 256;
const QICUT_SCOPE_VECTOR_SIZE: usize = 256;
const QICUT_SCOPE_MAX_PIXELS: usize = 4_194_304;
const QICUT_BT709_LUMA: [f64; 3] = [0.2126, 0.7152, 0.0722];
const QICUT_OPENFILM_SKIN_HUE: f64 = 0.056;

#[derive(Clone, Debug, Serialize)]
pub struct QiCutColorScopes {
    pub scope_schema_version: u32,
    pub sampled_pixels: u64,
    pub histogram: QiCutColorHistogram,
    pub waveform: QiCutColorWaveform,
    pub vectorscope: QiCutColorVectorscope,
    pub measurements: QiCutColorMeasurements,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutColorHistogram {
    /// 256 bins from signal black through signal white.
    pub red: Vec<u32>,
    pub green: Vec<u32>,
    pub blue: Vec<u32>,
    pub luma: Vec<u32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutColorWaveform {
    pub width: u32,
    pub height: u32,
    /// Row-major density map. Row zero is 100 IRE; the last row is 0 IRE.
    pub luma: Vec<u32>,
    /// Row-major density maps, one per channel, for the RGB parade.
    pub red: Vec<u32>,
    pub green: Vec<u32>,
    pub blue: Vec<u32>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutColorVectorscope {
    pub width: u32,
    pub height: u32,
    /// Row-major density map in BT.709 Cb/Cr space, centered on neutral.
    pub density: Vec<u32>,
    #[serde(skip)]
    /// Per-cell mean display RGB used only to draw the native vectorscope.
    pub average_rgb: Vec<[f32; 3]>,
    /// BT.709 target positions and the radial OpenFilm skin-tone guide.
    pub targets: QiCutVectorscopeTargets,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutVectorscopePoint {
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutVectorscopeTargets {
    pub red: QiCutVectorscopePoint,
    pub yellow: QiCutVectorscopePoint,
    pub green: QiCutVectorscopePoint,
    pub cyan: QiCutVectorscopePoint,
    pub blue: QiCutVectorscopePoint,
    pub magenta: QiCutVectorscopePoint,
    pub skin_line: [QiCutVectorscopePoint; 2],
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutColorMeasurements {
    /// Display-referred RGB channel means, normalized to 0..1.
    pub rgb_mean: [f64; 3],
    /// Population standard deviation for display-referred RGB, normalized to 0..1.
    pub rgb_stddev: [f64; 3],
    pub luma_ire: QiCutIreMeasurements,
    pub clipped_fraction: f64,
    pub crushed_fraction: f64,
    pub white_balance: QiCutWhiteBalanceMeasurement,
    pub saturation: QiCutSaturationMeasurement,
    pub skin_tone: QiCutSkinMeasurement,
    pub contrast: f64,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutIreMeasurements {
    pub mean: f64,
    pub median: f64,
    pub low: f64,
    pub high: f64,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutWhiteBalanceMeasurement {
    pub kelvin: u32,
    pub tint: i32,
    pub source: QiCutWhiteEstimateSource,
    pub neutral_share: f64,
    /// Linear-light RGB ratios normalized to green.
    pub rgb: [f64; 3],
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutWhiteEstimateSource {
    Neutrals,
    Brightest,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutSaturationMeasurement {
    pub mean: f64,
    pub high: f64,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutSkinMeasurement {
    pub share: f64,
    pub hue_degrees: Option<f64>,
    pub offset_from_skin_line_degrees: Option<f64>,
}

#[derive(Clone, Copy, Default)]
struct QiCutBrightBin {
    count: u64,
    linear_rgb: [f64; 3],
}

/// Analyze a decoded, graded RGBA frame using bounded, fixed-size display scopes.
/// Fully transparent pixels are omitted from all scope and measurement counts.
pub fn qicut_analyze_color_scopes(
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<QiCutColorScopes, String> {
    let width_usize = usize::try_from(width).map_err(|_| "scope frame width is invalid")?;
    let height_usize = usize::try_from(height).map_err(|_| "scope frame height is invalid")?;
    let pixel_count = width_usize
        .checked_mul(height_usize)
        .ok_or("scope frame dimensions overflow")?;
    let expected_bytes = pixel_count
        .checked_mul(4)
        .ok_or("scope frame byte count overflows")?;
    if width == 0 || height == 0 || rgba.len() != expected_bytes {
        return Err("decoded scope frame dimensions do not match its RGBA data".to_owned());
    }
    if pixel_count > QICUT_SCOPE_MAX_PIXELS {
        return Err(format!(
            "scope frame has {pixel_count} pixels; the QiCut analysis limit is {QICUT_SCOPE_MAX_PIXELS}"
        ));
    }

    let histogram_area = QICUT_SCOPE_HISTOGRAM_BINS;
    let waveform_area = QICUT_SCOPE_WAVEFORM_WIDTH * QICUT_SCOPE_WAVEFORM_HEIGHT;
    let vectorscope_area = QICUT_SCOPE_VECTOR_SIZE * QICUT_SCOPE_VECTOR_SIZE;
    let mut histogram_red = vec![0_u32; histogram_area];
    let mut histogram_green = vec![0_u32; histogram_area];
    let mut histogram_blue = vec![0_u32; histogram_area];
    let mut histogram_luma = vec![0_u32; histogram_area];
    let mut waveform_luma = vec![0_u32; waveform_area];
    let mut waveform_red = vec![0_u32; waveform_area];
    let mut waveform_green = vec![0_u32; waveform_area];
    let mut waveform_blue = vec![0_u32; waveform_area];
    let mut vectorscope = vec![0_u32; vectorscope_area];
    let mut vectorscope_rgb_sum = vec![[0.0_f64; 3]; vectorscope_area];
    let mut luma_sum = 0.0_f64;
    let mut rgb_sum = [0.0_f64; 3];
    let mut rgb_squared_sum = [0.0_f64; 3];
    let mut saturation_sum = 0.0_f64;
    let mut clipped = 0_u64;
    let mut crushed = 0_u64;
    let mut skin_count = 0_u64;
    let mut skin_hue_x = 0.0_f64;
    let mut skin_hue_y = 0.0_f64;
    let mut neutral_count = 0_u64;
    let mut neutral_linear_rgb = [0.0_f64; 3];
    let mut bright_bins = [QiCutBrightBin::default(); 1024];
    let mut saturation_histogram = [0_u64; QICUT_SCOPE_HISTOGRAM_BINS];
    let mut analyzed_pixels = 0_u64;

    for (pixel_index, pixel) in rgba.as_chunks::<4>().0.iter().enumerate() {
        let [red, green, blue, alpha] = [pixel[0], pixel[1], pixel[2], pixel[3]];
        if alpha == 0 {
            continue;
        }

        let r = f64::from(red) / 255.0;
        let g = f64::from(green) / 255.0;
        let b = f64::from(blue) / 255.0;
        for (sum, value) in rgb_sum.iter_mut().zip([r, g, b]) {
            *sum += value;
        }
        for (sum, value) in rgb_squared_sum.iter_mut().zip([r, g, b]) {
            *sum += value * value;
        }
        let luma = QICUT_BT709_LUMA[0] * r + QICUT_BT709_LUMA[1] * g + QICUT_BT709_LUMA[2] * b;
        let (hue, saturation) = qicut_hsv_hue_saturation(r, g, b);
        let luma_bin = qicut_scope_bin(luma, QICUT_SCOPE_HISTOGRAM_BINS);
        let saturation_bin = qicut_scope_bin(saturation, QICUT_SCOPE_HISTOGRAM_BINS);
        let x = pixel_index % width_usize;
        let x_bin = x * QICUT_SCOPE_WAVEFORM_WIDTH / width_usize;
        let luma_y =
            QICUT_SCOPE_WAVEFORM_HEIGHT - 1 - qicut_scope_bin(luma, QICUT_SCOPE_WAVEFORM_HEIGHT);
        let red_y =
            QICUT_SCOPE_WAVEFORM_HEIGHT - 1 - qicut_scope_bin(r, QICUT_SCOPE_WAVEFORM_HEIGHT);
        let green_y =
            QICUT_SCOPE_WAVEFORM_HEIGHT - 1 - qicut_scope_bin(g, QICUT_SCOPE_WAVEFORM_HEIGHT);
        let blue_y =
            QICUT_SCOPE_WAVEFORM_HEIGHT - 1 - qicut_scope_bin(b, QICUT_SCOPE_WAVEFORM_HEIGHT);

        qicut_increment(&mut histogram_red, usize::from(red));
        qicut_increment(&mut histogram_green, usize::from(green));
        qicut_increment(&mut histogram_blue, usize::from(blue));
        qicut_increment(&mut histogram_luma, luma_bin);
        qicut_increment(
            &mut waveform_luma,
            luma_y * QICUT_SCOPE_WAVEFORM_WIDTH + x_bin,
        );
        qicut_increment(
            &mut waveform_red,
            red_y * QICUT_SCOPE_WAVEFORM_WIDTH + x_bin,
        );
        qicut_increment(
            &mut waveform_green,
            green_y * QICUT_SCOPE_WAVEFORM_WIDTH + x_bin,
        );
        qicut_increment(
            &mut waveform_blue,
            blue_y * QICUT_SCOPE_WAVEFORM_WIDTH + x_bin,
        );

        let vector_point = qicut_vectorscope_point(r, g, b);
        let vector_index =
            vector_point.y as usize * QICUT_SCOPE_VECTOR_SIZE + vector_point.x as usize;
        qicut_increment(&mut vectorscope, vector_index);
        for (sum, value) in vectorscope_rgb_sum[vector_index].iter_mut().zip([r, g, b]) {
            *sum += value;
        }

        let linear = [
            qicut_bt1886_decode(r),
            qicut_bt1886_decode(g),
            qicut_bt1886_decode(b),
        ];
        if saturation < 0.22 && luma > 0.18 && luma < 0.92 {
            neutral_count += 1;
            for (sum, value) in neutral_linear_rgb.iter_mut().zip(linear) {
                *sum += value;
            }
        }
        if r.max(g).max(b) < 0.985 {
            let bright_bin = qicut_scope_bin(luma, bright_bins.len());
            bright_bins[bright_bin].count += 1;
            for (sum, value) in bright_bins[bright_bin].linear_rgb.iter_mut().zip(linear) {
                *sum += value;
            }
        }

        let hue_distance = ((hue - QICUT_OPENFILM_SKIN_HUE + 1.5).rem_euclid(1.0) - 0.5).abs();
        if hue_distance < 0.06 && (0.15..0.7).contains(&saturation) && (0.2..0.9).contains(&luma) {
            skin_count += 1;
            skin_hue_x += (2.0 * std::f64::consts::PI * hue).cos();
            skin_hue_y += (2.0 * std::f64::consts::PI * hue).sin();
        }

        analyzed_pixels += 1;
        luma_sum += luma;
        saturation_sum += saturation;
        saturation_histogram[saturation_bin] += 1;
        if r.max(g).max(b) >= 0.995 {
            clipped += 1;
        }
        if r.max(g).max(b) <= 0.01 {
            crushed += 1;
        }
    }

    if analyzed_pixels == 0 {
        return Err("scope frame contains no visible pixels".to_owned());
    }

    let total = analyzed_pixels as f64;
    let neutral_share = neutral_count as f64 / total;
    let (white_source, white_linear) = if neutral_count as f64 >= total * 0.01 {
        (
            QiCutWhiteEstimateSource::Neutrals,
            qicut_average_rgb(neutral_linear_rgb, neutral_count),
        )
    } else {
        let (rgb, count) = qicut_brightest_white(&bright_bins, analyzed_pixels);
        (
            QiCutWhiteEstimateSource::Brightest,
            qicut_average_rgb(rgb, count),
        )
    };
    let (kelvin, duv) = qicut_temperature_of_linear_rgb(white_linear);
    let (_, d65_duv) = qicut_temperature_of_xy(0.3127, 0.3290);
    let normalized_white = if white_linear[1] > 1e-12 {
        [
            white_linear[0] / white_linear[1],
            1.0,
            white_linear[2] / white_linear[1],
        ]
    } else {
        [1.0, 1.0, 1.0]
    };
    let median = qicut_histogram_percentile(&histogram_luma, analyzed_pixels, 0.5);
    let low = qicut_histogram_percentile(&histogram_luma, analyzed_pixels, 0.02);
    let high = qicut_histogram_percentile(&histogram_luma, analyzed_pixels, 0.98);
    let saturation_high =
        qicut_histogram_percentile_u64(&saturation_histogram, analyzed_pixels, 0.95);
    let skin_hue = (skin_count > 0)
        .then(|| (skin_hue_y.atan2(skin_hue_x) / (2.0 * std::f64::consts::PI)).rem_euclid(1.0));
    let skin_offset = skin_hue.map(|hue| {
        (((hue - QICUT_OPENFILM_SKIN_HUE + 1.5).rem_euclid(1.0) - 0.5) * 360.0 * 10.0).round()
            / 10.0
    });
    let vectorscope_average_rgb = vectorscope_rgb_sum
        .into_iter()
        .zip(&vectorscope)
        .map(|(sum, count)| {
            if *count == 0 {
                [0.0; 3]
            } else {
                let count = f64::from(*count);
                [
                    (sum[0] / count) as f32,
                    (sum[1] / count) as f32,
                    (sum[2] / count) as f32,
                ]
            }
        })
        .collect::<Vec<_>>();
    let skin_line_rgb = qicut_hsv_to_rgb(QICUT_OPENFILM_SKIN_HUE, 0.5, 1.0);
    Ok(QiCutColorScopes {
        scope_schema_version: 2,
        sampled_pixels: analyzed_pixels,
        histogram: QiCutColorHistogram {
            red: histogram_red,
            green: histogram_green,
            blue: histogram_blue,
            luma: histogram_luma,
        },
        waveform: QiCutColorWaveform {
            width: QICUT_SCOPE_WAVEFORM_WIDTH as u32,
            height: QICUT_SCOPE_WAVEFORM_HEIGHT as u32,
            luma: waveform_luma,
            red: waveform_red,
            green: waveform_green,
            blue: waveform_blue,
        },
        vectorscope: QiCutColorVectorscope {
            width: QICUT_SCOPE_VECTOR_SIZE as u32,
            height: QICUT_SCOPE_VECTOR_SIZE as u32,
            density: vectorscope,
            average_rgb: vectorscope_average_rgb,
            targets: QiCutVectorscopeTargets {
                red: qicut_vectorscope_point(1.0, 0.0, 0.0),
                yellow: qicut_vectorscope_point(1.0, 1.0, 0.0),
                green: qicut_vectorscope_point(0.0, 1.0, 0.0),
                cyan: qicut_vectorscope_point(0.0, 1.0, 1.0),
                blue: qicut_vectorscope_point(0.0, 0.0, 1.0),
                magenta: qicut_vectorscope_point(1.0, 0.0, 1.0),
                skin_line: [
                    QiCutVectorscopePoint {
                        x: (QICUT_SCOPE_VECTOR_SIZE / 2) as u32,
                        y: (QICUT_SCOPE_VECTOR_SIZE / 2) as u32,
                    },
                    qicut_vectorscope_point(skin_line_rgb[0], skin_line_rgb[1], skin_line_rgb[2]),
                ],
            },
        },
        measurements: QiCutColorMeasurements {
            rgb_mean: rgb_sum.map(|sum| sum / total),
            rgb_stddev: std::array::from_fn(|channel| {
                (rgb_squared_sum[channel] / total - (rgb_sum[channel] / total).powi(2))
                    .max(0.0)
                    .sqrt()
            }),
            luma_ire: QiCutIreMeasurements {
                mean: qicut_ire(luma_sum / total),
                median: qicut_ire(median),
                low: qicut_ire(low),
                high: qicut_ire(high),
            },
            clipped_fraction: clipped as f64 / total,
            crushed_fraction: crushed as f64 / total,
            white_balance: QiCutWhiteBalanceMeasurement {
                kelvin,
                tint: ((duv - d65_duv) / 0.0002).round() as i32,
                source: white_source,
                neutral_share,
                rgb: normalized_white,
            },
            saturation: QiCutSaturationMeasurement {
                mean: saturation_sum / total,
                high: saturation_high,
            },
            skin_tone: QiCutSkinMeasurement {
                share: skin_count as f64 / total,
                hue_degrees: skin_hue.map(|hue| (hue * 3600.0).round() / 10.0),
                offset_from_skin_line_degrees: skin_offset,
            },
            contrast: high - low,
        },
    })
}

fn qicut_increment(bins: &mut [u32], index: usize) {
    if let Some(value) = bins.get_mut(index) {
        *value = value.saturating_add(1);
    }
}

fn qicut_scope_bin(value: f64, bin_count: usize) -> usize {
    (value.clamp(0.0, 1.0) * (bin_count - 1) as f64).round() as usize
}

fn qicut_bt1886_decode(value: f64) -> f64 {
    value.powf(2.4)
}

fn qicut_hsv_hue_saturation(red: f64, green: f64, blue: f64) -> (f64, f64) {
    let maximum = red.max(green).max(blue);
    let minimum = red.min(green).min(blue);
    let chroma = maximum - minimum;
    let mut hue = 0.0;
    if chroma > 1e-9 {
        hue = if maximum == red {
            ((green - blue) / chroma) % 6.0
        } else if maximum == green {
            (blue - red) / chroma + 2.0
        } else {
            (red - green) / chroma + 4.0
        };
        hue = (hue / 6.0).rem_euclid(1.0);
    }
    (
        hue,
        if maximum > 1e-9 {
            chroma / maximum
        } else {
            0.0
        },
    )
}

fn qicut_hsv_to_rgb(hue: f64, saturation: f64, value: f64) -> [f64; 3] {
    let sector = (hue.rem_euclid(1.0) * 6.0).floor();
    let fraction = hue.rem_euclid(1.0) * 6.0 - sector;
    let low = value * (1.0 - saturation);
    let falling = value * (1.0 - saturation * fraction);
    let rising = value * (1.0 - saturation * (1.0 - fraction));
    match sector as u32 % 6 {
        0 => [value, rising, low],
        1 => [falling, value, low],
        2 => [low, value, rising],
        3 => [low, falling, value],
        4 => [rising, low, value],
        _ => [value, low, falling],
    }
}

fn qicut_vectorscope_point(red: f64, green: f64, blue: f64) -> QiCutVectorscopePoint {
    let luma = QICUT_BT709_LUMA[0] * red + QICUT_BT709_LUMA[1] * green + QICUT_BT709_LUMA[2] * blue;
    let cb = (blue - luma) / 1.8556;
    let cr = (red - luma) / 1.5748;
    let x = ((cb / 0.5 + 1.0) * 0.5 * (QICUT_SCOPE_VECTOR_SIZE - 1) as f64)
        .round()
        .clamp(0.0, (QICUT_SCOPE_VECTOR_SIZE - 1) as f64) as u32;
    let y = ((1.0 - (cr / 0.5 + 1.0) * 0.5) * (QICUT_SCOPE_VECTOR_SIZE - 1) as f64)
        .round()
        .clamp(0.0, (QICUT_SCOPE_VECTOR_SIZE - 1) as f64) as u32;
    QiCutVectorscopePoint { x, y }
}

fn qicut_average_rgb(rgb: [f64; 3], count: u64) -> [f64; 3] {
    if count == 0 {
        return [0.0; 3];
    }
    rgb.map(|value| value / count as f64)
}

fn qicut_brightest_white(bins: &[QiCutBrightBin], pixel_count: u64) -> ([f64; 3], u64) {
    let eligible = bins.iter().map(|bin| bin.count).sum::<u64>();
    let target_count = ((eligible as f64 * 0.03).round() as u64).max(1);
    let mut selected_count = 0_u64;
    let mut rgb = [0.0_f64; 3];
    for bin in bins.iter().rev() {
        if bin.count == 0 {
            continue;
        }
        let take = bin.count.min(target_count.saturating_sub(selected_count));
        let fraction = take as f64 / bin.count as f64;
        for (sum, value) in rgb.iter_mut().zip(bin.linear_rgb) {
            *sum += value * fraction;
        }
        selected_count += take;
        if selected_count >= target_count {
            break;
        }
    }
    if selected_count == 0 {
        let fallback_count = pixel_count.max(1);
        return ([0.0; 3], fallback_count);
    }
    (rgb, selected_count)
}

fn qicut_histogram_percentile(histogram: &[u32], total: u64, percentile: f64) -> f64 {
    let histogram = histogram
        .iter()
        .map(|count| u64::from(*count))
        .collect::<Vec<_>>();
    qicut_histogram_percentile_u64(&histogram, total, percentile)
}

fn qicut_histogram_percentile_u64(histogram: &[u64], total: u64, percentile: f64) -> f64 {
    let target = ((total.saturating_sub(1) as f64 * percentile).round() as u64).min(total - 1);
    let mut accumulated = 0_u64;
    for (bin, count) in histogram.iter().enumerate() {
        accumulated += count;
        if accumulated > target {
            return bin as f64 / (histogram.len() - 1) as f64;
        }
    }
    0.0
}

fn qicut_ire(value: f64) -> f64 {
    (value * 1000.0).round() / 10.0
}

fn qicut_temperature_of_linear_rgb(rgb: [f64; 3]) -> (u32, f64) {
    let xyz = [
        0.4123907993 * rgb[0] + 0.3575843394 * rgb[1] + 0.1804807884 * rgb[2],
        0.2126390059 * rgb[0] + 0.7151686788 * rgb[1] + 0.0721923154 * rgb[2],
        0.0193308187 * rgb[0] + 0.1191947798 * rgb[1] + 0.9505321522 * rgb[2],
    ];
    let sum = xyz.iter().sum::<f64>();
    if sum <= 1e-12 {
        return (6500, 0.0);
    }
    qicut_temperature_of_xy(xyz[0] / sum, xyz[1] / sum)
}

fn qicut_temperature_of_xy(x: f64, y: f64) -> (u32, f64) {
    let (u0, v0) = qicut_xy_to_uv(x, y);
    let mut best_mired = 153.5_f64;
    let mut least_distance = f64::INFINITY;
    let mut mired = 40.0;
    while mired <= 600.0 {
        let (locus_x, locus_y) = qicut_white_of(1_000_000.0 / mired);
        let (u, v) = qicut_xy_to_uv(locus_x, locus_y);
        let distance = (u - u0).powi(2) + (v - v0).powi(2);
        if distance < least_distance {
            least_distance = distance;
            best_mired = mired;
        }
        mired += 0.5;
    }
    let best_kelvin = 1_000_000.0 / best_mired;
    let (locus_x, locus_y) = qicut_white_of(best_kelvin);
    let (u, v) = qicut_xy_to_uv(locus_x, locus_y);
    let (ahead_x, ahead_y) = qicut_white_of(best_kelvin + 10.0);
    let (ahead_u, ahead_v) = qicut_xy_to_uv(ahead_x, ahead_y);
    let mut normal_u = -(ahead_v - v);
    let mut normal_v = ahead_u - u;
    if normal_v < 0.0 {
        normal_u = -normal_u;
        normal_v = -normal_v;
    }
    let side = match ((u0 - u) * normal_u + (v0 - v) * normal_v).signum() {
        0.0 => 1.0,
        value => value,
    };
    (best_kelvin.round() as u32, side * least_distance.sqrt())
}

fn qicut_white_of(kelvin: f64) -> (f64, f64) {
    let temperature = kelvin.clamp(1667.0, 25_000.0);
    let x = if temperature <= 4000.0 {
        -0.2661239e9 / temperature.powi(3) - 0.2343589e6 / temperature.powi(2)
            + 0.8776956e3 / temperature
            + 0.179910
    } else {
        -3.0258469e9 / temperature.powi(3)
            + 2.1070379e6 / temperature.powi(2)
            + 0.2226347e3 / temperature
            + 0.240390
    };
    let y = if temperature <= 2222.0 {
        -1.1063814 * x.powi(3) - 1.34811020 * x.powi(2) + 2.18555832 * x - 0.20219683
    } else if temperature <= 4000.0 {
        -0.9549476 * x.powi(3) - 1.37418593 * x.powi(2) + 2.09137015 * x - 0.16748867
    } else {
        3.0817580 * x.powi(3) - 5.87338670 * x.powi(2) + 3.75112997 * x - 0.37001483
    };
    (x, y)
}

fn qicut_xy_to_uv(x: f64, y: f64) -> (f64, f64) {
    let denominator = -2.0 * x + 12.0 * y + 3.0;
    (4.0 * x / denominator, 6.0 * y / denominator)
}

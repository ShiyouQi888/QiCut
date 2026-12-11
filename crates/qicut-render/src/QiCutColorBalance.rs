//! Bounded OpenFilm-style automatic white-balance and exposure recommendations.

use super::{QiCutColorScopesResult, QiCutWhiteEstimateSource};
use qicut_project::QiCutColorAdjust;
use serde::Serialize;

const QICUT_BALANCE_MIDDLE_LOW: f64 = 0.33;
const QICUT_BALANCE_MIDDLE_HIGH: f64 = 0.52;
const QICUT_BALANCE_MIDDLE_TARGET: f64 = 0.42;
const QICUT_BALANCE_HEADROOM: f64 = 0.94;
const QICUT_BALANCE_REFERENCE_KELVIN: f64 = 6500.0;
const QICUT_BALANCE_KELVIN_PER_SLIDER_UNIT: f64 = 35.0;
const QICUT_WHITE_BALANCE_POINT_WARM_STOPS: f64 = 0.4;
const QICUT_WHITE_BALANCE_POINT_TINT_STOPS: f64 = 0.3;
const QICUT_WHITE_BALANCE_POINT_MIN_SIGNAL: f64 = 1.0e-4;
const QICUT_WHITE_BALANCE_POINT_TOLERANCE_STOPS: f64 = 0.004;
pub const QICUT_WHITE_BALANCE_POINT_MAX_ITERATIONS: u8 = 8;

#[derive(Clone, Debug, Serialize)]
pub struct QiCutColorBalanceAnalysis {
    pub sample_times_us: [u64; 3],
    pub white_balance_kelvin: u32,
    pub white_balance_tint: i32,
    pub white_balance_applied: bool,
    pub median_ire: f64,
    pub high_ire: f64,
    pub temperature_delta: f64,
    pub tint_delta: f64,
    pub exposure_delta_stops: f64,
    pub color_adjust: QiCutColorAdjust,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutPointWhiteBalanceAnalysis {
    pub time_us: u64,
    pub x_percent: f64,
    pub y_percent: f64,
    pub sample_pixels: u32,
    pub sample_rgb_before: [f64; 3],
    pub sample_rgb_after: [f64; 3],
    pub iterations: u8,
    pub temperature_delta: f64,
    pub tint_delta: f64,
    pub color_adjust: QiCutColorAdjust,
}

/// Convert one display-referred neutral-point sample into an OpenFilm-style
/// temperature/tint correction step. The caller re-renders between steps so
/// non-linear effects in the shared graph are included in the next estimate.
pub fn qicut_white_balance_point_step(sample_rgb: [f64; 3]) -> Result<(f64, f64), String> {
    if sample_rgb
        .iter()
        .any(|channel| !channel.is_finite() || !(0.0..=1.0).contains(channel))
    {
        return Err("white-balance point sample must be finite normalized RGB".to_owned());
    }
    if sample_rgb
        .iter()
        .all(|channel| *channel <= QICUT_WHITE_BALANCE_POINT_MIN_SIGNAL)
    {
        return Err("white-balance point is too dark to estimate a neutral color".to_owned());
    }
    let green = sample_rgb[1].max(QICUT_WHITE_BALANCE_POINT_MIN_SIGNAL);
    let red_stops = (sample_rgb[0].max(QICUT_WHITE_BALANCE_POINT_MIN_SIGNAL) / green).log2();
    let blue_stops = (sample_rgb[2].max(QICUT_WHITE_BALANCE_POINT_MIN_SIGNAL) / green).log2();
    if red_stops.abs() < QICUT_WHITE_BALANCE_POINT_TOLERANCE_STOPS
        && blue_stops.abs() < QICUT_WHITE_BALANCE_POINT_TOLERANCE_STOPS
    {
        return Ok((0.0, 0.0));
    }
    let temperature_delta =
        (blue_stops - red_stops) / (2.0 * QICUT_WHITE_BALANCE_POINT_WARM_STOPS) * 100.0;
    let tint_delta =
        -((red_stops + blue_stops) / 2.0) / QICUT_WHITE_BALANCE_POINT_TINT_STOPS * 100.0;
    if !temperature_delta.is_finite() || !tint_delta.is_finite() {
        return Err("white-balance point correction produced a non-finite value".to_owned());
    }
    Ok((temperature_delta, tint_delta))
}

pub fn qicut_recommend_color_balance(
    samples: &[QiCutColorScopesResult],
    sample_times_us: [u64; 3],
    current: &QiCutColorAdjust,
) -> Result<QiCutColorBalanceAnalysis, String> {
    if samples.len() != sample_times_us.len() {
        return Err("color balance requires one analyzed frame at each sample time".to_owned());
    }
    if samples.is_empty() {
        return Err("color balance produced no analyzed frames".to_owned());
    }
    let first = &samples[0];
    if samples
        .iter()
        .zip(sample_times_us)
        .any(|(sample, expected_time_us)| {
            sample.project_id != first.project_id
                || sample.project_revision != first.project_revision
                || sample.sequence_id != first.sequence_id
                || sample.clip_id != first.clip_id
                || sample.time_us != expected_time_us
        })
    {
        return Err(
            "color balance samples must belong to the same clip snapshot and sample times"
                .to_owned(),
        );
    }
    samples.iter().try_for_each(|sample| {
        if sample.scopes.sampled_pixels == 0 {
            Err("color balance encountered a frame with no visible pixels".to_owned())
        } else {
            Ok(())
        }
    })?;
    let mut neutrals = samples
        .iter()
        .filter(|sample| {
            matches!(
                sample.scopes.measurements.white_balance.source,
                QiCutWhiteEstimateSource::Neutrals
            )
        })
        .map(|sample| {
            (
                f64::from(sample.scopes.measurements.white_balance.kelvin),
                f64::from(sample.scopes.measurements.white_balance.tint),
            )
        })
        .collect::<Vec<_>>();
    neutrals.sort_by(|left, right| left.0.total_cmp(&right.0));
    let white_balance_applied = neutrals.len() >= 2;
    let (kelvin, tint) = if white_balance_applied {
        let middle = neutrals.len() / 2;
        let mut tints = neutrals.iter().map(|(_, tint)| *tint).collect::<Vec<_>>();
        tints.sort_by(f64::total_cmp);
        (neutrals[middle].0, tints[middle])
    } else {
        (QICUT_BALANCE_REFERENCE_KELVIN, 0.0)
    };
    let median_ire =
        qicut_median_scope_value(samples, |sample| sample.scopes.measurements.luma_ire.median);
    let high_ire =
        qicut_median_scope_value(samples, |sample| sample.scopes.measurements.luma_ire.high);
    if [kelvin, tint, median_ire, high_ire]
        .iter()
        .any(|value| !value.is_finite())
        || kelvin <= 0.0
        || !(0.0..=100.0).contains(&median_ire)
        || !(0.0..=100.0).contains(&high_ire)
    {
        return Err(
            "color-balance measurements are outside the supported display-referred range"
                .to_owned(),
        );
    }

    // Positive Duv is green-side error; QiCut's positive tint control reduces green.
    // Temperature sensitivity is a bounded SDR heuristic, not an ACEScct conversion.
    let requested_temperature_delta = if white_balance_applied {
        ((kelvin - QICUT_BALANCE_REFERENCE_KELVIN) / QICUT_BALANCE_KELVIN_PER_SLIDER_UNIT)
            .clamp(-100.0, 100.0)
    } else {
        0.0
    };
    let requested_tint_delta = if white_balance_applied {
        tint.clamp(-100.0, 100.0)
    } else {
        0.0
    };
    let median = (median_ire / 100.0).clamp(1.0e-4, 1.0);
    let high = (high_ire / 100.0).clamp(1.0e-4, 1.0);
    let target = if !(QICUT_BALANCE_MIDDLE_LOW..=QICUT_BALANCE_MIDDLE_HIGH).contains(&median) {
        QICUT_BALANCE_MIDDLE_TARGET
    } else {
        median
    };
    let linear = |value: f64| value.max(1.0e-4).powf(2.4);
    let mut exposure_delta_stops = (linear(target) / linear(median)).log2();
    if linear(high) * 2.0_f64.powf(exposure_delta_stops) > linear(QICUT_BALANCE_HEADROOM) {
        exposure_delta_stops =
            exposure_delta_stops.min((linear(QICUT_BALANCE_HEADROOM) / linear(high)).log2());
    }
    exposure_delta_stops = exposure_delta_stops.clamp(-4.0, 4.0);

    let color_adjust = QiCutColorAdjust {
        temperature: (current.temperature + requested_temperature_delta).clamp(-100.0, 100.0),
        tint: (current.tint + requested_tint_delta).clamp(-100.0, 100.0),
        exposure: (current.exposure + exposure_delta_stops).clamp(-4.0, 4.0),
        ..current.clone()
    };
    let temperature_delta = color_adjust.temperature - current.temperature;
    let tint_delta = color_adjust.tint - current.tint;
    exposure_delta_stops = color_adjust.exposure - current.exposure;
    Ok(QiCutColorBalanceAnalysis {
        sample_times_us,
        white_balance_kelvin: kelvin.round().clamp(1000.0, 40_000.0) as u32,
        white_balance_tint: tint.round().clamp(-100.0, 100.0) as i32,
        white_balance_applied,
        median_ire,
        high_ire,
        temperature_delta,
        tint_delta,
        exposure_delta_stops,
        color_adjust,
    })
}

fn qicut_median_scope_value(
    samples: &[QiCutColorScopesResult],
    value: impl Fn(&QiCutColorScopesResult) -> f64,
) -> f64 {
    let mut values = samples.iter().map(value).collect::<Vec<_>>();
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

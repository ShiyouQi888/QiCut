//! Display-referred RGB statistics and matching coefficients shared by QiCut clients.

use super::QiCutColorScopesResult;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QiCutColorMatchReference<'a> {
    Clip(&'a str),
    ImageAsset(&'a str),
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutColorMatchMoments {
    pub mean: [f64; 3],
    pub standard_deviation: [f64; 3],
    pub sampled_pixels: u64,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutColorMatchGrade {
    pub slope: [f64; 3],
    pub offset: [f64; 3],
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutColorMatchAnalysis {
    pub source_sample_times_us: [u64; 3],
    pub reference_sample_times_us: Vec<u64>,
    pub source: QiCutColorMatchMoments,
    pub reference: QiCutColorMatchMoments,
    pub grade: QiCutColorMatchGrade,
}

pub fn qicut_color_match_sample_times(start_us: u64, duration_us: u64) -> Result<[u64; 3], String> {
    if duration_us == 0 {
        return Err("color matching requires a clip with a positive timeline duration".to_owned());
    }
    let sample_time = |numerator: u128| {
        let offset = (u128::from(duration_us) * numerator / 4).min(u128::from(duration_us - 1));
        let offset = u64::try_from(offset)
            .map_err(|_| "color-match sample offset exceeds the timeline range")?;
        start_us
            .checked_add(offset)
            .ok_or("color-match sample time exceeds the timeline range")
    };
    Ok([sample_time(1)?, sample_time(2)?, sample_time(3)?])
}

pub fn qicut_aggregate_color_match_moments(
    samples: &[QiCutColorScopesResult],
) -> Result<QiCutColorMatchMoments, String> {
    if samples.is_empty() {
        return Err("color matching produced no analyzed frames".to_owned());
    }
    let sampled_pixels = samples.iter().try_fold(0_u64, |total, sample| {
        if sample.scopes.sampled_pixels == 0 {
            return Err("color matching encountered a frame with no visible pixels".to_owned());
        }
        total
            .checked_add(sample.scopes.sampled_pixels)
            .ok_or_else(|| "color-match pixel count overflowed".to_owned())
    })?;
    let total = sampled_pixels as f64;
    let mut mean = [0.0_f64; 3];
    for sample in samples {
        let weight = sample.scopes.sampled_pixels as f64;
        for (channel, value) in mean.iter_mut().zip(sample.scopes.measurements.rgb_mean) {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(
                    "color-match RGB means must be finite and normalized to 0..1".to_owned(),
                );
            }
            *channel += value * weight;
        }
    }
    mean.iter_mut().for_each(|value| *value /= total);

    let mut variance = [0.0_f64; 3];
    for sample in samples {
        let weight = sample.scopes.sampled_pixels as f64;
        for channel in 0..3 {
            let sample_mean = sample.scopes.measurements.rgb_mean[channel];
            let sample_stddev = sample.scopes.measurements.rgb_stddev[channel];
            if !sample_stddev.is_finite() || !(0.0..=1.0).contains(&sample_stddev) {
                return Err(
                    "color-match RGB standard deviations must be finite and normalized to 0..1"
                        .to_owned(),
                );
            }
            let mean_delta = sample_mean - mean[channel];
            variance[channel] += (sample_stddev.powi(2) + mean_delta.powi(2)) * weight;
        }
    }
    let standard_deviation = variance.map(|value| (value / total).max(0.0).sqrt());
    Ok(QiCutColorMatchMoments {
        mean,
        standard_deviation,
        sampled_pixels,
    })
}

pub fn qicut_color_match_grade(
    source: QiCutColorMatchMoments,
    reference: QiCutColorMatchMoments,
) -> Result<QiCutColorMatchGrade, String> {
    let slope = std::array::from_fn(|channel| {
        let source_spread = source.standard_deviation[channel];
        if source_spread > 1.0e-4 {
            (reference.standard_deviation[channel] / source_spread).clamp(0.6, 1.7)
        } else {
            1.0
        }
    });
    let offset = std::array::from_fn(|channel| {
        reference.mean[channel] - source.mean[channel] * slope[channel]
    });
    if slope
        .iter()
        .chain(offset.iter())
        .any(|value| !value.is_finite())
    {
        return Err("color-match coefficient calculation produced a non-finite value".to_owned());
    }
    Ok(QiCutColorMatchGrade { slope, offset })
}

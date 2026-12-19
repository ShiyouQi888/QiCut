//! Shared native timeline waveform sizing for QiCut audio and video clips.

pub(super) fn qicut_timeline_waveform_peak_height(row_height_px: i32) -> f32 {
    row_height_px.saturating_sub(8).max(1) as f32
}

/// Expand quiet source peaks for timeline readability while preserving silence and clip gain.
pub(super) fn qicut_timeline_waveform_display_level(peak_amplitude: f32, volume: f32) -> f32 {
    let peak = if peak_amplitude.is_finite() {
        peak_amplitude.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let volume = if volume.is_finite() {
        volume.clamp(0.0, 5.0)
    } else {
        0.0
    };
    (peak * volume).sqrt().min(1.0)
}

use qicut_render::QiCutWaveformPoint;
use std::ops::Range;

/// Map clip-local timeline offsets to trimmed source time, including constant retiming.
pub(super) fn visible_source(source: Range<u64>, duration: u64, visible: Range<u64>) -> (u64, u64) {
    let span = u128::from(source.end.saturating_sub(source.start));
    let scale = |offset: u64| span * u128::from(offset.min(duration));
    let divisor = u128::from(duration.max(1));
    (
        source.start + (scale(visible.start) / divisor) as u64,
        source.start + scale(visible.end).div_ceil(divisor) as u64,
    )
}

pub(super) fn peak_columns(
    points: &[QiCutWaveformPoint],
    source: Range<u64>,
    width: usize,
) -> Vec<Option<(f32, f32)>> {
    let mut columns = vec![None; width];
    let span = u128::from(source.end.saturating_sub(source.start));
    if span == 0 || width == 0 {
        return columns;
    }
    let project = |time: u64| u128::from(time - source.start) * width as u128;
    for point in points {
        let start = point.start_us.max(source.start);
        let end = point.end_us.min(source.end);
        if start >= end || !point.min_amplitude.is_finite() || !point.max_amplitude.is_finite() {
            continue;
        }
        let left = (project(start) / span) as usize;
        let right = project(end).div_ceil(span) as usize;
        let low = point.min_amplitude.clamp(-1.0, 1.0);
        let high = point.max_amplitude.clamp(-1.0, 1.0);
        for column in &mut columns[left..right] {
            let bounds = column.get_or_insert((low, high));
            bounds.0 = bounds.0.min(low);
            bounds.1 = bounds.1.max(high);
        }
    }
    columns
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trimmed_double_speed_viewport() {
        assert_eq!(visible_source(500..2500, 1000, 250..750), (1000, 2000));
        assert_eq!(visible_source(10..15, 3, 1..2), (11, 14));
        assert_eq!(
            visible_source(0..u64::MAX, u64::MAX, 0..u64::MAX),
            (0, u64::MAX)
        );
    }
    #[test]
    fn zoom_preserves_intervals_silence_and_extrema() {
        let peak = |start_us, end_us, level: f32| QiCutWaveformPoint {
            start_us,
            end_us,
            min_amplitude: -level,
            max_amplitude: level,
            rms_amplitude: 0.0,
        };
        let points = [peak(0, 10, 1.0), peak(5, 20, 0.5), peak(25, 40, 0.75)];
        let a = Some((-0.5, 0.5));
        let b = Some((-0.75, 0.75));
        assert_eq!(peak_columns(&points, 10..30, 4), [a, a, None, b]);
        assert_eq!(peak_columns(&points, 10..30, 1), [b]);
    }
}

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
use std::path::Path;

use super::qicut_editor::QiCutDesktopState;

const QICUT_WAVEFORM_PEAK_REFERENCE_CACHE_LIMIT: usize = 2048;
pub(super) const QICUT_WAVEFORM_NORMALIZED_PEAK_LEVEL: f32 = 0.42;

/// Resolve a stable per-clip display reference from the analyzed source interval.
/// This only normalizes timeline drawing; renderer and playback amplitudes are unchanged.
pub(super) fn qicut_clip_peak_reference(
    state: &QiCutDesktopState,
    project_path: &Path,
    asset_id: &str,
    relative_path: &str,
    source: Range<u64>,
    points: &[QiCutWaveformPoint],
) -> f32 {
    let key = (
        project_path.to_owned(),
        asset_id.to_owned(),
        relative_path.to_owned(),
        source.start,
        source.end,
    );
    if let Ok(cache) = state.waveform_peak_reference_cache.lock()
        && let Some(reference) = cache.get(&key)
    {
        return *reference;
    }

    let reference = qicut_source_peak(points, source);
    if let Ok(mut cache) = state.waveform_peak_reference_cache.lock() {
        if cache.len() >= QICUT_WAVEFORM_PEAK_REFERENCE_CACHE_LIMIT
            && let Some(oldest_key) = cache.keys().next().cloned()
        {
            cache.remove(&oldest_key);
        }
        cache.insert(key, reference);
    }
    reference
}

pub(super) fn qicut_invalidate_clip_peak_references(
    state: &QiCutDesktopState,
    project_path: &Path,
    asset_id: &str,
    relative_path: &str,
) {
    if let Ok(mut cache) = state.waveform_peak_reference_cache.lock() {
        cache.retain(|(path, cached_asset_id, cached_relative_path, _, _), _| {
            path != project_path
                || cached_asset_id != asset_id
                || cached_relative_path != relative_path
        });
    }
}

fn qicut_source_peak(points: &[QiCutWaveformPoint], source: Range<u64>) -> f32 {
    if source.start >= source.end {
        return 0.0;
    }
    let start = points.partition_point(|point| point.end_us <= source.start);
    points[start..]
        .iter()
        .take_while(|point| point.start_us < source.end)
        .filter(|point| point.min_amplitude.is_finite() && point.max_amplitude.is_finite())
        .map(|point| {
            point
                .min_amplitude
                .abs()
                .max(point.max_amplitude.abs())
                .clamp(0.0, 1.0)
        })
        .fold(0.0, f32::max)
}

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

#[cfg(test)]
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

/// Project window RMS energy into display columns for a readable audio envelope.
/// Source peaks remain the normalization reference; per-window peaks are too dense to draw
/// directly at timeline zoom levels because even quiet music bins contain short transients.
pub(super) fn qicut_rms_columns(
    points: &[QiCutWaveformPoint],
    source: Range<u64>,
    width: usize,
) -> Vec<Option<f32>> {
    let mut columns = vec![None; width];
    let span = u128::from(source.end.saturating_sub(source.start));
    if span == 0 || width == 0 {
        return columns;
    }
    let project = |time: u64| u128::from(time - source.start) * width as u128;
    for point in points {
        let start = point.start_us.max(source.start);
        let end = point.end_us.min(source.end);
        if start >= end || !point.rms_amplitude.is_finite() {
            continue;
        }
        let left = (project(start) / span) as usize;
        let right = project(end).div_ceil(span) as usize;
        let rms = point.rms_amplitude.clamp(0.0, 1.0);
        for column in &mut columns[left..right] {
            *column = Some(column.unwrap_or(0.0_f32).max(rms));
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

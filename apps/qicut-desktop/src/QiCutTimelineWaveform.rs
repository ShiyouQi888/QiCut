//! Shared native timeline waveform sizing for QiCut audio and video clips.

pub(super) fn qicut_timeline_waveform_peak_height(row_height_px: i32) -> f32 {
    (row_height_px.saturating_sub(8).max(2) as f32 * 0.42).max(1.0)
}

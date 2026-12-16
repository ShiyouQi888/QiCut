//! Shared sequence contact-sheet rendering for CLI and MCP.
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage, imageops::FilterType};
use qicut_core::QiCutProjectStore;
use qicut_project::QiCutSequence;
use qicut_render::QiCutRenderEngine;
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) struct QiCutLookRequest<'a> {
    pub manifest: &'a std::path::Path,
    pub expected_revision: Option<u64>,
    pub sequence_id: Option<&'a str>,
    pub requested_times_us: &'a [u64],
    pub from_us: Option<u64>,
    pub to_us: Option<u64>,
    pub count: usize,
    pub output_name: &'a str,
    pub overwrite: bool,
    pub verify_repeat: bool,
    pub measure_audio: bool,
}

pub(crate) async fn qicut_look(request: QiCutLookRequest<'_>) -> anyhow::Result<serde_json::Value> {
    anyhow::ensure!(
        (1..=200).contains(&request.count),
        "--count must be between 1 and 200"
    );
    anyhow::ensure!(
        request.from_us.is_some() == request.to_us.is_some(),
        "--from-us and --to-us must be provided together"
    );
    let store = QiCutProjectStore::open(request.manifest)?;
    let project = store.snapshot()?;
    anyhow::ensure!(
        request
            .expected_revision
            .is_none_or(|revision| revision == project.revision),
        "project revision changed"
    );
    let sequence = request
        .sequence_id
        .and_then(|sequence_id| {
            project
                .sequences
                .iter()
                .find(|sequence| sequence.id == sequence_id)
        })
        .or_else(|| {
            request
                .sequence_id
                .is_none()
                .then(|| project.sequences.first())
                .flatten()
        })
        .ok_or_else(|| {
            anyhow::anyhow!(
                "the requested sequence was not found; choose a sequence_id from qicut inspect"
            )
        })?;
    let duration_us = qicut_sequence_duration_us(sequence);
    anyhow::ensure!(
        duration_us > 0,
        "the selected sequence has no renderable duration"
    );
    let sample_times = qicut_look_sample_times(
        duration_us,
        request.requested_times_us,
        request.from_us,
        request.to_us,
        request.count,
    )?;
    let audio_measurement = if request.measure_audio {
        let engine = QiCutRenderEngine::from_environment();
        Some(
            engine
                .analyze_sequence_loudness(
                    &store,
                    &project,
                    &sequence.id,
                    request.from_us,
                    request.to_us,
                )
                .await?,
        )
    } else {
        None
    };
    let output_path = store.resolve_export_path(&format!("exports/{}", request.output_name))?;
    anyhow::ensure!(
        request.overwrite || !output_path.exists(),
        "output already exists; pass --overwrite to replace it: {}",
        output_path.display()
    );
    let job_stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let mut temporary_frames = Vec::with_capacity(sample_times.len());
    let mut repeat_check = None;
    let mut measurements = Vec::with_capacity(sample_times.len());
    let mut previous_luma: Option<Vec<u8>> = None;
    let render_result: anyhow::Result<RgbaImage> = async {
        let columns = 3_u32.min(sample_times.len() as u32).max(1);
        let rows = (sample_times.len() as u32).div_ceil(columns);
        let tile_width = 320_u32;
        let image_height = 180_u32;
        let label_height = 24_u32;
        let mut contact_sheet = RgbaImage::from_pixel(
            columns * tile_width,
            rows * (image_height + label_height),
            Rgba([19, 21, 26, 255]),
        );
        let engine = QiCutRenderEngine::from_environment();
        for (index, time_us) in sample_times.iter().enumerate() {
            let frame_name = format!(".QiCut-look-{job_stamp}-{index:03}.png");
            let frame_path = store.resolve_export_path(&format!("exports/{frame_name}"))?;
            temporary_frames.push(frame_path.clone());
            engine
                .render_frame(
                    &store,
                    &project,
                    &sequence.id,
                    *time_us,
                    &format!("exports/{frame_name}"),
                    true,
                )
                .await?;
            let frame = image::open(&frame_path)?.to_rgba8();
            let (measurement, luma) =
                qicut_measure_look_sample(&frame, *time_us, previous_luma.as_deref());
            measurements.push(measurement);
            previous_luma = Some(luma);
            if index == 0 && request.verify_repeat {
                let repeat_name = format!(".QiCut-look-{job_stamp}-repeat.png");
                let repeat_path = store.resolve_export_path(&format!("exports/{repeat_name}"))?;
                temporary_frames.push(repeat_path.clone());
                engine
                    .render_frame(
                        &store,
                        &project,
                        &sequence.id,
                        *time_us,
                        &format!("exports/{repeat_name}"),
                        true,
                    )
                    .await?;
                let repeated = image::open(repeat_path)?.to_rgba8();
                repeat_check = Some(qicut_compare_look_frames(&frame, &repeated, *time_us));
            }
            let tile = qicut_fit_look_tile(&frame, tile_width, image_height);
            let column = index as u32 % columns;
            let row = index as u32 / columns;
            let x = column * tile_width;
            let y = row * (image_height + label_height);
            let tile_x = x + (tile_width - tile.width()) / 2;
            let tile_y = y + (image_height - tile.height()) / 2;
            image::imageops::overlay(
                &mut contact_sheet,
                &tile,
                i64::from(tile_x),
                i64::from(tile_y),
            );
            qicut_draw_time_label(
                &mut contact_sheet,
                x + 8,
                y + image_height + 8,
                &qicut_format_time_us(*time_us),
            );
        }
        Ok(contact_sheet)
    }
    .await;
    for frame_path in temporary_frames {
        let _ = std::fs::remove_file(frame_path);
    }
    let contact_sheet = render_result?;
    let output_width = contact_sheet.width();
    let output_height = contact_sheet.height();
    let output_parent = output_path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("resolved output path has no parent directory"))?;
    let mut temporary = tempfile::Builder::new()
        .prefix(".QiCut-look-output-")
        .suffix(".png")
        .tempfile_in(output_parent)?;
    DynamicImage::ImageRgba8(contact_sheet).write_to(&mut temporary, ImageFormat::Png)?;
    temporary.as_file().sync_all()?;
    if request.overwrite {
        temporary.persist(&output_path)?;
    } else {
        temporary.persist_noclobber(&output_path)?;
    }
    Ok(serde_json::json!({
        "product": "QiCut",
        "project_revision": project.revision,
        "sequence_id": sequence.id,
        "sequence_duration_us": duration_us,
        "sample_times_us": sample_times,
        "output": output_path,
        "width": output_width,
        "height": output_height,
        "frames": sample_times.len(),
        "sample_measurements": measurements,
        "audio_measurement": audio_measurement,
        "repeat_check": repeat_check
    }))
}

fn qicut_measure_look_sample(
    frame: &RgbaImage,
    time_us: u64,
    previous: Option<&[u8]>,
) -> (serde_json::Value, Vec<u8>) {
    let small = image::imageops::resize(frame, 64, 36, FilterType::Triangle);
    let luma: Vec<u8> = small
        .pixels()
        .map(|p| {
            let [r, g, b, _] = p.0;
            ((54 * u32::from(r) + 183 * u32::from(g) + 19 * u32::from(b) + 128) / 256) as u8
        })
        .collect();
    let mean = luma.iter().map(|&v| f64::from(v)).sum::<f64>() / luma.len() as f64;
    let black_fraction = luma.iter().filter(|&&v| v <= 13).count() as f64 / luma.len() as f64;
    let difference = previous.filter(|p| p.len() == luma.len()).map(|p| {
        p.iter()
            .zip(&luma)
            .map(|(&a, &b)| f64::from(a.abs_diff(b)))
            .sum::<f64>()
            / luma.len() as f64
    });
    (
        serde_json::json!({"time_us": time_us, "mean_luma": mean,
        "black_fraction": black_fraction, "mostly_black": black_fraction >= 0.98,
        "mean_absolute_luma_difference": difference}),
        luma,
    )
}

/// Scan the rendered sequence at its native frame rate with bounded memory.
pub(crate) async fn qicut_watch_sequence(
    store: &QiCutProjectStore,
    project: &qicut_project::QiCutProject,
    sequence_id: &str,
) -> anyhow::Result<serde_json::Value> {
    let sequence = project
        .sequences
        .iter()
        .find(|s| s.id == sequence_id)
        .ok_or_else(|| anyhow::anyhow!("sequence not found"))?;
    let duration = qicut_sequence_duration_us(sequence);
    anyhow::ensure!(
        duration > 0 && duration <= 600_000_000,
        "sequence watch requires a duration of at most 600 seconds"
    );
    let rate = sequence.frame_rate;
    anyhow::ensure!(
        rate.is_valid()
            && u128::from(duration) * u128::from(rate.numerator)
                <= 36_000 * 1_000_000 * u128::from(rate.denominator),
        "sequence watch is limited to 36000 frames"
    );
    let engine = QiCutRenderEngine::from_environment();
    let session = engine
        .prepare_render_session(store, project, sequence_id)
        .await?;
    let mut stream = engine.render_session_analysis_stream(&session).await?;
    let mut detector = QiCutWatchDetector::default();
    let mut frames = 0_u64;
    while let Some(frame) = stream.next_frame().await? {
        let mut luma = Vec::with_capacity(64 * 36);
        for y in 0..36_u32 {
            for x in 0..64_u32 {
                let sx = (x * frame.width / 64).min(frame.width - 1);
                let sy = (y * frame.height / 36).min(frame.height - 1);
                let i = ((u64::from(sy) * u64::from(frame.width) + u64::from(sx)) * 4) as usize;
                let p = &frame.bgra_pixels[i..i + 4];
                luma.push(
                    ((19 * u32::from(p[0]) + 183 * u32::from(p[1]) + 54 * u32::from(p[2]) + 128)
                        / 256) as u8,
                );
            }
        }
        detector.push(frame.presentation_time_us, luma);
        frames += 1;
    }
    let findings = detector.finish(duration);
    Ok(
        serde_json::json!({"project_revision": project.revision, "sequence_id": sequence_id,
        "frames": frames, "duration_us": duration, "findings": findings}),
    )
}

#[derive(Default)]
struct QiCutWatchDetector {
    previous: Option<Vec<u8>>,
    before_previous: Option<Vec<u8>>,
    previous_time: u64,
    dark_start: Option<u64>,
    still_start: Option<u64>,
    still_reference: Option<Vec<u8>>,
    findings: Vec<serde_json::Value>,
}

impl QiCutWatchDetector {
    fn close_run(&mut self, kind: &str, start: u64, end: u64, minimum: u64) {
        if end.saturating_sub(start) >= minimum && self.findings.len() < 1000 {
            self.findings
                .push(serde_json::json!({"kind": kind, "from_us": start, "to_us": end}));
        }
    }

    fn push(&mut self, time: u64, luma: Vec<u8>) {
        if let (Some(before), Some(middle)) = (&self.before_previous, &self.previous) {
            let delta = |a: &[u8], b: &[u8]| {
                a.iter()
                    .zip(b)
                    .map(|(&x, &y)| f64::from(x.abs_diff(y)))
                    .sum::<f64>()
                    / a.len().max(1) as f64
            };
            let left = delta(before, middle);
            let right = delta(middle, &luma);
            let neighbours = delta(before, &luma);
            if left > 14.0 && right > 14.0 && neighbours < 5.0 && self.findings.len() < 1000 {
                let mean =
                    |p: &[u8]| p.iter().map(|&x| f64::from(x)).sum::<f64>() / p.len().max(1) as f64;
                let kind = if mean(middle) - mean(before).max(mean(&luma)) > 18.0 {
                    "flash"
                } else {
                    "jump"
                };
                self.findings.push(
                    serde_json::json!({"kind": kind, "from_us": self.previous_time, "to_us": time}),
                );
            }
        }
        let dark = luma.iter().filter(|&&v| v < 24).count() * 1000 >= luma.len() * 995;
        if dark {
            self.dark_start.get_or_insert(time);
        } else if let Some(start) = self.dark_start.take() {
            self.close_run("dark", start, time, 100_000);
        }
        let difference = |other: &[u8]| -> f64 {
            luma.iter()
                .zip(other)
                .map(|(&a, &b)| f64::from(a.abs_diff(b)))
                .sum::<f64>()
                / luma.len().max(1) as f64
        };
        let still = self.previous.as_ref().is_some_and(|p| difference(p) < 0.35)
            && self
                .still_reference
                .as_ref()
                .is_some_and(|p| difference(p) < 0.5);
        if still {
            self.still_start.get_or_insert(time);
        } else {
            if let Some(start) = self.still_start.take() {
                self.close_run("still", start, time, 6_000_000);
            }
            self.still_reference = Some(luma.clone());
        }
        self.before_previous = self.previous.take();
        self.previous = Some(luma);
        self.previous_time = time;
    }

    fn finish(mut self, end: u64) -> Vec<serde_json::Value> {
        if let Some(start) = self.dark_start.take() {
            self.close_run("dark", start, end, 100_000);
        }
        if let Some(start) = self.still_start.take() {
            self.close_run("still", start, end, 6_000_000);
        }
        self.findings
            .sort_by_key(|f| f["from_us"].as_u64().unwrap_or(0));
        self.findings
    }
}

fn qicut_compare_look_frames(
    first: &RgbaImage,
    second: &RgbaImage,
    time_us: u64,
) -> serde_json::Value {
    if first.dimensions() != second.dimensions() {
        return serde_json::json!({"time_us": time_us, "identical": false, "dimensions_match": false});
    }
    let mut changed_pixels = 0_u64;
    let mut max_channel_difference = 0_u8;
    for (a, b) in first.pixels().zip(second.pixels()) {
        if a != b {
            changed_pixels += 1;
            for (left, right) in a.0.iter().zip(b.0) {
                max_channel_difference = max_channel_difference.max(left.abs_diff(right));
            }
        }
    }
    serde_json::json!({"time_us": time_us, "identical": changed_pixels == 0,
        "dimensions_match": true, "changed_pixels": changed_pixels,
        "max_channel_difference": max_channel_difference})
}

fn qicut_fit_look_tile(frame: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let scale = (f64::from(width) / f64::from(frame.width().max(1)))
        .min(f64::from(height) / f64::from(frame.height().max(1)));
    let target_width = (f64::from(frame.width()) * scale)
        .round()
        .clamp(1.0, f64::from(width)) as u32;
    let target_height = (f64::from(frame.height()) * scale)
        .round()
        .clamp(1.0, f64::from(height)) as u32;
    image::imageops::resize(frame, target_width, target_height, FilterType::Lanczos3)
}

fn qicut_sequence_duration_us(sequence: &QiCutSequence) -> u64 {
    sequence
        .tracks
        .iter()
        .flat_map(|track| {
            let clip_ends = track.clips.iter().filter_map(|clip| {
                clip.timeline_duration_us()
                    .map(|duration| clip.start_us.saturating_add(duration))
            });
            let caption_ends = track.captions.iter().map(|caption| caption.end_us);
            clip_ends.chain(caption_ends)
        })
        .max()
        .unwrap_or(0)
}

fn qicut_look_sample_times(
    duration_us: u64,
    requested_times_us: &[u64],
    from_us: Option<u64>,
    to_us: Option<u64>,
    count: usize,
) -> anyhow::Result<Vec<u64>> {
    let mut sample_times = requested_times_us.to_vec();
    if let (Some(from_us), Some(to_us)) = (from_us, to_us) {
        anyhow::ensure!(from_us < to_us, "--from-us must be less than --to-us");
        anyhow::ensure!(
            to_us <= duration_us,
            "--to-us exceeds the sequence duration"
        );
        let range_duration = to_us - from_us;
        sample_times.extend((0..count).map(|index| {
            from_us.saturating_add(
                ((u128::from(range_duration) * (2 * index as u128 + 1)) / (2 * count as u128))
                    as u64,
            )
        }));
    }
    if sample_times.is_empty() {
        sample_times.extend((0..count).map(|index| {
            ((u128::from(duration_us) * (2 * index as u128 + 1)) / (2 * count as u128)) as u64
        }));
    }
    anyhow::ensure!(
        sample_times.iter().all(|time_us| *time_us < duration_us),
        "a --time-us value must be before the sequence end"
    );
    sample_times.sort_unstable();
    sample_times.dedup();
    anyhow::ensure!(
        sample_times.len() <= 200,
        "a look supports at most 200 distinct samples"
    );
    anyhow::ensure!(
        !sample_times.is_empty(),
        "at least one look sample is required"
    );
    Ok(sample_times)
}

fn qicut_format_time_us(time_us: u64) -> String {
    let milliseconds = time_us / 1_000;
    let hours = milliseconds / 3_600_000;
    let minutes = (milliseconds / 60_000) % 60;
    let seconds = (milliseconds / 1_000) % 60;
    let millis = milliseconds % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

fn qicut_draw_time_label(image: &mut RgbaImage, x: u32, y: u32, label: &str) {
    const GLYPHS: [[&str; 5]; 12] = [
        ["111", "101", "101", "101", "111"],
        ["010", "110", "010", "010", "111"],
        ["111", "001", "111", "100", "111"],
        ["111", "001", "111", "001", "111"],
        ["101", "101", "111", "001", "001"],
        ["111", "100", "111", "001", "111"],
        ["111", "100", "111", "101", "111"],
        ["111", "001", "010", "010", "010"],
        ["111", "101", "111", "101", "111"],
        ["111", "101", "111", "001", "111"],
        ["000", "010", "000", "010", "000"],
        ["000", "000", "000", "000", "010"],
    ];
    for (character_index, character) in label.chars().enumerate() {
        let glyph_index = match character {
            '0'..='9' => character as usize - '0' as usize,
            ':' => 10,
            '.' => 11,
            _ => continue,
        };
        let glyph_x = x + character_index as u32 * 5;
        for (row, pattern) in GLYPHS[glyph_index].iter().enumerate() {
            for (column, pixel) in pattern.bytes().enumerate() {
                if pixel == b'1' {
                    let target_x = glyph_x + column as u32;
                    let target_y = y + row as u32;
                    if target_x < image.width() && target_y < image.height() {
                        image.put_pixel(target_x, target_y, Rgba([235, 238, 245, 255]));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qicut_watch_finds_dark_still_and_flash_ranges() {
        let mut watch = QiCutWatchDetector::default();
        watch.push(0, vec![0; 16]);
        watch.push(100_000, vec![255; 16]);
        watch.push(200_000, vec![0; 16]);
        for time in (300_000..=6_500_000).step_by(100_000) {
            watch.push(time, vec![0; 16]);
        }
        let findings = watch.finish(6_600_000);
        for kind in ["dark", "still", "flash"] {
            assert!(findings.iter().any(|f| f["kind"] == kind));
        }
    }

    #[test]
    fn qicut_look_measures_black_and_sample_changes() {
        let black = RgbaImage::from_pixel(64, 36, Rgba([0, 0, 0, 255]));
        let white = RgbaImage::from_pixel(64, 36, Rgba([255, 255, 255, 255]));
        let (first, luma) = qicut_measure_look_sample(&black, 0, None);
        let (second, _) = qicut_measure_look_sample(&white, 1, Some(&luma));
        assert_eq!(first["mostly_black"], true);
        assert_eq!(second["mostly_black"], false);
        assert_eq!(second["mean_absolute_luma_difference"], 255.0);
    }

    #[test]
    fn qicut_look_preserves_portrait_and_wide_aspect_ratios() {
        let portrait = RgbaImage::from_pixel(1080, 1920, Rgba([255, 0, 0, 255]));
        assert_eq!(
            qicut_fit_look_tile(&portrait, 320, 180).dimensions(),
            (101, 180)
        );
        let wide = RgbaImage::from_pixel(1920, 800, Rgba([0, 0, 255, 255]));
        assert_eq!(
            qicut_fit_look_tile(&wide, 320, 180).dimensions(),
            (320, 133)
        );
    }
}

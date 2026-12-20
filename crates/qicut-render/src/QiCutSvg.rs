//! Deterministic rasterization for bounded static SVG composition layers.

use std::{fs, io::Read, path::Path, process::Stdio};

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutRational, QiCutTextGradientFill, QiCutValue,
    QiCutVectorSvgTrimTemplate, qicut_validate_vector_svg,
    qicut_vector_svg_css_background_gradient,
};
use resvg::{tiny_skia, usvg};
use tokio::{io::AsyncWriteExt, task::yield_now};

const QICUT_SVG_MAX_DIMENSION: u32 = 16_384;
const QICUT_SVG_MAX_PIXELS: u64 = 100_000_000;
const QICUT_SVG_TRIM_MAX_FRAME_BYTES: usize = 64 * 1024 * 1024;
const QICUT_SVG_TRIM_MAX_TOTAL_FRAME_BYTES: u128 = 64 * 1024 * 1024 * 1024;

pub(super) fn qicut_render_static_svg_file_png(
    source: &Path,
    output: &Path,
) -> Result<(u32, u32), String> {
    let metadata = fs::symlink_metadata(source)
        .map_err(|error| format!("SVG media could not be inspected: {error}"))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("SVG media must be a regular file".to_owned());
    }
    if metadata.len() == 0 || metadata.len() > 1_048_576 {
        return Err("SVG media must contain 1 byte to 1 MiB".to_owned());
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    fs::File::open(source)
        .map_err(|error| format!("SVG media could not be opened: {error}"))?
        .take(1_048_577)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("SVG media could not be read: {error}"))?;
    if bytes.is_empty() || bytes.len() > 1_048_576 {
        return Err("SVG media must contain 1 byte to 1 MiB".to_owned());
    }
    let svg =
        String::from_utf8(bytes).map_err(|error| format!("SVG media is not UTF-8: {error}"))?;
    qicut_render_static_svg_png(&svg, output)
}

pub(super) fn qicut_render_static_svg_png(svg: &str, output: &Path) -> Result<(u32, u32), String> {
    qicut_validate_vector_svg(svg)?;
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default())
        .map_err(|error| format!("static SVG could not be parsed: {error}"))?;
    let size = tree.size();
    let width = size.width().ceil() as u32;
    let height = size.height().ceil() as u32;
    let pixels = u64::from(width) * u64::from(height);
    if width == 0
        || height == 0
        || width > QICUT_SVG_MAX_DIMENSION
        || height > QICUT_SVG_MAX_DIMENSION
        || pixels > QICUT_SVG_MAX_PIXELS
    {
        return Err("static SVG dimensions exceed QiCut's bounded raster size".to_owned());
    }
    let mut pixmap = tiny_skia::Pixmap::new(width, height)
        .ok_or_else(|| "static SVG raster allocation failed".to_owned())?;
    let scale_x = width as f32 / size.width();
    let scale_y = height as f32 / size.height();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale_x, scale_y),
        &mut pixmap.as_mut(),
    );

    let mut rgba = pixmap.data().to_vec();
    qicut_unpremultiply_rgba(&mut rgba);
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(&rgba, width, height, ExtendedColorType::Rgba8)
        .map_err(|error| format!("static SVG PNG encoding failed: {error}"))?;
    fs::write(output, png)
        .map_err(|error| format!("static SVG PNG could not be written: {error}"))?;
    Ok((width, height))
}

pub(super) async fn qicut_render_svg_trim_animation(
    svg: &str,
    track: &QiCutAnimationTrack,
    duration_us: u64,
    frame_rate: QiCutRational,
    ffmpeg_executable: &Path,
    output: &Path,
) -> Result<(u32, u32), String> {
    let trim_template = QiCutVectorSvgTrimTemplate::new(svg)?;
    qicut_render_svg_animation_frames(
        svg,
        duration_us,
        frame_rate,
        ffmpeg_executable,
        output,
        |time_us| {
            let trim_percent = match track.sample(time_us) {
                Some(QiCutValue::Scalar { value }) => value,
                _ => {
                    return Err("stroke trim keyframe track contains a non-scalar value".to_owned());
                }
            };
            trim_template.with_trim_percent(trim_percent)
        },
    )
    .await
}

pub(super) async fn qicut_render_svg_background_gradient_animation(
    svg: &str,
    fill: &QiCutTextGradientFill,
    tracks: &[&QiCutAnimationTrack],
    duration_us: u64,
    frame_rate: QiCutRational,
    ffmpeg_executable: &Path,
    output: &Path,
) -> Result<(u32, u32), String> {
    let base_tree = usvg::Tree::from_str(svg, &usvg::Options::default())
        .map_err(|error| format!("animated SVG could not be parsed: {error}"))?;
    let width = base_tree.size().width().ceil() as u32;
    let height = base_tree.size().height().ceil() as u32;
    let mut current_fill = fill.clone();
    qicut_render_svg_animation_frames(
        svg,
        duration_us,
        frame_rate,
        ffmpeg_executable,
        output,
        |time_us| {
            current_fill = fill.clone();
            for track in tracks {
                let value = track
                    .sample(time_us)
                    .ok_or_else(|| "background gradient keyframe track has no value".to_owned())?;
                match (track.property, value) {
                    (QiCutAnimatedProperty::BackgroundGradientPosition, QiCutValue::Vector2 { x, y }) => {
                        current_fill.position_x_percent = x;
                        current_fill.position_y_percent = y;
                    }
                    (QiCutAnimatedProperty::BackgroundGradientSize, QiCutValue::Vector2 { x, y }) => {
                        current_fill.size_width_percent = x;
                        current_fill.size_height_percent = y;
                    }
                    (
                        QiCutAnimatedProperty::BackgroundGradientStopColorAt { index },
                        QiCutValue::Color { value },
                    ) => {
                        let stop = current_fill
                            .stops
                            .get_mut(usize::from(index))
                            .ok_or_else(|| {
                                format!(
                                    "background gradient stop color track addresses missing stop {index}"
                                )
                            })?;
                        stop.color = value;
                    }
                    _ => {
                        return Err("background gradient keyframes have an incompatible value".to_owned());
                    }
                }
            }
            qicut_vector_svg_css_background_gradient(&current_fill, width, height)
        },
    )
    .await
}

async fn qicut_render_svg_animation_frames<F>(
    svg: &str,
    duration_us: u64,
    frame_rate: QiCutRational,
    ffmpeg_executable: &Path,
    output: &Path,
    mut frame_svg: F,
) -> Result<(u32, u32), String>
where
    F: FnMut(u64) -> Result<String, String>,
{
    if !frame_rate.is_valid() {
        return Err("animated SVG needs a valid render frame rate".to_owned());
    }
    let base_tree = usvg::Tree::from_str(svg, &usvg::Options::default())
        .map_err(|error| format!("animated SVG could not be parsed: {error}"))?;
    let size = base_tree.size();
    let width = size.width().ceil() as u32;
    let height = size.height().ceil() as u32;
    let frame_bytes = width
        .checked_mul(height)
        .and_then(|pixels| pixels.checked_mul(4))
        .and_then(|bytes| usize::try_from(bytes).ok())
        .filter(|bytes| *bytes > 0 && *bytes <= QICUT_SVG_TRIM_MAX_FRAME_BYTES)
        .ok_or_else(|| "animated SVG frame exceeds QiCut's bounded raster size".to_owned())?;
    let frame_count = u64::try_from(
        (u128::from(duration_us) * u128::from(frame_rate.numerator)
            + 1_000_000_u128 * u128::from(frame_rate.denominator)
            - 1)
            / (1_000_000_u128 * u128::from(frame_rate.denominator)),
    )
    .ok()
    .filter(|count| *count > 0 && *count <= 216_000)
    .ok_or_else(|| "animated SVG exceeds QiCut's 216,000-frame render bound".to_owned())?;
    if u128::try_from(frame_bytes)
        .ok()
        .and_then(|bytes| bytes.checked_mul(u128::from(frame_count)))
        .is_none_or(|total_bytes| total_bytes > QICUT_SVG_TRIM_MAX_TOTAL_FRAME_BYTES)
    {
        return Err("animated SVG exceeds QiCut's 64 GiB raw-frame work bound".to_owned());
    }
    let frame_rate_text = format!("{}/{}", frame_rate.numerator, frame_rate.denominator);
    let mut child = qicut_media::qicut_media_command(ffmpeg_executable)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-threads",
            "1",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
        ])
        .arg(format!("{width}x{height}"))
        .args(["-framerate", &frame_rate_text, "-i", "pipe:0"])
        .args(["-an", "-frames:v"])
        .arg(frame_count.to_string())
        .args(["-c:v", "qtrle", "-pix_fmt", "argb"])
        .arg(output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| format!("FFmpeg could not start animated SVG rendering: {error}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or_else(|| "FFmpeg has no raw frame input pipe".to_owned())?;
    for frame_index in 0..frame_count {
        let time_us = u64::try_from(
            u128::from(frame_index) * 1_000_000_u128 * u128::from(frame_rate.denominator)
                / u128::from(frame_rate.numerator),
        )
        .map_err(|_| "animated SVG frame timestamp overflowed".to_owned())?;
        let frame_svg = match frame_svg(time_us) {
            Ok(frame_svg) => frame_svg,
            Err(error) => {
                let _ = child.kill().await;
                return Err(error);
            }
        };
        let tree = usvg::Tree::from_str(&frame_svg, &usvg::Options::default())
            .map_err(|error| format!("trimmed SVG frame could not be parsed: {error}"))?;
        let mut pixmap = tiny_skia::Pixmap::new(width, height)
            .ok_or_else(|| "animated SVG frame allocation failed".to_owned())?;
        let current_size = tree.size();
        let scale_x = width as f32 / current_size.width();
        let scale_y = height as f32 / current_size.height();
        resvg::render(
            &tree,
            tiny_skia::Transform::from_scale(scale_x, scale_y),
            &mut pixmap.as_mut(),
        );
        if pixmap.data().len() != frame_bytes {
            let _ = child.kill().await;
            return Err("animated SVG frame has an unexpected pixel size".to_owned());
        }
        qicut_unpremultiply_rgba(pixmap.data_mut());
        if let Err(error) = stdin.write_all(pixmap.data()).await {
            let _ = child.kill().await;
            return Err(format!("FFmpeg rejected an animated SVG frame: {error}"));
        }
        if frame_index % 8 == 7 {
            yield_now().await;
        }
    }
    drop(stdin);
    let result = child
        .wait_with_output()
        .await
        .map_err(|error| format!("FFmpeg could not finish animated SVG rendering: {error}"))?;
    if !result.status.success() {
        let mut message = String::from_utf8_lossy(&result.stderr).into_owned();
        message.truncate(16 * 1024);
        return Err(format!("FFmpeg could not encode animated SVG: {message}"));
    }
    Ok((width, height))
}

fn qicut_unpremultiply_rgba(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u16::from(pixel[3]);
        if alpha == 0 || alpha == 255 {
            continue;
        }
        for channel in &mut pixel[..3] {
            *channel = ((u16::from(*channel) * 255 + alpha / 2) / alpha).min(255) as u8;
        }
    }
}

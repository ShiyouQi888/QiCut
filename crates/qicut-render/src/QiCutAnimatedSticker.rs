//! Native, deterministic rasterization for OpenFilm's animated SVG sticker pages.

use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
};

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use resvg::{tiny_skia, usvg};
use tempfile::TempDir;
use thiserror::Error;

const QICUT_STICKER_DURATION_US: u64 = 3_000_000;
const QICUT_STICKER_MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;
const QICUT_STICKER_STDERR_LIMIT: usize = 16 * 1024;

/// Rendered transparent sticker video kept alive by its temporary directory.
pub struct QiCutRenderedSticker {
    _directory: TempDir,
    pub path: PathBuf,
    pub duration_us: u64,
    pub width: u32,
    pub height: u32,
    pub frame_rate: u32,
}

/// One transparent PNG sample from an animated sticker's deterministic frame function.
pub struct QiCutStickerPreviewFrame {
    pub png_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Failure while converting an embedded OpenFilm SVG animation into QiCut media.
#[derive(Debug, Error)]
pub enum QiCutStickerRenderError {
    #[error("unsupported OpenFilm animated sticker: {0}")]
    UnsupportedSticker(String),
    #[error("sticker frame rate must be from 12 through 60 frames per second")]
    InvalidFrameRate,
    #[error("sticker SVG could not be parsed: {0}")]
    InvalidSvg(String),
    #[error("sticker rasterizer could not allocate a frame")]
    FrameAllocation,
    #[error("sticker frame exceeds QiCut's bounded frame size")]
    FrameTooLarge,
    #[error("sticker preview frame could not be encoded: {0}")]
    FrameEncode(String),
    #[error("FFmpeg could not start: {0}")]
    FfmpegStart(#[source] std::io::Error),
    #[error("FFmpeg could not encode the transparent sticker: {0}")]
    FfmpegFailed(String),
    #[error("sticker rendering failed: {0}")]
    Io(#[from] std::io::Error),
}

/// Rasterize one frame for native library previews and MCP image content.
pub fn qicut_render_openfilm_animated_sticker_frame(
    sticker_id: &str,
    time_us: u64,
) -> Result<QiCutStickerPreviewFrame, QiCutStickerRenderError> {
    let dimensions = qicut_sticker_dimensions(sticker_id)
        .ok_or_else(|| QiCutStickerRenderError::UnsupportedSticker(sticker_id.to_owned()))?;
    let svg = qicut_sticker_frame_svg(sticker_id, time_us, dimensions)
        .ok_or_else(|| QiCutStickerRenderError::UnsupportedSticker(sticker_id.to_owned()))?;
    let tree = usvg::Tree::from_str(&svg, &usvg::Options::default())
        .map_err(|error| QiCutStickerRenderError::InvalidSvg(error.to_string()))?;
    let mut pixmap = tiny_skia::Pixmap::new(dimensions.0, dimensions.1)
        .ok_or(QiCutStickerRenderError::FrameAllocation)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::identity(),
        &mut pixmap.as_mut(),
    );
    let mut rgba = pixmap.data().to_vec();
    qicut_unpremultiply_rgba(&mut rgba);
    let mut png_bytes = Vec::new();
    PngEncoder::new(&mut png_bytes)
        .write_image(&rgba, dimensions.0, dimensions.1, ExtendedColorType::Rgba8)
        .map_err(|error| QiCutStickerRenderError::FrameEncode(error.to_string()))?;
    Ok(QiCutStickerPreviewFrame {
        png_bytes,
        width: dimensions.0,
        height: dimensions.1,
    })
}

/// Render one of the animated stickers shipped by the OpenFilm library into a lossless alpha MOV.
/// The animation is sampled from integer microsecond timestamps so preview and export stay stable.
pub fn qicut_render_openfilm_animated_sticker(
    sticker_id: &str,
    frame_rate: u32,
) -> Result<QiCutRenderedSticker, QiCutStickerRenderError> {
    if !(12..=60).contains(&frame_rate) {
        return Err(QiCutStickerRenderError::InvalidFrameRate);
    }
    let dimensions = qicut_sticker_dimensions(sticker_id)
        .ok_or_else(|| QiCutStickerRenderError::UnsupportedSticker(sticker_id.to_owned()))?;
    let frame_bytes = dimensions
        .0
        .checked_mul(dimensions.1)
        .and_then(|pixels| pixels.checked_mul(4))
        .and_then(|bytes| usize::try_from(bytes).ok())
        .filter(|bytes| *bytes <= QICUT_STICKER_MAX_FRAME_BYTES)
        .ok_or(QiCutStickerRenderError::FrameTooLarge)?;
    let frame_count = u32::try_from(u64::from(frame_rate) * QICUT_STICKER_DURATION_US / 1_000_000)
        .map_err(|_| QiCutStickerRenderError::FrameTooLarge)?;
    let directory = TempDir::new()?;
    let output = directory.path().join("QiCut-Animated-Sticker.mov");
    let ffmpeg = std::env::var_os("QICUT_FFMPEG")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("ffmpeg"));
    let mut child = Command::new(ffmpeg)
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgba",
            "-video_size",
        ])
        .arg(format!("{}x{}", dimensions.0, dimensions.1))
        .args(["-framerate", &frame_rate.to_string(), "-i", "pipe:0"])
        .args(["-an", "-frames:v"])
        .arg(frame_count.to_string())
        .args(["-c:v", "qtrle", "-pix_fmt", "argb"])
        .arg(&output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(QiCutStickerRenderError::FfmpegStart)?;
    let frame_result = (|| {
        let stdin = child.stdin.as_mut().ok_or_else(|| {
            QiCutStickerRenderError::FfmpegFailed("FFmpeg has no frame input pipe".to_owned())
        })?;
        for frame in 0..frame_count {
            let time_us = u64::from(frame) * 1_000_000 / u64::from(frame_rate);
            let svg =
                qicut_sticker_frame_svg(sticker_id, time_us, dimensions).ok_or_else(|| {
                    QiCutStickerRenderError::UnsupportedSticker(sticker_id.to_owned())
                })?;
            let options = usvg::Options::default();
            let tree = usvg::Tree::from_str(&svg, &options)
                .map_err(|error| QiCutStickerRenderError::InvalidSvg(error.to_string()))?;
            let mut pixmap = tiny_skia::Pixmap::new(dimensions.0, dimensions.1)
                .ok_or(QiCutStickerRenderError::FrameAllocation)?;
            resvg::render(
                &tree,
                tiny_skia::Transform::identity(),
                &mut pixmap.as_mut(),
            );
            let mut rgba = pixmap.data().to_vec();
            if rgba.len() != frame_bytes {
                return Err(QiCutStickerRenderError::FrameTooLarge);
            }
            qicut_unpremultiply_rgba(&mut rgba);
            stdin.write_all(&rgba)?;
        }
        Ok::<_, QiCutStickerRenderError>(())
    })();
    if let Err(error) = frame_result {
        drop(child.stdin.take());
        let _ = child.kill();
        let _ = child.wait();
        return Err(error);
    }
    let result = child.wait_with_output()?;
    if !result.status.success() {
        let mut message = String::from_utf8_lossy(&result.stderr).into_owned();
        message.truncate(QICUT_STICKER_STDERR_LIMIT);
        return Err(QiCutStickerRenderError::FfmpegFailed(message));
    }
    Ok(QiCutRenderedSticker {
        _directory: directory,
        path: output,
        duration_us: QICUT_STICKER_DURATION_US,
        width: dimensions.0,
        height: dimensions.1,
        frame_rate,
    })
}

fn qicut_sticker_dimensions(sticker_id: &str) -> Option<(u32, u32)> {
    match sticker_id {
        "stickers/arrow-down"
        | "stickers/tap"
        | "stickers/heart"
        | "stickers/sparkle"
        | "stickers/star"
        | "stickers/check"
        | "stickers/cross"
        | "stickers/pin"
        | "stickers/arrow-right" => Some((400, 400)),
        "stickers/circle" => Some((500, 300)),
        "stickers/underline" => Some((600, 120)),
        _ => None,
    }
}

fn qicut_sticker_frame_svg(
    sticker_id: &str,
    time_us: u64,
    dimensions: (u32, u32),
) -> Option<String> {
    let period = |duration_us: u64, phase_us: u64| {
        (time_us.saturating_add(phase_us) % duration_us) as f64 / duration_us as f64
    };
    let ease = qicut_ease_in_out;
    let body = match sticker_id {
        "stickers/arrow-down" => {
            let y = 5.0 * (1.0 - (std::f64::consts::TAU * period(900_000, 0)).cos());
            format!(
                "<g transform=\"translate(0 {y:.4})\"><path d=\"M50 12 V70 M28 50 L50 74 L72 50\" fill=\"none\" stroke=\"#ffd35a\" stroke-width=\"10\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></g>"
            )
        }
        "stickers/arrow-right" => {
            let x = 4.0 * (1.0 - (std::f64::consts::TAU * period(900_000, 0)).cos());
            format!(
                "<g transform=\"translate({x:.4} 0)\"><path d=\"M12 50 H72 M52 28 L76 50 L52 72\" fill=\"none\" stroke=\"#ffd35a\" stroke-width=\"10\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/></g>"
            )
        }
        "stickers/tap" => {
            let phase = period(1_200_000, 0);
            let eased = qicut_ease_out(phase);
            let scale = 1.0 + 2.4 * eased;
            let opacity = 1.0 - eased;
            format!(
                "<circle cx=\"50\" cy=\"50\" r=\"12\" fill=\"#ffd35a\"/><g transform=\"translate(50 50) scale({scale:.4}) translate(-50 -50)\" opacity=\"{opacity:.4}\"><circle cx=\"50\" cy=\"50\" r=\"12\" fill=\"none\" stroke=\"#ffd35a\" stroke-width=\"4\"/></g>"
            )
        }
        "stickers/heart" => {
            let phase = period(900_000, 0);
            let scale = qicut_heart_scale(phase, ease);
            format!(
                "<g transform=\"translate(50 50) scale({scale:.4}) translate(-50 -50)\"><path d=\"M50 82 C20 62 10 45 10 32 C10 20 20 12 31 12 C40 12 46 18 50 25 C54 18 60 12 69 12 C80 12 90 20 90 32 C90 45 80 62 50 82 Z\" fill=\"#ff4d6d\"/></g>"
            )
        }
        "stickers/sparkle" => {
            let (scale, rotation, opacity) = qicut_sparkle_values(period(1_400_000, 0));
            let (small_scale, small_rotation, small_opacity) =
                qicut_sparkle_values(period(1_400_000, 700_000));
            format!(
                "<g transform=\"translate(45 45) rotate({rotation:.4}) scale({scale:.4}) translate(-45 -45)\" opacity=\"{opacity:.4}\"><path d=\"M45 10 L52 38 L80 45 L52 52 L45 80 L38 52 L10 45 L38 38 Z\" fill=\"#ffd35a\"/></g><g transform=\"translate(78 77) rotate({small_rotation:.4}) scale({small_scale:.4}) translate(-78 -77)\" opacity=\"{small_opacity:.4}\"><path d=\"M78 64 L81 74 L91 77 L81 80 L78 90 L75 80 L65 77 L75 74 Z\" fill=\"#ffd35a\"/></g>"
            )
        }
        "stickers/star" => {
            let rotation = qicut_star_rotation(period(1_200_000, 0), ease);
            format!(
                "<g transform=\"translate(50 55) rotate({rotation:.4}) translate(-50 -55)\"><path d=\"M50 8 L61 38 L94 39 L68 59 L77 91 L50 73 L23 91 L32 59 L6 39 L39 38 Z\" fill=\"#ffd35a\"/></g>"
            )
        }
        "stickers/check" => {
            let progress = qicut_draw_progress(time_us, 0, 500_000);
            let dash = 1.0 - qicut_ease_out(progress);
            format!(
                "<path d=\"M18 52 L40 74 L84 26\" fill=\"none\" stroke=\"#34c759\" stroke-width=\"12\" stroke-linecap=\"round\" stroke-linejoin=\"round\" pathLength=\"1\" stroke-dasharray=\"1\" stroke-dashoffset=\"{dash:.5}\"/>"
            )
        }
        "stickers/cross" => {
            let first = 1.0 - qicut_ease_out(qicut_draw_progress(time_us, 0, 300_000));
            let second = 1.0 - qicut_ease_out(qicut_draw_progress(time_us, 250_000, 300_000));
            format!(
                "<path d=\"M24 24 L76 76\" fill=\"none\" stroke=\"#ff3b30\" stroke-width=\"12\" stroke-linecap=\"round\" pathLength=\"1\" stroke-dasharray=\"1\" stroke-dashoffset=\"{first:.5}\"/><path d=\"M76 24 L24 76\" fill=\"none\" stroke=\"#ff3b30\" stroke-width=\"12\" stroke-linecap=\"round\" pathLength=\"1\" stroke-dasharray=\"1\" stroke-dashoffset=\"{second:.5}\"/>"
            )
        }
        "stickers/circle" => {
            let dash = 1.0 - qicut_ease_out(qicut_draw_progress(time_us, 0, 700_000));
            format!(
                "<path d=\"M50 6 C78 5 96 16 95 30 C94 46 72 55 48 54 C22 53 5 44 6 29 C7 15 26 8 55 9\" fill=\"none\" stroke=\"#ff3b30\" stroke-width=\"3.5\" stroke-linecap=\"round\" pathLength=\"1\" stroke-dasharray=\"1\" stroke-dashoffset=\"{dash:.5}\"/>"
            )
        }
        "stickers/underline" => {
            let dash = 1.0 - qicut_ease_out(qicut_draw_progress(time_us, 0, 500_000));
            format!(
                "<path d=\"M4 12 C30 6 60 16 96 8\" fill=\"none\" stroke=\"#ffd35a\" stroke-width=\"5\" stroke-linecap=\"round\" pathLength=\"1\" stroke-dasharray=\"1\" stroke-dashoffset=\"{dash:.5}\"/>"
            )
        }
        "stickers/pin" => {
            let phase = (time_us.min(600_000) as f64 / 600_000.0).clamp(0.0, 1.0);
            let eased = qicut_cubic_bezier(phase, 0.3, 1.6, 0.5, 1.0);
            let y = -40.0 * (1.0 - eased);
            let opacity = eased.clamp(0.0, 1.0);
            format!(
                "<g transform=\"translate(0 {y:.4})\" opacity=\"{opacity:.4}\"><path d=\"M50 92 C50 92 20 58 20 38 C20 21 33 8 50 8 C67 8 80 21 80 38 C80 58 50 92 50 92 Z M50 50 A12 12 0 1 0 50 26 A12 12 0 1 0 50 50 Z\" fill=\"#ff3b30\" fill-rule=\"evenodd\"/></g>"
            )
        }
        _ => return None,
    };
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 100 {}\">{body}</svg>",
        dimensions.0,
        dimensions.1,
        if sticker_id == "stickers/circle" {
            60
        } else if sticker_id == "stickers/underline" {
            20
        } else {
            100
        },
    ))
}

fn qicut_draw_progress(time_us: u64, delay_us: u64, duration_us: u64) -> f64 {
    if time_us <= delay_us {
        0.0
    } else {
        (time_us - delay_us) as f64 / duration_us as f64
    }
    .clamp(0.0, 1.0)
}

fn qicut_ease_out(value: f64) -> f64 {
    1.0 - (1.0 - value.clamp(0.0, 1.0)).powi(3)
}

fn qicut_ease_in_out(value: f64) -> f64 {
    0.5 - 0.5 * (std::f64::consts::PI * value.clamp(0.0, 1.0)).cos()
}

fn qicut_star_rotation(phase: f64, ease: fn(f64) -> f64) -> f64 {
    if phase <= 0.25 {
        -10.0 * ease(phase / 0.25)
    } else if phase <= 0.75 {
        -10.0 + 20.0 * ease((phase - 0.25) / 0.5)
    } else {
        10.0 - 10.0 * ease((phase - 0.75) / 0.25)
    }
}

fn qicut_heart_scale(phase: f64, ease: fn(f64) -> f64) -> f64 {
    let keyframes = [
        (0.0, 1.0),
        (0.15, 1.15),
        (0.3, 1.0),
        (0.45, 1.1),
        (1.0, 1.0),
    ];
    let Some(window) = keyframes.windows(2).find(|window| phase <= window[1].0) else {
        return 1.0;
    };
    let amount = (phase - window[0].0) / (window[1].0 - window[0].0);
    window[0].1 + (window[1].1 - window[0].1) * ease(amount)
}

fn qicut_sparkle_values(phase: f64) -> (f64, f64, f64) {
    let (amount, descending) = if phase < 0.5 {
        (qicut_ease_in_out(phase * 2.0), true)
    } else {
        (qicut_ease_in_out((phase - 0.5) * 2.0), false)
    };
    let progress = if descending { amount } else { 1.0 - amount };
    (1.0 - 0.4 * progress, 20.0 * progress, 1.0 - 0.4 * progress)
}

fn qicut_cubic_bezier(progress: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let progress = progress.clamp(0.0, 1.0);
    let mut lower = 0.0;
    let mut upper = 1.0;
    for _ in 0..24 {
        let t = (lower + upper) * 0.5;
        let inverse = 1.0 - t;
        let x = 3.0 * inverse * inverse * t * x1 + 3.0 * inverse * t * t * x2 + t * t * t;
        if x < progress {
            lower = t;
        } else {
            upper = t;
        }
    }
    let t = (lower + upper) * 0.5;
    let inverse = 1.0 - t;
    3.0 * inverse * inverse * t * y1 + 3.0 * inverse * t * t * y2 + t * t * t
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

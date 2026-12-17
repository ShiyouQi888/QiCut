//! Rasterize deterministic particle fields into an alpha-preserving video stream.
use qicut_project::{QiCutParticleField, QiCutRational};
use resvg::tiny_skia::{Color, Paint, PathBuilder, Pixmap, Transform};
use std::{path::Path, process::Stdio};
use tokio::io::AsyncWriteExt;

pub(super) async fn qicut_render_particles(
    field: &QiCutParticleField,
    duration_us: u64,
    rate: QiCutRational,
    ffmpeg: &Path,
    output: &Path,
) -> Result<(u32, u32), String> {
    field.validate()?;
    if !rate.is_valid() {
        return Err("Invalid particle frame rate.".into());
    }
    let count = (u128::from(duration_us) * u128::from(rate.numerator))
        .div_ceil(1_000_000 * u128::from(rate.denominator));
    let bytes = u128::from(field.width) * u128::from(field.height) * 4;
    if count == 0
        || count > 216_000
        || bytes * count > 64 * 1024 * 1024 * 1024
        || count * field.particles.len() as u128 > 100_000_000
    {
        return Err("Particle animation exceeds the render work limit.".into());
    }
    let hex = field
        .color
        .strip_prefix('#')
        .ok_or("Particle color must be hexadecimal.")?;
    let channel = |i| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| "Invalid particle color.");
    if hex.len() != 6 || !hex.is_ascii() {
        return Err("Particle color must be six hexadecimal digits.".into());
    }
    let rgb = [channel(0)?, channel(2)?, channel(4)?];
    let mut child = qicut_media::qicut_media_command(ffmpeg)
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
        .arg(format!("{}x{}", field.width, field.height))
        .args([
            "-framerate",
            &format!("{}/{}", rate.numerator, rate.denominator),
            "-i",
            "pipe:0",
            "-an",
            "-frames:v",
        ])
        .arg(count.to_string())
        .args(["-c:v", "qtrle", "-pix_fmt", "argb"])
        .arg(output)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("Cannot start particle encoder: {e}"))?;
    let mut stdin = child
        .stdin
        .take()
        .ok_or("Missing particle encoder input.")?;
    let mut pixmap =
        Pixmap::new(field.width, field.height).ok_or("Cannot allocate particle frame.")?;
    for index in 0..count {
        pixmap.fill(Color::TRANSPARENT);
        let time = index as f64 * f64::from(rate.denominator) / f64::from(rate.numerator);
        for particle in &field.particles {
            let (x, y) = field.position(particle, time);
            let alpha = particle.opacity
                * field.opacity_at(time, duration_us as f64 / 1_000_000.0)
                * particle.pulse.as_ref().map_or(1.0, |p| p.sample(time));
            if alpha <= 0.0 {
                continue;
            }
            let mut paint = Paint::default();
            let radius = particle.radius_px as f32;
            let sigma = particle.blur_sigma_px as f32;
            if let Some(glow) = &particle.glow {
                let hex = &glow.color[1..];
                let component =
                    |offset| u8::from_str_radix(&hex[offset..offset + 2], 16).unwrap_or(0);
                let color = |a| {
                    resvg::tiny_skia::Color::from_rgba8(component(0), component(2), component(4), a)
                };
                let stops = [(0.0, 1.0), (0.18, 0.85), (0.45, 0.22), (1.0, 0.0)]
                    .into_iter()
                    .map(|(at, a)| {
                        resvg::tiny_skia::GradientStop::new(
                            at,
                            color((alpha * a * 255.0).round() as u8),
                        )
                    })
                    .collect();
                let extent = glow.radius_px as f32;
                let Some(shader) = resvg::tiny_skia::RadialGradient::new(
                    (x as f32, y as f32).into(),
                    0.0,
                    (x as f32, y as f32).into(),
                    extent,
                    stops,
                    resvg::tiny_skia::SpreadMode::Pad,
                    Transform::identity(),
                ) else {
                    continue;
                };
                if glow.additive {
                    paint.blend_mode = resvg::tiny_skia::BlendMode::Plus;
                }
                paint.shader = shader;
                if let Some(rect) = resvg::tiny_skia::Rect::from_xywh(
                    x as f32 - extent,
                    y as f32 - extent,
                    extent * 2.0,
                    extent * 2.0,
                ) {
                    pixmap.fill_rect(rect, &paint, Transform::identity(), None);
                }
                continue;
            }
            if let Some(streak) = &particle.streak {
                let w = streak.width_px as f32;
                let h = streak.height_px as f32;
                let x = x as f32;
                let y = y as f32;
                let color = |a| resvg::tiny_skia::Color::from_rgba8(rgb[0], rgb[1], rgb[2], a);
                let Some(shader) = resvg::tiny_skia::LinearGradient::new(
                    (x, y - h / 2.0).into(),
                    (x, y + h / 2.0).into(),
                    vec![
                        resvg::tiny_skia::GradientStop::new(0.0, color(0)),
                        resvg::tiny_skia::GradientStop::new(
                            1.0,
                            color((alpha * 255.0).round() as u8),
                        ),
                    ],
                    resvg::tiny_skia::SpreadMode::Pad,
                    Transform::identity(),
                ) else {
                    continue;
                };
                paint.shader = shader;
                let Some(rect) = resvg::tiny_skia::Rect::from_xywh(x - w / 2.0, y - h / 2.0, w, h)
                else {
                    continue;
                };
                pixmap.fill_rect(
                    rect,
                    &paint,
                    Transform::from_rotate_at(streak.rotation_deg as f32, x, y),
                    None,
                );
                continue;
            }
            if sigma > 0.01 {
                // Gaussian blur of a disk, sampled along its radial profile.
                let extent = radius + 4.0 * sigma;
                let stops = (0..=32)
                    .map(|i| {
                        let offset = i as f32 / 32.0;
                        let distance = offset * extent;
                        let z = (distance - radius) / (sigma * std::f32::consts::SQRT_2);
                        let erf = qicut_erf(z);
                        let coverage = ((1.0 - erf) * 0.5).clamp(0.0, 1.0)
                            * (1.0
                                - (-f64::from(radius * radius) / (2.0 * f64::from(sigma * sigma)))
                                    .exp()) as f32;
                        resvg::tiny_skia::GradientStop::new(
                            offset,
                            resvg::tiny_skia::Color::from_rgba8(
                                rgb[0],
                                rgb[1],
                                rgb[2],
                                (alpha * f64::from(coverage) * 255.0).round() as u8,
                            ),
                        )
                    })
                    .collect();
                let Some(shader) = resvg::tiny_skia::RadialGradient::new(
                    (x as f32, y as f32).into(),
                    0.0,
                    (x as f32, y as f32).into(),
                    extent,
                    stops,
                    resvg::tiny_skia::SpreadMode::Pad,
                    Transform::identity(),
                ) else {
                    continue;
                };
                paint.shader = shader;
                let Some(rect) = resvg::tiny_skia::Rect::from_xywh(
                    x as f32 - extent,
                    y as f32 - extent,
                    extent * 2.0,
                    extent * 2.0,
                ) else {
                    continue;
                };
                pixmap.fill_rect(rect, &paint, Transform::identity(), None);
            } else {
                let Some(circle) = PathBuilder::from_circle(x as f32, y as f32, radius) else {
                    continue;
                };
                paint.set_color_rgba8(rgb[0], rgb[1], rgb[2], (alpha * 255.0).round() as u8);
                pixmap.fill_path(
                    &circle,
                    &paint,
                    resvg::tiny_skia::FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        // tiny-skia stores premultiplied channels, whereas rawvideo expects straight RGBA.
        let mut rgba = pixmap.data().to_vec();
        for pixel in rgba.as_chunks_mut::<4>().0 {
            let a = u16::from(pixel[3]);
            if a != 0 && a != 255 {
                for c in &mut pixel[..3] {
                    *c = ((u16::from(*c) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        stdin
            .write_all(&rgba)
            .await
            .map_err(|e| format!("Particle frame write failed: {e}"))?;
        if index % 8 == 7 {
            tokio::task::yield_now().await;
        }
    }
    drop(stdin);
    let result = child
        .wait_with_output()
        .await
        .map_err(|e| format!("Particle encoder failed: {e}"))?;
    if !result.status.success() {
        return Err(format!(
            "Particle encoder failed: {}",
            String::from_utf8_lossy(&result.stderr)
        ));
    }
    Ok((field.width, field.height))
}

fn qicut_erf(x: f32) -> f32 {
    let sign = x.signum();
    let x = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * x);
    let y = 1.0
        - (((((1.0614054 * t - 1.4531521) * t) + 1.4214138) * t - 0.28449672) * t + 0.2548296)
            * t
            * (-x * x).exp();
    sign * y
}

#[cfg(test)]
mod tests {
    use super::*;
    use qicut_project::QiCutParticle;

    #[tokio::test]
    async fn qicut_particle_encoder_preserves_alpha_and_motion() {
        if std::process::Command::new("ffmpeg")
            .arg("-version")
            .output()
            .is_err()
        {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("particles.mov");
        let field = QiCutParticleField {
            width: 64,
            height: 48,
            color: "#ffffff".into(),
            sway_frequency: 1.3,
            vertical_padding_px: 0.0,
            vertical_range_px: None,
            wrap_x: true,
            fade_in_seconds: 0.0,
            fade_out_seconds: 0.0,
            fade_end_seconds: None,
            particles: vec![QiCutParticle {
                x: 0.5,
                y: 0.2,
                radius_px: 4.0,
                fall_per_second: 0.5,
                sway_px: 2.0,
                phase: 0.0,
                opacity: 0.5,
                blur_sigma_px: 0.0,
                drift_x_px_per_cycle: 0.0,
                streak: None,
                wander: None,
                pulse: None,
                glow: None,
            }],
        };
        qicut_render_particles(
            &field,
            1_000_000,
            QiCutRational {
                numerator: 4,
                denominator: 1,
            },
            Path::new("ffmpeg"),
            &output,
        )
        .await
        .unwrap();
        let decoded = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(output)
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
            .output()
            .unwrap();
        assert!(decoded.status.success());
        assert_eq!(decoded.stdout.len(), 64 * 48 * 4 * 4);
        assert!(
            decoded
                .stdout
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] > 100 && p[3] < 150)
        );
        assert_ne!(
            &decoded.stdout[..64 * 48 * 4],
            &decoded.stdout[64 * 48 * 4..64 * 48 * 4 * 2]
        );
        let mut rain = field.clone();
        rain.vertical_range_px = Some((-4.0, 60.0));
        rain.particles[0].streak = Some(qicut_project::QiCutParticleStreak {
            width_px: 2.0,
            height_px: 12.0,
            rotation_deg: 12.0,
        });
        rain.particles[0].drift_x_px_per_cycle = -8.0;
        let output = dir.path().join("rain.mov");
        qicut_render_particles(
            &rain,
            1_000_000,
            QiCutRational {
                numerator: 4,
                denominator: 1,
            },
            Path::new("ffmpeg"),
            &output,
        )
        .await
        .unwrap();
        let decoded = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(output)
            .args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
            .output()
            .unwrap();
        assert!(decoded.status.success());
        assert!(decoded.stdout.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
        assert!(
            decoded
                .stdout
                .as_chunks::<4>()
                .0
                .iter()
                .any(|p| p[3] > 0 && p[3] < 100)
        );
    }
}

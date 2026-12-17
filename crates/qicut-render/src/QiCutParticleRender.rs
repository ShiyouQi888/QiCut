//! Rasterize deterministic particle fields into an alpha-preserving video stream.
use qicut_project::{QiCutParticleField, QiCutRational};
use resvg::tiny_skia::{Color, Paint, PathBuilder, Pixmap, Transform};
use std::{path::Path, process::Stdio};
use tokio::{io::AsyncWriteExt, process::Command};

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
    let mut child = Command::new(ffmpeg)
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
            let Some(circle) =
                PathBuilder::from_circle(x as f32, y as f32, particle.radius_px as f32)
            else {
                continue;
            };
            let mut paint = Paint::default();
            paint.set_color_rgba8(
                rgb[0],
                rgb[1],
                rgb[2],
                (particle.opacity
                    * field.opacity_at(time, duration_us as f64 / 1_000_000.0)
                    * 255.0)
                    .round() as u8,
            );
            pixmap.fill_path(
                &circle,
                &paint,
                resvg::tiny_skia::FillRule::Winding,
                Transform::identity(),
                None,
            );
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
    }
}

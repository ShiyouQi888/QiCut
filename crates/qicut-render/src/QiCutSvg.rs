//! Deterministic rasterization for bounded static SVG composition layers.

use std::{fs, io::Read, path::Path};

use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use qicut_project::qicut_validate_vector_svg;
use resvg::{tiny_skia, usvg};

const QICUT_SVG_MAX_DIMENSION: u32 = 16_384;
const QICUT_SVG_MAX_PIXELS: u64 = 100_000_000;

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

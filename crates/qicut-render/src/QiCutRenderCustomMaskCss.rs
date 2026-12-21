use image::{ImageFormat, ImageReader, imageops::FilterType};
use qicut_project::{
    QiCutAnimatedProperty, QiCutAnimationTrack, QiCutCustomMaskCss, QiCutValue,
    qicut_css_color_srgb_rgba, qicut_decode_css_svg_data_url,
};
use std::path::{Path, PathBuf};

pub const QICUT_CSS_MASK_MAX_LAYERS: usize = 8;
pub const QICUT_CSS_MASK_MAX_STOPS: usize = 32;
pub const QICUT_CSS_MASK_MAX_EXPRESSION_BYTES: usize = 2 << 20;
const QICUT_CSS_MASK_MAX_REPEAT_TILES: f64 = 1_048_576.0;
const QICUT_CSS_MASK_MAX_IMAGE_PIXELS: u64 = 64_000_000;

enum QiCutCssMaskLayer {
    Linear {
        angle_degrees: f64,
        repeating: bool,
        stops: Vec<QiCutMaskColorStop>,
    },
    Radial {
        center_x_percent: f64,
        center_y_percent: f64,
        radius_x_percent: f64,
        radius_y_percent: f64,
        repeating: bool,
        stops: Vec<QiCutMaskColorStop>,
    },
    Conic {
        center_x_percent: f64,
        center_y_percent: f64,
        from_degrees: f64,
        repeating: bool,
        stops: Vec<QiCutMaskColorStop>,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum QiCutCssMaskMode {
    Alpha,
    Luminance,
}

#[derive(Clone, Copy)]
struct QiCutMaskColorStop {
    position_percent: f64,
    alpha: f64,
    red: f64,
    green: f64,
    blue: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) enum QiCutMaskComposite {
    Add,
    Intersect,
    Subtract,
    Exclude,
}

struct QiCutCssMaskLayout {
    width_px: f64,
    height_px: f64,
    position_x: QiCutCssMaskAxisPosition,
    position_y: QiCutCssMaskAxisPosition,
    width_expression: Option<String>,
    height_expression: Option<String>,
    offset_x_px: f64,
    offset_y_px: f64,
    offset_x_expression: Option<String>,
    offset_y_expression: Option<String>,
    repeat_x: QiCutCssMaskAxisRepeat,
    repeat_y: QiCutCssMaskAxisRepeat,
    clip_to_box: bool,
}

#[derive(Default)]
struct QiCutCssMaskLayoutExpressionOverrides {
    width: Option<String>,
    height: Option<String>,
    offset_x: Option<String>,
    offset_y: Option<String>,
    geometry: Option<QiCutCssMaskGeometryExpressions>,
    stop_positions: Option<Vec<String>>,
    stop_channels: Option<Vec<QiCutCssMaskStopChannelExpressions>>,
}

/// Radial sizing forms whose geometry can be re-evaluated as the mask image box changes.
#[derive(Clone, Copy)]
enum QiCutCssRadialSizeAnimation {
    Ellipse {
        radius_x_is_pixels: bool,
        radius_y_is_pixels: bool,
    },
    CirclePixels,
    CirclePercentage(f64),
    CircleSide {
        farthest: bool,
    },
    CircleCorner {
        farthest: bool,
    },
}

enum QiCutCssMaskGeometryExpressions {
    Linear {
        angle_degrees: String,
    },
    Radial {
        center_x_percent: String,
        center_y_percent: String,
        radius_x_percent: String,
        radius_y_percent: String,
    },
    Conic {
        center_x_percent: String,
        center_y_percent: String,
        from_degrees: String,
    },
}

struct QiCutCssMaskStopChannelExpressions {
    alpha: String,
    red_premultiplied: String,
    green_premultiplied: String,
    blue_premultiplied: String,
}

#[derive(Clone, Copy)]
enum QiCutCssMaskStopChannel {
    Alpha,
    RedPremultiplied,
    GreenPremultiplied,
    BluePremultiplied,
}

impl QiCutCssMaskStopChannelExpressions {
    fn get(&self, channel: QiCutCssMaskStopChannel) -> &str {
        match channel {
            QiCutCssMaskStopChannel::Alpha => &self.alpha,
            QiCutCssMaskStopChannel::RedPremultiplied => &self.red_premultiplied,
            QiCutCssMaskStopChannel::GreenPremultiplied => &self.green_premultiplied,
            QiCutCssMaskStopChannel::BluePremultiplied => &self.blue_premultiplied,
        }
    }
}

#[derive(Clone, Copy)]
enum QiCutCssMaskRepeatMode {
    Repeat,
    NoRepeat,
    Space,
    Round,
}

#[derive(Clone, Copy)]
enum QiCutCssMaskAxisRepeat {
    Repeat,
    NoRepeat,
    Space { period_px: f64 },
}

pub(super) fn qicut_custom_mask_css_filter(
    mask: &QiCutCustomMaskCss,
    width: u32,
    height: u32,
    padding: u32,
) -> Result<String, String> {
    let coverage = qicut_custom_mask_css_coverage(mask, width, height, padding)?;
    Ok(qicut_alpha_mask_filter(&coverage))
}

pub(super) fn qicut_custom_mask_css_image_asset_ids(
    mask: &QiCutCustomMaskCss,
) -> Result<Option<Vec<&str>>, String> {
    let layers = qicut_split_css_layers(&mask.image);
    let mut has_image_layer = false;
    let mut registered_image_layer_count = 0;
    for layer in &layers {
        if !qicut_css_mask_is_url_image(layer) {
            continue;
        }
        has_image_layer = true;
        if qicut_css_mask_inline_svg(layer)?.is_none() {
            registered_image_layer_count += 1;
        }
    }
    if !has_image_layer {
        return Ok(None);
    }
    if mask.image_asset_ids.len() != registered_image_layer_count {
        return Err(format!(
            "a URL-backed custom CSS mask needs {registered_image_layer_count} registered QiCut image assets"
        ));
    }
    Ok(Some(
        mask.image_asset_ids.iter().map(String::as_str).collect(),
    ))
}

#[derive(Debug)]
pub(super) enum QiCutCustomMaskCssRenderLayer {
    UrlImage {
        asset_id: String,
        composite: QiCutMaskComposite,
    },
    InlineSvg {
        svg: String,
        composite: QiCutMaskComposite,
    },
    Gradient {
        coverage: String,
        composite: QiCutMaskComposite,
    },
}

pub(super) fn qicut_custom_mask_css_render_layers(
    mask: &QiCutCustomMaskCss,
    width: u32,
    height: u32,
    padding: u32,
) -> Result<Vec<QiCutCustomMaskCssRenderLayer>, String> {
    let images = qicut_split_css_layers(&mask.image);
    if images.len() > QICUT_CSS_MASK_MAX_LAYERS {
        return Err(format!(
            "custom CSS mask has {} layers; the native renderer supports at most {QICUT_CSS_MASK_MAX_LAYERS}",
            images.len()
        ));
    }
    if images.is_empty() {
        return Ok(Vec::new());
    }
    let asset_ids = qicut_custom_mask_css_image_asset_ids(mask)?.unwrap_or_default();
    let layouts = qicut_css_mask_layouts(mask, width, height, images.len())?;
    let modes = qicut_css_mask_modes(mask.mode.as_deref(), images.len())?;
    let operations = qicut_parse_mask_composite(mask.composite.as_deref(), images.len())?;
    let mut asset_index = 0;
    images
        .iter()
        .zip(layouts)
        .zip(modes)
        .zip(operations)
        .map(|(((image, layout), mode), composite)| {
            if qicut_css_mask_is_url_image(image) {
                if let Some(svg) = qicut_css_mask_inline_svg(image)? {
                    return Ok(QiCutCustomMaskCssRenderLayer::InlineSvg { svg, composite });
                }
                let asset_id = asset_ids
                    .get(asset_index)
                    .ok_or_else(|| {
                        "custom CSS mask URL layer has no registered QiCut image asset".to_owned()
                    })?
                    .to_string();
                asset_index += 1;
                return Ok(QiCutCustomMaskCssRenderLayer::UrlImage {
                    asset_id,
                    composite,
                });
            }
            let coverage = if qicut_css_mask_is_none_layer(image)
                || layout.width_px <= 0.0
                || layout.height_px <= 0.0
            {
                "0".to_owned()
            } else {
                let layer =
                    qicut_parse_css_mask_layer(image, layout.width_px, layout.height_px, mode)?;
                qicut_css_mask_layer_expression(&layer, layout, width, height, padding, mode, None)
            };
            Ok(QiCutCustomMaskCssRenderLayer::Gradient {
                coverage,
                composite,
            })
        })
        .collect::<Result<Vec<_>, String>>()
}

pub(super) struct QiCutCustomMaskCssImageAsset {
    pub source_path: PathBuf,
    pub source_width: u32,
    pub source_height: u32,
}

pub(super) struct QiCutCustomMaskCssImageRequest<'a> {
    pub mask: &'a QiCutCustomMaskCss,
    pub assets: &'a [QiCutCustomMaskCssImageAsset],
    pub width: u32,
    pub height: u32,
    pub padding: u32,
    pub output_path: &'a Path,
}

pub(super) fn qicut_render_custom_mask_css_image(
    request: QiCutCustomMaskCssImageRequest<'_>,
) -> Result<bool, String> {
    let QiCutCustomMaskCssImageRequest {
        mask,
        assets,
        width,
        height,
        padding,
        output_path,
    } = request;
    let Some(asset_ids) = qicut_custom_mask_css_image_asset_ids(mask)? else {
        return Ok(false);
    };
    let layer_count = qicut_split_css_layers(&mask.image).len();
    if assets.len() != layer_count || asset_ids.len() != layer_count {
        return Err("custom CSS mask image asset count does not match its layers".to_owned());
    }
    if width == 0 || height == 0 {
        return Err("custom CSS mask target dimensions are invalid".to_owned());
    }
    let operations = qicut_parse_mask_composite(mask.composite.as_deref(), layer_count)?;
    let sizes = qicut_css_mask_property_layers(
        mask.size.as_deref(),
        "auto auto",
        layer_count,
        "mask-size",
    )?;
    let positions = qicut_css_mask_property_layers(
        mask.position.as_deref(),
        "0% 0%",
        layer_count,
        "mask-position",
    )?;
    let repeats = qicut_css_mask_property_layers(
        mask.repeat.as_deref(),
        "repeat",
        layer_count,
        "mask-repeat",
    )?;
    let origins = qicut_css_mask_property_layers(
        mask.origin.as_deref(),
        "border-box",
        layer_count,
        "mask-origin",
    )?;
    let clips = qicut_css_mask_property_layers(
        mask.clip.as_deref(),
        "border-box",
        layer_count,
        "mask-clip",
    )?;
    let modes = qicut_css_mask_modes(mask.mode.as_deref(), layer_count)?;
    let layers = qicut_split_css_layers(&mask.image);
    let mut coverage: Option<image::GrayImage> = None;
    for index in (0..layer_count).rev() {
        let layer_mask = QiCutCustomMaskCss {
            image: layers[index].to_owned(),
            image_asset_ids: vec![asset_ids[index].to_owned()],
            composite: None,
            mode: Some(
                match modes[index] {
                    QiCutCssMaskMode::Alpha => "alpha",
                    QiCutCssMaskMode::Luminance => "luminance",
                }
                .to_owned(),
            ),
            size: Some(sizes[index].to_owned()),
            position: Some(positions[index].to_owned()),
            repeat: Some(repeats[index].to_owned()),
            origin: Some(origins[index].to_owned()),
            clip: Some(clips[index].to_owned()),
        };
        let asset = &assets[index];
        let source = qicut_render_custom_mask_css_image_layer(
            &layer_mask,
            &asset.source_path,
            asset.source_width,
            asset.source_height,
            width,
            height,
            padding,
        )?;
        if let Some(destination) = coverage.as_mut() {
            for (source_pixel, destination_pixel) in source.pixels().zip(destination.pixels_mut()) {
                let source = f64::from(source_pixel.0[0]) / 255.0;
                let destination = f64::from(destination_pixel.0[0]) / 255.0;
                let value = match operations[index] {
                    QiCutMaskComposite::Add => source + destination * (1.0 - source),
                    QiCutMaskComposite::Intersect => source * destination,
                    QiCutMaskComposite::Subtract => source * (1.0 - destination),
                    QiCutMaskComposite::Exclude => {
                        source * (1.0 - destination) + destination * (1.0 - source)
                    }
                };
                destination_pixel.0[0] = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
        } else {
            coverage = Some(source);
        }
    }
    let coverage = coverage.ok_or_else(|| "custom CSS mask has no image layers".to_owned())?;
    coverage
        .save_with_format(output_path, ImageFormat::Png)
        .map_err(|error| format!("custom CSS mask image could not be cached: {error}"))?;
    Ok(true)
}

pub(super) struct QiCutCustomMaskCssImageLayerRequest<'a> {
    pub mask: &'a QiCutCustomMaskCss,
    pub layer_index: usize,
    pub asset: &'a QiCutCustomMaskCssImageAsset,
    pub width: u32,
    pub height: u32,
    pub padding: u32,
    pub output_path: &'a Path,
}

pub(super) fn qicut_render_custom_mask_css_image_layer_file(
    request: QiCutCustomMaskCssImageLayerRequest<'_>,
) -> Result<(), String> {
    let QiCutCustomMaskCssImageLayerRequest {
        mask,
        layer_index,
        asset,
        width,
        height,
        padding,
        output_path,
    } = request;
    let layers = qicut_split_css_layers(&mask.image);
    let layer_count = layers.len();
    let image = layers
        .get(layer_index)
        .ok_or_else(|| "custom CSS mask image layer index is invalid".to_owned())?;
    if !qicut_css_mask_is_url_image(image) {
        return Err("custom CSS mask layer is not a registered URL image".to_owned());
    }
    let asset_ids = qicut_custom_mask_css_image_asset_ids(mask)?
        .ok_or_else(|| "custom CSS mask has no registered URL image layers".to_owned())?;
    let mut asset_index = 0_usize;
    for layer in &layers[..layer_index] {
        if qicut_css_mask_is_url_image(layer) && qicut_css_mask_inline_svg(layer)?.is_none() {
            asset_index += 1;
        }
    }
    let asset_id = asset_ids
        .get(asset_index)
        .ok_or_else(|| "custom CSS mask URL layer has no registered image asset".to_owned())?;
    let sizes = qicut_css_mask_property_layers(
        mask.size.as_deref(),
        "auto auto",
        layer_count,
        "mask-size",
    )?;
    let positions = qicut_css_mask_property_layers(
        mask.position.as_deref(),
        "0% 0%",
        layer_count,
        "mask-position",
    )?;
    let repeats = qicut_css_mask_property_layers(
        mask.repeat.as_deref(),
        "repeat",
        layer_count,
        "mask-repeat",
    )?;
    let origins = qicut_css_mask_property_layers(
        mask.origin.as_deref(),
        "border-box",
        layer_count,
        "mask-origin",
    )?;
    let clips = qicut_css_mask_property_layers(
        mask.clip.as_deref(),
        "border-box",
        layer_count,
        "mask-clip",
    )?;
    let modes = qicut_css_mask_modes(mask.mode.as_deref(), layer_count)?;
    let layer_mask = QiCutCustomMaskCss {
        image: (*image).to_owned(),
        image_asset_ids: vec![(*asset_id).to_owned()],
        composite: None,
        mode: Some(
            match modes[layer_index] {
                QiCutCssMaskMode::Alpha => "alpha",
                QiCutCssMaskMode::Luminance => "luminance",
            }
            .to_owned(),
        ),
        size: Some(sizes[layer_index].to_owned()),
        position: Some(positions[layer_index].to_owned()),
        repeat: Some(repeats[layer_index].to_owned()),
        origin: Some(origins[layer_index].to_owned()),
        clip: Some(clips[layer_index].to_owned()),
    };
    let coverage = qicut_render_custom_mask_css_image_layer(
        &layer_mask,
        &asset.source_path,
        asset.source_width,
        asset.source_height,
        width,
        height,
        padding,
    )?;
    coverage
        .save_with_format(output_path, ImageFormat::Png)
        .map_err(|error| format!("custom CSS mask layer could not be cached: {error}"))
}

pub(super) fn qicut_render_custom_mask_css_inline_svg_layer_file(
    mask: &QiCutCustomMaskCss,
    layer_index: usize,
    source_path: &Path,
    source_dimensions: (u32, u32),
    output_dimensions: (u32, u32),
    padding: u32,
    output_path: &Path,
) -> Result<(), String> {
    let (source_width, source_height) = source_dimensions;
    let (width, height) = output_dimensions;
    let layers = qicut_split_css_layers(&mask.image);
    let layer_count = layers.len();
    let image = layers
        .get(layer_index)
        .ok_or_else(|| "custom CSS mask inline SVG layer index is invalid".to_owned())?;
    if qicut_css_mask_inline_svg(image)?.is_none() {
        return Err("custom CSS mask layer is not an inline SVG data URL".to_owned());
    }
    let sizes = qicut_css_mask_property_layers(
        mask.size.as_deref(),
        "auto auto",
        layer_count,
        "mask-size",
    )?;
    let positions = qicut_css_mask_property_layers(
        mask.position.as_deref(),
        "0% 0%",
        layer_count,
        "mask-position",
    )?;
    let repeats = qicut_css_mask_property_layers(
        mask.repeat.as_deref(),
        "repeat",
        layer_count,
        "mask-repeat",
    )?;
    let origins = qicut_css_mask_property_layers(
        mask.origin.as_deref(),
        "border-box",
        layer_count,
        "mask-origin",
    )?;
    let clips = qicut_css_mask_property_layers(
        mask.clip.as_deref(),
        "border-box",
        layer_count,
        "mask-clip",
    )?;
    let modes = qicut_css_mask_modes(mask.mode.as_deref(), layer_count)?;
    let layer_mask = QiCutCustomMaskCss {
        image: (*image).to_owned(),
        image_asset_ids: Vec::new(),
        composite: None,
        mode: Some(
            match modes[layer_index] {
                QiCutCssMaskMode::Alpha => "alpha",
                QiCutCssMaskMode::Luminance => "luminance",
            }
            .to_owned(),
        ),
        size: Some(sizes[layer_index].to_owned()),
        position: Some(positions[layer_index].to_owned()),
        repeat: Some(repeats[layer_index].to_owned()),
        origin: Some(origins[layer_index].to_owned()),
        clip: Some(clips[layer_index].to_owned()),
    };
    let coverage = qicut_render_custom_mask_css_image_layer(
        &layer_mask,
        source_path,
        source_width,
        source_height,
        width,
        height,
        padding,
    )?;
    coverage
        .save_with_format(output_path, ImageFormat::Png)
        .map_err(|error| format!("custom inline SVG mask layer could not be cached: {error}"))
}

fn qicut_render_custom_mask_css_image_layer(
    mask: &QiCutCustomMaskCss,
    source_path: &Path,
    source_width: u32,
    source_height: u32,
    width: u32,
    height: u32,
    padding: u32,
) -> Result<image::GrayImage, String> {
    let _ = qicut_custom_mask_css_image_asset_ids(mask)?;
    let source_pixels = u64::from(source_width) * u64::from(source_height);
    if source_width == 0
        || source_height == 0
        || source_width > 16_384
        || source_height > 16_384
        || source_pixels > QICUT_CSS_MASK_MAX_IMAGE_PIXELS
        || width == 0
        || height == 0
    {
        return Err("custom CSS mask image or target dimensions are invalid".to_owned());
    }
    let output_width = width
        .checked_add(padding.saturating_mul(2))
        .filter(|dimension| *dimension <= 16_384)
        .ok_or_else(|| "custom CSS mask image exceeds the 16384-pixel render bound".to_owned())?;
    let output_height = height
        .checked_add(padding.saturating_mul(2))
        .filter(|dimension| *dimension <= 16_384)
        .ok_or_else(|| "custom CSS mask image exceeds the 16384-pixel render bound".to_owned())?;
    if u64::from(output_width) * u64::from(output_height) > QICUT_CSS_MASK_MAX_IMAGE_PIXELS {
        return Err("custom CSS mask image exceeds QiCut's 64-megapixel render bound".to_owned());
    }
    let image = ImageReader::open(source_path)
        .map_err(|error| format!("custom CSS mask image could not be opened: {error}"))?
        .decode()
        .map_err(|error| format!("custom CSS mask image could not be decoded: {error}"))?
        .to_rgba8();
    if image.width() != source_width || image.height() != source_height {
        return Err("custom CSS mask image dimensions changed after import".to_owned());
    }
    let intrinsic_width = f64::from(source_width);
    let intrinsic_height = f64::from(source_height);
    let box_width = f64::from(width);
    let box_height = f64::from(height);
    let size = qicut_css_mask_property_layers(mask.size.as_deref(), "auto auto", 1, "mask-size")?
        [0]
    .trim();
    let size_tokens = qicut_split_css_components(size);
    let (mut tile_width, mut tile_height) = match size_tokens.as_slice() {
        [keyword] if keyword.eq_ignore_ascii_case("cover") => {
            let scale = (box_width / intrinsic_width).max(box_height / intrinsic_height);
            (intrinsic_width * scale, intrinsic_height * scale)
        }
        [keyword] if keyword.eq_ignore_ascii_case("contain") => {
            let scale = (box_width / intrinsic_width).min(box_height / intrinsic_height);
            (intrinsic_width * scale, intrinsic_height * scale)
        }
        [one] if one.eq_ignore_ascii_case("auto") => (intrinsic_width, intrinsic_height),
        [one] => {
            let tile_width = qicut_css_mask_dimension(one, box_width)?;
            (tile_width, tile_width * intrinsic_height / intrinsic_width)
        }
        [x, y] => match (
            x.eq_ignore_ascii_case("auto"),
            y.eq_ignore_ascii_case("auto"),
        ) {
            (true, true) => (intrinsic_width, intrinsic_height),
            (false, true) => {
                let tile_width = qicut_css_mask_dimension(x, box_width)?;
                (tile_width, tile_width * intrinsic_height / intrinsic_width)
            }
            (true, false) => {
                let tile_height = qicut_css_mask_dimension(y, box_height)?;
                (
                    tile_height * intrinsic_width / intrinsic_height,
                    tile_height,
                )
            }
            (false, false) => (
                qicut_css_mask_dimension(x, box_width)?,
                qicut_css_mask_dimension(y, box_height)?,
            ),
        },
        _ => return Err(format!("custom CSS mask-size is unsupported: {size}")),
    };
    if !tile_width.is_finite()
        || !tile_height.is_finite()
        || tile_width < 0.0
        || tile_height < 0.0
        || tile_width > 1_048_576.0
        || tile_height > 1_048_576.0
    {
        return Err("custom CSS mask image size exceeds QiCut's pixel bounds".to_owned());
    }
    tile_width = tile_width.max(1.0);
    tile_height = tile_height.max(1.0);
    let size_px = format!(
        "{}px {}px",
        qicut_css_mask_number(tile_width),
        qicut_css_mask_number(tile_height)
    );
    let position =
        qicut_css_mask_property_layers(mask.position.as_deref(), "0% 0%", 1, "mask-position")?[0];
    let repeat =
        qicut_css_mask_property_layers(mask.repeat.as_deref(), "repeat", 1, "mask-repeat")?[0];
    let origin =
        qicut_css_mask_property_layers(mask.origin.as_deref(), "border-box", 1, "mask-origin")?[0];
    let clip =
        qicut_css_mask_property_layers(mask.clip.as_deref(), "border-box", 1, "mask-clip")?[0];
    let layout = qicut_css_mask_layout(
        &size_px, position, repeat, origin, clip, box_width, box_height,
    )?;
    let mode = qicut_css_mask_modes(mask.mode.as_deref(), 1)?[0];
    let resized = image::imageops::resize(
        &image,
        layout.width_px.round().clamp(1.0, 16_384.0) as u32,
        layout.height_px.round().clamp(1.0, 16_384.0) as u32,
        FilterType::Lanczos3,
    );
    let mut output = image::GrayImage::new(output_width, output_height);
    let offset_x = layout.offset_x_px + f64::from(padding);
    let offset_y = layout.offset_y_px + f64::from(padding);
    for y in 0..output_height {
        for x in 0..output_width {
            let local_x = f64::from(x) - offset_x;
            let local_y = f64::from(y) - offset_y;
            if layout.clip_to_box
                && (f64::from(x) < f64::from(padding)
                    || f64::from(y) < f64::from(padding)
                    || f64::from(x) >= f64::from(padding + width)
                    || f64::from(y) >= f64::from(padding + height))
            {
                continue;
            }
            let tile_x =
                qicut_css_mask_image_tile_coordinate(local_x, layout.repeat_x, resized.width());
            let tile_y =
                qicut_css_mask_image_tile_coordinate(local_y, layout.repeat_y, resized.height());
            let (Some(tile_x), Some(tile_y)) = (tile_x, tile_y) else {
                continue;
            };
            let pixel = resized.get_pixel(tile_x, tile_y).0;
            let alpha = f64::from(pixel[3]) / 255.0;
            let coverage = match mode {
                QiCutCssMaskMode::Alpha => alpha,
                QiCutCssMaskMode::Luminance => {
                    let linear = [pixel[0], pixel[1], pixel[2]].map(|channel| {
                        let encoded = f64::from(channel) / 255.0;
                        if encoded <= 0.04045 {
                            encoded / 12.92
                        } else {
                            ((encoded + 0.055) / 1.055).powf(2.4)
                        }
                    });
                    (0.2126 * linear[0] + 0.7152 * linear[1] + 0.0722 * linear[2]) * alpha
                }
            };
            output.put_pixel(
                x,
                y,
                image::Luma([(coverage.clamp(0.0, 1.0) * 255.0).round() as u8]),
            );
        }
    }
    Ok(output)
}

fn qicut_css_mask_image_tile_coordinate(
    coordinate: f64,
    repeat: QiCutCssMaskAxisRepeat,
    size: u32,
) -> Option<u32> {
    if size == 0 || !coordinate.is_finite() {
        return None;
    }
    let size_f64 = f64::from(size);
    let tile_coordinate = match repeat {
        QiCutCssMaskAxisRepeat::NoRepeat => {
            if !(0.0..size_f64).contains(&coordinate) {
                return None;
            }
            coordinate
        }
        QiCutCssMaskAxisRepeat::Repeat => coordinate.rem_euclid(size_f64),
        QiCutCssMaskAxisRepeat::Space { period_px } => coordinate.rem_euclid(period_px),
    };
    if tile_coordinate >= size_f64 {
        None
    } else {
        Some(tile_coordinate.floor().max(0.0) as u32)
    }
}

fn qicut_css_mask_is_url_image(value: &str) -> bool {
    let value = value.trim();
    value
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("url("))
        && value.ends_with(')')
}

fn qicut_css_mask_is_none_layer(value: &str) -> bool {
    value.trim().eq_ignore_ascii_case("none")
}

fn qicut_css_mask_inline_svg(value: &str) -> Result<Option<String>, String> {
    let value = value.trim();
    if !qicut_css_mask_is_url_image(value) {
        return Ok(None);
    }
    let arguments = value
        .get(4..value.len() - 1)
        .ok_or_else(|| "custom CSS mask url() layer is malformed".to_owned())?
        .trim();
    let source = if let Some(quote) = arguments
        .as_bytes()
        .first()
        .copied()
        .filter(|quote| matches!(quote, b'\'' | b'"'))
    {
        if arguments.as_bytes().last().copied() != Some(quote) || arguments.len() < 2 {
            return Err("custom CSS mask url() layer has an unclosed quote".to_owned());
        }
        &arguments[1..arguments.len() - 1]
    } else {
        arguments
    };
    if !source
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:"))
    {
        return Ok(None);
    }
    qicut_decode_css_svg_data_url(source)
}

pub(super) fn qicut_custom_mask_css_animation_filter(
    track: &QiCutAnimationTrack,
    width: u32,
    height: u32,
    padding: u32,
    time_expression: &str,
) -> Result<Option<String>, String> {
    if track.property != QiCutAnimatedProperty::CustomMaskCss || track.keyframes.is_empty() {
        return Ok(None);
    }
    let coverages = track
        .keyframes
        .iter()
        .map(|keyframe| match &keyframe.value {
            QiCutValue::CustomMaskCss { value: Some(mask) } => {
                qicut_custom_mask_css_coverage(mask, width, height, padding)
            }
            QiCutValue::CustomMaskCss { value: None } => Ok("1".to_owned()),
            _ => Err("custom CSS mask animation contains an invalid keyframe value".to_owned()),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut coverage = coverages
        .last()
        .cloned()
        .ok_or_else(|| "custom CSS mask animation is empty".to_owned())?;
    for index in (0..coverages.len().saturating_sub(1)).rev() {
        let left = &track.keyframes[index];
        let right = &track.keyframes[index + 1];
        let segment = if let Some(expressions) =
            qicut_custom_mask_css_size_transition(left, right, width, height, time_expression)?
        {
            let QiCutValue::CustomMaskCss { value: Some(mask) } = &left.value else {
                return Err(
                    "custom CSS mask animation contains an invalid keyframe value".to_owned(),
                );
            };
            qicut_custom_mask_css_coverage_with_layout_expressions(
                mask,
                width,
                height,
                padding,
                Some(&expressions),
            )?
        } else if let Some(expressions) =
            qicut_custom_mask_css_position_transition(left, right, width, height, time_expression)?
        {
            let QiCutValue::CustomMaskCss { value: Some(mask) } = &left.value else {
                return Err(
                    "custom CSS mask animation contains an invalid keyframe value".to_owned(),
                );
            };
            qicut_custom_mask_css_coverage_with_layout_expressions(
                mask,
                width,
                height,
                padding,
                Some(&expressions),
            )?
        } else if let Some(expressions) = qicut_custom_mask_css_gradient_stop_transition(
            left,
            right,
            width,
            height,
            time_expression,
        )? {
            let QiCutValue::CustomMaskCss { value: Some(mask) } = &left.value else {
                return Err(
                    "custom CSS mask animation contains an invalid keyframe value".to_owned(),
                );
            };
            qicut_custom_mask_css_coverage_with_layout_expressions(
                mask,
                width,
                height,
                padding,
                Some(&expressions),
            )?
        } else if coverages[index] == coverages[index + 1] {
            coverages[index].clone()
        } else {
            let switch_time_us = qicut_custom_mask_css_switch_time_us(left, right);
            let switch_time_seconds = (switch_time_us as f64) / 1_000_000.0;
            format!(
                "if(lt(({time_expression}),{switch_time_seconds:.6}),{},{} )",
                coverages[index],
                coverages[index + 1]
            )
        };
        let segment_end_seconds = (right.at_us as f64) / 1_000_000.0;
        coverage =
            format!("if(lt(({time_expression}),{segment_end_seconds:.6}),{segment},{coverage})");
        if coverage.len() > QICUT_CSS_MASK_MAX_EXPRESSION_BYTES {
            return Err(format!(
                "custom CSS mask animation exceeds QiCut's {} MiB expression limit",
                QICUT_CSS_MASK_MAX_EXPRESSION_BYTES >> 20
            ));
        }
    }
    if let Some(first) = track.keyframes.first() {
        let first_seconds = (first.at_us as f64) / 1_000_000.0;
        coverage = format!(
            "if(lt(({time_expression}),{first_seconds:.6}),{},{} )",
            coverages[0], coverage
        );
    }
    if coverage.len() > QICUT_CSS_MASK_MAX_EXPRESSION_BYTES {
        return Err(format!(
            "custom CSS mask animation exceeds QiCut's {} MiB expression limit",
            QICUT_CSS_MASK_MAX_EXPRESSION_BYTES >> 20
        ));
    }
    Ok(Some(qicut_alpha_mask_filter(&coverage)))
}

fn qicut_custom_mask_css_switch_time_us(
    left: &qicut_project::QiCutKeyframe,
    right: &qicut_project::QiCutKeyframe,
) -> u64 {
    if left.easing == qicut_project::QiCutEasing::Hold {
        return right.at_us;
    }
    let span_us = right.at_us.saturating_sub(left.at_us);
    if span_us == 0 {
        return right.at_us;
    }
    let progress = match left.easing {
        qicut_project::QiCutEasing::Hold => 1.0,
        qicut_project::QiCutEasing::Linear => 0.5,
        qicut_project::QiCutEasing::Bezier => {
            let curve = left.bezier.unwrap_or_default();
            let mut lower = 0.0;
            let mut upper = 1.0;
            for _ in 0..48 {
                let midpoint = (lower + upper) / 2.0;
                if curve.sample(midpoint) < 0.5 {
                    lower = midpoint;
                } else {
                    upper = midpoint;
                }
            }
            (lower + upper) / 2.0
        }
    };
    left.at_us
        .saturating_add((span_us as f64 * progress).round() as u64)
}

fn qicut_custom_mask_css_position_transition(
    left: &qicut_project::QiCutKeyframe,
    right: &qicut_project::QiCutKeyframe,
    width: u32,
    height: u32,
    time_expression: &str,
) -> Result<Option<Vec<QiCutCssMaskLayoutExpressionOverrides>>, String> {
    let (
        QiCutValue::CustomMaskCss {
            value: Some(left_mask),
        },
        QiCutValue::CustomMaskCss {
            value: Some(right_mask),
        },
    ) = (&left.value, &right.value)
    else {
        return Ok(None);
    };
    // CSS size keywords and comma-separated lists need different interpolation rules.
    if left_mask.image != right_mask.image
        || left_mask.composite != right_mask.composite
        || left_mask.mode != right_mask.mode
        || left_mask.size != right_mask.size
        || left_mask.repeat != right_mask.repeat
        || left_mask.origin != right_mask.origin
        || left_mask.clip != right_mask.clip
        || left_mask.position == right_mask.position
        || left.easing == qicut_project::QiCutEasing::Hold
    {
        return Ok(None);
    }

    let layer_count = qicut_split_css_layers(&left_mask.image).len();
    if layer_count == 0 || layer_count > QICUT_CSS_MASK_MAX_LAYERS {
        return Ok(None);
    }
    let left_layouts = qicut_css_mask_layouts(left_mask, width, height, layer_count)?;
    let right_layouts = qicut_css_mask_layouts(right_mask, width, height, layer_count)?;
    if left_layouts.len() != right_layouts.len()
        || left_layouts
            .iter()
            .zip(&right_layouts)
            .any(|(left, right)| {
                left.width_px != right.width_px || left.height_px != right.height_px
            })
    {
        return Ok(None);
    }

    let Some(progress) = qicut_custom_mask_css_interpolation_progress(left, right, time_expression)
    else {
        return Ok(None);
    };
    let mut any_position_changed = false;
    let overrides = left_layouts
        .iter()
        .zip(&right_layouts)
        .map(|(left_layout, right_layout)| {
            let offset_x = (!matches!(left_layout.repeat_x, QiCutCssMaskAxisRepeat::Space { .. })
                && left_layout.offset_x_px != right_layout.offset_x_px)
                .then(|| {
                    qicut_custom_mask_css_interpolate_number(
                        left_layout.offset_x_px,
                        right_layout.offset_x_px,
                        &progress,
                    )
                });
            let offset_y = (!matches!(left_layout.repeat_y, QiCutCssMaskAxisRepeat::Space { .. })
                && left_layout.offset_y_px != right_layout.offset_y_px)
                .then(|| {
                    qicut_custom_mask_css_interpolate_number(
                        left_layout.offset_y_px,
                        right_layout.offset_y_px,
                        &progress,
                    )
                });
            any_position_changed |= offset_x.is_some() || offset_y.is_some();
            QiCutCssMaskLayoutExpressionOverrides {
                offset_x,
                offset_y,
                ..QiCutCssMaskLayoutExpressionOverrides::default()
            }
        })
        .collect::<Vec<_>>();
    Ok(any_position_changed.then_some(overrides))
}

fn qicut_custom_mask_css_size_transition(
    left: &qicut_project::QiCutKeyframe,
    right: &qicut_project::QiCutKeyframe,
    width: u32,
    height: u32,
    time_expression: &str,
) -> Result<Option<Vec<QiCutCssMaskLayoutExpressionOverrides>>, String> {
    let (
        QiCutValue::CustomMaskCss {
            value: Some(left_mask),
        },
        QiCutValue::CustomMaskCss {
            value: Some(right_mask),
        },
    ) = (&left.value, &right.value)
    else {
        return Ok(None);
    };
    let images = qicut_split_css_layers(&left_mask.image);
    if left_mask.image != right_mask.image
        || left_mask.composite != right_mask.composite
        || left_mask.mode != right_mask.mode
        || left_mask.repeat != right_mask.repeat
        || left_mask.origin != right_mask.origin
        || left_mask.clip != right_mask.clip
        || left_mask.size == right_mask.size
        || images.is_empty()
        || images.len() > QICUT_CSS_MASK_MAX_LAYERS
        || images
            .iter()
            .any(|image| qicut_css_mask_is_none_layer(image))
        || !qicut_css_mask_sizes_are_interpolable(left_mask.size.as_deref())
        || !qicut_css_mask_sizes_are_interpolable(right_mask.size.as_deref())
    {
        return Ok(None);
    }
    let Some(progress) = qicut_custom_mask_css_interpolation_progress(left, right, time_expression)
    else {
        return Ok(None);
    };
    let left_layouts = qicut_css_mask_layouts(left_mask, width, height, images.len())?;
    let right_layouts = qicut_css_mask_layouts(right_mask, width, height, images.len())?;
    let left_modes = qicut_css_mask_modes(left_mask.mode.as_deref(), images.len())?;
    let right_modes = qicut_css_mask_modes(right_mask.mode.as_deref(), images.len())?;
    let left_repeats = qicut_css_mask_property_layers(
        left_mask.repeat.as_deref(),
        "repeat",
        images.len(),
        "mask-repeat",
    )?;
    if left_layouts.len() != images.len()
        || right_layouts.len() != images.len()
        || left_modes != right_modes
    {
        return Ok(None);
    }
    let mut any_size_or_position_changed = false;
    let mut overrides = Vec::with_capacity(images.len());
    for (index, image) in images.iter().enumerate() {
        let left_layout = &left_layouts[index];
        let right_layout = &right_layouts[index];
        if left_layout.width_px <= 0.0
            || left_layout.height_px <= 0.0
            || right_layout.width_px <= 0.0
            || right_layout.height_px <= 0.0
        {
            return Ok(None);
        }

        let layer_size_changed = left_layout.width_px != right_layout.width_px
            || left_layout.height_px != right_layout.height_px;
        let position_x_changed = left_layout.position_x != right_layout.position_x;
        let position_y_changed = left_layout.position_y != right_layout.position_y;
        let width_expression = qicut_custom_mask_css_interpolate_number(
            left_layout.width_px,
            right_layout.width_px,
            &progress,
        );
        let height_expression = qicut_custom_mask_css_interpolate_number(
            left_layout.height_px,
            right_layout.height_px,
            &progress,
        );
        let mut geometry = None;
        if layer_size_changed {
            let (repeat_x, repeat_y) = qicut_css_mask_repeat(left_repeats[index])?;
            if matches!(
                repeat_x,
                QiCutCssMaskRepeatMode::Space | QiCutCssMaskRepeatMode::Round
            ) || matches!(
                repeat_y,
                QiCutCssMaskRepeatMode::Space | QiCutCssMaskRepeatMode::Round
            ) {
                return Ok(None);
            }
            let layer = qicut_parse_css_mask_layer(
                image,
                left_layout.width_px,
                left_layout.height_px,
                left_modes[index],
            )?;
            if !qicut_css_mask_layer_supports_size_animation(image, &layer) {
                return Ok(None);
            }
            if let QiCutCssMaskLayer::Linear { .. } = &layer {
                geometry = qicut_css_mask_linear_size_geometry_expressions(
                    image,
                    &width_expression,
                    &height_expression,
                );
            }
            if let QiCutCssMaskLayer::Radial { .. } = &layer {
                let Some(size_animation) = qicut_css_radial_size_animation(image) else {
                    return Ok(None);
                };
                geometry = qicut_css_radial_size_geometry_expressions(
                    size_animation,
                    &layer,
                    left_layout.width_px,
                    left_layout.height_px,
                    &width_expression,
                    &height_expression,
                );
            }
        }
        any_size_or_position_changed |=
            layer_size_changed || position_x_changed || position_y_changed;
        let offset_x_expression = qicut_custom_css_mask_position_expression(
            f64::from(width.max(1)),
            &width_expression,
            left_layout.position_x,
            right_layout.position_x,
            &progress,
        );
        let offset_y_expression = qicut_custom_css_mask_position_expression(
            f64::from(height.max(1)),
            &height_expression,
            left_layout.position_y,
            right_layout.position_y,
            &progress,
        );
        overrides.push(QiCutCssMaskLayoutExpressionOverrides {
            width: Some(width_expression),
            height: Some(height_expression),
            geometry,
            offset_x: Some(offset_x_expression),
            offset_y: Some(offset_y_expression),
            ..QiCutCssMaskLayoutExpressionOverrides::default()
        });
    }
    Ok(any_size_or_position_changed.then_some(overrides))
}
fn qicut_custom_mask_css_gradient_stop_transition(
    left: &qicut_project::QiCutKeyframe,
    right: &qicut_project::QiCutKeyframe,
    width: u32,
    height: u32,
    time_expression: &str,
) -> Result<Option<Vec<QiCutCssMaskLayoutExpressionOverrides>>, String> {
    let (
        QiCutValue::CustomMaskCss {
            value: Some(left_mask),
        },
        QiCutValue::CustomMaskCss {
            value: Some(right_mask),
        },
    ) = (&left.value, &right.value)
    else {
        return Ok(None);
    };
    if left_mask.image == right_mask.image
        || left_mask.composite != right_mask.composite
        || left_mask.mode != right_mask.mode
        || left_mask.size != right_mask.size
        || left_mask.position != right_mask.position
        || left_mask.repeat != right_mask.repeat
        || left_mask.origin != right_mask.origin
        || left_mask.clip != right_mask.clip
    {
        return Ok(None);
    }
    let left_images = qicut_split_css_layers(&left_mask.image);
    let right_images = qicut_split_css_layers(&right_mask.image);
    if left_images.is_empty()
        || left_images.len() != right_images.len()
        || left_images.len() > QICUT_CSS_MASK_MAX_LAYERS
        || left_images
            .iter()
            .chain(&right_images)
            .any(|image| qicut_css_mask_is_none_layer(image))
    {
        return Ok(None);
    }
    let Some(progress) = qicut_custom_mask_css_interpolation_progress(left, right, time_expression)
    else {
        return Ok(None);
    };
    let left_layouts = qicut_css_mask_layouts(left_mask, width, height, left_images.len())?;
    let right_layouts = qicut_css_mask_layouts(right_mask, width, height, right_images.len())?;
    if left_layouts.len() != right_layouts.len()
        || left_layouts
            .iter()
            .zip(&right_layouts)
            .any(|(left, right)| {
                left.width_px != right.width_px || left.height_px != right.height_px
            })
    {
        return Ok(None);
    }
    let left_modes = qicut_css_mask_modes(left_mask.mode.as_deref(), left_images.len())?;
    let right_modes = qicut_css_mask_modes(right_mask.mode.as_deref(), right_images.len())?;
    if left_modes != right_modes {
        return Ok(None);
    }

    let mut any_gradient_changed = false;
    let mut overrides = Vec::with_capacity(left_images.len());
    for index in 0..left_images.len() {
        let mode = left_modes[index];
        let left_layout = &left_layouts[index];
        let right_layout = &right_layouts[index];
        let left_layer = qicut_parse_css_mask_layer(
            left_images[index],
            left_layout.width_px,
            left_layout.height_px,
            mode,
        )?;
        let right_layer = qicut_parse_css_mask_layer(
            right_images[index],
            right_layout.width_px,
            right_layout.height_px,
            mode,
        )?;
        let Some((left_stops, right_stops)) =
            qicut_css_mask_layers_matching_gradient_stops(&left_layer, &right_layer)
        else {
            return Ok(None);
        };
        let geometry = match qicut_css_mask_gradient_geometry_expressions(
            &left_layer,
            &right_layer,
            &progress,
        ) {
            Ok(geometry) => geometry,
            Err(()) => return Ok(None),
        };
        let positions_changed = left_stops
            .iter()
            .zip(right_stops)
            .any(|(left, right)| left.position_percent != right.position_percent);
        let colors_changed = left_stops.iter().zip(right_stops).any(|(left, right)| {
            left.alpha != right.alpha
                || (mode == QiCutCssMaskMode::Luminance
                    && (left.red != right.red
                        || left.green != right.green
                        || left.blue != right.blue))
        });
        if positions_changed
            && matches!(
                left_layer,
                QiCutCssMaskLayer::Linear {
                    repeating: true,
                    ..
                } | QiCutCssMaskLayer::Radial {
                    repeating: true,
                    ..
                } | QiCutCssMaskLayer::Conic {
                    repeating: true,
                    ..
                }
            )
        {
            let left_period =
                left_stops.last().unwrap().position_percent - left_stops[0].position_percent;
            let right_period =
                right_stops.last().unwrap().position_percent - right_stops[0].position_percent;
            if left_period <= 0.0 || right_period <= 0.0 {
                return Ok(None);
            }
        }
        any_gradient_changed |= positions_changed || colors_changed || geometry.is_some();
        overrides.push(QiCutCssMaskLayoutExpressionOverrides {
            geometry,
            stop_positions: positions_changed.then(|| {
                left_stops
                    .iter()
                    .zip(right_stops)
                    .map(|(left, right)| {
                        qicut_custom_mask_css_interpolate_number(
                            left.position_percent,
                            right.position_percent,
                            &progress,
                        )
                    })
                    .collect()
            }),
            stop_channels: colors_changed.then(|| {
                left_stops
                    .iter()
                    .zip(right_stops)
                    .map(|(left, right)| QiCutCssMaskStopChannelExpressions {
                        alpha: qicut_custom_mask_css_interpolate_number(
                            left.alpha,
                            right.alpha,
                            &progress,
                        ),
                        red_premultiplied: qicut_custom_mask_css_interpolate_number(
                            left.red * left.alpha,
                            right.red * right.alpha,
                            &progress,
                        ),
                        green_premultiplied: qicut_custom_mask_css_interpolate_number(
                            left.green * left.alpha,
                            right.green * right.alpha,
                            &progress,
                        ),
                        blue_premultiplied: qicut_custom_mask_css_interpolate_number(
                            left.blue * left.alpha,
                            right.blue * right.alpha,
                            &progress,
                        ),
                    })
                    .collect()
            }),
            ..QiCutCssMaskLayoutExpressionOverrides::default()
        });
    }
    Ok(any_gradient_changed.then_some(overrides))
}

fn qicut_css_mask_geometry_interpolation(
    left: f64,
    right: f64,
    progress: &str,
) -> Result<String, ()> {
    if !left.is_finite() || !right.is_finite() || !(right - left).is_finite() {
        return Err(());
    }
    Ok(qicut_custom_mask_css_interpolate_number(
        left, right, progress,
    ))
}

fn qicut_css_mask_gradient_geometry_expressions(
    left: &QiCutCssMaskLayer,
    right: &QiCutCssMaskLayer,
    progress: &str,
) -> Result<Option<QiCutCssMaskGeometryExpressions>, ()> {
    match (left, right) {
        (
            QiCutCssMaskLayer::Linear {
                angle_degrees: left_angle,
                ..
            },
            QiCutCssMaskLayer::Linear {
                angle_degrees: right_angle,
                ..
            },
        ) if left_angle != right_angle => Ok(Some(QiCutCssMaskGeometryExpressions::Linear {
            angle_degrees: qicut_css_mask_geometry_interpolation(
                *left_angle,
                *right_angle,
                progress,
            )?,
        })),
        (
            QiCutCssMaskLayer::Radial {
                center_x_percent: left_x,
                center_y_percent: left_y,
                radius_x_percent: left_rx,
                radius_y_percent: left_ry,
                ..
            },
            QiCutCssMaskLayer::Radial {
                center_x_percent: right_x,
                center_y_percent: right_y,
                radius_x_percent: right_rx,
                radius_y_percent: right_ry,
                ..
            },
        ) if left_x != right_x
            || left_y != right_y
            || left_rx != right_rx
            || left_ry != right_ry =>
        {
            Ok(Some(QiCutCssMaskGeometryExpressions::Radial {
                center_x_percent: qicut_css_mask_geometry_interpolation(
                    *left_x, *right_x, progress,
                )?,
                center_y_percent: qicut_css_mask_geometry_interpolation(
                    *left_y, *right_y, progress,
                )?,
                radius_x_percent: qicut_css_mask_geometry_interpolation(
                    *left_rx, *right_rx, progress,
                )?,
                radius_y_percent: qicut_css_mask_geometry_interpolation(
                    *left_ry, *right_ry, progress,
                )?,
            }))
        }
        (
            QiCutCssMaskLayer::Conic {
                center_x_percent: left_x,
                center_y_percent: left_y,
                from_degrees: left_from,
                ..
            },
            QiCutCssMaskLayer::Conic {
                center_x_percent: right_x,
                center_y_percent: right_y,
                from_degrees: right_from,
                ..
            },
        ) if left_x != right_x || left_y != right_y || left_from != right_from => {
            Ok(Some(QiCutCssMaskGeometryExpressions::Conic {
                center_x_percent: qicut_css_mask_geometry_interpolation(
                    *left_x, *right_x, progress,
                )?,
                center_y_percent: qicut_css_mask_geometry_interpolation(
                    *left_y, *right_y, progress,
                )?,
                from_degrees: qicut_css_mask_geometry_interpolation(
                    *left_from,
                    *right_from,
                    progress,
                )?,
            }))
        }
        (QiCutCssMaskLayer::Linear { .. }, QiCutCssMaskLayer::Linear { .. })
        | (QiCutCssMaskLayer::Radial { .. }, QiCutCssMaskLayer::Radial { .. })
        | (QiCutCssMaskLayer::Conic { .. }, QiCutCssMaskLayer::Conic { .. }) => Ok(None),
        _ => Err(()),
    }
}

fn qicut_css_mask_layers_matching_gradient_stops<'a>(
    left: &'a QiCutCssMaskLayer,
    right: &'a QiCutCssMaskLayer,
) -> Option<(&'a [QiCutMaskColorStop], &'a [QiCutMaskColorStop])> {
    match (left, right) {
        (
            QiCutCssMaskLayer::Linear {
                repeating: left_repeating,
                stops: left_stops,
                ..
            },
            QiCutCssMaskLayer::Linear {
                repeating: right_repeating,
                stops: right_stops,
                ..
            },
        ) if left_repeating == right_repeating && left_stops.len() == right_stops.len() => {
            Some((left_stops, right_stops))
        }
        (
            QiCutCssMaskLayer::Radial {
                repeating: left_repeating,
                stops: left_stops,
                ..
            },
            QiCutCssMaskLayer::Radial {
                repeating: right_repeating,
                stops: right_stops,
                ..
            },
        ) if left_repeating == right_repeating && left_stops.len() == right_stops.len() => {
            Some((left_stops, right_stops))
        }
        (
            QiCutCssMaskLayer::Conic {
                repeating: left_repeating,
                stops: left_stops,
                ..
            },
            QiCutCssMaskLayer::Conic {
                repeating: right_repeating,
                stops: right_stops,
                ..
            },
        ) if left_repeating == right_repeating && left_stops.len() == right_stops.len() => {
            Some((left_stops, right_stops))
        }
        _ => None,
    }
}

fn qicut_custom_mask_css_interpolation_progress(
    left: &qicut_project::QiCutKeyframe,
    right: &qicut_project::QiCutKeyframe,
    time_expression: &str,
) -> Option<String> {
    if left.easing == qicut_project::QiCutEasing::Hold
        || right.at_us.saturating_sub(left.at_us) == 0
    {
        return None;
    }
    let start = super::qicut_seconds(left.at_us);
    let end = super::qicut_seconds(right.at_us);
    let raw_progress = format!("clip((({time_expression})-{start})/({end}-{start}),0,1)");
    Some(match left.easing {
        qicut_project::QiCutEasing::Hold => return None,
        qicut_project::QiCutEasing::Linear => raw_progress,
        qicut_project::QiCutEasing::Bezier => {
            super::qicut_bezier_easing_expression(&raw_progress, left.bezier.unwrap_or_default())
        }
    })
}

fn qicut_custom_mask_css_interpolate_number(start: f64, end: f64, progress: &str) -> String {
    let start = qicut_css_mask_number(start);
    let end = qicut_css_mask_number(end);
    format!("({start}+({end}-{start})*({progress}))")
}

fn qicut_custom_css_mask_position_expression(
    box_size_px: f64,
    tile_size_expression: &str,
    start: QiCutCssMaskAxisPosition,
    end: QiCutCssMaskAxisPosition,
    progress: &str,
) -> String {
    let box_size = qicut_css_mask_number(box_size_px);
    let percent = qicut_custom_mask_css_interpolate_number(start.percent, end.percent, progress);
    let offset_px =
        qicut_custom_mask_css_interpolate_number(start.offset_px, end.offset_px, progress);
    let box_percent =
        qicut_custom_mask_css_interpolate_number(start.box_percent, end.box_percent, progress);
    format!(
        "((({box_size}-{tile_size_expression})*({percent}))+({box_size}*({box_percent}))+({offset_px}))"
    )
}

fn qicut_css_mask_sizes_are_interpolable(value: Option<&str>) -> bool {
    let Some(value) = value.filter(|value| !value.trim().is_empty()) else {
        return false;
    };
    let layers = qicut_split_css_layers(value);
    !layers.is_empty()
        && layers.len() <= QICUT_CSS_MASK_MAX_LAYERS
        && layers.iter().all(|layer| {
            let dimensions = qicut_split_css_components(layer);
            (1..=2).contains(&dimensions.len())
                && dimensions.iter().all(|dimension| {
                    let dimension = dimension.trim();
                    dimension
                        .strip_suffix('%')
                        .or_else(|| dimension.strip_suffix("px"))
                        .is_some_and(|number| {
                            number
                                .trim()
                                .parse::<f64>()
                                .is_ok_and(|value| value.is_finite() && value >= 0.0)
                        })
                })
        })
}
fn qicut_css_radial_size_animation(image: &str) -> Option<QiCutCssRadialSizeAnimation> {
    let open = image.find('(')?;
    if !image.ends_with(')') {
        return None;
    }
    let components = qicut_split_css_layers(&image[open + 1..image.len() - 1]);
    let geometry = components.first().copied()?;
    let (specification, position) = if qicut_is_css_color_stop(geometry) {
        ("", "50% 50%")
    } else {
        let normalized_geometry = geometry.to_ascii_lowercase();
        if let Some(index) = normalized_geometry.find(" at ") {
            (&geometry[..index], &geometry[index + 4..])
        } else if normalized_geometry.starts_with("at ") {
            ("", &geometry[3..])
        } else {
            (geometry, "50% 50%")
        }
    };
    let size = specification.split_ascii_whitespace().collect::<Vec<_>>();
    let radius_is_pixels = |radius: &str| {
        let normalized = radius.trim().to_ascii_lowercase();
        let is_percentage = normalized.ends_with('%');
        let is_pixels = normalized.ends_with("px");
        if !is_percentage && !is_pixels {
            return None;
        }
        qicut_parse_radial_length(radius, 100.0).ok()?;
        Some(is_pixels)
    };
    let size_animation = match size.as_slice() {
        [] => QiCutCssRadialSizeAnimation::Ellipse {
            radius_x_is_pixels: false,
            radius_y_is_pixels: false,
        },
        [shape] if shape.eq_ignore_ascii_case("ellipse") => QiCutCssRadialSizeAnimation::Ellipse {
            radius_x_is_pixels: false,
            radius_y_is_pixels: false,
        },
        [shape] if shape.eq_ignore_ascii_case("circle") => {
            QiCutCssRadialSizeAnimation::CircleCorner { farthest: true }
        }
        [shape, keyword] if shape.eq_ignore_ascii_case("ellipse") => {
            if !matches!(
                keyword.to_ascii_lowercase().as_str(),
                "closest-side" | "farthest-side" | "closest-corner" | "farthest-corner"
            ) {
                return None;
            }
            QiCutCssRadialSizeAnimation::Ellipse {
                radius_x_is_pixels: false,
                radius_y_is_pixels: false,
            }
        }
        [shape, radius] if shape.eq_ignore_ascii_case("circle") => {
            let normalized = radius.trim().to_ascii_lowercase();
            if normalized.ends_with("px") {
                radius_is_pixels(radius)?;
                QiCutCssRadialSizeAnimation::CirclePixels
            } else if normalized.ends_with('%') {
                qicut_parse_radial_length(radius, 100.0).ok()?;
                QiCutCssRadialSizeAnimation::CirclePercentage(qicut_parse_percent(radius).ok()?)
            } else {
                match normalized.as_str() {
                    "closest-side" => QiCutCssRadialSizeAnimation::CircleSide { farthest: false },
                    "farthest-side" => QiCutCssRadialSizeAnimation::CircleSide { farthest: true },
                    "closest-corner" => {
                        QiCutCssRadialSizeAnimation::CircleCorner { farthest: false }
                    }
                    "farthest-corner" => {
                        QiCutCssRadialSizeAnimation::CircleCorner { farthest: true }
                    }
                    _ => return None,
                }
            }
        }
        [shape, radius_x, radius_y] if shape.eq_ignore_ascii_case("ellipse") => {
            QiCutCssRadialSizeAnimation::Ellipse {
                radius_x_is_pixels: radius_is_pixels(radius_x)?,
                radius_y_is_pixels: radius_is_pixels(radius_y)?,
            }
        }
        [radius_x, radius_y] => QiCutCssRadialSizeAnimation::Ellipse {
            radius_x_is_pixels: radius_is_pixels(radius_x)?,
            radius_y_is_pixels: radius_is_pixels(radius_y)?,
        },
        _ => return None,
    };

    let position_tokens = qicut_split_css_components(position);
    let position_is_box_invariant = (1..=2).contains(&position_tokens.len())
        && position_tokens.iter().all(|token| {
            token.trim().ends_with('%')
                || matches!(
                    token.trim().to_ascii_lowercase().as_str(),
                    "left" | "right" | "top" | "bottom" | "center"
                )
        })
        && qicut_parse_radial_position(position, 50.0, 50.0).is_ok();
    position_is_box_invariant.then_some(size_animation)
}
fn qicut_css_mask_layer_supports_size_animation(image: &str, layer: &QiCutCssMaskLayer) -> bool {
    // Diagonal linear directions still need a dynamic angle expression and fall back discretely.
    match layer {
        QiCutCssMaskLayer::Linear { .. } => {
            let Some(open) = image.find('(') else {
                return false;
            };
            let Some(first) = qicut_split_css_components(&image[open + 1..image.len() - 1])
                .first()
                .copied()
            else {
                return true;
            };
            let direction = first.trim().to_ascii_lowercase();
            !direction.starts_with("to ")
                || qicut_parse_css_direction(&direction, 1.0, 1.0).is_some()
        }
        QiCutCssMaskLayer::Conic { .. } => true,
        QiCutCssMaskLayer::Radial { .. } => qicut_css_radial_size_animation(image).is_some(),
    }
}
fn qicut_css_mask_linear_size_geometry_expressions(
    image: &str,
    width_expression: &str,
    height_expression: &str,
) -> Option<QiCutCssMaskGeometryExpressions> {
    let open = image.find('(')?;
    if !image.ends_with(')') {
        return None;
    }
    let direction = qicut_split_css_components(&image[open + 1..image.len() - 1])
        .first()?
        .trim()
        .to_ascii_lowercase();
    let sides = direction
        .strip_prefix("to ")?
        .split_ascii_whitespace()
        .collect::<Vec<_>>();
    if sides.len() != 2 || qicut_parse_css_direction(&direction, 1.0, 1.0).is_none() {
        return None;
    }
    let corner = format!(
        "(atan2(({width_expression}),({height_expression}))*{})",
        qicut_css_mask_number(180.0 / std::f64::consts::PI),
    );
    let angle_degrees = match sides.as_slice() {
        ["top", "right"] | ["right", "top"] => corner,
        ["bottom", "right"] | ["right", "bottom"] => format!("(180-({corner}))"),
        ["bottom", "left"] | ["left", "bottom"] => format!("(180+({corner}))"),
        ["top", "left"] | ["left", "top"] => format!("(360-({corner}))"),
        _ => return None,
    };
    Some(QiCutCssMaskGeometryExpressions::Linear { angle_degrees })
}
fn qicut_css_mask_reduce_radius_expression(values: Vec<String>, farthest: bool) -> Option<String> {
    let mut values = values.into_iter();
    let mut expression = values.next()?;
    let operator = if farthest { "max" } else { "min" };
    for value in values {
        expression = format!("{operator}(({expression}),({value}))");
    }
    Some(expression)
}

fn qicut_css_radial_size_geometry_expressions(
    size_animation: QiCutCssRadialSizeAnimation,
    layer: &QiCutCssMaskLayer,
    left_width_px: f64,
    left_height_px: f64,
    width_expression: &str,
    height_expression: &str,
) -> Option<QiCutCssMaskGeometryExpressions> {
    let QiCutCssMaskLayer::Radial {
        center_x_percent,
        center_y_percent,
        radius_x_percent,
        radius_y_percent,
        ..
    } = layer
    else {
        return None;
    };
    let center_x = qicut_css_mask_number(*center_x_percent);
    let center_y = qicut_css_mask_number(*center_y_percent);
    let pixel_radius_as_percent = |radius_px: &str, size_expression: &str| {
        format!("(({radius_px})/max(({size_expression}),0.001)*100)")
    };
    match size_animation {
        QiCutCssRadialSizeAnimation::Ellipse {
            radius_x_is_pixels,
            radius_y_is_pixels,
        } => {
            if !radius_x_is_pixels && !radius_y_is_pixels {
                return None;
            }
            let radius_x_expression = if radius_x_is_pixels {
                let radius_px = qicut_css_mask_number(left_width_px * radius_x_percent / 100.0);
                pixel_radius_as_percent(&radius_px, width_expression)
            } else {
                qicut_css_mask_number(*radius_x_percent)
            };
            let radius_y_expression = if radius_y_is_pixels {
                let radius_px = qicut_css_mask_number(left_height_px * radius_y_percent / 100.0);
                pixel_radius_as_percent(&radius_px, height_expression)
            } else {
                qicut_css_mask_number(*radius_y_percent)
            };
            Some(QiCutCssMaskGeometryExpressions::Radial {
                center_x_percent: center_x,
                center_y_percent: center_y,
                radius_x_percent: radius_x_expression,
                radius_y_percent: radius_y_expression,
            })
        }
        QiCutCssRadialSizeAnimation::CirclePixels
        | QiCutCssRadialSizeAnimation::CirclePercentage(_) => {
            let radius_px = match size_animation {
                QiCutCssRadialSizeAnimation::CirclePixels => {
                    qicut_css_mask_number(left_width_px * radius_x_percent / 100.0)
                }
                QiCutCssRadialSizeAnimation::CirclePercentage(percentage) => format!(
                    "(min(({width_expression}),({height_expression}))*({})/100)",
                    qicut_css_mask_number(percentage)
                ),
                _ => unreachable!(),
            };
            Some(QiCutCssMaskGeometryExpressions::Radial {
                center_x_percent: center_x,
                center_y_percent: center_y,
                radius_x_percent: pixel_radius_as_percent(&radius_px, width_expression),
                radius_y_percent: pixel_radius_as_percent(&radius_px, height_expression),
            })
        }
        QiCutCssRadialSizeAnimation::CircleSide { farthest }
        | QiCutCssRadialSizeAnimation::CircleCorner { farthest } => {
            let x_left = format!("(({width_expression})*({center_x})/100)");
            let x_right = format!("(({width_expression})*(100-({center_x}))/100)");
            let y_top = format!("(({height_expression})*({center_y})/100)");
            let y_bottom = format!("(({height_expression})*(100-({center_y}))/100)");
            let is_corner = matches!(
                size_animation,
                QiCutCssRadialSizeAnimation::CircleCorner { .. }
            );
            let candidates = if is_corner {
                [&x_left, &x_right]
                    .into_iter()
                    .flat_map(|x| {
                        [&y_top, &y_bottom]
                            .into_iter()
                            .map(move |y| format!("sqrt(pow(({x}),2)+pow(({y}),2))"))
                    })
                    .collect()
            } else {
                vec![x_left, x_right, y_top, y_bottom]
            };
            let radius_px = qicut_css_mask_reduce_radius_expression(candidates, farthest)?;
            Some(QiCutCssMaskGeometryExpressions::Radial {
                center_x_percent: center_x,
                center_y_percent: center_y,
                radius_x_percent: pixel_radius_as_percent(&radius_px, width_expression),
                radius_y_percent: pixel_radius_as_percent(&radius_px, height_expression),
            })
        }
    }
}
fn qicut_custom_mask_css_coverage(
    mask: &QiCutCustomMaskCss,
    width: u32,
    height: u32,
    padding: u32,
) -> Result<String, String> {
    qicut_custom_mask_css_coverage_with_layout_expressions(mask, width, height, padding, None)
}

fn qicut_custom_mask_css_coverage_with_layout_expressions(
    mask: &QiCutCustomMaskCss,
    width: u32,
    height: u32,
    padding: u32,
    expression_overrides: Option<&[QiCutCssMaskLayoutExpressionOverrides]>,
) -> Result<String, String> {
    let images = qicut_split_css_layers(&mask.image);
    if images.len() > QICUT_CSS_MASK_MAX_LAYERS {
        return Err(format!(
            "custom CSS mask has {} layers; the native renderer supports at most {QICUT_CSS_MASK_MAX_LAYERS}",
            images.len()
        ));
    }
    if images.is_empty() {
        return Ok("1".to_owned());
    }
    let mut layouts = qicut_css_mask_layouts(mask, width, height, images.len())?;
    if let Some(overrides) = expression_overrides {
        if overrides.len() != layouts.len() {
            return Err("custom CSS mask animation layout count changed".to_owned());
        }
        for (layout, overrides) in layouts.iter_mut().zip(overrides) {
            if let Some(expression) = &overrides.width {
                layout.width_expression = Some(expression.clone());
            }
            if let Some(expression) = &overrides.height {
                layout.height_expression = Some(expression.clone());
            }
            if !matches!(layout.repeat_x, QiCutCssMaskAxisRepeat::Space { .. })
                && overrides.offset_x.is_some()
            {
                layout.offset_x_expression = overrides.offset_x.clone();
            }
            if !matches!(layout.repeat_y, QiCutCssMaskAxisRepeat::Space { .. })
                && overrides.offset_y.is_some()
            {
                layout.offset_y_expression = overrides.offset_y.clone();
            }
        }
    }
    let modes = qicut_css_mask_modes(mask.mode.as_deref(), images.len())?;
    let mut layer_coverages = Vec::with_capacity(images.len());
    for (index, ((image, layout), mode)) in images.iter().zip(layouts).zip(modes).enumerate() {
        if qicut_css_mask_is_none_layer(image) || layout.width_px <= 0.0 || layout.height_px <= 0.0
        {
            layer_coverages.push("0".to_owned());
            continue;
        }
        let layer = qicut_parse_css_mask_layer(image, layout.width_px, layout.height_px, mode)?;
        let layer_overrides = expression_overrides.and_then(|overrides| overrides.get(index));
        layer_coverages.push(qicut_css_mask_layer_expression(
            &layer,
            layout,
            width,
            height,
            padding,
            mode,
            layer_overrides,
        ));
    }
    let operations = qicut_parse_mask_composite(mask.composite.as_deref(), layer_coverages.len())?;
    let mut coverage = layer_coverages
        .last()
        .cloned()
        .ok_or_else(|| "custom CSS mask is empty".to_owned())?;
    for index in (0..layer_coverages.len().saturating_sub(1)).rev() {
        let source = layer_coverages[index].clone();
        coverage = qicut_composite_alpha(source, coverage, operations[index]);
    }
    if coverage.len() > QICUT_CSS_MASK_MAX_EXPRESSION_BYTES {
        return Err(format!(
            "custom CSS mask exceeds QiCut's {} MiB expression limit",
            QICUT_CSS_MASK_MAX_EXPRESSION_BYTES >> 20
        ));
    }
    Ok(coverage)
}

fn qicut_css_mask_modes(
    value: Option<&str>,
    layer_count: usize,
) -> Result<Vec<QiCutCssMaskMode>, String> {
    qicut_css_mask_property_layers(value, "match-source", layer_count, "mask-mode")?
        .into_iter()
        .map(|entry| match entry.trim().to_ascii_lowercase().as_str() {
            "alpha" | "match-source" => Ok(QiCutCssMaskMode::Alpha),
            "luminance" => Ok(QiCutCssMaskMode::Luminance),
            _ => Err(format!(
                "custom CSS mask uses unsupported mask-mode: {entry}"
            )),
        })
        .collect()
}

fn qicut_css_mask_layouts(
    mask: &QiCutCustomMaskCss,
    width: u32,
    height: u32,
    layer_count: usize,
) -> Result<Vec<QiCutCssMaskLayout>, String> {
    let box_width = f64::from(width.max(1));
    let box_height = f64::from(height.max(1));
    let sizes = qicut_css_mask_property_layers(
        mask.size.as_deref(),
        "auto auto",
        layer_count,
        "mask-size",
    )?;
    let positions = qicut_css_mask_property_layers(
        mask.position.as_deref(),
        "0% 0%",
        layer_count,
        "mask-position",
    )?;
    let repeats = qicut_css_mask_property_layers(
        mask.repeat.as_deref(),
        "repeat",
        layer_count,
        "mask-repeat",
    )?;
    let origins = qicut_css_mask_property_layers(
        mask.origin.as_deref(),
        "border-box",
        layer_count,
        "mask-origin",
    )?;
    let clips = qicut_css_mask_property_layers(
        mask.clip.as_deref(),
        "border-box",
        layer_count,
        "mask-clip",
    )?;
    sizes
        .into_iter()
        .zip(positions)
        .zip(repeats)
        .zip(origins)
        .zip(clips)
        .map(|((((size, position), repeat), origin), clip)| {
            qicut_css_mask_layout(size, position, repeat, origin, clip, box_width, box_height)
        })
        .collect()
}

fn qicut_css_mask_property_layers<'a>(
    value: Option<&'a str>,
    default: &'a str,
    layer_count: usize,
    property: &str,
) -> Result<Vec<&'a str>, String> {
    let source = value
        .filter(|value| !value.trim().is_empty())
        .unwrap_or(default);
    let entries = qicut_split_css_layers(source);
    if entries.is_empty()
        || entries.len() > QICUT_CSS_MASK_MAX_LAYERS
        || entries.iter().any(|entry| entry.trim().is_empty())
    {
        return Err(format!("custom CSS mask has an invalid {property} list"));
    }
    Ok((0..layer_count)
        .map(|index| entries[index % entries.len()])
        .collect())
}

fn qicut_css_mask_layout(
    size: &str,
    position: &str,
    repeat: &str,
    origin: &str,
    clip: &str,
    box_width: f64,
    box_height: f64,
) -> Result<QiCutCssMaskLayout, String> {
    for value in qicut_split_css_layers(origin) {
        if !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "border-box" | "padding-box" | "content-box"
        ) {
            return Err(format!(
                "custom CSS mask uses unsupported mask-origin: {value}"
            ));
        }
    }
    for value in qicut_split_css_layers(clip) {
        if !matches!(
            value.trim().to_ascii_lowercase().as_str(),
            "border-box" | "padding-box" | "content-box" | "no-clip"
        ) {
            return Err(format!(
                "custom CSS mask uses unsupported mask-clip: {value}"
            ));
        }
    }

    let size_tokens = qicut_split_css_components(size);
    let (width_px, height_px) = match size_tokens.as_slice() {
        [keyword]
            if keyword.eq_ignore_ascii_case("cover") || keyword.eq_ignore_ascii_case("contain") =>
        {
            (box_width, box_height)
        }
        [one] if one.eq_ignore_ascii_case("auto") => (box_width, box_height),
        [one] => (qicut_css_mask_dimension(one, box_width)?, box_height),
        [x, y] => (
            qicut_css_mask_dimension(x, box_width)?,
            qicut_css_mask_dimension(y, box_height)?,
        ),
        _ => return Err(format!("custom CSS mask-size is unsupported: {size}")),
    };
    let (position_x, position_y) = qicut_css_mask_position(position)?;
    let (repeat_x, repeat_y) = qicut_css_mask_repeat(repeat)?;
    let (width_px, offset_x_px, repeat_x) =
        qicut_css_mask_resolve_repeat_axis(box_width, width_px, position_x, repeat_x)?;
    let (height_px, offset_y_px, repeat_y) =
        qicut_css_mask_resolve_repeat_axis(box_height, height_px, position_y, repeat_y)?;
    Ok(QiCutCssMaskLayout {
        width_px,
        height_px,
        position_x,
        position_y,
        width_expression: None,
        height_expression: None,
        offset_x_px,
        offset_y_px,
        offset_x_expression: None,
        offset_y_expression: None,
        repeat_x,
        repeat_y,
        clip_to_box: !clip.trim().eq_ignore_ascii_case("no-clip"),
    })
}

fn qicut_css_mask_resolve_repeat_axis(
    box_size_px: f64,
    mut tile_size_px: f64,
    position: QiCutCssMaskAxisPosition,
    repeat: QiCutCssMaskRepeatMode,
) -> Result<(f64, f64, QiCutCssMaskAxisRepeat), String> {
    let positioned_offset = |tile_size_px: f64| {
        (box_size_px - tile_size_px) * position.percent
            + box_size_px * position.box_percent
            + position.offset_px
    };
    match repeat {
        QiCutCssMaskRepeatMode::Repeat => Ok((
            tile_size_px,
            positioned_offset(tile_size_px),
            QiCutCssMaskAxisRepeat::Repeat,
        )),
        QiCutCssMaskRepeatMode::NoRepeat => Ok((
            tile_size_px,
            positioned_offset(tile_size_px),
            QiCutCssMaskAxisRepeat::NoRepeat,
        )),
        QiCutCssMaskRepeatMode::Space if tile_size_px > 0.0 => {
            let count = (box_size_px / tile_size_px).floor();
            if !count.is_finite() || count > QICUT_CSS_MASK_MAX_REPEAT_TILES {
                return Err("custom CSS mask-repeat exceeds QiCut's tile-count bounds".to_owned());
            }
            if count >= 2.0 {
                let period_px = (box_size_px - tile_size_px) / (count - 1.0);
                if !period_px.is_finite() || period_px < tile_size_px {
                    return Err("custom CSS mask-repeat space layout is invalid".to_owned());
                }
                Ok((
                    tile_size_px,
                    0.0,
                    QiCutCssMaskAxisRepeat::Space { period_px },
                ))
            } else {
                Ok((
                    tile_size_px,
                    positioned_offset(tile_size_px),
                    QiCutCssMaskAxisRepeat::NoRepeat,
                ))
            }
        }
        QiCutCssMaskRepeatMode::Round if tile_size_px > 0.0 => {
            let approximate_count = box_size_px / tile_size_px;
            if !approximate_count.is_finite()
                || approximate_count > QICUT_CSS_MASK_MAX_REPEAT_TILES + 0.5
            {
                return Err("custom CSS mask-repeat exceeds QiCut's tile-count bounds".to_owned());
            }
            let count = approximate_count.round().max(1.0);
            tile_size_px = box_size_px / count;
            Ok((
                tile_size_px,
                positioned_offset(tile_size_px),
                QiCutCssMaskAxisRepeat::Repeat,
            ))
        }
        QiCutCssMaskRepeatMode::Space | QiCutCssMaskRepeatMode::Round => Ok((
            tile_size_px,
            positioned_offset(tile_size_px),
            QiCutCssMaskAxisRepeat::NoRepeat,
        )),
    }
}

fn qicut_css_mask_dimension(value: &str, reference: f64) -> Result<f64, String> {
    let value = value.trim();
    let dimension = if value.eq_ignore_ascii_case("auto") {
        reference
    } else if let Some(percent) = value.strip_suffix('%') {
        let percent = percent
            .trim()
            .parse::<f64>()
            .map_err(|_| format!("custom CSS mask-size is invalid: {value}"))?;
        reference * percent / 100.0
    } else if let Some(pixels) = value.strip_suffix("px") {
        pixels
            .trim()
            .parse::<f64>()
            .map_err(|_| format!("custom CSS mask-size is invalid: {value}"))?
    } else if value == "0" {
        0.0
    } else {
        return Err(format!(
            "custom CSS mask-size requires auto, px, %, cover, or contain values: {value}"
        ));
    };
    if !dimension.is_finite() || !(0.0..=1_048_576.0).contains(&dimension) {
        return Err("custom CSS mask-size is outside QiCut's 0..1048576 px bounds".to_owned());
    }
    Ok(dimension)
}

#[derive(Clone, Copy, PartialEq)]
struct QiCutCssMaskAxisPosition {
    percent: f64,
    offset_px: f64,
    box_percent: f64,
}

fn qicut_css_mask_position(
    value: &str,
) -> Result<(QiCutCssMaskAxisPosition, QiCutCssMaskAxisPosition), String> {
    let tokens = qicut_split_css_components(value);
    let mut x = None;
    let mut y = None;
    let mut index = 0;
    while index < tokens.len() {
        let token = tokens[index];
        let normalized = token.to_ascii_lowercase();
        let edge_axis = match normalized.as_str() {
            "left" | "right" => Some(0),
            "top" | "bottom" => Some(1),
            _ => None,
        };
        if let Some(axis) = edge_axis {
            let (offset_px, box_percent) =
                if index + 1 < tokens.len() && qicut_css_mask_dimension_token(tokens[index + 1]) {
                    index += 1;
                    qicut_css_mask_position_offset(tokens[index])?
                } else {
                    (0.0, 0.0)
                };
            let percent = if matches!(normalized.as_str(), "right" | "bottom") {
                1.0
            } else {
                0.0
            };
            let position = QiCutCssMaskAxisPosition {
                percent,
                offset_px: if percent == 1.0 {
                    -offset_px
                } else {
                    offset_px
                },
                box_percent: if percent == 1.0 {
                    -box_percent
                } else {
                    box_percent
                },
            };
            let target = if axis == 0 { &mut x } else { &mut y };
            if target.replace(position).is_some() {
                return Err(format!("custom CSS mask-position repeats an axis: {value}"));
            }
        } else if normalized == "center" {
            if x.is_none() {
                x = Some(QiCutCssMaskAxisPosition {
                    percent: 0.5,
                    offset_px: 0.0,
                    box_percent: 0.0,
                });
            } else if y.is_none() {
                y = Some(QiCutCssMaskAxisPosition {
                    percent: 0.5,
                    offset_px: 0.0,
                    box_percent: 0.0,
                });
            } else {
                return Err(format!(
                    "custom CSS mask-position has too many values: {value}"
                ));
            }
        } else {
            let axis = if x.is_none() { 0 } else { 1 };
            let position = QiCutCssMaskAxisPosition {
                percent: if normalized.ends_with('%') {
                    let percent = normalized
                        .strip_suffix('%')
                        .unwrap_or_default()
                        .trim()
                        .parse::<f64>()
                        .map_err(|_| format!("custom CSS mask-position is invalid: {token}"))?;
                    if !percent.is_finite() || percent.abs() > 10_000.0 {
                        return Err(
                            "custom CSS mask-position percentage exceeds QiCut's bounds".to_owned()
                        );
                    }
                    percent / 100.0
                } else {
                    0.0
                },
                offset_px: if normalized.ends_with('%') {
                    0.0
                } else {
                    qicut_css_mask_length(&normalized)?
                },
                box_percent: 0.0,
            };
            let target = if axis == 0 { &mut x } else { &mut y };
            if target.replace(position).is_some() {
                return Err(format!("custom CSS mask-position repeats an axis: {value}"));
            }
        }
        index += 1;
    }
    let center = QiCutCssMaskAxisPosition {
        percent: 0.5,
        offset_px: 0.0,
        box_percent: 0.0,
    };
    Ok((x.unwrap_or(center), y.unwrap_or(center)))
}

fn qicut_css_mask_dimension_token(value: &str) -> bool {
    value.trim().ends_with('%') || value.trim().ends_with("px") || value.trim() == "0"
}

fn qicut_css_mask_length(value: &str) -> Result<f64, String> {
    let value = value.trim();
    let parsed = if let Some(pixels) = value.strip_suffix("px") {
        pixels.trim().parse::<f64>()
    } else if value == "0" {
        Ok(0.0)
    } else {
        return Err(format!(
            "custom CSS mask-position requires px or % values: {value}"
        ));
    }
    .map_err(|_| format!("custom CSS mask-position is invalid: {value}"))?;
    if !parsed.is_finite() || parsed.abs() > 1_048_576.0 {
        return Err("custom CSS mask-position is outside QiCut's ±1048576 px bounds".to_owned());
    }
    Ok(parsed)
}

fn qicut_css_mask_position_offset(value: &str) -> Result<(f64, f64), String> {
    let value = value.trim();
    if let Some(percent) = value.strip_suffix('%') {
        let percent = percent
            .trim()
            .parse::<f64>()
            .map_err(|_| format!("custom CSS mask-position is invalid: {value}"))?;
        if !percent.is_finite() || percent.abs() > 10_000.0 {
            return Err("custom CSS mask-position percentage exceeds QiCut's bounds".to_owned());
        }
        Ok((0.0, percent / 100.0))
    } else {
        Ok((qicut_css_mask_length(value)?, 0.0))
    }
}

fn qicut_css_mask_repeat(
    value: &str,
) -> Result<(QiCutCssMaskRepeatMode, QiCutCssMaskRepeatMode), String> {
    let tokens = qicut_split_css_components(value);
    let repeat = |token: &str| match token.trim().to_ascii_lowercase().as_str() {
        "repeat" => Ok(QiCutCssMaskRepeatMode::Repeat),
        "no-repeat" => Ok(QiCutCssMaskRepeatMode::NoRepeat),
        "space" => Ok(QiCutCssMaskRepeatMode::Space),
        "round" => Ok(QiCutCssMaskRepeatMode::Round),
        _ => Err(format!(
            "custom CSS mask-repeat value is unsupported: {token}"
        )),
    };
    match tokens.as_slice() {
        [one] if one.eq_ignore_ascii_case("repeat-x") => Ok((
            QiCutCssMaskRepeatMode::Repeat,
            QiCutCssMaskRepeatMode::NoRepeat,
        )),
        [one] if one.eq_ignore_ascii_case("repeat-y") => Ok((
            QiCutCssMaskRepeatMode::NoRepeat,
            QiCutCssMaskRepeatMode::Repeat,
        )),
        [one] => {
            let repeat = repeat(one)?;
            Ok((repeat, repeat))
        }
        [x, y] => Ok((repeat(x)?, repeat(y)?)),
        _ => Err(format!("custom CSS mask-repeat is unsupported: {value}")),
    }
}

fn qicut_split_css_layers(value: &str) -> Vec<&str> {
    let mut layers = Vec::new();
    let mut depth = 0_usize;
    let mut quote = None;
    let mut start = 0;
    for (index, character) in value.char_indices() {
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                layers.push(value[start..index].trim());
                start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    layers.push(value[start..].trim());
    if layers.len() == 1 && layers[0].eq_ignore_ascii_case("none") {
        Vec::new()
    } else {
        layers
    }
}

fn qicut_parse_mask_composite(
    value: Option<&str>,
    layer_count: usize,
) -> Result<Vec<QiCutMaskComposite>, String> {
    let entries = value
        .unwrap_or("add")
        .split(',')
        .map(str::trim)
        .map(|value| match value.to_ascii_lowercase().as_str() {
            "add" => Ok(QiCutMaskComposite::Add),
            "intersect" => Ok(QiCutMaskComposite::Intersect),
            "subtract" => Ok(QiCutMaskComposite::Subtract),
            "exclude" => Ok(QiCutMaskComposite::Exclude),
            _ => Err(format!(
                "custom CSS mask uses unsupported mask-composite: {value}"
            )),
        })
        .collect::<Result<Vec<_>, _>>()?;
    if entries.is_empty() || entries.len() > QICUT_CSS_MASK_MAX_LAYERS {
        return Err("custom CSS mask has an invalid mask-composite list".to_owned());
    }
    Ok((0..layer_count)
        .map(|index| entries[index % entries.len()])
        .collect())
}

fn qicut_parse_css_mask_layer(
    value: &str,
    width: f64,
    height: f64,
    mask_mode: QiCutCssMaskMode,
) -> Result<QiCutCssMaskLayer, String> {
    let open = value
        .find('(')
        .ok_or_else(|| "custom CSS mask layer is not a supported gradient".to_owned())?;
    match value[..open].trim().to_ascii_lowercase().as_str() {
        "linear-gradient" | "repeating-linear-gradient" => {
            qicut_parse_linear_mask_layer(value, width, height, mask_mode)
        }
        "radial-gradient" | "repeating-radial-gradient" => {
            qicut_parse_radial_mask_layer(value, width, height, mask_mode)
        }
        "conic-gradient" | "repeating-conic-gradient" => {
            qicut_parse_conic_mask_layer(value, mask_mode)
        }
        name => Err(format!(
            "custom CSS mask layer `{name}` is retained but not supported by the native renderer"
        )),
    }
}

fn qicut_parse_linear_mask_layer(
    value: &str,
    width: f64,
    height: f64,
    mask_mode: QiCutCssMaskMode,
) -> Result<QiCutCssMaskLayer, String> {
    let open = value
        .find('(')
        .ok_or_else(|| "custom CSS mask layer is not a supported linear gradient".to_owned())?;
    let name = value[..open].trim().to_ascii_lowercase();
    let repeating = match name.as_str() {
        "linear-gradient" => false,
        "repeating-linear-gradient" => true,
        _ => {
            return Err(format!(
                "custom CSS mask layer `{name}` is retained but not supported by the native renderer"
            ));
        }
    };
    if !value.ends_with(')') {
        return Err("custom CSS mask gradient has invalid delimiters".to_owned());
    }
    let mut components = qicut_split_css_components(&value[open + 1..value.len() - 1]);
    if components.len() < 2 {
        return Err("custom CSS linear gradient needs at least two color stops".to_owned());
    }
    let mut angle_degrees = 180.0;
    if let Some(first) = components.first() {
        if let Some(angle) = qicut_parse_css_angle(first) {
            angle_degrees = angle;
            components.remove(0);
        } else if first.trim_start().to_ascii_lowercase().starts_with("to ") {
            angle_degrees = qicut_parse_css_direction(first, width, height)
                .ok_or_else(|| format!("unsupported linear-gradient direction: {first}"))?;
            components.remove(0);
        }
    }
    if components.len() < 2 || components.len() > QICUT_CSS_MASK_MAX_STOPS {
        return Err(format!(
            "custom CSS linear gradient needs 2..={QICUT_CSS_MASK_MAX_STOPS} color stops"
        ));
    }
    let stops = qicut_parse_css_mask_stops(&components, mask_mode)?;
    Ok(QiCutCssMaskLayer::Linear {
        angle_degrees,
        repeating,
        stops,
    })
}

fn qicut_parse_conic_mask_layer(
    value: &str,
    mask_mode: QiCutCssMaskMode,
) -> Result<QiCutCssMaskLayer, String> {
    let open = value
        .find('(')
        .ok_or_else(|| "custom CSS mask layer is not a supported conic gradient".to_owned())?;
    let name = value[..open].trim().to_ascii_lowercase();
    let repeating = match name.as_str() {
        "conic-gradient" => false,
        "repeating-conic-gradient" => true,
        _ => return Err("custom CSS conic gradient name is invalid".to_owned()),
    };
    if !value.ends_with(')') {
        return Err("custom CSS conic gradient has invalid delimiters".to_owned());
    }
    let mut components = qicut_split_css_layers(&value[open + 1..value.len() - 1]);
    if components.len() < 2 {
        return Err("custom CSS conic gradient needs at least two color stops".to_owned());
    }

    let geometry = components[0];
    let mut center = (50.0, 50.0);
    let mut from_degrees = 0.0;
    let mut has_geometry = false;
    if !qicut_is_css_conic_color_stop(geometry) {
        has_geometry = true;
        let tokens = qicut_split_css_components(geometry);
        let mut index = 0;
        let mut saw_from = false;
        let mut saw_at = false;
        while index < tokens.len() {
            if tokens[index].eq_ignore_ascii_case("from") {
                if saw_from || index + 1 >= tokens.len() {
                    return Err("custom CSS conic gradient has invalid `from` geometry".to_owned());
                }
                from_degrees = qicut_parse_css_angle(tokens[index + 1]).ok_or_else(|| {
                    "custom CSS conic gradient `from` value must use a CSS angle".to_owned()
                })?;
                saw_from = true;
                index += 2;
            } else if tokens[index].eq_ignore_ascii_case("at") {
                if saw_at || index + 1 >= tokens.len() {
                    return Err("custom CSS conic gradient has invalid `at` geometry".to_owned());
                }
                let position_start = index + 1;
                let position_end = tokens[position_start..]
                    .iter()
                    .position(|token| token.eq_ignore_ascii_case("from"))
                    .map_or(tokens.len(), |offset| position_start + offset);
                if position_end == position_start {
                    return Err("custom CSS conic gradient position is empty".to_owned());
                }
                let position = tokens[position_start..position_end].join(" ");
                center = qicut_parse_radial_position(&position, 50.0, 50.0)?;
                saw_at = true;
                index = position_end;
            } else {
                return Err(format!(
                    "custom CSS conic gradient geometry is unsupported: {}",
                    tokens[index]
                ));
            }
        }
    }
    if has_geometry {
        components.remove(0);
    }
    let stops = qicut_parse_css_conic_mask_stops(&components, mask_mode)?;
    Ok(QiCutCssMaskLayer::Conic {
        center_x_percent: center.0,
        center_y_percent: center.1,
        from_degrees,
        repeating,
        stops,
    })
}

fn qicut_parse_radial_mask_layer(
    value: &str,
    width: f64,
    height: f64,
    mask_mode: QiCutCssMaskMode,
) -> Result<QiCutCssMaskLayer, String> {
    let open = value
        .find('(')
        .ok_or_else(|| "custom CSS mask layer is not a supported radial gradient".to_owned())?;
    let name = value[..open].trim().to_ascii_lowercase();
    let repeating = match name.as_str() {
        "radial-gradient" => false,
        "repeating-radial-gradient" => true,
        _ => return Err("custom CSS radial gradient name is invalid".to_owned()),
    };
    if !value.ends_with(')') {
        return Err("custom CSS radial gradient has invalid delimiters".to_owned());
    }
    let mut components = qicut_split_css_layers(&value[open + 1..value.len() - 1]);
    if components.len() < 2 {
        return Err("custom CSS radial gradient needs at least two color stops".to_owned());
    }
    let width_px = width.max(0.001);
    let height_px = height.max(0.001);
    let geometry = components[0];
    let is_color_stop = qicut_is_css_color_stop(geometry);
    let (specification, position, has_geometry) = if is_color_stop {
        ("", "50% 50%", false)
    } else {
        let normalized_geometry = geometry.to_ascii_lowercase();
        if let Some(index) = normalized_geometry.find(" at ") {
            let (specification, position) = geometry.split_at(index);
            (specification.trim(), position[4..].trim(), true)
        } else if normalized_geometry.starts_with("at ") {
            ("", geometry[3..].trim(), true)
        } else {
            (geometry.trim(), "50% 50%", true)
        }
    };
    let (center_x_percent, center_y_percent) = qicut_parse_radial_position(position, 50.0, 50.0)?;
    let horizontal_distances = [
        width_px * center_x_percent / 100.0,
        width_px * (100.0 - center_x_percent) / 100.0,
    ];
    let vertical_distances = [
        height_px * center_y_percent / 100.0,
        height_px * (100.0 - center_y_percent) / 100.0,
    ];
    let corners = horizontal_distances
        .into_iter()
        .flat_map(|x| vertical_distances.map(|y| (x, y)))
        .collect::<Vec<_>>();
    let size = specification.split_ascii_whitespace().collect::<Vec<_>>();
    let mut is_circle = false;
    let mut explicit_radii = None;
    let size_keyword = match size.as_slice() {
        [] => "farthest-corner",
        [ellipse] if ellipse.eq_ignore_ascii_case("ellipse") => "farthest-corner",
        [circle] if circle.eq_ignore_ascii_case("circle") => {
            is_circle = true;
            "farthest-corner"
        }
        [ellipse, size] if ellipse.eq_ignore_ascii_case("ellipse") => *size,
        [circle, size] if circle.eq_ignore_ascii_case("circle") => {
            is_circle = true;
            *size
        }
        [ellipse, x, y] if ellipse.eq_ignore_ascii_case("ellipse") => {
            explicit_radii = Some((
                qicut_parse_radial_length(x, width_px)?,
                qicut_parse_radial_length(y, height_px)?,
            ));
            "explicit"
        }
        [circle, radius] if circle.eq_ignore_ascii_case("circle") => {
            is_circle = true;
            let radius = qicut_parse_radial_length(radius, width_px.min(height_px))?;
            explicit_radii = Some((radius, radius));
            "explicit"
        }
        [x, y] if qicut_is_percent_or_length(x) && qicut_is_percent_or_length(y) => {
            explicit_radii = Some((
                qicut_parse_radial_length(x, width_px)?,
                qicut_parse_radial_length(y, height_px)?,
            ));
            "explicit"
        }
        _ => return Err("custom CSS radial gradient geometry is unsupported".to_owned()),
    };
    if !matches!(
        size_keyword,
        "explicit" | "closest-side" | "farthest-side" | "closest-corner" | "farthest-corner"
    ) {
        return Err(format!(
            "custom CSS radial gradient size `{size_keyword}` is unsupported"
        ));
    }
    let (radius_x_px, radius_y_px) = if let Some(radii) = explicit_radii {
        radii
    } else if is_circle {
        let side = match size_keyword {
            "closest-side" => horizontal_distances
                .into_iter()
                .chain(vertical_distances)
                .fold(f64::INFINITY, f64::min),
            "farthest-side" => horizontal_distances
                .into_iter()
                .chain(vertical_distances)
                .fold(0.0, f64::max),
            "closest-corner" => corners
                .iter()
                .map(|(x, y)| x.hypot(*y))
                .fold(f64::INFINITY, f64::min),
            _ => corners.iter().map(|(x, y)| x.hypot(*y)).fold(0.0, f64::max),
        };
        (side, side)
    } else {
        match size_keyword {
            "closest-side" => (
                horizontal_distances
                    .into_iter()
                    .fold(f64::INFINITY, f64::min),
                vertical_distances.into_iter().fold(f64::INFINITY, f64::min),
            ),
            "farthest-side" => (
                horizontal_distances.into_iter().fold(0.0, f64::max),
                vertical_distances.into_iter().fold(0.0, f64::max),
            ),
            "closest-corner" | "farthest-corner" => {
                let farthest = size_keyword == "farthest-corner";
                let scale = corners
                    .iter()
                    .map(|(x, y)| (x / width_px).hypot(y / height_px))
                    .fold(
                        if farthest { 0.0 } else { f64::INFINITY },
                        |current, value| {
                            if farthest {
                                current.max(value)
                            } else {
                                current.min(value)
                            }
                        },
                    );
                (scale * width_px, scale * height_px)
            }
            _ => unreachable!(),
        }
    };
    let radius_x_percent = radius_x_px / width_px * 100.0;
    let radius_y_percent = radius_y_px / height_px * 100.0;
    if !radius_x_percent.is_finite()
        || !radius_y_percent.is_finite()
        || !(0.001..=100_000.0).contains(&radius_x_percent)
        || !(0.001..=100_000.0).contains(&radius_y_percent)
    {
        return Err("custom CSS radial gradient radius exceeds QiCut's bounds".to_owned());
    }
    if has_geometry {
        components.remove(0);
    }
    let stops = qicut_parse_css_mask_stops(&components, mask_mode)?;
    Ok(QiCutCssMaskLayer::Radial {
        center_x_percent,
        center_y_percent,
        radius_x_percent,
        radius_y_percent,
        repeating,
        stops,
    })
}

fn qicut_is_percent_or_length(value: &str) -> bool {
    value.trim().ends_with('%') || value.trim().ends_with("px")
}

fn qicut_is_css_color_stop(value: &str) -> bool {
    let tokens = qicut_split_css_components(value);
    (1..=3).contains(&tokens.len())
        && qicut_css_color_alpha(tokens[0]).is_some()
        && tokens[1..]
            .iter()
            .all(|token| qicut_parse_percent(token).is_ok())
}

fn qicut_is_css_conic_color_stop(value: &str) -> bool {
    let tokens = qicut_split_css_components(value);
    (1..=3).contains(&tokens.len())
        && qicut_css_color_alpha(tokens[0]).is_some()
        && tokens[1..]
            .iter()
            .all(|token| qicut_parse_css_conic_position(token).is_ok())
}

fn qicut_parse_radial_length(value: &str, percent_basis: f64) -> Result<f64, String> {
    let value = value.trim();
    let normalized = value.to_ascii_lowercase();
    let radius = if let Some(percent) = normalized.strip_suffix('%') {
        percent
            .trim()
            .parse::<f64>()
            .map_err(|_| "custom CSS radial gradient radius is invalid".to_owned())?
            * percent_basis
            / 100.0
    } else if let Some(pixels) = normalized.strip_suffix("px") {
        pixels
            .trim()
            .parse::<f64>()
            .map_err(|_| "custom CSS radial gradient radius is invalid".to_owned())?
    } else {
        return Err("custom CSS radial gradient radius must use % or px".to_owned());
    };
    if radius.is_finite() && (0.001..=1_000_000.0).contains(&radius) {
        Ok(radius)
    } else {
        Err("custom CSS radial gradient radius exceeds QiCut's bounds".to_owned())
    }
}

fn qicut_parse_css_mask_stops(
    components: &[&str],
    mask_mode: QiCutCssMaskMode,
) -> Result<Vec<QiCutMaskColorStop>, String> {
    qicut_parse_css_mask_stops_with_positions(components, qicut_parse_percent, mask_mode)
}

fn qicut_parse_css_conic_mask_stops(
    components: &[&str],
    mask_mode: QiCutCssMaskMode,
) -> Result<Vec<QiCutMaskColorStop>, String> {
    qicut_parse_css_mask_stops_with_positions(components, qicut_parse_css_conic_position, mask_mode)
}

fn qicut_parse_css_mask_stops_with_positions(
    components: &[&str],
    mut parse_position: impl FnMut(&str) -> Result<f64, String>,
    mask_mode: QiCutCssMaskMode,
) -> Result<Vec<QiCutMaskColorStop>, String> {
    if components.len() < 2 || components.len() > QICUT_CSS_MASK_MAX_STOPS {
        return Err(format!(
            "custom CSS gradient needs 2..={QICUT_CSS_MASK_MAX_STOPS} color stops"
        ));
    }
    let mut stops = Vec::with_capacity(components.len() + 4);
    for component in components {
        let tokens = qicut_split_css_components(component);
        if tokens.is_empty() || tokens.len() > 3 {
            return Err("custom CSS gradient has an invalid color stop".to_owned());
        }
        let alpha = qicut_css_color_alpha(tokens[0])
            .ok_or_else(|| format!("unsupported CSS color in mask gradient: {}", tokens[0]))?;
        let [red, green, blue] = if mask_mode == QiCutCssMaskMode::Luminance {
            qicut_css_color_rgb(tokens[0]).ok_or_else(|| {
                format!(
                    "unsupported CSS color for luminance mask mode: {}; use a CSS named color, hex, rgb()/rgba(), hsl()/hsla(), hwb(), lab()/lch(), oklab()/oklch(), or a supported color() space",
                    tokens[0]
                )
            })?
        } else {
            [0.0; 3]
        };
        match tokens.len() {
            1 => stops.push(QiCutMaskColorStop {
                position_percent: f64::NAN,
                alpha,
                red,
                green,
                blue,
            }),
            2 => stops.push(QiCutMaskColorStop {
                position_percent: parse_position(tokens[1])?,
                alpha,
                red,
                green,
                blue,
            }),
            3 => {
                let start = parse_position(tokens[1])?;
                let end = parse_position(tokens[2])?;
                stops.push(QiCutMaskColorStop {
                    position_percent: start,
                    alpha,
                    red,
                    green,
                    blue,
                });
                stops.push(QiCutMaskColorStop {
                    position_percent: end,
                    alpha,
                    red,
                    green,
                    blue,
                });
            }
            _ => unreachable!(),
        }
    }
    if stops.len() > QICUT_CSS_MASK_MAX_STOPS {
        return Err(format!(
            "custom CSS gradient expands beyond {QICUT_CSS_MASK_MAX_STOPS} stops"
        ));
    }
    qicut_distribute_css_gradient_stops(&mut stops)?;
    Ok(stops)
}

fn qicut_parse_radial_position(
    value: &str,
    default_x: f64,
    default_y: f64,
) -> Result<(f64, f64), String> {
    let tokens = qicut_split_css_components(value);
    let keyword_axis = |token: &str| match token.to_ascii_lowercase().as_str() {
        "left" => Some((Some(0.0), None)),
        "right" => Some((Some(100.0), None)),
        "top" => Some((None, Some(0.0))),
        "bottom" => Some((None, Some(100.0))),
        "center" => Some((None, None)),
        _ => None,
    };
    match tokens.as_slice() {
        [token] => {
            if let Some((x, y)) = keyword_axis(token) {
                Ok((x.unwrap_or(default_x), y.unwrap_or(default_y)))
            } else {
                Ok((qicut_parse_percent(token)?, default_y))
            }
        }
        [first, second] => {
            let first_axis = keyword_axis(first);
            let second_axis = keyword_axis(second);
            if first_axis.is_none() || second_axis.is_none() {
                return Ok((qicut_parse_percent(first)?, qicut_parse_percent(second)?));
            }
            let (mut x, mut y) = (None, None);
            for (axis_x, axis_y) in [first_axis, second_axis].into_iter().flatten() {
                if axis_x.is_some() {
                    x = axis_x;
                }
                if axis_y.is_some() {
                    y = axis_y;
                }
            }
            if first.eq_ignore_ascii_case("center") && second.eq_ignore_ascii_case("center") {
                return Ok((50.0, 50.0));
            }
            if first.eq_ignore_ascii_case("center") {
                if second.eq_ignore_ascii_case("left") || second.eq_ignore_ascii_case("right") {
                    y = Some(50.0);
                } else {
                    x = Some(50.0);
                }
            }
            if second.eq_ignore_ascii_case("center") {
                if first.eq_ignore_ascii_case("left") || first.eq_ignore_ascii_case("right") {
                    y = Some(50.0);
                } else {
                    x = Some(50.0);
                }
            }
            Ok((x.unwrap_or(default_x), y.unwrap_or(default_y)))
        }
        _ => Err("custom CSS radial gradient position must use one or two coordinates".to_owned()),
    }
}

fn qicut_distribute_css_gradient_stops(stops: &mut [QiCutMaskColorStop]) -> Result<(), String> {
    if stops.len() < 2 {
        return Err("custom CSS linear gradient needs at least two color stops".to_owned());
    }
    if !stops[0].position_percent.is_finite() {
        stops[0].position_percent = 0.0;
    }
    let last = stops.len() - 1;
    if !stops[last].position_percent.is_finite() {
        stops[last].position_percent = 100.0;
    }
    let mut index = 0;
    while index < stops.len() {
        if stops[index].position_percent.is_finite() {
            index += 1;
            continue;
        }
        let start = index - 1;
        let end = (index..stops.len())
            .find(|candidate| stops[*candidate].position_percent.is_finite())
            .ok_or_else(|| "custom CSS gradient has no trailing stop bound".to_owned())?;
        let left = stops[start].position_percent;
        let right = stops[end].position_percent.max(left);
        let interval = (end - start) as f64;
        for (offset, stop) in stops[start + 1..end].iter_mut().enumerate() {
            stop.position_percent = left + (right - left) * ((offset + 1) as f64 / interval);
        }
        index = end + 1;
    }
    for index in 1..stops.len() {
        if !stops[index].position_percent.is_finite()
            || !(-100_000.0..=100_000.0).contains(&stops[index].position_percent)
        {
            return Err("custom CSS gradient stop position exceeds QiCut's bounds".to_owned());
        }
        stops[index].position_percent = stops[index]
            .position_percent
            .max(stops[index - 1].position_percent);
    }
    if !stops[0].position_percent.is_finite()
        || !(-100_000.0..=100_000.0).contains(&stops[0].position_percent)
    {
        return Err("custom CSS gradient stop position exceeds QiCut's bounds".to_owned());
    }
    Ok(())
}

fn qicut_split_css_components(value: &str) -> Vec<&str> {
    let mut components = Vec::new();
    let mut depth = 0_usize;
    let mut quote = None;
    let mut start = None;
    for (index, character) in value.char_indices() {
        if let Some(active_quote) = quote {
            if character == active_quote {
                quote = None;
            }
            continue;
        }
        match character {
            '\'' | '"' => quote = Some(character),
            '(' => depth = depth.saturating_add(1),
            ')' => depth = depth.saturating_sub(1),
            c if c.is_ascii_whitespace() && depth == 0 => {
                if let Some(component_start) = start.take() {
                    components.push(value[component_start..index].trim());
                }
            }
            _ => {
                if start.is_none() {
                    start = Some(index);
                }
            }
        }
    }
    if let Some(component_start) = start {
        components.push(value[component_start..].trim());
    }
    components
}

fn qicut_parse_css_angle(value: &str) -> Option<f64> {
    let value = value.trim().to_ascii_lowercase();
    if value == "0" {
        return Some(0.0);
    }
    let (number, scale) = if let Some(value) = value.strip_suffix("deg") {
        (value, 1.0)
    } else if let Some(value) = value.strip_suffix("turn") {
        (value, 360.0)
    } else if let Some(value) = value.strip_suffix("rad") {
        (value, 180.0 / std::f64::consts::PI)
    } else {
        (value.strip_suffix("grad")?, 0.9)
    };
    let angle = number.trim().parse::<f64>().ok()? * scale;
    angle.is_finite().then_some(angle)
}

fn qicut_parse_css_direction(value: &str, width: f64, height: f64) -> Option<f64> {
    let direction = value.trim().to_ascii_lowercase();
    match direction.as_str() {
        "to top" => Some(0.0),
        "to right" => Some(90.0),
        "to bottom" => Some(180.0),
        "to left" => Some(270.0),
        _ => {
            let sides = direction
                .strip_prefix("to ")?
                .split_ascii_whitespace()
                .collect::<Vec<_>>();
            if sides.len() != 2
                || !sides.contains(&"top") && !sides.contains(&"bottom")
                || !sides.contains(&"left") && !sides.contains(&"right")
            {
                return None;
            }
            let corner = width.max(0.001).atan2(height.max(0.001)).to_degrees();
            Some(match sides.as_slice() {
                ["top", "right"] | ["right", "top"] => corner,
                ["bottom", "right"] | ["right", "bottom"] => 180.0 - corner,
                ["bottom", "left"] | ["left", "bottom"] => 180.0 + corner,
                ["top", "left"] | ["left", "top"] => 360.0 - corner,
                _ => return None,
            })
        }
    }
}

fn qicut_parse_percent(value: &str) -> Result<f64, String> {
    let position = value
        .trim()
        .strip_suffix('%')
        .ok_or_else(|| "custom CSS mask currently requires percentage gradient stops".to_owned())?
        .trim()
        .parse::<f64>()
        .map_err(|_| "custom CSS gradient stop is not a valid percentage".to_owned())?;
    if !position.is_finite() || !(-100_000.0..=100_000.0).contains(&position) {
        return Err("custom CSS gradient stop position exceeds QiCut's bounds".to_owned());
    }
    Ok(position)
}

fn qicut_parse_css_conic_position(value: &str) -> Result<f64, String> {
    if value.trim().ends_with('%') {
        return qicut_parse_percent(value);
    }
    let degrees = qicut_parse_css_angle(value).ok_or_else(|| {
        "custom CSS conic gradient stops must use percentages or CSS angles".to_owned()
    })?;
    let position = degrees / 3.6;
    if position.is_finite() && (-100_000.0..=100_000.0).contains(&position) {
        Ok(position)
    } else {
        Err("custom CSS conic gradient stop position exceeds QiCut's bounds".to_owned())
    }
}

fn qicut_css_color_alpha(value: &str) -> Option<f64> {
    qicut_css_color_srgb_rgba(value).map(|rgba| rgba[3])
}

fn qicut_css_color_rgb(value: &str) -> Option<[f64; 3]> {
    let rgba = qicut_css_color_srgb_rgba(value)?;
    Some([rgba[0], rgba[1], rgba[2]])
}
fn qicut_css_mask_layer_expression(
    layer: &QiCutCssMaskLayer,
    layout: QiCutCssMaskLayout,
    box_width: u32,
    box_height: u32,
    padding: u32,
    mask_mode: QiCutCssMaskMode,
    expression_overrides: Option<&QiCutCssMaskLayoutExpressionOverrides>,
) -> String {
    let stop_position_expressions =
        expression_overrides.and_then(|overrides| overrides.stop_positions.as_deref());
    let stop_channel_expressions =
        expression_overrides.and_then(|overrides| overrides.stop_channels.as_deref());
    let geometry_expressions =
        expression_overrides.and_then(|overrides| overrides.geometry.as_ref());
    let width = layout.width_px;
    let height = layout.height_px;
    let width_layout_expression = layout
        .width_expression
        .as_deref()
        .map_or_else(|| qicut_css_mask_number(width), str::to_owned);
    let height_layout_expression = layout
        .height_expression
        .as_deref()
        .map_or_else(|| qicut_css_mask_number(height), str::to_owned);
    let offset_x = layout
        .offset_x_expression
        .as_deref()
        .map_or_else(|| qicut_css_mask_number(layout.offset_x_px), str::to_owned);
    let offset_y = layout
        .offset_y_expression
        .as_deref()
        .map_or_else(|| qicut_css_mask_number(layout.offset_y_px), str::to_owned);
    let raw_x = format!(
        "((X+0.5-{}-{}))",
        qicut_css_mask_number(f64::from(padding)),
        offset_x,
    );
    let raw_y = format!(
        "((Y+0.5-{}-{}))",
        qicut_css_mask_number(f64::from(padding)),
        offset_y,
    );
    let (x, repeat_clip_x) = qicut_css_mask_axis_expression(
        &raw_x,
        width,
        layout.width_expression.as_deref(),
        f64::from(box_width),
        layout.repeat_x,
    );
    let (y, repeat_clip_y) = qicut_css_mask_axis_expression(
        &raw_y,
        height,
        layout.height_expression.as_deref(),
        f64::from(box_height),
        layout.repeat_y,
    );
    let mut clip = Vec::new();
    if layout.clip_to_box {
        let box_x = format!("(X+0.5-{})", qicut_css_mask_number(f64::from(padding)));
        let box_y = format!("(Y+0.5-{})", qicut_css_mask_number(f64::from(padding)));
        clip.push(format!(
            "gte({box_x},0)*lt({box_x},{})",
            qicut_css_mask_number(f64::from(box_width))
        ));
        clip.push(format!(
            "gte({box_y},0)*lt({box_y},{})",
            qicut_css_mask_number(f64::from(box_height))
        ));
    }
    if let Some(repeat_clip_x) = repeat_clip_x {
        clip.push(repeat_clip_x);
    }
    if let Some(repeat_clip_y) = repeat_clip_y {
        clip.push(repeat_clip_y);
    }
    let mask = match layer {
        QiCutCssMaskLayer::Linear {
            angle_degrees,
            repeating,
            stops,
        } => {
            let radians = angle_degrees.to_radians();
            let sin = radians.sin();
            let cos = radians.cos();
            let animated_angle = match geometry_expressions {
                Some(QiCutCssMaskGeometryExpressions::Linear { angle_degrees }) => {
                    Some(angle_degrees.as_str())
                }
                _ => None,
            };
            let position = if let Some(angle_degrees) = animated_angle {
                let radians = format!("(({angle_degrees})*0.017453292519943295)");
                let sin = format!("sin({radians})");
                let cos = format!("cos({radians})");
                let length = format!(
                    "(abs(({width_layout_expression})*{sin})+abs(({height_layout_expression})*{cos}))"
                );
                format!(
                    "((({x}-({width_layout_expression}/2))*{sin}-({y}-({height_layout_expression}/2))*{cos}+({length}/2))/max(({length}),0.001)*100)"
                )
            } else if layout.width_expression.is_some() || layout.height_expression.is_some() {
                let sin = qicut_css_mask_number(sin);
                let cos = qicut_css_mask_number(cos);
                let length = format!(
                    "(abs(({width_layout_expression})*{sin})+abs(({height_layout_expression})*{cos}))"
                );
                format!(
                    "((({x}-({width_layout_expression}/2))*{sin}-({y}-({height_layout_expression}/2))*{cos}+({length}/2))/max(({length}),0.001)*100)"
                )
            } else {
                let length = (width * sin).abs() + (height * cos).abs();
                format!(
                    "((({x}-{})*{}-({y}-{})*{}+{}/2)/{}*100)",
                    qicut_css_mask_number(width / 2.0),
                    qicut_css_mask_number(sin),
                    qicut_css_mask_number(height / 2.0),
                    qicut_css_mask_number(cos),
                    qicut_css_mask_number(length),
                    qicut_css_mask_number(length),
                )
            };
            let position = qicut_repeating_gradient_position(
                stops,
                *repeating,
                position,
                stop_position_expressions,
            );
            qicut_mask_stops_expression(
                stops,
                &position,
                mask_mode,
                stop_position_expressions,
                stop_channel_expressions,
            )
        }
        QiCutCssMaskLayer::Radial {
            center_x_percent,
            center_y_percent,
            radius_x_percent,
            radius_y_percent,
            repeating,
            stops,
        } => {
            let position = match geometry_expressions {
                Some(QiCutCssMaskGeometryExpressions::Radial {
                    center_x_percent,
                    center_y_percent,
                    radius_x_percent,
                    radius_y_percent,
                }) => {
                    let center_x = format!("({width_layout_expression}*({center_x_percent})/100)");
                    let center_y = format!("({height_layout_expression}*({center_y_percent})/100)");
                    let radius_x =
                        format!("max(({width_layout_expression})*({radius_x_percent})/100,0.001)");
                    let radius_y =
                        format!("max(({height_layout_expression})*({radius_y_percent})/100,0.001)");
                    format!(
                        "(sqrt(pow(({x}-({center_x}))/({radius_x}),2)+pow(({y}-({center_y}))/({radius_y}),2))*100)"
                    )
                }
                _ => {
                    let center_x = width * center_x_percent / 100.0;
                    let center_y = height * center_y_percent / 100.0;
                    let radius_x = width * radius_x_percent / 100.0;
                    let radius_y = height * radius_y_percent / 100.0;
                    format!(
                        "(sqrt(pow(({x}-{})/{},2)+pow(({y}-{})/{},2))*100)",
                        qicut_css_mask_number(center_x),
                        qicut_css_mask_number(radius_x.max(0.001)),
                        qicut_css_mask_number(center_y),
                        qicut_css_mask_number(radius_y.max(0.001)),
                    )
                }
            };
            let position = qicut_repeating_gradient_position(
                stops,
                *repeating,
                position,
                stop_position_expressions,
            );
            qicut_mask_stops_expression(
                stops,
                &position,
                mask_mode,
                stop_position_expressions,
                stop_channel_expressions,
            )
        }
        QiCutCssMaskLayer::Conic {
            center_x_percent,
            center_y_percent,
            from_degrees,
            repeating,
            stops,
        } => {
            let animated_geometry = match geometry_expressions {
                Some(QiCutCssMaskGeometryExpressions::Conic {
                    center_x_percent,
                    center_y_percent,
                    from_degrees,
                }) => Some((
                    format!("({width_layout_expression}*({center_x_percent})/100)"),
                    format!("({height_layout_expression}*({center_y_percent})/100)"),
                    from_degrees.as_str(),
                )),
                _ => None,
            };
            let (center_x, center_y) = if let Some((center_x, center_y, _)) = &animated_geometry {
                (center_x.clone(), center_y.clone())
            } else {
                let center_x = if layout.width_expression.is_some() {
                    format!(
                        "({width_layout_expression}*{})",
                        qicut_css_mask_number(center_x_percent / 100.0)
                    )
                } else {
                    qicut_css_mask_number(width * center_x_percent / 100.0)
                };
                let center_y = if layout.height_expression.is_some() {
                    format!(
                        "({height_layout_expression}*{})",
                        qicut_css_mask_number(center_y_percent / 100.0)
                    )
                } else {
                    qicut_css_mask_number(height * center_y_percent / 100.0)
                };
                (center_x, center_y)
            };
            let angle = format!(
                "(atan2({x}-{},{}-{y})*{})",
                center_x,
                center_y,
                qicut_css_mask_number(180.0 / std::f64::consts::PI),
            );
            let position = if let Some((_, _, from_degrees)) = animated_geometry {
                format!("(mod(mod(({angle})-({from_degrees}),360)+360,360)/3.6)")
            } else {
                format!(
                    "(mod(mod(({angle})-{},360)+360,360)/3.6)",
                    qicut_css_mask_number(*from_degrees),
                )
            };
            let position = qicut_repeating_gradient_position(
                stops,
                *repeating,
                position,
                stop_position_expressions,
            );
            qicut_mask_stops_expression(
                stops,
                &position,
                mask_mode,
                stop_position_expressions,
                stop_channel_expressions,
            )
        }
    };
    if clip.is_empty() {
        mask
    } else {
        format!("({})*({mask})", clip.join("*"))
    }
}

fn qicut_css_mask_axis_expression(
    position: &str,
    size: f64,
    size_expression: Option<&str>,
    area_size: f64,
    repeat: QiCutCssMaskAxisRepeat,
) -> (String, Option<String>) {
    let size_expression =
        size_expression.map_or_else(|| qicut_css_mask_number(size), str::to_owned);
    match repeat {
        QiCutCssMaskAxisRepeat::Repeat if size > 0.0 => (
            format!("mod(mod(({position}),{size_expression})+{size_expression},{size_expression})"),
            None,
        ),
        QiCutCssMaskAxisRepeat::Space { period_px } if period_px > 0.0 && size > 0.0 => {
            let period = qicut_css_mask_number(period_px);
            let local = format!("mod(mod(({position}),{period})+{period},{period})");
            let clip = format!(
                "gte({position},0)*lt({position},{})*lt({local},{})",
                qicut_css_mask_number(area_size),
                size_expression,
            );
            (local, Some(clip))
        }
        QiCutCssMaskAxisRepeat::Repeat
        | QiCutCssMaskAxisRepeat::NoRepeat
        | QiCutCssMaskAxisRepeat::Space { .. } => (
            position.to_owned(),
            Some(format!(
                "gte({position},0)*lt({position},{size_expression})"
            )),
        ),
    }
}

fn qicut_repeating_gradient_position(
    stops: &[QiCutMaskColorStop],
    repeating: bool,
    position: String,
    stop_position_expressions: Option<&[String]>,
) -> String {
    let first = stops[0].position_percent;
    let last = stops.last().map_or(100.0, |stop| stop.position_percent);
    let period = last - first;
    if !repeating || (period <= 0.0 && stop_position_expressions.is_none()) {
        return position;
    }
    let first_position = stop_position_expressions
        .and_then(|positions| positions.first())
        .cloned()
        .unwrap_or_else(|| qicut_css_mask_number(first));
    let last_position = stop_position_expressions
        .and_then(|positions| positions.last())
        .cloned()
        .unwrap_or_else(|| qicut_css_mask_number(last));
    let period_expression = format!("(({last_position})-({first_position}))");
    let period_expression = if period > 0.0 || stop_position_expressions.is_some() {
        period_expression
    } else {
        return position;
    };
    format!(
        "(mod(mod(({position})-({first_position}),{period_expression})+{period_expression},{period_expression})+({first_position}))",
    )
}

fn qicut_mask_stops_expression(
    stops: &[QiCutMaskColorStop],
    position: &str,
    mask_mode: QiCutCssMaskMode,
    stop_position_expressions: Option<&[String]>,
    stop_channel_expressions: Option<&[QiCutCssMaskStopChannelExpressions]>,
) -> String {
    let alpha = qicut_mask_stops_channel_expression(
        stops,
        position,
        stop_position_expressions,
        stop_channel_expressions,
        QiCutCssMaskStopChannel::Alpha,
        |stop| stop.alpha,
    );
    if mask_mode == QiCutCssMaskMode::Alpha {
        return alpha;
    }
    let red = qicut_mask_stops_channel_expression(
        stops,
        position,
        stop_position_expressions,
        stop_channel_expressions,
        QiCutCssMaskStopChannel::RedPremultiplied,
        |stop| stop.red * stop.alpha,
    );
    let green = qicut_mask_stops_channel_expression(
        stops,
        position,
        stop_position_expressions,
        stop_channel_expressions,
        QiCutCssMaskStopChannel::GreenPremultiplied,
        |stop| stop.green * stop.alpha,
    );
    let blue = qicut_mask_stops_channel_expression(
        stops,
        position,
        stop_position_expressions,
        stop_channel_expressions,
        QiCutCssMaskStopChannel::BluePremultiplied,
        |stop| stop.blue * stop.alpha,
    );
    let red = format!("if(gt(({alpha}),0),({red})/({alpha}),0)");
    let green = format!("if(gt(({alpha}),0),({green})/({alpha}),0)");
    let blue = format!("if(gt(({alpha}),0),({blue})/({alpha}),0)");
    let linearize = |channel: &str| {
        format!("if(lte(({channel}),0.04045),({channel})/12.92,pow((({channel})+0.055)/1.055,2.4))")
    };
    format!(
        "clip((0.2126*{}+0.7152*{}+0.0722*{})*({alpha}),0,1)",
        linearize(&red),
        linearize(&green),
        linearize(&blue),
    )
}

fn qicut_mask_stops_channel_expression(
    stops: &[QiCutMaskColorStop],
    position: &str,
    stop_position_expressions: Option<&[String]>,
    stop_channel_expressions: Option<&[QiCutCssMaskStopChannelExpressions]>,
    channel_role: QiCutCssMaskStopChannel,
    value_for_stop: impl Fn(QiCutMaskColorStop) -> f64,
) -> String {
    let channel_value = |index: usize, stop: QiCutMaskColorStop| {
        stop_channel_expressions
            .and_then(|values| values.get(index))
            .map(|values| values.get(channel_role).to_owned())
            .unwrap_or_else(|| qicut_css_mask_number(value_for_stop(stop)))
    };
    let last_value = stops.last().map_or_else(
        || qicut_css_mask_number(1.0),
        |stop| channel_value(stops.len() - 1, *stop),
    );
    let mut expression = last_value;
    for (index, pair) in stops.windows(2).enumerate().rev() {
        let left = pair[0];
        let right = pair[1];
        let left_position = stop_position_expressions
            .and_then(|positions| positions.get(index))
            .cloned()
            .unwrap_or_else(|| qicut_css_mask_number(left.position_percent));
        let right_position = stop_position_expressions
            .and_then(|positions| positions.get(index + 1))
            .cloned()
            .unwrap_or_else(|| qicut_css_mask_number(right.position_percent));
        let left_value = channel_value(index, left);
        let right_value = channel_value(index + 1, right);
        let alpha = if stop_channel_expressions.is_some() {
            let span = format!("(({right_position})-({left_position}))");
            let interpolation = format!(
                "(({left_value})+(({right_value})-({left_value}))*clip(({position}-({left_position}))/max({span},0.0000001),0,1))"
            );
            if stop_position_expressions.is_some() {
                format!("if(gt({span},0.0000001),{interpolation},{left_value})")
            } else {
                let interval = right.position_percent - left.position_percent;
                if interval.abs() <= f64::EPSILON {
                    left_value
                } else {
                    format!(
                        "(({left_value})+(({right_value})-({left_value}))*clip(({position}-({left_position}))/{},0,1))",
                        qicut_css_mask_number(interval),
                    )
                }
            }
        } else if stop_position_expressions.is_some() {
            let left_value = value_for_stop(left);
            let slope = qicut_css_mask_number(value_for_stop(right) - left_value);
            let span = format!("(({right_position})-({left_position}))");
            let interpolation = format!(
                "({}+{}*clip(({position}-({left_position}))/max({span},0.0000001),0,1))",
                qicut_css_mask_number(left_value),
                slope,
            );
            format!(
                "if(gt({span},0.0000001),{interpolation},{})",
                qicut_css_mask_number(left_value)
            )
        } else if (right.position_percent - left.position_percent).abs() <= f64::EPSILON {
            qicut_css_mask_number(value_for_stop(left))
        } else {
            let interval = qicut_css_mask_number(right.position_percent - left.position_percent);
            format!(
                "({}+{}*clip(({}-{})/{},0,1))",
                qicut_css_mask_number(value_for_stop(left)),
                qicut_css_mask_number(value_for_stop(right) - value_for_stop(left)),
                position,
                left_position,
                interval,
            )
        };
        expression = format!("if(lt({position},{right_position}),{alpha},{expression})");
    }
    let first = stops[0];
    let first_position = stop_position_expressions
        .and_then(|positions| positions.first())
        .cloned()
        .unwrap_or_else(|| qicut_css_mask_number(first.position_percent));
    format!(
        "if(lt({position},{first_position}),{},{expression})",
        channel_value(0, first),
    )
}

fn qicut_composite_alpha(
    source: String,
    destination: String,
    operation: QiCutMaskComposite,
) -> String {
    match operation {
        QiCutMaskComposite::Add => format!("(({source})+({destination})*(1-({source})))"),
        QiCutMaskComposite::Intersect => format!("(({source})*({destination}))"),
        QiCutMaskComposite::Subtract => format!("(({source})*(1-({destination})))"),
        QiCutMaskComposite::Exclude => {
            format!("(({source})*(1-({destination}))+({destination})*(1-({source})))")
        }
    }
}

fn qicut_css_mask_number(value: f64) -> String {
    if value == 0.0 {
        "0".to_owned()
    } else {
        format!("{value:.12}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

fn qicut_alpha_mask_filter(coverage: &str) -> String {
    format!(
        "geq=r='{}':g='{}':b='{}':a='{}*({})'",
        qicut_css_escape_filter_expression("r(X,Y)"),
        qicut_css_escape_filter_expression("g(X,Y)"),
        qicut_css_escape_filter_expression("b(X,Y)"),
        qicut_css_escape_filter_expression("alpha(X,Y)"),
        qicut_css_escape_filter_expression(coverage),
    )
}

fn qicut_css_escape_filter_expression(expression: &str) -> String {
    expression.replace(',', "\\,")
}

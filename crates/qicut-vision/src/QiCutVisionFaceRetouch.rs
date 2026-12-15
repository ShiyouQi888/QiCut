//! Landmark-guided, frame-local OpenFilm-style face retouch primitives.

use std::borrow::Cow;

use super::{
    QiCutVisionError, qicut_vision_face_protection::QICUT_FACE_SAMPLE_LANDMARKS,
    qicut_vision_face_protection::qicut_detect_face_landmarks,
};

const QICUT_FACE_EYE_LEFT: [usize; 16] = [
    33, 7, 163, 144, 145, 153, 154, 155, 133, 173, 157, 158, 159, 160, 161, 246,
];
const QICUT_FACE_EYE_RIGHT: [usize; 16] = [
    362, 382, 381, 380, 374, 373, 390, 249, 263, 466, 388, 387, 386, 385, 384, 398,
];
const QICUT_FACE_MOUTH: [usize; 20] = [
    61, 146, 91, 181, 84, 17, 314, 405, 321, 375, 291, 308, 324, 318, 402, 317, 14, 87, 178, 88,
];
const QICUT_FACE_MOUTH_TIGHT: [usize; 12] =
    [61, 146, 91, 181, 84, 17, 314, 405, 321, 375, 291, 308];
const QICUT_FACE_NOSE: [usize; 12] = [1, 2, 4, 5, 6, 19, 98, 168, 195, 197, 326, 327];
const QICUT_FACE_RETOUCH_PIXEL_LIMIT: u64 = 16_777_216;

/// The frame-local retouch controls currently implemented by the QiCut native vision engine.
#[derive(Clone, Copy, Debug)]
pub struct QiCutVisionFaceRetouchSettings {
    /// Skin smoothing strength in 0..=1.
    pub smooth: f32,
    /// Face-local exposure lift in 0..=1.
    pub light: f32,
    /// Warmth shift in -1..=1.
    pub warm: f32,
    /// Rosy tint in 0..=1.
    pub rosy: f32,
    /// High-frequency detail recovery in 0..=1.
    pub detail: f32,
    /// Face-local luminance equalization in 0..=1.
    pub even: f32,
    /// Localized blemish smoothing in 0..=1.
    pub blemish: f32,
    /// Face highlight lift in 0..=1.
    pub highlights: f32,
    /// Localized under-eye shadow reduction in 0..=1.
    pub dark_circles: f32,
    /// Eye-region highlight lift in 0..=1.
    pub eye_bright: f32,
    /// Bounded tooth whitening in 0..=1.
    pub teeth: f32,
    /// Face-width reduction in 0..=1.
    pub slim: f32,
    /// Lower-jaw narrowing in 0..=1.
    pub jaw: f32,
    /// Chin-length adjustment in -1..=1.
    pub chin: f32,
    /// Eye enlargement in 0..=1.
    pub eyes: f32,
    /// Nose narrowing in 0..=1.
    pub nose: f32,
    /// Amount of original skin texture to retain in 0..=1.
    pub texture_retention: f32,
}

impl Default for QiCutVisionFaceRetouchSettings {
    fn default() -> Self {
        Self {
            smooth: 0.0,
            light: 0.0,
            warm: 0.0,
            rosy: 0.0,
            detail: 0.0,
            even: 0.0,
            blemish: 0.0,
            highlights: 0.0,
            dark_circles: 0.0,
            eye_bright: 0.0,
            teeth: 0.0,
            slim: 0.0,
            jaw: 0.0,
            chin: 0.0,
            eyes: 0.0,
            nose: 0.0,
            texture_retention: 0.6,
        }
    }
}

#[derive(Clone, Debug)]
pub struct QiCutVisionFaceRetouchResult {
    /// Processed packed RGB24 pixels; dimensions match the input.
    pub rgb: Vec<u8>,
    pub faces_detected: usize,
}

/// Apply the implemented face controls to a single packed RGB24 frame.
///
/// Face detection is local and uses QiCut's pinned MediaPipe FaceLandmarker. Eyes and the mouth
/// are excluded from the skin treatment mask. A frame without a valid face is returned unchanged.
pub fn qicut_retouch_rgb_frame(
    rgb: &[u8],
    width: u32,
    height: u32,
    settings: QiCutVisionFaceRetouchSettings,
) -> Result<QiCutVisionFaceRetouchResult, QiCutVisionError> {
    let pixel_count = u64::from(width)
        .checked_mul(u64::from(height))
        .filter(|pixels| *pixels <= QICUT_FACE_RETOUCH_PIXEL_LIMIT)
        .ok_or_else(|| {
            QiCutVisionError::InvalidInput(format!(
                "face retouch is limited to {QICUT_FACE_RETOUCH_PIXEL_LIMIT} pixels per frame"
            ))
        })?;
    let expected = usize::try_from(pixel_count.checked_mul(3).ok_or_else(|| {
        QiCutVisionError::InvalidInput("face-retouch frame size overflowed".to_owned())
    })?)
    .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    if width == 0 || height == 0 || rgb.len() != expected {
        return Err(QiCutVisionError::InvalidInput(
            "face-retouch RGB dimensions do not match the frame".to_owned(),
        ));
    }
    qicut_validate_retouch_settings(settings)?;
    if qicut_retouch_is_neutral(settings) {
        return Ok(QiCutVisionFaceRetouchResult {
            rgb: rgb.to_vec(),
            faces_detected: 0,
        });
    }

    let faces = qicut_detect_face_landmarks(rgb, width, height)?;
    let width = width as usize;
    let height = height as usize;
    let mut output = rgb.to_vec();
    let mut faces_processed = 0;
    for face in &faces {
        let Some((mut mask, face_width)) = qicut_face_skin_mask(face, width, height) else {
            continue;
        };
        let soft_radius = ((face_width * 0.012).round() as usize).clamp(1, 18);
        qicut_blur_mask(&mut mask, width, height, soft_radius);
        let mut shape_mask = if qicut_retouch_has_shape_effects(settings) {
            qicut_face_shape_mask(face, width, height)
        } else {
            None
        };
        if let Some(mask) = &mut shape_mask {
            qicut_blur_mask(mask, width, height, soft_radius);
        }

        let smoothing = (settings.smooth + settings.blemish * 0.7).clamp(0.0, 1.0);
        let blur_radius =
            ((face_width * (0.008 + smoothing * 0.035)).round() as usize).clamp(1, 32);
        let blurred = if settings.smooth > 0.0
            || settings.blemish > 0.0
            || settings.detail > 0.0
            || settings.dark_circles > 0.0
        {
            Cow::Owned(qicut_box_blur_rgb(rgb, width, height, blur_radius))
        } else {
            Cow::Borrowed(rgb)
        };
        let face_mean_luma = qicut_face_mean_luma(rgb, &mask);
        qicut_apply_face_controls(
            &mut output,
            rgb,
            &blurred,
            &mask,
            face_mean_luma,
            QiCutFaceRetouchFrameContext {
                landmarks: face,
                width,
                height,
                shape_mask: shape_mask.as_deref(),
            },
            settings,
        );
        faces_processed += 1;
    }

    Ok(QiCutVisionFaceRetouchResult {
        rgb: output,
        faces_detected: faces_processed,
    })
}

/// Apply frame retouch in-place to RGBA pixels while preserving the source alpha channel.
pub fn qicut_retouch_rgba_frame(
    rgba: &mut [u8],
    width: u32,
    height: u32,
    settings: QiCutVisionFaceRetouchSettings,
) -> Result<usize, QiCutVisionError> {
    let pixel_count = u64::from(width)
        .checked_mul(u64::from(height))
        .filter(|pixels| *pixels <= QICUT_FACE_RETOUCH_PIXEL_LIMIT)
        .ok_or_else(|| {
            QiCutVisionError::InvalidInput(format!(
                "face retouch is limited to {QICUT_FACE_RETOUCH_PIXEL_LIMIT} pixels per frame"
            ))
        })?;
    let expected = usize::try_from(pixel_count.checked_mul(4).ok_or_else(|| {
        QiCutVisionError::InvalidInput("face-retouch RGBA frame size overflowed".to_owned())
    })?)
    .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    if width == 0 || height == 0 || rgba.len() != expected {
        return Err(QiCutVisionError::InvalidInput(
            "face-retouch RGBA dimensions do not match the frame".to_owned(),
        ));
    }
    let mut rgb = Vec::with_capacity((pixel_count * 3) as usize);
    for pixel in rgba.as_chunks::<4>().0 {
        rgb.extend_from_slice(&pixel[..3]);
    }
    let result = qicut_retouch_rgb_frame(&rgb, width, height, settings)?;
    for (pixel, retouched) in rgba
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(result.rgb.as_chunks::<3>().0.iter())
    {
        pixel[..3].copy_from_slice(retouched);
    }
    Ok(result.faces_detected)
}

fn qicut_validate_retouch_settings(
    settings: QiCutVisionFaceRetouchSettings,
) -> Result<(), QiCutVisionError> {
    let nonnegative = [
        settings.smooth,
        settings.light,
        settings.rosy,
        settings.detail,
        settings.even,
        settings.blemish,
        settings.highlights,
        settings.slim,
        settings.jaw,
        settings.eyes,
        settings.nose,
        settings.texture_retention,
    ];
    if nonnegative
        .iter()
        .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
        || !settings.warm.is_finite()
        || !(-1.0..=1.0).contains(&settings.warm)
        || !settings.chin.is_finite()
        || !(-1.0..=1.0).contains(&settings.chin)
    {
        return Err(QiCutVisionError::InvalidInput(
            "face-retouch values must be finite; strength and texture fields use 0..=1, warmth uses -1..=1"
                .to_owned(),
        ));
    }
    Ok(())
}

fn qicut_retouch_is_neutral(settings: QiCutVisionFaceRetouchSettings) -> bool {
    settings.smooth == 0.0
        && settings.light == 0.0
        && settings.warm == 0.0
        && settings.rosy == 0.0
        && settings.detail == 0.0
        && settings.even == 0.0
        && settings.blemish == 0.0
        && settings.highlights == 0.0
        && settings.dark_circles == 0.0
        && settings.eye_bright == 0.0
        && settings.teeth == 0.0
        && settings.slim == 0.0
        && settings.jaw == 0.0
        && settings.chin == 0.0
        && settings.eyes == 0.0
        && settings.nose == 0.0
}

fn qicut_retouch_has_shape_effects(settings: QiCutVisionFaceRetouchSettings) -> bool {
    settings.slim > 0.0
        || settings.jaw > 0.0
        || settings.chin != 0.0
        || settings.eyes > 0.0
        || settings.nose > 0.0
}

fn qicut_face_shape_mask(face: &[[f32; 2]], width: usize, height: usize) -> Option<Vec<u8>> {
    if face.len() <= *QICUT_FACE_SAMPLE_LANDMARKS.iter().max()? {
        return None;
    }
    let boundary = QICUT_FACE_SAMPLE_LANDMARKS
        .iter()
        .map(|index| face[*index])
        .collect::<Vec<_>>();
    if boundary.iter().flatten().any(|value| !value.is_finite()) {
        return None;
    }
    let mut mask = vec![0_u8; width.checked_mul(height)?];
    qicut_rasterize_face_polygon(&boundary, width, height, &mut mask, 255);
    Some(mask)
}

fn qicut_face_skin_mask(face: &[[f32; 2]], width: usize, height: usize) -> Option<(Vec<u8>, f32)> {
    if face.len() <= *QICUT_FACE_SAMPLE_LANDMARKS.iter().max()? {
        return None;
    }
    let boundary = QICUT_FACE_SAMPLE_LANDMARKS
        .iter()
        .map(|index| face[*index])
        .collect::<Vec<_>>();
    if boundary.iter().flatten().any(|value| !value.is_finite()) {
        return None;
    }
    let min_x = boundary
        .iter()
        .map(|point| point[0])
        .fold(f32::INFINITY, f32::min);
    let max_x = boundary
        .iter()
        .map(|point| point[0])
        .fold(f32::NEG_INFINITY, f32::max);
    let face_width = (max_x - min_x).max(0.0) * width as f32;
    if face_width < 8.0 {
        return None;
    }

    let pixel_count = width.checked_mul(height)?;
    let mut mask = vec![0_u8; pixel_count];
    qicut_rasterize_face_polygon(&boundary, width, height, &mut mask, 255);
    for feature in [
        QICUT_FACE_EYE_LEFT.as_slice(),
        QICUT_FACE_EYE_RIGHT.as_slice(),
        QICUT_FACE_MOUTH.as_slice(),
    ] {
        let points = feature
            .iter()
            .filter_map(|index| face.get(*index).copied())
            .collect::<Vec<_>>();
        if points.len() == feature.len() && points.iter().flatten().all(|value| value.is_finite()) {
            let mut exclusion = vec![0_u8; pixel_count];
            qicut_rasterize_face_polygon(&points, width, height, &mut exclusion, 255);
            for (value, excluded) in mask.iter_mut().zip(exclusion) {
                *value = value.saturating_sub(excluded);
            }
        }
    }
    Some((mask, face_width))
}

fn qicut_rasterize_face_polygon(
    points: &[[f32; 2]],
    width: usize,
    height: usize,
    output: &mut [u8],
    value: u8,
) {
    if points.len() < 3 || width == 0 || height == 0 {
        return;
    }
    let minimum_y = points
        .iter()
        .map(|point| point[1].clamp(0.0, 1.0) * height as f32)
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.0) as usize;
    let maximum_y = points
        .iter()
        .map(|point| point[1].clamp(0.0, 1.0) * height as f32)
        .fold(f32::NEG_INFINITY, f32::max)
        .ceil()
        .min(height as f32) as usize;
    let mut intersections = Vec::with_capacity(points.len());
    for y in minimum_y..maximum_y {
        let scan_y = y as f32 + 0.5;
        intersections.clear();
        for index in 0..points.len() {
            let current = points[index];
            let next = points[(index + 1) % points.len()];
            let current_y = current[1].clamp(0.0, 1.0) * height as f32;
            let next_y = next[1].clamp(0.0, 1.0) * height as f32;
            if (current_y <= scan_y && scan_y < next_y) || (next_y <= scan_y && scan_y < current_y)
            {
                let fraction = (scan_y - current_y) / (next_y - current_y);
                intersections.push(
                    (current[0].clamp(0.0, 1.0)
                        + (next[0].clamp(0.0, 1.0) - current[0].clamp(0.0, 1.0)) * fraction)
                        * width as f32,
                );
            }
        }
        intersections.sort_by(f32::total_cmp);
        for interval in intersections.as_chunks::<2>().0 {
            let start = (interval[0] - 0.5).ceil().clamp(0.0, width as f32) as usize;
            let end = (interval[1] - 0.5).ceil().clamp(0.0, width as f32) as usize;
            output[y * width + start..y * width + end].fill(value);
        }
    }
}

fn qicut_blur_mask(mask: &mut Vec<u8>, width: usize, height: usize, radius: usize) {
    for vertical in [false, true] {
        let length = if vertical { height } else { width };
        let lines = if vertical { width } else { height };
        if length == 0 {
            return;
        }
        let mut output = vec![0_u8; mask.len()];
        for line in 0..lines {
            let index = |position: usize| {
                if vertical {
                    position * width + line
                } else {
                    line * width + position
                }
            };
            let mut sum = 0_u64;
            for position in 0..=radius.min(length - 1) {
                sum += u64::from(mask[index(position)]);
            }
            for position in 0..length {
                let start = position.saturating_sub(radius);
                let end = position.saturating_add(radius).min(length - 1);
                if position > 0 {
                    let previous_start = position - 1;
                    let previous_end = previous_start.saturating_add(radius).min(length - 1);
                    if start > previous_start {
                        sum -= u64::from(mask[index(previous_start)]);
                    }
                    if end > previous_end {
                        sum += u64::from(mask[index(end)]);
                    }
                }
                output[index(position)] = (sum / (end - start + 1) as u64) as u8;
            }
        }
        *mask = output;
    }
}

fn qicut_box_blur_rgb(rgb: &[u8], width: usize, height: usize, radius: usize) -> Vec<u8> {
    let mut horizontal = vec![0_u8; rgb.len()];
    let mut output = vec![0_u8; rgb.len()];
    qicut_box_blur_rgb_pass(rgb, &mut horizontal, width, height, radius, false);
    qicut_box_blur_rgb_pass(&horizontal, &mut output, width, height, radius, true);
    output
}

fn qicut_box_blur_rgb_pass(
    source: &[u8],
    output: &mut [u8],
    width: usize,
    height: usize,
    radius: usize,
    vertical: bool,
) {
    let length = if vertical { height } else { width };
    let lines = if vertical { width } else { height };
    for line in 0..lines {
        let offset = |position: usize, channel: usize| {
            if vertical {
                (position * width + line) * 3 + channel
            } else {
                (line * width + position) * 3 + channel
            }
        };
        let mut sums = [0_u64; 3];
        for position in 0..=radius.min(length - 1) {
            for (channel, sum) in sums.iter_mut().enumerate() {
                *sum += u64::from(source[offset(position, channel)]);
            }
        }
        for position in 0..length {
            let start = position.saturating_sub(radius);
            let end = position.saturating_add(radius).min(length - 1);
            if position > 0 {
                let previous_start = position - 1;
                let previous_end = previous_start.saturating_add(radius).min(length - 1);
                if start > previous_start {
                    for (channel, sum) in sums.iter_mut().enumerate() {
                        *sum -= u64::from(source[offset(previous_start, channel)]);
                    }
                }
                if end > previous_end {
                    for (channel, sum) in sums.iter_mut().enumerate() {
                        *sum += u64::from(source[offset(end, channel)]);
                    }
                }
            }
            for (channel, sum) in sums.iter().enumerate() {
                output[offset(position, channel)] = (sum / (end - start + 1) as u64) as u8;
            }
        }
    }
}

fn qicut_face_mean_luma(rgb: &[u8], mask: &[u8]) -> f32 {
    let mut sum = 0.0_f32;
    let mut weight = 0.0_f32;
    for (pixel, alpha) in rgb.as_chunks::<3>().0.iter().zip(mask) {
        let weight_here = f32::from(*alpha) / 255.0;
        if weight_here <= 0.0 {
            continue;
        }
        sum += qicut_luma(pixel) * weight_here;
        weight += weight_here;
    }
    if weight > 0.0 { sum / weight } else { 0.5 }
}

struct QiCutFaceRetouchFrameContext<'a> {
    landmarks: &'a [[f32; 2]],
    width: usize,
    height: usize,
    shape_mask: Option<&'a [u8]>,
}

fn qicut_apply_face_controls(
    output: &mut [u8],
    original: &[u8],
    blurred: &[u8],
    mask: &[u8],
    face_mean_luma: f32,
    context: QiCutFaceRetouchFrameContext<'_>,
    settings: QiCutVisionFaceRetouchSettings,
) {
    let QiCutFaceRetouchFrameContext {
        landmarks,
        width,
        height,
        shape_mask,
    } = context;
    let smoothing = (settings.smooth + settings.blemish * 0.7).clamp(0.0, 1.0)
        * (1.0 - settings.texture_retention * 0.65);
    let left_eye = qicut_face_landmark_bounds(landmarks, &QICUT_FACE_EYE_LEFT, width, height);
    let right_eye = qicut_face_landmark_bounds(landmarks, &QICUT_FACE_EYE_RIGHT, width, height);
    let mouth = qicut_face_landmark_bounds(landmarks, &QICUT_FACE_MOUTH_TIGHT, width, height);
    let face = qicut_face_landmark_bounds(landmarks, &QICUT_FACE_SAMPLE_LANDMARKS, width, height);
    let nose = qicut_face_landmark_bounds(landmarks, &QICUT_FACE_NOSE, width, height);
    for (index, ((target, original_pixel), original_blur)) in output
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .zip(original.as_chunks::<3>().0.iter())
        .zip(blurred.as_chunks::<3>().0.iter())
        .enumerate()
    {
        let x = (index % width) as f32 + 0.5;
        let y = (index / width) as f32 + 0.5;
        let shape_alpha = shape_mask
            .map(|shape_mask| f32::from(shape_mask[index]) / 255.0)
            .unwrap_or(0.0);
        let mut source_pixel = [original_pixel[0], original_pixel[1], original_pixel[2]];
        let mut blur_pixel = [original_blur[0], original_blur[1], original_blur[2]];
        if shape_alpha > 0.0
            && let Some(face) = face
        {
            let (source_x, source_y) =
                qicut_face_shape_source_position(x, y, face, left_eye, right_eye, nose, settings);
            if (source_x - x).abs() > 0.001 || (source_y - y).abs() > 0.001 {
                let morphed =
                    qicut_sample_rgb_bilinear(original, width, height, source_x, source_y);
                let morphed_blur =
                    qicut_sample_rgb_bilinear(blurred, width, height, source_x, source_y);
                for channel in 0..3 {
                    source_pixel[channel] = (f32::from(original_pixel[channel])
                        + (f32::from(morphed[channel]) - f32::from(original_pixel[channel]))
                            * shape_alpha)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    blur_pixel[channel] = (f32::from(original_blur[channel])
                        + (f32::from(morphed_blur[channel]) - f32::from(original_blur[channel]))
                            * shape_alpha)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                    target[channel] = (f32::from(target[channel])
                        + (f32::from(morphed[channel]) - f32::from(target[channel])) * shape_alpha)
                        .round()
                        .clamp(0.0, 255.0) as u8;
                }
            }
        }
        let source = source_pixel.as_slice();
        let blur = blur_pixel.as_slice();
        let mask_alpha = f32::from(mask[index]) / 255.0;
        if mask_alpha > 0.0 {
            let source_luma = qicut_luma(source);
            let shadow_gate = (source_luma / 0.12).clamp(0.0, 1.0);
            let highlight_gate =
                ((source_luma - face_mean_luma) / (1.0 - face_mean_luma).max(0.05)).clamp(0.0, 1.0);
            let smooth_alpha = smoothing * mask_alpha * shadow_gate;
            for channel in 0..3 {
                let mut value = f32::from(source[channel]);
                let blurred_value = f32::from(blur[channel]);
                value += (blurred_value - value) * smooth_alpha;
                value += (value - blurred_value) * settings.detail * mask_alpha * 0.45;
                value *= 1.0 + settings.light * mask_alpha * 0.22;
                value += settings.warm
                    * mask_alpha
                    * if channel == 0 {
                        13.0
                    } else if channel == 2 {
                        -11.0
                    } else {
                        0.0
                    };
                value += settings.rosy
                    * mask_alpha
                    * if channel == 0 {
                        8.0
                    } else if channel == 1 {
                        -2.5
                    } else {
                        1.0
                    };
                value *= 1.0
                    + settings.even
                        * mask_alpha
                        * ((face_mean_luma / source_luma.max(0.08)).clamp(0.85, 1.15) - 1.0)
                        * 0.45;
                value *= 1.0 + settings.highlights * mask_alpha * highlight_gate * 0.16;
                target[channel] = value.round().clamp(0.0, 255.0) as u8;
            }
        }
        if settings.dark_circles == 0.0 && settings.eye_bright == 0.0 && settings.teeth == 0.0 {
            continue;
        }
        let skin_alpha = f32::from(mask[index]) / 255.0;
        let mut dark_alpha = 0.0_f32;
        let mut eye_alpha = 0.0_f32;
        for bounds in [left_eye, right_eye].into_iter().flatten() {
            let eye_width = (bounds.right - bounds.left).max(1.0);
            let eye_height = (bounds.bottom - bounds.top).max(1.0);
            eye_alpha = eye_alpha.max(qicut_ellipse_alpha(
                x,
                y,
                (bounds.left + bounds.right) * 0.5,
                (bounds.top + bounds.bottom) * 0.5,
                eye_width * 0.56,
                eye_height * 0.72,
            ));
            dark_alpha = dark_alpha.max(qicut_ellipse_alpha(
                x,
                y,
                (bounds.left + bounds.right) * 0.5,
                bounds.bottom + eye_width * 0.17,
                eye_width * 0.46,
                eye_width * 0.21,
            ));
        }
        dark_alpha *= skin_alpha * settings.dark_circles;
        if dark_alpha > 0.0 {
            for (channel, target_value) in target.iter_mut().enumerate() {
                let base = f32::from(*target_value);
                let softened = f32::from(blur[channel]);
                let lifted = base
                    + (softened - base) * dark_alpha * 0.65
                    + dark_alpha * (1.0 - qicut_luma(source) / 0.75).clamp(0.0, 1.0) * 15.0;
                *target_value = lifted.round().clamp(0.0, 255.0) as u8;
            }
        }
        let eye_alpha = eye_alpha * settings.eye_bright * 0.16;
        if eye_alpha > 0.0 {
            let brightest = f32::from(*source.iter().max().unwrap_or(&0));
            for target_value in target.iter_mut() {
                let base = f32::from(*target_value);
                let lifted = base + (brightest - base) * eye_alpha;
                *target_value = lifted.round().clamp(0.0, 255.0) as u8;
            }
        }
        if settings.teeth > 0.0
            && let Some(bounds) = mouth
        {
            let mouth_width = (bounds.right - bounds.left).max(1.0);
            let mouth_height = (bounds.bottom - bounds.top).max(1.0);
            let mouth_alpha = qicut_ellipse_alpha(
                x,
                y,
                (bounds.left + bounds.right) * 0.5,
                (bounds.top + bounds.bottom) * 0.5,
                mouth_width * 0.32,
                (mouth_height * 0.34).max(1.5),
            );
            let source_luma = qicut_luma(source);
            let source_max = f32::from(*source.iter().max().unwrap_or(&0));
            let source_min = f32::from(*source.iter().min().unwrap_or(&0));
            let brightness_gate = ((source_luma - 0.16) / 0.58).clamp(0.0, 1.0);
            let saturation_gate = (1.0 - (source_max - source_min) / 160.0).clamp(0.0, 1.0);
            let teeth_alpha =
                mouth_alpha * settings.teeth * brightness_gate * saturation_gate * 0.32;
            for target_value in target.iter_mut() {
                let base = f32::from(*target_value);
                let whitened = base + (source_max - base) * teeth_alpha + teeth_alpha * 10.0;
                *target_value = whitened.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

#[derive(Clone, Copy)]
struct QiCutFaceLandmarkBounds {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
}

fn qicut_face_landmark_bounds(
    landmarks: &[[f32; 2]],
    indices: &[usize],
    width: usize,
    height: usize,
) -> Option<QiCutFaceLandmarkBounds> {
    let points = indices
        .iter()
        .map(|index| landmarks.get(*index).copied())
        .collect::<Option<Vec<_>>>()?;
    if points.iter().flatten().any(|value| !value.is_finite()) {
        return None;
    }
    Some(QiCutFaceLandmarkBounds {
        left: points
            .iter()
            .map(|point| point[0].clamp(0.0, 1.0) * width as f32)
            .fold(f32::INFINITY, f32::min),
        top: points
            .iter()
            .map(|point| point[1].clamp(0.0, 1.0) * height as f32)
            .fold(f32::INFINITY, f32::min),
        right: points
            .iter()
            .map(|point| point[0].clamp(0.0, 1.0) * width as f32)
            .fold(f32::NEG_INFINITY, f32::max),
        bottom: points
            .iter()
            .map(|point| point[1].clamp(0.0, 1.0) * height as f32)
            .fold(f32::NEG_INFINITY, f32::max),
    })
}

fn qicut_ellipse_alpha(
    x: f32,
    y: f32,
    center_x: f32,
    center_y: f32,
    radius_x: f32,
    radius_y: f32,
) -> f32 {
    let dx = (x - center_x) / radius_x.max(1.0);
    let dy = (y - center_y) / radius_y.max(1.0);
    let distance = (dx * dx + dy * dy).sqrt();
    ((1.08 - distance) / 0.2).clamp(0.0, 1.0)
}

fn qicut_face_shape_source_position(
    x: f32,
    y: f32,
    face: QiCutFaceLandmarkBounds,
    left_eye: Option<QiCutFaceLandmarkBounds>,
    right_eye: Option<QiCutFaceLandmarkBounds>,
    nose: Option<QiCutFaceLandmarkBounds>,
    settings: QiCutVisionFaceRetouchSettings,
) -> (f32, f32) {
    let face_width = (face.right - face.left).max(1.0);
    let face_height = (face.bottom - face.top).max(1.0);
    let face_center_x = (face.left + face.right) * 0.5;
    let mut source_x = x;
    let mut source_y = y;
    let slim_weight = qicut_gaussian_weight(
        x,
        y,
        face_center_x,
        face.top + face_height * 0.55,
        face_width * 0.58,
        face_height * 0.55,
    );
    source_x += (x - face_center_x) * settings.slim * slim_weight * 0.075;
    let jaw_weight = qicut_gaussian_weight(
        x,
        y,
        face_center_x,
        face.top + face_height * 0.77,
        face_width * 0.46,
        face_height * 0.23,
    );
    source_x += (x - face_center_x) * settings.jaw * jaw_weight * 0.11;
    let chin_weight = qicut_gaussian_weight(
        x,
        y,
        face_center_x,
        face.top + face_height * 0.9,
        face_width * 0.3,
        face_height * 0.14,
    );
    source_y -= settings.chin * face_height * chin_weight * 0.08;
    for bounds in [left_eye, right_eye].into_iter().flatten() {
        let eye_width = (bounds.right - bounds.left).max(1.0);
        let eye_height = (bounds.bottom - bounds.top).max(1.0);
        let center_x = (bounds.left + bounds.right) * 0.5;
        let center_y = (bounds.top + bounds.bottom) * 0.5;
        let eye_weight =
            qicut_gaussian_weight(x, y, center_x, center_y, eye_width * 0.9, eye_height * 1.2);
        let dilation = 1.0 + settings.eyes * eye_weight * 0.14;
        source_x += (x - center_x) * (1.0 / dilation - 1.0);
        source_y += (y - center_y) * (1.0 / dilation - 1.0);
    }
    if let Some(nose) = nose {
        let nose_width = (nose.right - nose.left).max(1.0);
        let nose_height = (nose.bottom - nose.top).max(1.0);
        let center_x = (nose.left + nose.right) * 0.5;
        let center_y = (nose.top + nose.bottom) * 0.5;
        let nose_weight = qicut_gaussian_weight(
            x,
            y,
            center_x,
            center_y,
            nose_width * 0.9,
            nose_height * 1.3,
        );
        source_x += (x - center_x) * settings.nose * nose_weight * 0.12;
    }
    (source_x, source_y)
}

fn qicut_gaussian_weight(
    x: f32,
    y: f32,
    center_x: f32,
    center_y: f32,
    radius_x: f32,
    radius_y: f32,
) -> f32 {
    let dx = (x - center_x) / radius_x.max(1.0);
    let dy = (y - center_y) / radius_y.max(1.0);
    let distance_squared = dx * dx + dy * dy;
    if distance_squared > 9.0 {
        0.0
    } else {
        (-2.0 * distance_squared).exp()
    }
}

fn qicut_sample_rgb_bilinear(rgb: &[u8], width: usize, height: usize, x: f32, y: f32) -> [u8; 3] {
    let x = x.clamp(0.0, width.saturating_sub(1) as f32);
    let y = y.clamp(0.0, height.saturating_sub(1) as f32);
    let left = x.floor() as usize;
    let top = y.floor() as usize;
    let right = left.saturating_add(1).min(width - 1);
    let bottom = top.saturating_add(1).min(height - 1);
    let fraction_x = x - left as f32;
    let fraction_y = y - top as f32;
    let top_left = (top * width + left) * 3;
    let top_right = (top * width + right) * 3;
    let bottom_left = (bottom * width + left) * 3;
    let bottom_right = (bottom * width + right) * 3;
    let mut sampled = [0_u8; 3];
    for channel in 0..3 {
        let top_value = f32::from(rgb[top_left + channel])
            + (f32::from(rgb[top_right + channel]) - f32::from(rgb[top_left + channel]))
                * fraction_x;
        let bottom_value = f32::from(rgb[bottom_left + channel])
            + (f32::from(rgb[bottom_right + channel]) - f32::from(rgb[bottom_left + channel]))
                * fraction_x;
        sampled[channel] = (top_value + (bottom_value - top_value) * fraction_y)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    sampled
}

fn qicut_luma(rgb: &[u8]) -> f32 {
    (f32::from(rgb[0]) * 0.2126 + f32::from(rgb[1]) * 0.7152 + f32::from(rgb[2]) * 0.0722) / 255.0
}

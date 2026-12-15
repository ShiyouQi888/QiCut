//! Pinned MediaPipe face landmarks used to keep real faces inside portrait mattes.

use std::{
    env, fs,
    num::NonZeroU32,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

use mediapipe::{FaceLandmarker, Image, ModelSource, Size};

use super::QiCutVisionError;

const QICUT_FACE_MODEL_FILE_NAME: &str = "QiCut-FaceLandmarker.task";
const QICUT_FACE_MODEL_BYTES: u64 = 3_758_596;
const QICUT_FACE_MODEL_SHA256: &str =
    "64184e229b263107bc2b804c6625db1341ff2bb731874b0bcc2fe6544e0bc9ff";
const QICUT_FACE_MAX_COUNT: u32 = 4;
pub(super) const QICUT_FACE_SAMPLE_LANDMARKS: [usize; 36] = [
    10, 338, 297, 332, 284, 251, 389, 356, 454, 323, 361, 288, 397, 365, 379, 378, 400, 377, 152,
    148, 176, 149, 150, 136, 172, 58, 132, 93, 234, 127, 162, 21, 54, 103, 67, 109,
];

static QICUT_FACE_LANDMARKER: OnceLock<Mutex<Option<FaceLandmarker>>> = OnceLock::new();

pub(super) fn qicut_detect_face_landmarks(
    rgb: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<Vec<[f32; 2]>>, QiCutVisionError> {
    let expected = usize::try_from(u64::from(width) * u64::from(height) * 3)
        .map_err(|error| QiCutVisionError::InvalidInput(error.to_string()))?;
    if width == 0 || height == 0 || rgb.len() != expected {
        return Err(QiCutVisionError::InvalidInput(
            "face-landmarker RGB dimensions do not match the frame".to_owned(),
        ));
    }

    let image = Image::from_rgb(Size { width, height }, rgb)
        .map_err(|error| QiCutVisionError::Inference(format!("MediaPipe image: {error}")))?;
    let mutex = QICUT_FACE_LANDMARKER.get_or_init(|| Mutex::new(None));
    let mut guard = mutex.lock().map_err(|_| {
        QiCutVisionError::Inference("the MediaPipe face-landmarker lock was poisoned".to_owned())
    })?;
    if guard.is_none() {
        let model_path = qicut_face_model_path()?;
        let face_count = NonZeroU32::new(QICUT_FACE_MAX_COUNT).ok_or_else(|| {
            QiCutVisionError::Inference("the configured face count must be positive".to_owned())
        })?;
        let landmarker = FaceLandmarker::builder(ModelSource::path(model_path))
            .num_faces(face_count)
            .build()
            .map_err(|error| {
                QiCutVisionError::Inference(format!("MediaPipe face-landmarker: {error}"))
            })?;
        *guard = Some(landmarker);
    }
    let landmarker = guard.as_mut().ok_or_else(|| {
        QiCutVisionError::Inference("MediaPipe did not initialize the face landmarker".to_owned())
    })?;
    let result = landmarker.detect(&image).map_err(|error| {
        QiCutVisionError::Inference(format!("MediaPipe face detection: {error}"))
    })?;
    Ok(result
        .landmarks
        .into_iter()
        .map(|face| {
            face.into_iter()
                .map(|landmark| {
                    let point = landmark.point.xy();
                    [point.x(), point.y()]
                })
                .collect()
        })
        .collect())
}

pub(super) fn qicut_protect_face_interior(
    matte: &mut [u8],
    width: usize,
    height: usize,
    faces: &[Vec<[f32; 2]>],
) -> Result<(), QiCutVisionError> {
    let expected = width.checked_mul(height).ok_or_else(|| {
        QiCutVisionError::InvalidInput("face-mask dimensions overflow".to_owned())
    })?;
    if width == 0 || height == 0 || matte.len() != expected {
        return Err(QiCutVisionError::InvalidInput(
            "face-protection dimensions do not match the coarse matte".to_owned(),
        ));
    }

    for face in faces {
        if face.len() <= *QICUT_FACE_SAMPLE_LANDMARKS.iter().max().unwrap_or(&0) {
            continue;
        }
        let mut points = Vec::with_capacity(QICUT_FACE_SAMPLE_LANDMARKS.len());
        for landmark in QICUT_FACE_SAMPLE_LANDMARKS {
            let [x, y] = face[landmark];
            if !x.is_finite() || !y.is_finite() {
                points.clear();
                break;
            }
            points.push((x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)));
        }
        if points.len() != QICUT_FACE_SAMPLE_LANDMARKS.len() {
            continue;
        }

        let center_x = points.iter().map(|point| point.0).sum::<f32>() / points.len() as f32;
        let center_y = points.iter().map(|point| point.1).sum::<f32>() / points.len() as f32;
        for point in &mut points {
            point.0 = (center_x + (point.0 - center_x) * 0.96).clamp(0.0, 1.0);
            point.1 = (center_y + (point.1 - center_y) * 0.96).clamp(0.0, 1.0);
        }
        let (minimum_x, maximum_x) = points.iter().map(|point| point.0).fold(
            (f32::INFINITY, f32::NEG_INFINITY),
            |(minimum, maximum), value| (minimum.min(value), maximum.max(value)),
        );
        let blur_radius =
            (((maximum_x - minimum_x) * width as f32 * 0.004).round() as usize).clamp(1, 16);
        let mut face_mask = vec![0_u8; expected];
        qicut_rasterize_polygon(&points, width, height, &mut face_mask);
        qicut_blur_mask(&mut face_mask, width, height, blur_radius);
        for (matte_alpha, face_alpha) in matte.iter_mut().zip(face_mask) {
            *matte_alpha = (*matte_alpha).max(face_alpha);
        }
    }
    Ok(())
}

fn qicut_face_model_path() -> Result<PathBuf, QiCutVisionError> {
    let model_path = if let Some(override_path) = env::var_os("QICUT_FACE_LANDMARKER_MODEL_PATH") {
        let path = PathBuf::from(override_path);
        if !path.is_absolute() {
            return Err(QiCutVisionError::ModelCache(
                "QICUT_FACE_LANDMARKER_MODEL_PATH must be an absolute file path".to_owned(),
            ));
        }
        path
    } else {
        env::current_exe()
            .map_err(QiCutVisionError::Io)?
            .parent()
            .ok_or_else(|| {
                QiCutVisionError::ModelCache(
                    "the QiCut executable has no parent directory for its face model".to_owned(),
                )
            })?
            .join(QICUT_FACE_MODEL_FILE_NAME)
    };
    let metadata = fs::symlink_metadata(&model_path)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(QiCutVisionError::ModelCache(
            "the bundled MediaPipe face model must be a regular non-symlink file".to_owned(),
        ));
    }
    if metadata.len() != QICUT_FACE_MODEL_BYTES
        || super::qicut_sha256(&fs::read(&model_path)?) != QICUT_FACE_MODEL_SHA256
    {
        return Err(QiCutVisionError::ModelCache(
            "the bundled MediaPipe face model failed its pinned size or SHA-256 check".to_owned(),
        ));
    }
    Ok(model_path)
}

fn qicut_rasterize_polygon(points: &[(f32, f32)], width: usize, height: usize, output: &mut [u8]) {
    let minimum_y = points
        .iter()
        .map(|point| point.1 * height as f32)
        .fold(f32::INFINITY, f32::min)
        .floor()
        .max(0.0) as usize;
    let maximum_y = points
        .iter()
        .map(|point| point.1 * height as f32)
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
            let current_y = current.1 * height as f32;
            let next_y = next.1 * height as f32;
            if (current_y <= scan_y && scan_y < next_y) || (next_y <= scan_y && scan_y < current_y)
            {
                let fraction = (scan_y - current_y) / (next_y - current_y);
                intersections.push((current.0 + (next.0 - current.0) * fraction) * width as f32);
            }
        }
        intersections.sort_by(f32::total_cmp);
        for interval in intersections.as_chunks::<2>().0 {
            let start = (interval[0] - 0.5).ceil().clamp(0.0, width as f32) as usize;
            let end = (interval[1] - 0.5).ceil().clamp(0.0, width as f32) as usize;
            output[y * width + start..y * width + end].fill(255);
        }
    }
}

fn qicut_blur_mask(mask: &mut Vec<u8>, width: usize, height: usize, radius: usize) {
    for vertical in [false, true] {
        let length = if vertical { height } else { width };
        let lines = if vertical { width } else { height };
        let mut output = vec![0_u8; mask.len()];
        let mut prefix = vec![0_u64; length + 1];
        for line in 0..lines {
            let index = |position: usize| {
                if vertical {
                    position * width + line
                } else {
                    line * width + position
                }
            };
            prefix[0] = 0;
            for position in 0..length {
                prefix[position + 1] = prefix[position] + u64::from(mask[index(position)]);
            }
            for position in 0..length {
                let start = position.saturating_sub(radius);
                let end = position.saturating_add(radius).min(length - 1);
                let sum = prefix[end + 1] - prefix[start];
                output[index(position)] = (sum / (end - start + 1) as u64) as u8;
            }
        }
        *mask = output;
    }
}

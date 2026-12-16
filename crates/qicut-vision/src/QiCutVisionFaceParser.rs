//! CPU ONNX inference for OpenFilm's pinned 19-class BiSeNet face parser.

use ort::value::Tensor;

use super::super::{
    QICUT_FACE_PARSER_SESSION, QiCutVisionError, qicut_ensure_face_parser_model,
    qicut_vision_session,
};

const QICUT_FACE_PARSER_SIDE: usize = 512;
const QICUT_FACE_PARSER_CLASS_COUNT: usize = 19;
const QICUT_FACE_PARSER_PIXEL_COUNT: usize = QICUT_FACE_PARSER_SIDE * QICUT_FACE_PARSER_SIDE;

pub(super) fn qicut_face_parser_labels(rgb: &[u8]) -> Result<Vec<u8>, QiCutVisionError> {
    if rgb.len() != QICUT_FACE_PARSER_PIXEL_COUNT * 3 {
        return Err(QiCutVisionError::InvalidInput(
            "face-parser input must be one packed 512 by 512 RGB crop".to_owned(),
        ));
    }
    let model_path = qicut_ensure_face_parser_model()?;
    let session = qicut_vision_session(&QICUT_FACE_PARSER_SESSION, &model_path)?;
    let mut session = session.lock().map_err(|_| {
        QiCutVisionError::Inference("the face-parser session lock was poisoned".to_owned())
    })?;

    const MEAN: [f32; 3] = [0.485, 0.456, 0.406];
    const STD: [f32; 3] = [0.229, 0.224, 0.225];
    let mut input = vec![0.0_f32; QICUT_FACE_PARSER_PIXEL_COUNT * 3];
    for pixel in 0..QICUT_FACE_PARSER_PIXEL_COUNT {
        for channel in 0..3 {
            input[channel * QICUT_FACE_PARSER_PIXEL_COUNT + pixel] =
                (f32::from(rgb[pixel * 3 + channel]) / 255.0 - MEAN[channel]) / STD[channel];
        }
    }
    let input_tensor = Tensor::from_array((
        [1_usize, 3, QICUT_FACE_PARSER_SIDE, QICUT_FACE_PARSER_SIDE],
        input,
    ))
    .map_err(|error| QiCutVisionError::Inference(error.to_string()))?;
    let output_name = session
        .outputs()
        .first()
        .map(|output| output.name().to_owned())
        .ok_or_else(|| {
            QiCutVisionError::Inference("the face parser declares no output tensor".to_owned())
        })?;
    let outputs = session
        .run(ort::inputs![input_tensor])
        .map_err(|error| QiCutVisionError::Inference(error.to_string()))?;
    let logits = outputs
        .get(&output_name)
        .ok_or_else(|| {
            QiCutVisionError::Inference("the face parser returned no output tensor".to_owned())
        })?
        .try_extract_tensor::<f32>()
        .map_err(|error| QiCutVisionError::Inference(error.to_string()))?
        .1;
    let expected = QICUT_FACE_PARSER_PIXEL_COUNT * QICUT_FACE_PARSER_CLASS_COUNT;
    if logits.len() != expected {
        return Err(QiCutVisionError::Inference(format!(
            "the face parser returned {} values; expected {expected}",
            logits.len()
        )));
    }

    let mut labels = vec![0_u8; QICUT_FACE_PARSER_PIXEL_COUNT];
    for (pixel, label) in labels.iter_mut().enumerate() {
        let mut best_score = f32::NEG_INFINITY;
        for class in 0..QICUT_FACE_PARSER_CLASS_COUNT {
            let score = logits[class * QICUT_FACE_PARSER_PIXEL_COUNT + pixel];
            if !score.is_finite() {
                return Err(QiCutVisionError::Inference(
                    "the face parser returned a non-finite class score".to_owned(),
                ));
            }
            if score > best_score {
                best_score = score;
                *label = class as u8;
            }
        }
    }
    Ok(labels)
}

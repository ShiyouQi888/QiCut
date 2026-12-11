//! Shared delivery-frame arithmetic for image and animation exports.

use serde::{Deserialize, Serialize};

use super::QiCutRenderError;

const QICUT_DELIVERY_MAX_EDGE: u32 = 4096;

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QiCutFrameFill {
    #[default]
    Contain,
    Cover,
}

pub(super) fn qicut_parse_delivery_frame(
    frame: Option<&str>,
    native_ratio: f64,
) -> Result<(String, f64), QiCutRenderError> {
    if !native_ratio.is_finite() || native_ratio <= 0.0 {
        return Err(QiCutRenderError::InvalidDeliveryFrame);
    }
    let Some(frame) = frame.filter(|frame| *frame != "native") else {
        return Ok(("native".to_owned(), native_ratio));
    };
    let Some((width, height)) = frame.split_once(':') else {
        return Err(QiCutRenderError::InvalidDeliveryFrame);
    };
    if frame.matches(':').count() != 1 {
        return Err(QiCutRenderError::InvalidDeliveryFrame);
    }
    let Some(width) = qicut_delivery_ratio_component(width) else {
        return Err(QiCutRenderError::InvalidDeliveryFrame);
    };
    let Some(height) = qicut_delivery_ratio_component(height) else {
        return Err(QiCutRenderError::InvalidDeliveryFrame);
    };
    let ratio = width / height;
    if !(0.25..=4.0).contains(&ratio) {
        return Err(QiCutRenderError::InvalidDeliveryFrame);
    }
    Ok((frame.to_owned(), ratio))
}

pub(super) fn qicut_delivery_long_edge_dimensions(
    requested_long_edge: f64,
    ratio: f64,
) -> Result<(u32, u32), QiCutRenderError> {
    if !requested_long_edge.is_finite()
        || requested_long_edge <= 0.0
        || !ratio.is_finite()
        || ratio <= 0.0
    {
        return Err(QiCutRenderError::InvalidDeliveryFrame);
    }
    if ratio >= 1.0 {
        Ok((
            qicut_even_delivery_dimension(requested_long_edge),
            qicut_even_delivery_dimension(requested_long_edge / ratio),
        ))
    } else {
        Ok((
            qicut_even_delivery_dimension(requested_long_edge * ratio),
            qicut_even_delivery_dimension(requested_long_edge),
        ))
    }
}

pub(super) fn qicut_delivery_short_edge_dimensions(
    source_width: u32,
    source_height: u32,
    ratio: f64,
    requested_short_edge: Option<f64>,
) -> Result<(u32, u32), QiCutRenderError> {
    if source_width == 0
        || source_height == 0
        || !ratio.is_finite()
        || ratio <= 0.0
        || requested_short_edge.is_some_and(|edge| !edge.is_finite() || edge <= 0.0)
    {
        return Err(QiCutRenderError::InvalidDeliveryFrame);
    }
    let (box_width, box_height) = if f64::from(source_width) / ratio >= f64::from(source_height) {
        (
            qicut_even_delivery_dimension(f64::from(source_width)),
            qicut_even_delivery_dimension(f64::from(source_width) / ratio),
        )
    } else {
        (
            qicut_even_delivery_dimension(f64::from(source_height) * ratio),
            qicut_even_delivery_dimension(f64::from(source_height)),
        )
    };
    let short_edge = requested_short_edge.unwrap_or_else(|| f64::from(box_width.min(box_height)));
    let (mut width, mut height) = if ratio >= 1.0 {
        (
            qicut_even_delivery_dimension(short_edge * ratio),
            qicut_even_delivery_dimension(short_edge),
        )
    } else {
        (
            qicut_even_delivery_dimension(short_edge),
            qicut_even_delivery_dimension(short_edge / ratio),
        )
    };
    if width > QICUT_DELIVERY_MAX_EDGE || height > QICUT_DELIVERY_MAX_EDGE {
        let scale = (f64::from(QICUT_DELIVERY_MAX_EDGE) / f64::from(width))
            .min(f64::from(QICUT_DELIVERY_MAX_EDGE) / f64::from(height));
        width = qicut_even_delivery_dimension(f64::from(width) * scale);
        height = qicut_even_delivery_dimension(f64::from(height) * scale);
    }
    Ok((width, height))
}

pub(super) fn qicut_delivery_frame_filter(
    source_width: u32,
    source_height: u32,
    output_width: u32,
    output_height: u32,
    frame_ratio: f64,
    fill: QiCutFrameFill,
    native_frame: bool,
) -> Result<String, QiCutRenderError> {
    if source_width == 0 || source_height == 0 {
        return Err(QiCutRenderError::VideoDimensionsMissing(
            "sequence".to_owned(),
        ));
    }
    let source_ratio = f64::from(source_width) / f64::from(source_height);
    let output_ratio = f64::from(output_width) / f64::from(output_height);
    if native_frame || (source_ratio - output_ratio).abs() < 0.01 {
        return Ok(format!(
            "scale={output_width}:{output_height}:flags=lanczos"
        ));
    }

    let (box_width, box_height) =
        if f64::from(source_width) / frame_ratio >= f64::from(source_height) {
            (
                f64::from(source_width),
                f64::from(source_width) / frame_ratio,
            )
        } else {
            (
                f64::from(source_height) * frame_ratio,
                f64::from(source_height),
            )
        };
    let box_width = qicut_even_delivery_dimension(box_width);
    let box_height = qicut_even_delivery_dimension(box_height);
    let frame_scale = match fill {
        QiCutFrameFill::Contain => (f64::from(box_width) / f64::from(source_width))
            .min(f64::from(box_height) / f64::from(source_height)),
        QiCutFrameFill::Cover => (f64::from(box_width) / f64::from(source_width))
            .max(f64::from(box_height) / f64::from(source_height)),
    };
    let scale = f64::from(output_width) / f64::from(box_width) * frame_scale;
    let scaled_width = (f64::from(source_width) * scale).round().max(2.0) as u32;
    let scaled_height = (f64::from(source_height) * scale).round().max(2.0) as u32;

    match fill {
        QiCutFrameFill::Contain => {
            let scaled_width = scaled_width.min(output_width);
            let scaled_height = scaled_height.min(output_height);
            Ok(format!(
                "scale={scaled_width}:{scaled_height}:flags=lanczos,pad={output_width}:{output_height}:(ow-iw)/2:(oh-ih)/2:color=black"
            ))
        }
        QiCutFrameFill::Cover => {
            let scaled_width = scaled_width.max(output_width);
            let scaled_height = scaled_height.max(output_height);
            Ok(format!(
                "scale={scaled_width}:{scaled_height}:flags=lanczos,crop={output_width}:{output_height}"
            ))
        }
    }
}

fn qicut_delivery_ratio_component(value: &str) -> Option<f64> {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    let valid_integer =
        !whole.is_empty() && whole.len() <= 4 && whole.bytes().all(|byte| byte.is_ascii_digit());
    let valid_fraction = if value.contains('.') {
        !fraction.is_empty()
            && fraction.len() <= 3
            && fraction.bytes().all(|byte| byte.is_ascii_digit())
    } else {
        true
    };
    if !valid_integer || !valid_fraction {
        return None;
    }
    value.parse::<f64>().ok().filter(|number| *number > 0.0)
}

fn qicut_even_delivery_dimension(value: f64) -> u32 {
    ((value / 2.0).round() * 2.0).clamp(2.0, f64::from(u32::MAX)) as u32
}

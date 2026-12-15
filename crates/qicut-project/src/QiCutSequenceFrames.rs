//! OpenFilm's fixed canvas-frame choices and size-preserving ratio conversion.

use crate::{QiCutAssetDimensions, QiCutAssetKind, QiCutClipSource, QiCutProject, QiCutSequence};

/// Return an even-pixel canvas for `width_ratio:height_ratio`, keeping the old
/// canvas's short side. Custom ratios outside OpenFilm's 1:4..=4:1 range are rejected.
pub fn qicut_sequence_canvas_for_ratio(
    stage_width: u32,
    stage_height: u32,
    width_ratio: u32,
    height_ratio: u32,
) -> Option<(u32, u32)> {
    if stage_width == 0
        || stage_height == 0
        || width_ratio == 0
        || height_ratio == 0
        || u64::from(width_ratio) * 4 < u64::from(height_ratio)
        || u64::from(width_ratio) > u64::from(height_ratio) * 4
    {
        return None;
    }

    let ratio = f64::from(width_ratio) / f64::from(height_ratio);
    let short_side = f64::from(stage_width.min(stage_height));
    let (width, height) = if ratio >= 1.0 {
        (short_side * ratio, short_side)
    } else {
        (short_side, short_side / ratio)
    };
    Some((
        qicut_canvas_even_side(width),
        qicut_canvas_even_side(height),
    ))
}

/// The earliest visual source with known intrinsic dimensions, matching OpenFilm's Original frame choice.
pub fn qicut_sequence_first_picture_size(
    project: &QiCutProject,
    sequence: &QiCutSequence,
) -> Option<QiCutAssetDimensions> {
    let mut pictures = sequence
        .tracks
        .iter()
        .flat_map(|track| track.clips.iter())
        .filter_map(|clip| {
            let dimensions = match &clip.source {
                QiCutClipSource::Asset { asset_id } => {
                    let asset = project.assets.iter().find(|asset| asset.id == *asset_id)?;
                    if asset.kind == QiCutAssetKind::Audio {
                        return None;
                    }
                    asset.media_dimensions.or_else(|| {
                        asset.media_probe.as_ref().and_then(|probe| {
                            probe.video_streams.iter().find_map(|stream| {
                                let (width, height) = (stream.width?, stream.height?);
                                (width > 0 && height > 0)
                                    .then_some(QiCutAssetDimensions { width, height })
                            })
                        })
                    })?
                }
                QiCutClipSource::Composition { composition_id } => {
                    let composition = project
                        .compositions
                        .iter()
                        .find(|composition| composition.id == *composition_id)?;
                    QiCutAssetDimensions {
                        width: composition.width,
                        height: composition.height,
                    }
                }
            };
            Some((clip.start_us, dimensions))
        })
        .collect::<Vec<_>>();
    pictures.sort_by_key(|(start_us, _)| *start_us);
    pictures.first().map(|(_, dimensions)| *dimensions)
}

fn qicut_canvas_even_side(value: f64) -> u32 {
    (value / 2.0).round().mul_add(2.0, 0.0).clamp(2.0, 8_192.0) as u32
}

//! Shared validation and transactional import for provider-generated media assets.

use std::io::Write;

use qicut_core::{QiCutCoreError, QiCutMediaImportRequest, QiCutMutationResult, QiCutProjectStore};
use qicut_media::{QiCutMediaInfo, QiCutMediaProbe, qicut_analyze_media_import};
use qicut_project::{QiCutAsset, QiCutAssetKind, QiCutAssetProvenance};

const QICUT_PROVIDER_IMAGE_LIMIT: usize = 64 << 20;
const QICUT_PROVIDER_VIDEO_LIMIT: usize = 200 << 20;
const QICUT_PROVIDER_AUDIO_LIMIT: usize = 64 << 20;

pub struct QiCutProviderMediaImportRequest {
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub expected_kind: QiCutAssetKind,
    pub asset_id: String,
    pub expected_revision: u64,
    pub operation_id: String,
    pub provenance: QiCutAssetProvenance,
    pub provider: String,
}

pub struct QiCutProviderMediaImportResult {
    pub asset: QiCutAsset,
    pub mutation: QiCutMutationResult,
    pub media_info: QiCutMediaInfo,
}

pub enum QiCutProviderMediaImportError {
    Media(String),
    Project(QiCutCoreError),
    Worker(String),
}

pub async fn qicut_import_provider_media(
    store: QiCutProjectStore,
    request: QiCutProviderMediaImportRequest,
) -> Result<QiCutProviderMediaImportResult, QiCutProviderMediaImportError> {
    let extension = qicut_provider_media_extension(&request.content_type, request.expected_kind)
        .ok_or_else(|| {
            QiCutProviderMediaImportError::Media(format!(
                "{} returned an unsupported content type {}",
                request.provider, request.content_type
            ))
        })?;
    let byte_limit = match request.expected_kind {
        QiCutAssetKind::Image => QICUT_PROVIDER_IMAGE_LIMIT,
        QiCutAssetKind::Video => QICUT_PROVIDER_VIDEO_LIMIT,
        QiCutAssetKind::Audio => QICUT_PROVIDER_AUDIO_LIMIT,
    };
    if request.bytes.is_empty() || request.bytes.len() > byte_limit {
        return Err(QiCutProviderMediaImportError::Media(format!(
            "{} media must contain 1 to {} bytes",
            request.provider, byte_limit
        )));
    }
    let mut temporary = tempfile::Builder::new()
        .prefix("QiCut-Provider-")
        .suffix(extension)
        .tempfile()
        .map_err(|error| QiCutProviderMediaImportError::Worker(error.to_string()))?;
    temporary
        .write_all(&request.bytes)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| QiCutProviderMediaImportError::Worker(error.to_string()))?;
    let analysis =
        qicut_analyze_media_import(&QiCutMediaProbe::from_environment(), temporary.path())
            .await
            .map_err(|error| {
                QiCutProviderMediaImportError::Media(format!(
                    "{} media could not be probed: {error}",
                    request.provider
                ))
            })?;
    if analysis.kind != request.expected_kind {
        return Err(QiCutProviderMediaImportError::Media(format!(
            "{} returned {:?}, not {:?} media",
            request.provider, analysis.kind, request.expected_kind
        )));
    }
    if analysis.kind == QiCutAssetKind::Image {
        let dimensions = analysis
            .media_info
            .video_streams
            .first()
            .and_then(|stream| stream.width.zip(stream.height));
        let Some((width, height)) = dimensions else {
            return Err(QiCutProviderMediaImportError::Media(format!(
                "{} image has no readable pixel dimensions",
                request.provider
            )));
        };
        if width > 16_384 || height > 16_384 || u64::from(width) * u64::from(height) > 100_000_000 {
            return Err(QiCutProviderMediaImportError::Media(format!(
                "{} image exceeds QiCut's 16,384-pixel edge and 100-megapixel limits",
                request.provider
            )));
        }
    }
    let media_dimensions = analysis
        .media_info
        .video_streams
        .first()
        .and_then(|stream| {
            stream
                .width
                .zip(stream.height)
                .map(|(width, height)| qicut_project::QiCutAssetDimensions { width, height })
        });
    let media_probe = Some((&analysis.media_info).into());
    let media_info = analysis.media_info;
    let import_result = tokio::task::spawn_blocking(move || {
        store.import_media_file_with_provenance(
            temporary.path(),
            QiCutMediaImportRequest {
                media_dimensions,
                media_probe,
                asset_id: request.asset_id,
                kind: analysis.kind,
                duration_us: analysis.duration_us,
                expected_revision: request.expected_revision,
                operation_id: request.operation_id,
                provenance: Some(request.provenance),
            },
        )
    })
    .await
    .map_err(|error| QiCutProviderMediaImportError::Worker(error.to_string()))?
    .map_err(QiCutProviderMediaImportError::Project)?;
    Ok(QiCutProviderMediaImportResult {
        asset: import_result.0,
        mutation: import_result.1,
        media_info,
    })
}

fn qicut_provider_media_extension(
    content_type: &str,
    expected_kind: QiCutAssetKind,
) -> Option<&'static str> {
    let content_type = content_type
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    match (expected_kind, content_type.as_str()) {
        (QiCutAssetKind::Image, "image/jpeg") => Some(".jpg"),
        (QiCutAssetKind::Image, "image/png") => Some(".png"),
        (QiCutAssetKind::Image, "image/webp") => Some(".webp"),
        (QiCutAssetKind::Image, "image/gif") => Some(".gif"),
        (QiCutAssetKind::Image, "image/svg+xml") => Some(".svg"),
        (QiCutAssetKind::Video, "video/mp4") => Some(".mp4"),
        (QiCutAssetKind::Video, "video/webm") => Some(".webm"),
        (QiCutAssetKind::Video, "video/quicktime") => Some(".mov"),
        (QiCutAssetKind::Audio, "audio/wav" | "audio/wave" | "audio/x-wav") => Some(".wav"),
        (QiCutAssetKind::Audio, "audio/mpeg" | "audio/mp3") => Some(".mp3"),
        (QiCutAssetKind::Audio, "audio/mp4") => Some(".m4a"),
        (QiCutAssetKind::Audio, "audio/aac" | "audio/x-aac") => Some(".aac"),
        (QiCutAssetKind::Audio, "audio/ogg" | "audio/opus") => Some(".ogg"),
        (QiCutAssetKind::Audio, "audio/flac" | "audio/x-flac") => Some(".flac"),
        (QiCutAssetKind::Audio, "audio/webm") => Some(".webm"),
        _ => None,
    }
}

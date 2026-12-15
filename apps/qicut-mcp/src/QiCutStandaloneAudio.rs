//! Fixed-origin synchronous providers and provenance-aware import for standalone audio generation.

use std::{
    io::Write,
    time::{SystemTime, UNIX_EPOCH},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use qicut_core::{QiCutMediaImportRequest, QiCutProjectStore};
use qicut_media::{QiCutMediaProbe, qicut_analyze_media_import};
use qicut_project::{QiCutAsset, QiCutAssetGeneration, QiCutAssetKind, QiCutAssetProvenance};
use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{qicut_canvas_audio_generation, qicut_standalone_audio_jobs};

use qicut_standalone_audio_jobs::{QiCutStandaloneAudioJob, QiCutStandaloneAudioJobs};

use super::qicut_canvas_audio_generation::{
    QICUT_DOUBAO_ORIGIN, QICUT_ELEVENLABS_ORIGIN, QiCutCanvasAudioPlan,
};

const QICUT_STANDALONE_AUDIO_LIMIT: usize = 64 << 20;
const QICUT_STANDALONE_AUDIO_JSON_LIMIT: usize = 90 << 20;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum QiCutStandaloneAudioKind {
    Music,
    SoundEffect,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub(super) struct QiCutAudioGenerateInput {
    /// Project ID returned by project.inspect.
    pub(super) project_id: String,
    pub(super) expected_revision: u64,
    /// Stable request key; a reserved operation is never submitted a second time.
    #[schemars(length(min = 1, max = 128))]
    pub(super) operation_id: String,
    /// Explicit approval before a new billable provider request.
    pub(super) cost_approved_by_user: bool,
    /// Generate either music or a sound effect.
    pub(super) kind: QiCutStandaloneAudioKind,
    /// Stable ID for the generated audio asset.
    #[schemars(length(min = 1, max = 96))]
    pub(super) asset_id: String,
    /// Stable service ID configured for the selected fixed-origin provider.
    #[schemars(length(min = 1, max = 64))]
    pub(super) service_id: String,
    /// Provider adapter; accepts `elevenlabs`, `doubao`, or `fal`, and can be inferred from model.
    #[schemars(length(min = 1, max = 32))]
    pub(super) provider: Option<String>,
    /// Optional provider model; defaults to the selected provider's model for this media kind.
    #[schemars(length(min = 1, max = 128))]
    pub(super) model: Option<String>,
    /// Text direction for one audio output.
    #[schemars(length(min = 1, max = 4096))]
    pub(super) prompt: String,
    /// Optional requested duration in seconds; provider-specific limits and rounding apply.
    pub(super) duration_seconds: Option<f64>,
}

pub(super) async fn qicut_generate_standalone_audio_request(
    store: QiCutProjectStore,
    jobs: QiCutStandaloneAudioJobs,
    authorized_project_id: &str,
    input: QiCutAudioGenerateInput,
) -> Result<Value, (String, String)> {
    let QiCutAudioGenerateInput {
        project_id,
        expected_revision,
        operation_id,
        cost_approved_by_user,
        kind,
        asset_id,
        service_id,
        provider,
        model,
        prompt,
        duration_seconds,
    } = input;
    if project_id != authorized_project_id {
        return Err((
            "PROJECT_ACCESS_ERROR".to_owned(),
            "project_id does not match the project authorized for this MCP process".to_owned(),
        ));
    }
    let (media_kind, kind_name) = match kind {
        QiCutStandaloneAudioKind::Music => (qicut_project::QiCutCanvasMediaKind::Music, "music"),
        QiCutStandaloneAudioKind::SoundEffect => (
            qicut_project::QiCutCanvasMediaKind::SoundEffect,
            "sound_effect",
        ),
    };
    let request_id = qicut_standalone_audio_request_id(&project_id, &operation_id);
    let plan = qicut_canvas_audio_generation::qicut_prepare_standalone_audio_plan(
        media_kind,
        prompt,
        service_id,
        provider,
        model,
        duration_seconds,
        request_id,
    )
    .map_err(|error| (error.code.to_owned(), error.message))?;
    if plan.provider == qicut_canvas_audio_generation::QiCutCanvasAudioProvider::Fal {
        return Err((
            "UNSUPPORTED_AUDIO_PROVIDER".to_owned(),
            "audio.generate supports standalone ElevenLabs and Doubao requests; use canvas.generate_audio for Fal".to_owned(),
        ));
    }
    let fingerprint_bytes = serde_json::to_vec(&plan.expected_generation).map_err(|error| {
        (
            "INVALID_AUDIO_GENERATION_REQUEST".to_owned(),
            error.to_string(),
        )
    })?;
    let request_fingerprint = format!("{:x}", Sha256::digest(&fingerprint_bytes));
    let project = store
        .snapshot()
        .map_err(|error| ("PROJECT_ACCESS_ERROR".to_owned(), error.to_string()))?;
    if project.project_id != project_id {
        return Err((
            "PROJECT_ACCESS_ERROR".to_owned(),
            "project identity changed while preparing the audio request".to_owned(),
        ));
    }
    let existing_job = jobs
        .get(&project_id, &operation_id)
        .map_err(|code| (code.to_owned(), code.to_owned()))?;
    if let Some(job) = &existing_job
        && (job.request_fingerprint != request_fingerprint
            || job.media_kind != kind_name
            || job.provider != plan.provider.id()
            || job.service_id != plan.service_id
            || job.model != plan.model
            || job.asset_id != asset_id)
    {
        return Err((
            "OPERATION_CONFLICT".to_owned(),
            "operation_id is already reserved for different audio generation parameters".to_owned(),
        ));
    }
    if let Some(asset) = project.assets.iter().find(|asset| asset.id == asset_id) {
        if !qicut_standalone_audio_asset_matches(asset, &plan.expected_generation) {
            return Err((
                "ASSET_ID_CONFLICT".to_owned(),
                format!("asset_id {asset_id} is already registered for different media"),
            ));
        }
        if existing_job
            .as_ref()
            .is_some_and(|job| job.status == "submitting")
        {
            jobs.complete(&project_id, &operation_id).map_err(|code| {
                (
                    code.to_owned(),
                    format!(
                        "audio asset was imported but its journal could not be completed: {code}"
                    ),
                )
            })?;
        }
        return Ok(json!({
            "project_id": project_id,
            "revision": project.revision,
            "operation_id": operation_id,
            "asset_id": asset_id,
            "asset": asset,
            "provider": plan.provider.id(),
            "service_id": plan.service_id,
            "model": plan.model,
            "media_kind": kind_name,
            "already_completed": true
        }));
    }
    if let Some(job) = &existing_job {
        return if job.status == "completed" {
            Err((
                "AUDIO_ASSET_MISSING".to_owned(),
                "QiCut recorded this operation as completed, but its project asset is missing; it will not be resubmitted".to_owned(),
            ))
        } else {
            Err((
                "AUDIO_SUBMISSION_INDETERMINATE".to_owned(),
                "QiCut reserved this synchronous operation but has no registered output. Check provider usage; QiCut will not submit it again. Use a new operation_id only after confirming the request was not accepted.".to_owned(),
            ))
        };
    }
    if project.revision != expected_revision {
        return Err((
            "REVISION_CONFLICT".to_owned(),
            format!(
                "expected project revision {expected_revision}, current revision is {}",
                project.revision
            ),
        ));
    }
    if !cost_approved_by_user {
        let provider_name = match plan.provider {
            qicut_canvas_audio_generation::QiCutCanvasAudioProvider::ElevenLabs => "ElevenLabs",
            qicut_canvas_audio_generation::QiCutCanvasAudioProvider::Doubao => "Doubao",
            qicut_canvas_audio_generation::QiCutCanvasAudioProvider::Fal => "Fal",
        };
        return Err((
            "COST_APPROVAL_REQUIRED".to_owned(),
            format!(
                "A new {provider_name} {kind_name} request may incur provider charges (model {}); QiCut cannot query a live price estimate. Ask the user to approve this exact provider/model/request, then call again with cost_approved_by_user=true.",
                plan.model
            ),
        ));
    }
    let now = qicut_standalone_audio_now_ms();
    let reservation = QiCutStandaloneAudioJob {
        operation_id: operation_id.clone(),
        request_fingerprint,
        media_kind: kind_name.to_owned(),
        provider: plan.provider.id().to_owned(),
        service_id: plan.service_id.clone(),
        model: plan.model.clone(),
        asset_id: asset_id.clone(),
        status: "submitting".to_owned(),
        created_at_unix_ms: now,
        updated_at_unix_ms: now,
    };
    match jobs.reserve(&project_id, reservation) {
        Ok(None) => {}
        Ok(Some(_)) => {
            return Err((
                "AUDIO_SUBMISSION_INDETERMINATE".to_owned(),
                "another call already reserved this operation; QiCut will not submit it again"
                    .to_owned(),
            ));
        }
        Err(code) => {
            return Err((
                code.to_owned(),
                format!("audio operation could not be reserved: {code}"),
            ));
        }
    }
    let generated =
        qicut_generate_standalone_audio(store, &project_id, &operation_id, &asset_id, &plan)
            .await?;
    jobs.complete(&project_id, &operation_id).map_err(|code| {
        (
            code.to_owned(),
            format!("QiCut imported the generated audio, but could not persist completion: {code}; call again with the same operation_id to recover the asset"),
        )
    })?;
    Ok(json!({
        "project_id": project_id,
        "revision": generated.revision,
        "operation_id": operation_id,
        "asset_id": generated.asset.id,
        "asset": generated.asset,
        "provider": plan.provider.id(),
        "service_id": plan.service_id,
        "model": plan.model,
        "media_kind": kind_name,
        "already_completed": false
    }))
}

pub(super) fn qicut_audio_generate_selects_fal(input: &QiCutAudioGenerateInput) -> bool {
    input
        .provider
        .as_deref()
        .is_some_and(|provider| provider.trim().eq_ignore_ascii_case("fal"))
        || (input.provider.is_none()
            && input
                .model
                .as_deref()
                .is_some_and(|model| model.trim().starts_with("fal-ai/")))
}

pub(super) fn qicut_standalone_audio_request_id(project_id: &str, operation_id: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(project_id.as_bytes());
    digest.update([0]);
    digest.update(operation_id.as_bytes());
    let digest = digest.finalize();
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x50;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

fn qicut_standalone_audio_now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
}

pub(super) struct QiCutStandaloneAudioOutput {
    pub(super) asset: QiCutAsset,
    pub(super) revision: u64,
}

pub(super) async fn qicut_generate_standalone_audio(
    store: QiCutProjectStore,
    project_id: &str,
    operation_id: &str,
    asset_id: &str,
    plan: &QiCutCanvasAudioPlan,
) -> Result<QiCutStandaloneAudioOutput, (String, String)> {
    let body = serde_json::to_vec(&plan.body).map_err(|error| {
        (
            "INVALID_AUDIO_GENERATION_REQUEST".to_owned(),
            error.to_string(),
        )
    })?;
    let headers = if plan.provider.id() == "doubao" {
        vec![
            ("X-Api-Key".to_owned(), "{key}".to_owned()),
            (
                "X-Api-Request-Id".to_owned(),
                plan.request_id.clone().unwrap_or_default(),
            ),
        ]
    } else {
        vec![("xi-api-key".to_owned(), "{key}".to_owned())]
    };
    let service_id = plan.service_id.clone();
    let path = plan.path.clone();
    let origin = match plan.provider.id() {
        "elevenlabs" => QICUT_ELEVENLABS_ORIGIN,
        "doubao" => QICUT_DOUBAO_ORIGIN,
        _ => {
            return Err((
                "UNSUPPORTED_AUDIO_PROVIDER".to_owned(),
            "the synchronous standalone audio worker accepts ElevenLabs and Doubao; Fal uses the durable queue adapter".to_owned(),
            ));
        }
    };
    let response = tokio::task::spawn_blocking(move || {
        let services = QiCutServiceStore::for_current_user().map_err(|error| error.to_string())?;
        services
            .call_fixed_origin(
                &service_id,
                origin,
                QiCutServiceRequest {
                    method: "POST",
                    path: &path,
                    headers: &headers,
                    content_type: Some("application/json"),
                    body: Some(&body),
                    response_completion: None,
                },
            )
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| {
        (
            "AUDIO_PROVIDER_FAILED".to_owned(),
            format!("provider worker failed after the operation was reserved: {error}"),
        )
    })?
    .map_err(|message| {
        (
            "AUDIO_PROVIDER_INDETERMINATE".to_owned(),
            format!("provider call may have been accepted and QiCut will not retry it: {message}"),
        )
    })?;

    if !(200..300).contains(&response.status) {
        let preview = String::from_utf8_lossy(&response.body)
            .chars()
            .take(1200)
            .collect::<String>();
        return Err((
            "AUDIO_PROVIDER_REJECTED".to_owned(),
            format!(
                "provider returned HTTP {}; operation {operation_id} remains reserved to prevent a duplicate charge; inspect provider usage before creating a new operation. Response: {preview}",
                response.status
            ),
        ));
    }
    let response = if plan.provider.id() == "doubao" {
        qicut_decode_doubao_audio_response(response.body)?
    } else {
        response.body
    };
    if response.len() < 16
        || response.len() > QICUT_STANDALONE_AUDIO_LIMIT
        || !qicut_is_mp3(&response)
    {
        return Err((
            "AUDIO_PROVIDER_RESPONSE_INVALID".to_owned(),
            format!(
                "provider response is not a valid MP3 within the {} MiB limit; operation {operation_id} remains reserved and will not be resubmitted",
                QICUT_STANDALONE_AUDIO_LIMIT >> 20
            ),
        ));
    }

    let mut temporary = tempfile::Builder::new()
        .prefix("QiCut-Generated-Audio-")
        .suffix(".mp3")
        .tempfile()
        .map_err(|error| ("AUDIO_IMPORT_FAILED".to_owned(), error.to_string()))?;
    temporary
        .write_all(&response)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| ("AUDIO_IMPORT_FAILED".to_owned(), error.to_string()))?;
    let analysis =
        qicut_analyze_media_import(&QiCutMediaProbe::from_environment(), temporary.path())
            .await
            .map_err(|error| ("AUDIO_IMPORT_FAILED".to_owned(), error.to_string()))?;
    if analysis.kind != QiCutAssetKind::Audio {
        return Err((
            "AUDIO_PROVIDER_KIND_MISMATCH".to_owned(),
            "provider output did not probe as audio; the operation remains reserved and will not be resubmitted".to_owned(),
        ));
    }

    let project = store
        .snapshot()
        .map_err(|error| ("PROJECT_ACCESS_ERROR".to_owned(), error.to_string()))?;
    if project.project_id != project_id {
        return Err((
            "PROJECT_ACCESS_ERROR".to_owned(),
            "project identity changed while generating audio".to_owned(),
        ));
    }
    if let Some(existing) = project.assets.iter().find(|asset| asset.id == asset_id) {
        if qicut_standalone_audio_asset_matches(existing, &plan.expected_generation) {
            return Ok(QiCutStandaloneAudioOutput {
                asset: existing.clone(),
                revision: project.revision,
            });
        }
        return Err((
            "ASSET_ID_CONFLICT".to_owned(),
            format!("asset_id {asset_id} is already registered for a different asset"),
        ));
    }

    let service_id = plan.service_id.clone();
    let provider_name = if plan.provider.id() == "doubao" {
        "Doubao"
    } else {
        "ElevenLabs"
    };
    let generation = plan.expected_generation.clone();
    let import_operation_id = qicut_standalone_audio_import_operation_id(project_id, operation_id);
    let media_probe = Some((&analysis.media_info).into());
    let import_store = store.clone();
    let asset_id = asset_id.to_owned();
    let import = tokio::task::spawn_blocking(move || {
        import_store.import_media_file_with_provenance(
            temporary.path(),
            QiCutMediaImportRequest {
                media_dimensions: None,
                media_probe,
                asset_id,
                kind: analysis.kind,
                duration_us: analysis.duration_us,
                expected_revision: project.revision,
                operation_id: import_operation_id,
                provenance: Some(QiCutAssetProvenance {
                    source: format!("qicut://service/{service_id}"),
                    license: None,
                    attribution: Some(format!("{provider_name} generated audio")),
                    generation: Some(generation),
                }),
            },
        )
    })
    .await
    .map_err(|error| ("AUDIO_IMPORT_FAILED".to_owned(), error.to_string()))?
    .map_err(|error| {
        (
            "AUDIO_IMPORT_FAILED".to_owned(),
            format!("{error}; provider request was not retried and operation {operation_id} remains reserved"),
        )
    })?;
    Ok(QiCutStandaloneAudioOutput {
        asset: import.0,
        revision: import.1.revision_after,
    })
}

pub(super) fn qicut_standalone_audio_asset_matches(
    asset: &QiCutAsset,
    expected_generation: &QiCutAssetGeneration,
) -> bool {
    asset.kind == QiCutAssetKind::Audio
        && asset
            .provenance
            .as_ref()
            .and_then(|provenance| provenance.generation.as_ref())
            == Some(expected_generation)
}

fn qicut_decode_doubao_audio_response(body: Vec<u8>) -> Result<Vec<u8>, (String, String)> {
    if body.len() > QICUT_STANDALONE_AUDIO_JSON_LIMIT {
        return Err((
            "AUDIO_PROVIDER_RESPONSE_INVALID".to_owned(),
            "Doubao base64 JSON response exceeds the 90 MiB processing limit".to_owned(),
        ));
    }
    let value: serde_json::Value = serde_json::from_slice(&body).map_err(|error| {
        (
            "AUDIO_PROVIDER_RESPONSE_INVALID".to_owned(),
            format!("Doubao response is not valid JSON: {error}"),
        )
    })?;
    if value
        .get("code")
        .and_then(serde_json::Value::as_i64)
        .is_some_and(|code| code != 0 && code != 20_000_000)
    {
        let message = value
            .get("message")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("provider reported a rejected request");
        return Err((
            "AUDIO_PROVIDER_REJECTED".to_owned(),
            format!("Doubao rejected the request: {message}"),
        ));
    }
    let encoded = value
        .pointer("/audio")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| {
            (
                "AUDIO_PROVIDER_RESPONSE_INVALID".to_owned(),
                "Doubao response contains no base64 audio at /audio".to_owned(),
            )
        })?;
    let maximum_encoded = QICUT_STANDALONE_AUDIO_LIMIT.div_ceil(3) * 4;
    if encoded.len() > maximum_encoded {
        return Err((
            "AUDIO_PROVIDER_RESPONSE_INVALID".to_owned(),
            "Doubao audio exceeds the 64 MiB decoded audio limit".to_owned(),
        ));
    }
    STANDARD.decode(encoded).map_err(|error| {
        (
            "AUDIO_PROVIDER_RESPONSE_INVALID".to_owned(),
            format!("Doubao audio base64 is invalid: {error}"),
        )
    })
}

fn qicut_is_mp3(bytes: &[u8]) -> bool {
    bytes.starts_with(b"ID3") || (bytes.len() >= 2 && bytes[0] == 0xff && bytes[1] & 0xe0 == 0xe0)
}

fn qicut_standalone_audio_import_operation_id(project_id: &str, operation_id: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(project_id.as_bytes());
    digest.update([0]);
    digest.update(operation_id.as_bytes());
    format!("audio-generation-{:x}", digest.finalize())
}

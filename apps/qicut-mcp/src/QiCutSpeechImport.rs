//! Shared bounded WAV import and provenance for fixed-provider speech workflows.

use std::collections::BTreeMap;

use qicut_core::QiCutProjectStore;
use qicut_project::{QiCutAssetGeneration, QiCutAssetKind, QiCutAssetProvenance};
use serde_json::{Value, json};

pub(super) struct QiCutSpeechAudioImportInput {
    pub(super) project_id: String,
    pub(super) base_revision: u64,
    pub(super) service_id: String,
    pub(super) provider_id: String,
    pub(super) provider_name: String,
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) prompt: String,
    pub(super) bytes: Vec<u8>,
    pub(super) request_id: String,
    pub(super) word_timings: Vec<super::qicut_speech_stream_adapters::QiCutSpeechWordTiming>,
    pub(super) asset_id: Option<String>,
}

pub(super) async fn qicut_import_speech_audio(
    store: QiCutProjectStore,
    input: QiCutSpeechAudioImportInput,
) -> Result<Value, String> {
    let project = store.snapshot().map_err(|error| {
        format!(
            "{} generated audio, but QiCut could not read the project before import: {error}; request_id={}",
            input.provider_name, input.request_id
        )
    })?;
    let asset_id = input
        .asset_id
        .unwrap_or_else(|| format!("speech_{}", input.request_id.replace('-', "")));
    if project.assets.iter().any(|asset| asset.id == asset_id) {
        return Err(format!(
            "{} generated audio, but asset ID {asset_id} is already registered; request_id={}",
            input.provider_name, input.request_id
        ));
    }
    let mut parameters = BTreeMap::from([
        ("provider_adapter".to_owned(), input.provider_id.clone()),
        ("service_id".to_owned(), input.service_id),
        ("voice".to_owned(), input.voice.clone()),
        ("response_format".to_owned(), "wav".to_owned()),
        ("request_id".to_owned(), input.request_id.clone()),
        (
            "word_timing_count".to_owned(),
            input.word_timings.len().to_string(),
        ),
        (
            "dialogue_turn_count".to_owned(),
            input
                .word_timings
                .iter()
                .filter(|timing| timing.speaker.is_some())
                .count()
                .to_string(),
        ),
    ]);
    parameters.insert("output_channels".to_owned(), "mono".to_owned());
    let imported =
        super::qicut_provider_media_import::qicut_import_provider_media(
            store,
            super::qicut_provider_media_import::QiCutProviderMediaImportRequest {
                bytes: input.bytes,
                content_type: "audio/wav".to_owned(),
                expected_kind: QiCutAssetKind::Audio,
                asset_id,
                expected_revision: project.revision,
                operation_id: format!("{}-{}", input.provider_id, input.request_id),
                provenance: QiCutAssetProvenance {
                    source: format!("{}://speech/tts", input.provider_id),
                    license: None,
                    attribution: Some(format!(
                        "Generated through the user's {} account",
                        input.provider_name
                    )),
                    generation: Some(QiCutAssetGeneration {
                        provider: input.provider_name.clone(),
                        model: Some(input.model.clone()),
                        prompt: Some(input.prompt),
                        parameters,
                    }),
                },
                provider: input.provider_name.clone(),
            },
        )
        .await
        .map_err(|error| {
            let detail = match error {
                super::qicut_provider_media_import::QiCutProviderMediaImportError::Media(
                    message,
                )
                | super::qicut_provider_media_import::QiCutProviderMediaImportError::Worker(
                    message,
                ) => message,
                super::qicut_provider_media_import::QiCutProviderMediaImportError::Project(
                    error,
                ) => {
                    format!("{}: {error}", error.code())
                }
            };
            format!(
                "{} generated audio, but QiCut could not import it: {detail}; request_id={}",
                input.provider_name, input.request_id
            )
        })?;
    Ok(json!({
        "project_id": input.project_id,
        "provider": input.provider_id,
        "model": input.model,
        "voice": input.voice,
        "format": "wav",
        "asset": imported.asset,
        "mutation": imported.mutation,
        "media_info": imported.media_info,
        "word_timings": input.word_timings,
        "request_id": input.request_id,
        "project_revision_rebased": project.revision != input.base_revision,
        "automatic_provider_retries": false
    }))
}

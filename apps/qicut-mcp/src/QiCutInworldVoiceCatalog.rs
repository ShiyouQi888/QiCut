use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};

const QICUT_INWORLD_VOICE_ORIGIN: &str = "https://api.inworld.ai";
const QICUT_INWORLD_VOICE_RESPONSE_LIMIT: u64 = 16 << 20;
const QICUT_INWORLD_PAGE_SIZE: usize = 1000;

#[allow(clippy::too_many_arguments)]
pub(super) fn qicut_inworld_live_voice_catalog(
    services: &QiCutServiceStore,
    service_id: &str,
    model: Option<&str>,
    language: Option<&str>,
    gender: Option<&str>,
    tag: Option<&str>,
    search: Option<&str>,
    offset: usize,
    limit: usize,
) -> Result<Value, String> {
    if model.is_some_and(|model| !matches!(model, "inworld-tts-2" | "inworld-tts-2-flash")) {
        return Err(
            "Inworld voice discovery supports inworld-tts-2 and inworld-tts-2-flash".to_owned(),
        );
    }
    if offset > QICUT_INWORLD_PAGE_SIZE {
        return Err("live Inworld voice discovery supports offsets from 0 to 1000".to_owned());
    }
    if limit == 0 || limit > 100 {
        return Err("live Inworld voice discovery supports page sizes from 1 to 100".to_owned());
    }

    let response = qicut_inworld_fetch_voices(services, service_id)?;
    let raw_voices = response
        .get("voices")
        .and_then(Value::as_array)
        .ok_or_else(|| "Inworld voice response must contain a voices array".to_owned())?;
    let mut voices = raw_voices
        .iter()
        .filter_map(qicut_inworld_voice_record)
        .filter(|voice| {
            language.is_none_or(|language| {
                voice
                    .get("language")
                    .and_then(Value::as_str)
                    .is_none_or(|voice_language| {
                        voice_language
                            .to_lowercase()
                            .starts_with(&language.to_lowercase())
                    })
            })
        })
        .filter(|voice| {
            gender.is_none_or(|gender| {
                let voice_gender = voice.get("gender").and_then(Value::as_str);
                if gender.eq_ignore_ascii_case("n") {
                    voice_gender.is_none()
                } else {
                    voice_gender
                        .is_some_and(|voice_gender| voice_gender.eq_ignore_ascii_case(gender))
                }
            })
        })
        .filter(|voice| {
            tag.is_none_or(|tag| {
                voice
                    .get("tags")
                    .and_then(Value::as_array)
                    .is_some_and(|tags| {
                        tags.iter()
                            .filter_map(Value::as_str)
                            .any(|voice_tag| voice_tag.eq_ignore_ascii_case(tag))
                    })
            })
        })
        .collect::<Vec<_>>();

    let search_query = search
        .map(str::trim)
        .filter(|search| !search.is_empty())
        .map(str::to_lowercase);
    let mut search_fallback = false;
    if let Some(search) = search_query.as_deref() {
        let words = search.split_whitespace().collect::<Vec<_>>();
        let matched = voices
            .iter()
            .filter(|voice| qicut_inworld_voice_matches(voice, &words))
            .cloned()
            .collect::<Vec<_>>();
        if matched.is_empty() {
            search_fallback = true;
        } else {
            voices = matched;
        }
    }

    let total = voices.len();
    let voices = voices
        .into_iter()
        .skip(offset.min(QICUT_INWORLD_PAGE_SIZE))
        .take(limit)
        .collect::<Vec<_>>();
    let notes = if search_fallback {
        vec![format!(
            "No Inworld voice matched {}; returning other voices matching the remaining filters.",
            search.unwrap_or_default()
        )]
    } else {
        Vec::new()
    };

    Ok(json!({
        "provider": "inworld",
        "provider_name": "Inworld",
        "service_id": service_id,
        "models": [
            {"id": "inworld-tts-2", "name": "TTS-2"},
            {"id": "inworld-tts-2-flash", "name": "TTS-2 Flash"}
        ],
        "voices": voices,
        "total": total,
        "provider_total": response.get("totalSize").and_then(Value::as_u64),
        "offset": offset,
        "limit": limit,
        "provider_page_size": QICUT_INWORLD_PAGE_SIZE,
        "catalog_snapshot_only": false,
        "live_provider_query": true,
        "notes": notes,
        "synthesis_guidance": "Use a returned voice ID with audio.synthesize provider=inworld, a supported TTS-2 model, and the same configured Inworld service."
    }))
}

fn qicut_inworld_fetch_voices(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<Value, String> {
    let headers = [("authorization".to_owned(), "Basic {key}".to_owned())];
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_INWORLD_VOICE_ORIGIN,
            QiCutServiceRequest {
                method: "GET",
                path: "/voices/v1/voices?pageSize=1000",
                headers: &headers,
                content_type: None,
                body: None,
                response_completion: None,
            },
            QICUT_INWORLD_VOICE_RESPONSE_LIMIT,
        )
        .map_err(|error| format!("Inworld voice discovery failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Inworld voice discovery returned HTTP {}",
            response.status
        ));
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| format!("Inworld returned an invalid voice catalog: {error}"))
}

fn qicut_inworld_voice_record(value: &Value) -> Option<Value> {
    let id = qicut_inworld_text(value.get("voiceId"), 256)?;
    let name = qicut_inworld_text(value.get("displayName"), 256).unwrap_or_else(|| id.clone());
    let language = qicut_inworld_text(value.get("languageCode"), 64);
    let gender = qicut_inworld_text(value.get("gender"), 64)
        .map(|gender| gender.to_ascii_lowercase())
        .and_then(|gender| match gender.as_str() {
            "male" => Some("m"),
            "female" => Some("f"),
            _ => None,
        });
    let description = qicut_inworld_text(value.get("description"), 1024);
    let tags = value
        .get("tags")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|tag| qicut_inworld_text(Some(tag), 128))
        .take(64)
        .collect::<Vec<_>>();
    Some(json!({
        "provider": "inworld",
        "id": id,
        "name": name,
        "description": description,
        "gender": gender,
        "language": language,
        "tags": tags,
        "featured": null
    }))
}

fn qicut_inworld_text(value: Option<&Value>, maximum: usize) -> Option<String> {
    let text = value?.as_str()?.trim();
    if text.is_empty() || text.chars().count() > maximum || text.chars().any(char::is_control) {
        return None;
    }
    Some(text.to_owned())
}

fn qicut_inworld_voice_matches(voice: &Value, words: &[&str]) -> bool {
    let searchable = ["name", "description"]
        .into_iter()
        .filter_map(|field| voice.get(field).and_then(Value::as_str))
        .chain(
            voice
                .get("tags")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str),
        )
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    words.iter().all(|word| searchable.contains(word))
}

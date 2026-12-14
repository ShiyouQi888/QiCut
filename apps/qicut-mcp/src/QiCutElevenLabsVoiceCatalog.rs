use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};

const QICUT_ELEVENLABS_VOICE_ORIGIN: &str = "https://api.elevenlabs.io";
const QICUT_ELEVENLABS_VOICE_RESPONSE_LIMIT: u64 = 16 << 20;
const QICUT_ELEVENLABS_PAGE_SIZE: usize = 100;

#[allow(clippy::too_many_arguments)]
pub(super) fn qicut_elevenlabs_live_voice_catalog(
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
    if offset > QICUT_ELEVENLABS_PAGE_SIZE {
        return Err(
            "live ElevenLabs voice discovery supports offset values from 0 to 100".to_owned(),
        );
    }
    if limit == 0 || limit > QICUT_ELEVENLABS_PAGE_SIZE {
        return Err("live ElevenLabs voice discovery supports page sizes from 1 to 100".to_owned());
    }
    if model.is_some_and(|model| !matches!(model, "eleven_v4" | "eleven_v4_turbo")) {
        return Err("ElevenLabs voice discovery supports eleven_v4 and eleven_v4_turbo".to_owned());
    }

    let search_query = search
        .map(str::split_whitespace)
        .map(|words| words.take(30).collect::<Vec<_>>().join(" "))
        .filter(|search| !search.is_empty());
    let search = search_query.as_deref();
    let (response, search_fallback) = qicut_elevenlabs_fetch_voices(services, service_id, search)?;
    let raw_voices = response
        .get("voices")
        .and_then(Value::as_array)
        .ok_or_else(|| "ElevenLabs voice response must contain a voices array".to_owned())?;
    let voices = raw_voices
        .iter()
        .filter_map(qicut_elevenlabs_voice_record)
        .filter(|voice| {
            language.is_none_or(|language| {
                voice
                    .get("languages")
                    .and_then(Value::as_array)
                    .is_some_and(|languages| {
                        languages.is_empty()
                            || languages
                                .iter()
                                .filter_map(Value::as_str)
                                .any(|voice_language| {
                                    voice_language
                                        .to_lowercase()
                                        .starts_with(&language.to_lowercase())
                                })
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

    let total = voices.len();
    let voices = voices
        .into_iter()
        .skip(offset.min(QICUT_ELEVENLABS_PAGE_SIZE))
        .take(limit)
        .collect::<Vec<_>>();
    let provider_total = response.get("total_count").and_then(Value::as_u64);
    let notes = if search_fallback {
        vec![format!(
            "No ElevenLabs voice matched {}; returning other voices from the first bounded account page.",
            search.unwrap_or_default()
        )]
    } else {
        Vec::new()
    };
    Ok(json!({
        "provider": "elevenlabs",
        "provider_name": "ElevenLabs",
        "service_id": service_id,
        "models": [
            {"id": "eleven_v4", "name": "Eleven v4"},
            {"id": "eleven_v4_turbo", "name": "Eleven v4 Turbo"}
        ],
        "voices": voices,
        "total": total,
        "provider_total": provider_total,
        "offset": offset,
        "limit": limit,
        "provider_page_size": QICUT_ELEVENLABS_PAGE_SIZE,
        "catalog_snapshot_only": false,
        "live_provider_query": true,
        "notes": notes,
        "synthesis_guidance": "Use a returned voice ID with audio.synthesize provider=elevenlabs, a supported TTS model, and the same configured ElevenLabs service."
    }))
}

fn qicut_elevenlabs_fetch_voices(
    services: &QiCutServiceStore,
    service_id: &str,
    search: Option<&str>,
) -> Result<(Value, bool), String> {
    let first = qicut_elevenlabs_fetch_voice_page(services, service_id, search)?;
    let has_voices = first
        .get("voices")
        .and_then(Value::as_array)
        .is_some_and(|voices| !voices.is_empty());
    if search.is_some() && !has_voices {
        return qicut_elevenlabs_fetch_voice_page(services, service_id, None)
            .map(|response| (response, true));
    }
    Ok((first, false))
}

fn qicut_elevenlabs_fetch_voice_page(
    services: &QiCutServiceStore,
    service_id: &str,
    search: Option<&str>,
) -> Result<Value, String> {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.append_pair("page_size", "100");
    if let Some(search) = search {
        query.append_pair("search", search);
    }
    let path = format!("/v2/voices?{}", query.finish());
    let headers = [("xi-api-key".to_owned(), "{key}".to_owned())];
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_ELEVENLABS_VOICE_ORIGIN,
            QiCutServiceRequest {
                method: "GET",
                path: &path,
                headers: &headers,
                content_type: None,
                body: None,
                response_completion: None,
            },
            QICUT_ELEVENLABS_VOICE_RESPONSE_LIMIT,
        )
        .map_err(|error| format!("ElevenLabs voice discovery failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "ElevenLabs voice discovery returned HTTP {}",
            response.status
        ));
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| format!("ElevenLabs returned an invalid voice catalog: {error}"))
}

fn qicut_elevenlabs_voice_record(value: &Value) -> Option<Value> {
    let id = qicut_elevenlabs_text(value.get("voice_id"), 256)?;
    let name = qicut_elevenlabs_text(value.get("name"), 256).unwrap_or_else(|| id.clone());
    let labels = value.get("labels").and_then(Value::as_object);
    let label_text = |key: &str| {
        labels
            .and_then(|labels| labels.get(key))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty() && text.chars().count() <= 128)
    };
    let mut languages = value
        .get("verified_languages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|language| qicut_elevenlabs_text(language.get("language"), 64))
        .collect::<Vec<_>>();
    if let Some(language) = label_text("language") {
        languages.push(language.to_owned());
    }
    languages.sort_by_key(|language| language.to_lowercase());
    languages.dedup_by(|left, right| left.eq_ignore_ascii_case(right));
    let gender = label_text("gender")
        .map(str::to_ascii_lowercase)
        .and_then(|gender| match gender.as_str() {
            "male" => Some("m"),
            "female" => Some("f"),
            _ => None,
        });
    let tags = ["accent", "age", "use_case"]
        .into_iter()
        .filter_map(|key| label_text(key).map(str::to_owned))
        .collect::<Vec<_>>();
    let label_description = ["description", "accent", "age", "use_case"]
        .into_iter()
        .filter_map(label_text)
        .collect::<Vec<_>>()
        .join(", ");
    let description = qicut_elevenlabs_text(value.get("description"), 1024)
        .or_else(|| (!label_description.is_empty()).then_some(label_description));
    Some(json!({
        "provider": "elevenlabs",
        "id": id,
        "name": name,
        "description": description,
        "gender": gender,
        "language": (!languages.is_empty()).then(|| languages.join(", ")),
        "languages": languages,
        "accent": label_text("accent"),
        "tags": tags,
        "featured": null
    }))
}

fn qicut_elevenlabs_text(value: Option<&Value>, maximum: usize) -> Option<String> {
    let text = value?.as_str()?.trim();
    if text.is_empty() || text.chars().count() > maximum || text.chars().any(char::is_control) {
        return None;
    }
    Some(text.to_owned())
}

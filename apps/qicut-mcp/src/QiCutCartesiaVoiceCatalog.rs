use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};

const QICUT_CARTESIA_VOICE_ORIGIN: &str = "https://api.cartesia.ai";
const QICUT_CARTESIA_VOICE_VERSION: &str = "2026-08-14";
const QICUT_CARTESIA_VOICE_RESPONSE_LIMIT: u64 = 16 << 20;
const QICUT_CARTESIA_PAGE_SIZE: usize = 100;

#[allow(clippy::too_many_arguments)]
pub(super) fn qicut_cartesia_live_voice_catalog(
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
    if model.is_some_and(|model| model != "sonic-3.6") {
        return Err("Cartesia voice discovery supports only the sonic-3.6 model".to_owned());
    }
    if tag.is_some() {
        return Err(
            "Cartesia live voice discovery does not expose searchable voice tags".to_owned(),
        );
    }
    if offset > QICUT_CARTESIA_PAGE_SIZE {
        return Err("live Cartesia voice discovery supports offsets from 0 to 100".to_owned());
    }
    if limit == 0 || limit > QICUT_CARTESIA_PAGE_SIZE {
        return Err("live Cartesia voice discovery supports page sizes from 1 to 100".to_owned());
    }

    let search_query = search.map(str::trim).filter(|search| !search.is_empty());
    let (response, search_fallback) =
        qicut_cartesia_fetch_voices(services, service_id, search_query, language, gender)?;
    let raw_voices = response
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| "Cartesia voice response must contain a data array".to_owned())?;
    let voices = raw_voices
        .iter()
        .filter_map(qicut_cartesia_voice_record)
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
        .collect::<Vec<_>>();
    let total = voices.len();
    let voices = voices
        .into_iter()
        .skip(offset.min(QICUT_CARTESIA_PAGE_SIZE))
        .take(limit)
        .collect::<Vec<_>>();
    let notes = if search_fallback {
        vec![format!(
            "No Cartesia voice matched {}; returning other voices matching the remaining filters.",
            search_query.unwrap_or_default()
        )]
    } else {
        Vec::new()
    };

    Ok(json!({
        "provider": "cartesia",
        "provider_name": "Cartesia",
        "service_id": service_id,
        "models": [{"id": "sonic-3.6", "name": "Sonic 3.6"}],
        "voices": voices,
        "total": total,
        "provider_total": response.get("total_count").and_then(Value::as_u64),
        "offset": offset,
        "limit": limit,
        "provider_page_size": QICUT_CARTESIA_PAGE_SIZE,
        "catalog_snapshot_only": false,
        "live_provider_query": true,
        "notes": notes,
        "synthesis_guidance": "Use a returned voice ID with audio.synthesize provider=cartesia, model=sonic-3.6, and the same configured Cartesia service."
    }))
}

fn qicut_cartesia_fetch_voices(
    services: &QiCutServiceStore,
    service_id: &str,
    search: Option<&str>,
    language: Option<&str>,
    gender: Option<&str>,
) -> Result<(Value, bool), String> {
    let first = qicut_cartesia_fetch_voice_page(services, service_id, search, language, gender)?;
    let has_voices = first
        .get("data")
        .and_then(Value::as_array)
        .is_some_and(|voices| !voices.is_empty());
    if search.is_some() && !has_voices {
        return qicut_cartesia_fetch_voice_page(services, service_id, None, language, gender)
            .map(|response| (response, true));
    }
    Ok((first, false))
}

fn qicut_cartesia_fetch_voice_page(
    services: &QiCutServiceStore,
    service_id: &str,
    search: Option<&str>,
    language: Option<&str>,
    gender: Option<&str>,
) -> Result<Value, String> {
    let mut query = url::form_urlencoded::Serializer::new(String::new());
    query.append_pair("limit", "100");
    if let Some(search) = search {
        query.append_pair("q", search);
    }
    if let Some(language) = language {
        query.append_pair("language", language);
    }
    match gender.map(str::to_ascii_lowercase).as_deref() {
        Some("m") => {
            query.append_pair("gender", "masculine");
        }
        Some("f") => {
            query.append_pair("gender", "feminine");
        }
        _ => {}
    }
    let path = format!("/voices?{}", query.finish());
    let headers = [
        ("authorization".to_owned(), "Bearer {key}".to_owned()),
        (
            "cartesia-version".to_owned(),
            QICUT_CARTESIA_VOICE_VERSION.to_owned(),
        ),
    ];
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_CARTESIA_VOICE_ORIGIN,
            QiCutServiceRequest {
                method: "GET",
                path: &path,
                headers: &headers,
                content_type: None,
                body: None,
                response_completion: None,
            },
            QICUT_CARTESIA_VOICE_RESPONSE_LIMIT,
        )
        .map_err(|error| format!("Cartesia voice discovery failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Cartesia voice discovery returned HTTP {}",
            response.status
        ));
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| format!("Cartesia returned an invalid voice catalog: {error}"))
}

fn qicut_cartesia_voice_record(value: &Value) -> Option<Value> {
    let id = qicut_cartesia_text(value.get("id"), 256)?;
    let name = qicut_cartesia_text(value.get("name"), 256).unwrap_or_else(|| id.clone());
    let language = qicut_cartesia_text(value.get("language"), 64);
    let gender = qicut_cartesia_text(value.get("gender"), 64)
        .map(|gender| gender.to_ascii_lowercase())
        .and_then(|gender| match gender.as_str() {
            "masculine" | "male" => Some("m"),
            "feminine" | "female" => Some("f"),
            _ => None,
        });
    let description = qicut_cartesia_text(value.get("description"), 1024)
        .or_else(|| qicut_cartesia_text(value.get("tagline"), 1024));
    Some(json!({
        "provider": "cartesia",
        "id": id,
        "name": name,
        "description": description,
        "gender": gender,
        "language": language,
        "tags": [],
        "featured": null
    }))
}

fn qicut_cartesia_text(value: Option<&Value>, maximum: usize) -> Option<String> {
    let text = value?.as_str()?.trim();
    if text.is_empty() || text.chars().count() > maximum || text.chars().any(char::is_control) {
        return None;
    }
    Some(text.to_owned())
}

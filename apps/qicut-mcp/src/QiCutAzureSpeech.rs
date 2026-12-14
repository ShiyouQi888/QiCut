use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};
use url::Url;

const QICUT_AZURE_SPEECH_SUFFIX: &str = ".tts.speech.microsoft.com";
const QICUT_AZURE_VOICE_CATALOG_LIMIT: u64 = 16 << 20;
const QICUT_AZURE_TTS_AUDIO_LIMIT: u64 = 64 << 20;
const QICUT_AZURE_TTS_FORMAT: &str = "riff-24khz-16bit-mono-pcm";

pub(super) struct QiCutAzureSpeechRequest {
    pub(super) model: String,
    pub(super) voice: String,
    pub(super) text: String,
    body: Vec<u8>,
}

pub(super) struct QiCutAzureSpeechOutput {
    pub(super) bytes: Vec<u8>,
}

pub(super) fn qicut_select_azure_speech_provider(provider: Option<&str>) -> bool {
    provider.is_some_and(|provider| provider.trim().eq_ignore_ascii_case("azure"))
}

pub(super) fn qicut_prepare_azure_speech_request(
    model: Option<&str>,
    voice: &str,
    text: &str,
    format: Option<&str>,
    speed: Option<f64>,
    instructions: Option<&str>,
    path_override: Option<&str>,
) -> Result<QiCutAzureSpeechRequest, String> {
    if model.is_some_and(|model| {
        !matches!(
            model.trim().to_ascii_lowercase().as_str(),
            "" | "azure" | "azure-neural-tts"
        )
    }) {
        return Err(
            "Azure Speech selects voices directly and does not accept a model ID".to_owned(),
        );
    }
    if format.is_some_and(|format| !format.trim().eq_ignore_ascii_case("wav")) {
        return Err("Azure Speech returns WAV audio only".to_owned());
    }
    if speed.is_some() {
        return Err("Azure Speech does not support a speed override".to_owned());
    }
    if instructions.is_some_and(|instructions| !instructions.trim().is_empty()) {
        return Err("Azure Speech does not support delivery instructions".to_owned());
    }
    if path_override.is_some_and(|path| !path.trim().is_empty()) {
        return Err(
            "Azure Speech uses fixed endpoints; path overrides are not supported".to_owned(),
        );
    }

    let voice = voice.trim();
    if voice.is_empty() || voice.chars().count() > 256 || voice.chars().any(char::is_control) {
        return Err("Azure voice ID must contain 1-256 printable characters".to_owned());
    }
    if text.trim().is_empty()
        || text.chars().count() > 4096
        || text
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err("Azure Speech text must contain 1-4096 printable characters".to_owned());
    }

    let locale = qicut_azure_voice_locale(voice);
    let ssml = format!(
        "<speak version=\"1.0\" xml:lang=\"{}\"><voice name=\"{}\">{}</voice></speak>",
        qicut_azure_xml_escape(&locale),
        qicut_azure_xml_escape(voice),
        qicut_azure_xml_escape(text),
    );
    Ok(QiCutAzureSpeechRequest {
        model: "azure-neural-tts".to_owned(),
        voice: voice.to_owned(),
        text: text.to_owned(),
        body: ssml.into_bytes(),
    })
}

pub(super) fn qicut_azure_synthesize_speech(
    services: &QiCutServiceStore,
    service_id: &str,
    request: &QiCutAzureSpeechRequest,
) -> Result<QiCutAzureSpeechOutput, String> {
    let origin = qicut_azure_service_origin(services, service_id)?;
    let headers = [(
        "x-microsoft-outputformat".to_owned(),
        QICUT_AZURE_TTS_FORMAT.to_owned(),
    )];
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            &origin,
            QiCutServiceRequest {
                method: "POST",
                path: "cognitiveservices/v1",
                headers: &headers,
                content_type: Some("application/ssml+xml; charset=utf-8"),
                body: Some(&request.body),
                response_completion: None,
            },
            QICUT_AZURE_TTS_AUDIO_LIMIT,
        )
        .map_err(|error| format!("Azure Speech request failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!("Azure Speech returned HTTP {}", response.status));
    }
    if response.body.len() < 12
        || response.body.len() as u64 > QICUT_AZURE_TTS_AUDIO_LIMIT
        || !response.body.starts_with(b"RIFF")
        || response.body.get(8..12) != Some(b"WAVE")
    {
        return Err("Azure Speech response was not a bounded RIFF/WAVE file".to_owned());
    }
    Ok(QiCutAzureSpeechOutput {
        bytes: response.body,
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn qicut_azure_live_voice_catalog(
    services: &QiCutServiceStore,
    service_id: &str,
    language: Option<&str>,
    gender: Option<&str>,
    tag: Option<&str>,
    search: Option<&str>,
    offset: usize,
    limit: usize,
) -> Result<Value, String> {
    let origin = qicut_azure_service_origin(services, service_id)?;
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            &origin,
            QiCutServiceRequest {
                method: "GET",
                path: "cognitiveservices/voices/list",
                headers: &[],
                content_type: None,
                body: None,
                response_completion: None,
            },
            QICUT_AZURE_VOICE_CATALOG_LIMIT,
        )
        .map_err(|error| format!("Azure voice discovery failed: {error}"))?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Azure voice discovery returned HTTP {}",
            response.status
        ));
    }
    let raw: Value = serde_json::from_slice(&response.body)
        .map_err(|error| format!("Azure returned an invalid voice catalog: {error}"))?;
    let source = raw
        .as_array()
        .ok_or_else(|| "Azure voice catalog response must be a JSON array".to_owned())?;
    let voices = source
        .iter()
        .filter_map(qicut_azure_voice_record)
        .collect::<Vec<_>>();
    let language = language.map(str::to_ascii_lowercase);
    let gender = gender.map(str::to_ascii_lowercase);
    if gender.as_deref().is_some_and(|gender| gender == "n") {
        return Err("Azure voice discovery supports gender filters m and f".to_owned());
    }
    let tag = tag.map(str::to_ascii_lowercase);
    let search = search.map(str::to_ascii_lowercase);
    let mut filtered = voices
        .iter()
        .filter(|voice| {
            language.as_deref().is_none_or(|language| {
                voice
                    .get("language")
                    .and_then(Value::as_str)
                    .is_some_and(|value| value.to_ascii_lowercase().starts_with(language))
            })
        })
        .filter(|voice| {
            gender.as_deref().is_none_or(|gender| {
                voice
                    .get("gender")
                    .and_then(Value::as_str)
                    .is_some_and(|value| value == gender)
            })
        })
        .filter(|voice| {
            tag.as_deref().is_none_or(|tag| {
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
        .filter(|voice| {
            search.as_deref().is_none_or(|search| {
                ["id", "name", "language", "description"]
                    .into_iter()
                    .filter_map(|key| voice.get(key).and_then(Value::as_str))
                    .any(|value| value.to_ascii_lowercase().contains(search))
                    || voice
                        .get("tags")
                        .and_then(Value::as_array)
                        .is_some_and(|tags| {
                            tags.iter()
                                .filter_map(Value::as_str)
                                .any(|tag| tag.to_ascii_lowercase().contains(search))
                        })
            })
        })
        .cloned()
        .collect::<Vec<_>>();
    filtered.sort_by(|left, right| {
        left.get("id")
            .and_then(Value::as_str)
            .cmp(&right.get("id").and_then(Value::as_str))
    });
    let total = filtered.len();
    let page = filtered
        .into_iter()
        .skip(offset)
        .take(limit)
        .collect::<Vec<_>>();
    let host = Url::parse(&origin)
        .map_err(|error| format!("validated Azure Speech origin became invalid: {error}"))?
        .host_str()
        .unwrap_or_default()
        .to_owned();
    let region = host
        .strip_suffix(QICUT_AZURE_SPEECH_SUFFIX)
        .unwrap_or_default();
    Ok(json!({
        "provider": "azure",
        "provider_name": "Microsoft Azure Speech",
        "service_id": service_id,
        "region": region,
        "models": [],
        "voices": page,
        "total": total,
        "offset": offset,
        "limit": limit,
        "catalog_snapshot_only": false,
        "live_provider_query": true,
        "synthesis_guidance": "Use a returned voice ID with audio.synthesize provider=azure and the same configured regional service. Azure selects the voice directly and does not use a model ID."
    }))
}

fn qicut_azure_service_origin(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<String, String> {
    let service = services
        .list()
        .map_err(|error| format!("could not read configured services: {error}"))?
        .into_iter()
        .find(|service| service.id == service_id)
        .ok_or_else(|| format!("Azure Speech service was not found: {service_id}"))?;
    if !service.has_key {
        return Err(format!(
            "Azure Speech service {service_id} has no protected subscription key"
        ));
    }
    let uses_azure_key_header = service
        .auth_header
        .split_once(':')
        .is_some_and(|(name, value)| {
            name.trim()
                .eq_ignore_ascii_case("ocp-apim-subscription-key")
                && value.trim() == "{key}"
        });
    let base = Url::parse(&service.base_url)
        .map_err(|error| format!("Azure Speech service URL is invalid: {error}"))?;
    let host = base.host_str().unwrap_or_default();
    let region = host.strip_suffix(QICUT_AZURE_SPEECH_SUFFIX);
    if base.scheme() != "https"
        || base.port_or_known_default() != Some(443)
        || base.path() != "/"
        || base.query().is_some()
        || base.fragment().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
        || !uses_azure_key_header
        || region.is_none_or(|region| {
            region.is_empty()
                || region.len() > 32
                || !region
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        })
    {
        return Err(
            "Azure Speech requires a protected service at https://<region>.tts.speech.microsoft.com with the ocp-apim-subscription-key header and no base path"
                .to_owned(),
        );
    }
    Ok(format!("https://{host}"))
}

fn qicut_azure_voice_record(value: &Value) -> Option<Value> {
    let id = qicut_azure_field(value, "ShortName", 256)?;
    let name = qicut_azure_field(value, "DisplayName", 256)
        .or_else(|| qicut_azure_field(value, "LocalName", 256))
        .unwrap_or_else(|| id.clone());
    let language = qicut_azure_field(value, "Locale", 64);
    let locale_name = qicut_azure_field(value, "LocaleName", 128);
    let gender = match qicut_azure_field(value, "Gender", 32)
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "male" => Some("m"),
        "female" => Some("f"),
        _ => None,
    };
    let tags = value
        .get("StyleList")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|tag| {
            !tag.is_empty() && tag.chars().count() <= 64 && !tag.chars().any(char::is_control)
        })
        .take(64)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let description = [
        locale_name,
        (!tags.is_empty()).then(|| format!("styles: {}", tags.join(", "))),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    Some(json!({
        "provider": "azure",
        "id": id,
        "name": name,
        "description": (!description.is_empty()).then_some(description),
        "gender": gender,
        "language": language,
        "accent": Value::Null,
        "tags": tags,
        "featured": false
    }))
}

fn qicut_azure_field(value: &Value, field: &str, maximum: usize) -> Option<String> {
    let text = value.get(field)?.as_str()?;
    if text.is_empty() || text.chars().count() > maximum || text.chars().any(char::is_control) {
        return None;
    }
    Some(text.to_owned())
}

fn qicut_azure_voice_locale(voice: &str) -> String {
    let bytes = voice.as_bytes();
    let Some(separator) = bytes.iter().position(|byte| *byte == b'-') else {
        return "en-US".to_owned();
    };
    let language = &voice[..separator];
    let remainder = &voice[separator + 1..];
    let locale_region = remainder
        .split_once('-')
        .map_or(remainder, |(region, _)| region);
    if (2..=3).contains(&language.len())
        && language.bytes().all(|byte| byte.is_ascii_alphabetic())
        && (2..=8).contains(&locale_region.len())
        && locale_region
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric())
    {
        format!("{language}-{locale_region}")
    } else {
        "en-US".to_owned()
    }
}

fn qicut_azure_xml_escape(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        escaped.push_str(match character {
            '&' => "&amp;",
            '<' => "&lt;",
            '>' => "&gt;",
            '"' => "&quot;",
            '\'' => "&apos;",
            _ => {
                escaped.push(character);
                continue;
            }
        });
    }
    escaped
}

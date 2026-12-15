//! Read-only OpenFilm and provider voice snapshots used by QiCut's AI voice discovery tool.

use std::sync::OnceLock;

use serde_json::{Value, json};

static QICUT_VOICE_CATALOG: OnceLock<Value> = OnceLock::new();

fn qicut_catalog() -> &'static Value {
    QICUT_VOICE_CATALOG.get_or_init(|| {
        let mut catalog: Value = serde_json::from_str(include_str!("QiCut-Voice-Catalog.json"))
            .expect("bundled QiCut voice catalog must be valid JSON");
        let groq = super::qicut_groq_speech::qicut_groq_speech_voice_catalog();
        let google = super::qicut_google_speech::qicut_google_speech_voice_catalog();
        let mimo = super::qicut_mimo_speech::qicut_mimo_speech_voice_catalog();
        let doubao_dialogue =
            super::qicut_speech_stream_adapters::qicut_doubao_dialogue_voice_catalog();
        let object = catalog
            .as_object_mut()
            .expect("bundled QiCut voice catalog root must be an object");
        object.insert("version".to_owned(), json!(5));
        object.insert(
            "source".to_owned(),
            json!("OpenFilm packages/openfilm/library/voices.json plus Groq, Google Gemini, MiMo, and Doubao Podcast voice snapshots from packages/openfilm/studio/server/providers/groq.mjs, google.mjs, mimo.mjs, and doubao-dialogue.mjs"),
        );
        let providers = object
            .get_mut("providers")
            .and_then(Value::as_array_mut)
            .expect("bundled QiCut voice catalog providers must be an array");
        providers.extend([groq["provider"].clone(), google["provider"].clone(), mimo["provider"].clone()]);
        if let Some(doubao) = providers.iter_mut().find(|provider| {
            qicut_text(provider, "id").is_some_and(|id| id == "doubao")
        }) {
            doubao
                .get_mut("models")
                .and_then(Value::as_array_mut)
                .expect("Doubao voice catalog models must be an array")
                .push(doubao_dialogue["model"].clone());
        }
        let voices = object
            .get_mut("voices")
            .and_then(Value::as_array_mut)
            .expect("bundled QiCut voice catalog voices must be an array");
        for voice in voices
            .iter_mut()
            .filter(|voice| qicut_text(voice, "provider") == Some("doubao"))
        {
            voice["model"] = json!("seed-tts-2.0");
        }
        voices.extend(
            groq["voices"]
                    .as_array()
                    .expect("Groq TTS voices must be an array")
                    .iter()
                    .chain(
                        google["voices"]
                            .as_array()
                            .expect("Google Gemini TTS voices must be an array")
                            .iter(),
                    )
                    .chain(
                        mimo["voices"]
                            .as_array()
                            .expect("MiMo TTS voices must be an array")
                            .iter(),
                    )
                    .cloned(),
        );
        voices.extend(
            doubao_dialogue["voices"]
                .as_array()
                .expect("Doubao Podcast voices must be an array")
                .iter()
                .cloned(),
        );
        catalog
    })
}

fn qicut_text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn qicut_matches_text(value: Option<&str>, filter: Option<&str>) -> bool {
    filter.is_none_or(|filter| value.is_some_and(|value| value.eq_ignore_ascii_case(filter)))
}

fn qicut_matches_search(voice: &Value, query: Option<&str>) -> bool {
    let Some(query) = query else {
        return true;
    };
    let query = query.to_lowercase();
    ["id", "name", "description", "language", "accent"]
        .into_iter()
        .filter_map(|key| qicut_text(voice, key))
        .any(|value| value.to_lowercase().contains(&query))
        || voice
            .get("tags")
            .and_then(Value::as_array)
            .is_some_and(|tags| {
                tags.iter()
                    .filter_map(Value::as_str)
                    .any(|tag| tag.to_lowercase().contains(&query))
            })
}

fn qicut_provider<'a>(catalog: &'a Value, provider_id: &str) -> Option<&'a Value> {
    catalog
        .get("providers")?
        .as_array()?
        .iter()
        .find(|provider| {
            qicut_text(provider, "id").is_some_and(|id| id.eq_ignore_ascii_case(provider_id))
        })
}

/// Return a bounded page from the bundled OpenFilm voice metadata snapshot.
#[allow(clippy::too_many_arguments)]
pub fn qicut_search_voice_catalog(
    provider_filter: Option<&str>,
    model_filter: Option<&str>,
    language_filter: Option<&str>,
    gender_filter: Option<&str>,
    tag_filter: Option<&str>,
    search_filter: Option<&str>,
    featured_filter: Option<bool>,
    offset: usize,
    limit: usize,
) -> Result<Value, String> {
    let catalog = qicut_catalog();
    if let Some(provider_id) = provider_filter
        && qicut_provider(catalog, provider_id).is_none()
    {
        return Err(format!("unknown voice provider `{provider_id}`"));
    }
    if let Some(model_id) = model_filter {
        let provider = provider_filter
            .and_then(|provider_id| qicut_provider(catalog, provider_id))
            .or_else(|| {
                catalog
                    .get("providers")?
                    .as_array()?
                    .iter()
                    .find(|provider| {
                        provider
                            .get("models")
                            .and_then(Value::as_array)
                            .is_some_and(|models| {
                                models.iter().any(|model| {
                                    qicut_text(model, "id")
                                        .is_some_and(|id| id.eq_ignore_ascii_case(model_id))
                                })
                            })
                    })
            });
        if !provider.is_some_and(|provider| {
            provider
                .get("models")
                .and_then(Value::as_array)
                .is_some_and(|models| {
                    models.iter().any(|model| {
                        qicut_text(model, "id").is_some_and(|id| id.eq_ignore_ascii_case(model_id))
                    })
                })
        }) {
            return Err(format!("unknown voice model `{model_id}`"));
        }
    }

    let provider_summaries = catalog
        .get("providers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|provider| {
            provider_filter.is_none_or(|filter| {
                qicut_text(provider, "id").is_some_and(|id| id.eq_ignore_ascii_case(filter))
            })
        })
        .cloned()
        .collect::<Vec<_>>();

    let mut matches = catalog
        .get("voices")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|voice| {
            if !qicut_matches_text(qicut_text(voice, "provider"), provider_filter)
                || !qicut_matches_text(qicut_text(voice, "language"), language_filter)
                || !qicut_matches_text(qicut_text(voice, "gender"), gender_filter)
                || !qicut_matches_search(voice, search_filter)
            {
                return false;
            }
            if let Some(featured) = featured_filter
                && voice.get("featured").and_then(Value::as_bool) != Some(featured)
            {
                return false;
            }
            if let Some(tag) = tag_filter {
                let has_tag = voice
                    .get("tags")
                    .and_then(Value::as_array)
                    .is_some_and(|tags| {
                        tags.iter()
                            .filter_map(Value::as_str)
                            .any(|candidate| candidate.eq_ignore_ascii_case(tag))
                    });
                if !has_tag {
                    return false;
                }
            }
            model_filter.is_none_or(|model_id| {
                qicut_provider(catalog, qicut_text(voice, "provider").unwrap_or_default())
                    .and_then(|provider| provider.get("models"))
                    .and_then(Value::as_array)
                    .is_some_and(|models| {
                        models.iter().any(|model| {
                            qicut_text(model, "id")
                                .is_some_and(|id| id.eq_ignore_ascii_case(model_id))
                        })
                    })
                    && qicut_text(voice, "model")
                        .is_none_or(|voice_model| voice_model.eq_ignore_ascii_case(model_id))
            })
        })
        .cloned()
        .collect::<Vec<_>>();
    let total = matches.len();
    let page = matches
        .drain(offset.min(total)..(offset.saturating_add(limit)).min(total))
        .collect::<Vec<_>>();
    let next_offset = (offset + page.len())
        .lt(&total)
        .then_some(offset + page.len());

    Ok(json!({
        "catalog_version": catalog.get("version").and_then(Value::as_u64).unwrap_or(1),
        "source": catalog.get("source"),
        "providers": provider_summaries,
        "filter": {
            "provider": provider_filter,
            "model": model_filter,
            "language": language_filter,
            "gender": gender_filter,
            "tag": tag_filter,
            "search": search_filter,
            "featured": featured_filter
        },
        "total": total,
        "offset": offset,
        "limit": limit,
        "next_offset": next_offset,
        "voices": page
    }))
}

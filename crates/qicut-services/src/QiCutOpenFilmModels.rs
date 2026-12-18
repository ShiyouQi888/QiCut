//! Bounded validation for OpenFilm's account-backed dynamic media-model catalog.

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;
use serde_json::Value;

use super::QiCutServiceError;

const QICUT_OPENFILM_MODEL_BODY_LIMIT: usize = 2 << 20;
const QICUT_OPENFILM_MODEL_LIMIT: usize = 1000;
const QICUT_OPENFILM_MODEL_SPEC_NODE_LIMIT: usize = 4096;
const QICUT_OPENFILM_MODEL_SPEC_DEPTH_LIMIT: usize = 16;

const QICUT_OPENFILM_MODEL_KINDS: [&str; 7] = [
    "tts",
    "sfx",
    "music",
    "asr",
    "image-search",
    "image",
    "video",
];

#[derive(Clone, Debug, Serialize)]
pub struct QiCutOpenFilmModel {
    pub id: String,
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spec: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clones: Option<String>,
    #[serde(skip_serializing_if = "qicut_openfilm_false")]
    pub dialogue: bool,
}

fn qicut_openfilm_false(value: &bool) -> bool {
    !value
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutOpenFilmModelCatalog {
    pub models: BTreeMap<String, Vec<QiCutOpenFilmModel>>,
    pub model_count: usize,
    pub truncated: bool,
    pub omitted_invalid_models: usize,
    pub omitted_oversized_specs: usize,
}

pub(super) fn qicut_parse_openfilm_model_catalog(
    body: &[u8],
) -> Result<QiCutOpenFilmModelCatalog, QiCutServiceError> {
    if body.is_empty() || body.len() > QICUT_OPENFILM_MODEL_BODY_LIMIT {
        return Err(QiCutServiceError::InvalidOpenFilmModelCatalog(
            "the response must be non-empty and no larger than 2 MiB".to_owned(),
        ));
    }
    let root: Value = serde_json::from_slice(body)
        .map_err(|error| QiCutServiceError::InvalidOpenFilmModelCatalog(error.to_string()))?;
    let Some(by_kind) = root.get("models").and_then(Value::as_object) else {
        return Err(QiCutServiceError::InvalidOpenFilmModelCatalog(
            "the response must contain a models object".to_owned(),
        ));
    };

    let mut models = BTreeMap::new();
    let mut seen = HashSet::new();
    let mut model_count = 0_usize;
    let mut truncated = false;
    let mut omitted_invalid_models = 0_usize;
    let mut omitted_oversized_specs = 0_usize;

    for kind in QICUT_OPENFILM_MODEL_KINDS {
        let Some(entries) = by_kind.get(kind).and_then(Value::as_array) else {
            continue;
        };
        let mut accepted = Vec::new();
        for entry in entries {
            if model_count >= QICUT_OPENFILM_MODEL_LIMIT {
                truncated = true;
                break;
            }
            let Some(id) = entry.get("id").and_then(Value::as_str).map(str::trim) else {
                omitted_invalid_models = omitted_invalid_models.saturating_add(1);
                continue;
            };
            let Some(name) = entry.get("name").and_then(Value::as_str).map(str::trim) else {
                omitted_invalid_models = omitted_invalid_models.saturating_add(1);
                continue;
            };
            if id.is_empty()
                || id.len() > 512
                || id.chars().any(char::is_control)
                || name.is_empty()
                || name.len() > 256
                || name.chars().any(char::is_control)
                || !seen.insert((kind, id.to_owned()))
            {
                omitted_invalid_models = omitted_invalid_models.saturating_add(1);
                continue;
            }

            let spec = entry
                .get("spec")
                .filter(|value| value.is_object() && qicut_openfilm_spec_within_budget(value));
            if entry.get("spec").is_some() && spec.is_none() {
                omitted_oversized_specs = omitted_oversized_specs.saturating_add(1);
            }
            let clones = entry
                .get("clones")
                .and_then(Value::as_str)
                .filter(|value| matches!(*value, "also" | "only"))
                .map(str::to_owned);
            let dialogue = entry.get("dialogue").and_then(Value::as_bool) == Some(true);

            accepted.push(QiCutOpenFilmModel {
                id: id.to_owned(),
                name: name.to_owned(),
                spec: spec.cloned(),
                clones,
                dialogue,
            });
            model_count += 1;
        }
        if !accepted.is_empty() {
            models.insert(kind.to_owned(), accepted);
        }
        if truncated {
            break;
        }
    }

    Ok(QiCutOpenFilmModelCatalog {
        models,
        model_count,
        truncated,
        omitted_invalid_models,
        omitted_oversized_specs,
    })
}

fn qicut_openfilm_spec_within_budget(value: &Value) -> bool {
    fn visit(value: &Value, depth: usize, nodes: &mut usize) -> bool {
        *nodes = nodes.saturating_add(1);
        if *nodes > QICUT_OPENFILM_MODEL_SPEC_NODE_LIMIT
            || depth > QICUT_OPENFILM_MODEL_SPEC_DEPTH_LIMIT
        {
            return false;
        }
        match value {
            Value::Array(items) => items.iter().all(|item| visit(item, depth + 1, nodes)),
            Value::Object(fields) => fields.iter().all(|(key, item)| {
                key.len() <= 256
                    && !key.chars().any(char::is_control)
                    && visit(item, depth + 1, nodes)
            }),
            Value::String(text) => {
                text.len() <= 8192
                    && !text.chars().any(|character| {
                        character.is_control() && !matches!(character, '\n' | '\r' | '\t')
                    })
            }
            _ => true,
        }
    }

    let mut nodes = 0;
    visit(value, 0, &mut nodes)
}

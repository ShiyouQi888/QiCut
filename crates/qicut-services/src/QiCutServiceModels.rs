//! Bounded parsing for OpenAI-compatible QiCut service model catalogs.

use std::collections::HashSet;

use serde_json::Value;

use super::QiCutServiceError;

const QICUT_SERVICE_MODEL_CATALOG_LIMIT_BYTES: usize = 2 << 20;
const QICUT_SERVICE_MODEL_LIMIT: usize = 500;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QiCutServiceModel {
    pub id: String,
    pub owned_by: Option<String>,
    pub created: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct QiCutServiceModelCatalog {
    pub models: Vec<QiCutServiceModel>,
    pub truncated: bool,
}

pub(super) fn qicut_parse_service_model_catalog(
    body: &[u8],
) -> Result<QiCutServiceModelCatalog, QiCutServiceError> {
    if body.len() > QICUT_SERVICE_MODEL_CATALOG_LIMIT_BYTES {
        return Err(QiCutServiceError::InvalidModelCatalog(
            "the model catalog exceeds QiCut's 2 MiB limit".to_owned(),
        ));
    }
    let catalog: Value = serde_json::from_slice(body)
        .map_err(|error| QiCutServiceError::InvalidModelCatalog(error.to_string()))?;
    let Some(entries) = catalog.get("data").and_then(Value::as_array) else {
        return Err(QiCutServiceError::InvalidModelCatalog(
            "the service response must contain a JSON data array".to_owned(),
        ));
    };

    let mut seen = HashSet::new();
    let mut models = Vec::with_capacity(QICUT_SERVICE_MODEL_LIMIT + 1);
    for entry in entries {
        let Some(id) = entry.get("id").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        if id.is_empty() || id.len() > 512 || id.chars().any(char::is_control) {
            continue;
        }
        if !seen.insert(id.to_owned()) {
            continue;
        }
        let owned_by = entry
            .get("owned_by")
            .and_then(Value::as_str)
            .filter(|owner| owner.len() <= 128 && !owner.chars().any(char::is_control))
            .map(str::to_owned);
        let created = entry.get("created").and_then(Value::as_u64);
        models.push(QiCutServiceModel {
            id: id.to_owned(),
            owned_by,
            created,
        });
        if models.len() > QICUT_SERVICE_MODEL_LIMIT {
            break;
        }
    }
    let truncated = models.len() > QICUT_SERVICE_MODEL_LIMIT;
    models.truncate(QICUT_SERVICE_MODEL_LIMIT);
    Ok(QiCutServiceModelCatalog { models, truncated })
}

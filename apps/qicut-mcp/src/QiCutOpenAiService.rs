//! Shared fixed-origin OpenAI service validation for native QiCut provider adapters.

use qicut_services::QiCutServiceStore;
use url::Url;

pub const QICUT_OPENAI_API_ORIGIN: &str = "https://api.openai.com";

pub fn qicut_openai_validate_service(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<(), String> {
    let service = services
        .list()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|service| service.id == service_id)
        .ok_or_else(|| format!("OpenAI service was not found: {service_id}"))?;
    let base = Url::parse(&service.base_url)
        .map_err(|error| format!("OpenAI service base URL is invalid: {error}"))?;
    if base.scheme() != "https"
        || base.host_str() != Some("api.openai.com")
        || base.port_or_known_default() != Some(443)
        || !matches!(base.path(), "" | "/")
        || base.query().is_some()
        || base.fragment().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
    {
        return Err(format!(
            "service {service_id} must use the exact base URL {QICUT_OPENAI_API_ORIGIN}"
        ));
    }
    if !service.has_key {
        return Err(format!(
            "service {service_id} has no protected OpenAI API key"
        ));
    }
    Ok(())
}

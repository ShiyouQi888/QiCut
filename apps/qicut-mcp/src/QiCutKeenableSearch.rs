//! Browserless Keenable web search and remote page extraction through QiCut's protected service registry.

use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde_json::{Value, json};
use url::Url;

const QICUT_KEENABLE_API_ORIGIN: &str = "https://api.keenable.ai";
const QICUT_KEENABLE_API_HOST: &str = "api.keenable.ai";
const QICUT_KEENABLE_RESPONSE_LIMIT: u64 = 8 << 20;
const QICUT_KEENABLE_MAX_INPUT_ITEMS: usize = 32;
const QICUT_KEENABLE_MAX_QUERIES: usize = 3;
const QICUT_KEENABLE_MAX_URLS: usize = 3;
const QICUT_KEENABLE_HITS_PER_QUERY: usize = 8;
const QICUT_KEENABLE_MAX_QUERY_CHARS: usize = 1_200;
const QICUT_KEENABLE_MAX_EXCERPT_CHARS: usize = 300;
const QICUT_KEENABLE_MAX_PAGE_CHARS: usize = 20_000;

#[derive(Clone, Copy)]
struct QiCutKeenableService {
    has_key: bool,
}

pub fn qicut_keenable_search(
    services: &QiCutServiceStore,
    service_id: &str,
    queries: &[String],
) -> Result<Value, String> {
    let service = qicut_keenable_validate_service(services, service_id)?;
    let queries = qicut_keenable_queries(queries)?;
    let (requested, ignored) = queries.split_at(queries.len().min(QICUT_KEENABLE_MAX_QUERIES));
    let mut searches = Vec::with_capacity(requested.len());
    for query in requested {
        let path = format!("/v1/search{}", qicut_keenable_public_suffix(service));
        let response = qicut_keenable_request(
            services,
            service_id,
            "POST",
            &path,
            Some(&json!({ "query": query, "max_results": QICUT_KEENABLE_HITS_PER_QUERY })),
        )?;
        let results = response
            .get("results")
            .and_then(Value::as_array)
            .ok_or_else(|| "Keenable search response has no results array".to_owned())?;
        let hits = results
            .iter()
            .filter_map(qicut_keenable_search_hit)
            .take(QICUT_KEENABLE_HITS_PER_QUERY)
            .collect::<Vec<_>>();
        searches.push(json!({ "query": query, "hits": hits }));
    }
    let billing = qicut_keenable_billing_note(service);
    if searches.len() == 1 && ignored.is_empty() {
        let row = searches.remove(0);
        Ok(json!({
            "provider": "keenable",
            "query": row["query"],
            "hits": row["hits"],
            "service_id": service_id,
            "provider_notes": [billing]
        }))
    } else {
        Ok(json!({
            "provider": "keenable",
            "searches": searches,
            "ignored": ignored,
            "service_id": service_id,
            "provider_notes": [billing]
        }))
    }
}

pub fn qicut_keenable_extract(
    services: &QiCutServiceStore,
    service_id: &str,
    urls: &[String],
) -> Result<Value, String> {
    let service = qicut_keenable_validate_service(services, service_id)?;
    if urls.is_empty() || urls.len() > QICUT_KEENABLE_MAX_INPUT_ITEMS {
        return Err(format!(
            "url must contain 1-{QICUT_KEENABLE_MAX_INPUT_ITEMS} web addresses"
        ));
    }
    let urls = urls
        .iter()
        .map(|url| url.trim())
        .filter(|url| !url.is_empty())
        .map(|url| {
            if super::qicut_tavily_search::qicut_tavily_page_url_is_valid(url) {
                Ok(url.to_owned())
            } else {
                Err(
                    "url entries must be public HTTP or HTTPS addresses without credentials"
                        .to_owned(),
                )
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if urls.is_empty() {
        return Err("url must contain at least one web address".to_owned());
    }
    let (requested, ignored) = urls.split_at(urls.len().min(QICUT_KEENABLE_MAX_URLS));
    let mut pages = Vec::new();
    let mut failed = Vec::new();
    for url in requested {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .append_pair("url", url)
            .finish();
        let path = format!("/v1/fetch{}?{query}", qicut_keenable_public_suffix(service));
        match qicut_keenable_request(services, service_id, "GET", &path, None) {
            Ok(body) => {
                let title = qicut_keenable_text(body.get("title"), 512);
                let text = qicut_keenable_text(body.get("content"), QICUT_KEENABLE_MAX_PAGE_CHARS);
                if text.is_empty() {
                    failed.push(json!({ "url": url, "why": "Keenable read no text from it." }));
                } else {
                    pages.push(json!({ "url": url, "title": title, "text": text }));
                }
            }
            Err(error) if service.has_key && error.starts_with("Keenable account balance") => {
                return Err(error);
            }
            Err(error) => failed.push(json!({
                "url": url,
                "why": error.chars().take(500).collect::<String>()
            })),
        }
    }
    if pages.is_empty() {
        let failures = failed
            .iter()
            .map(|page| {
                format!(
                    "{}: {}",
                    page.get("url")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown URL"),
                    page.get("why").and_then(Value::as_str).unwrap_or("no text")
                )
            })
            .collect::<Vec<_>>()
            .join("; ");
        return Err(format!("Keenable extracted no pages: {failures}"));
    }
    Ok(json!({
        "provider": "keenable",
        "pages": pages,
        "failed": failed,
        "ignored": ignored,
        "service_id": service_id,
        "provider_notes": [qicut_keenable_billing_note(service)]
    }))
}

fn qicut_keenable_validate_service(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<QiCutKeenableService, String> {
    let service = services
        .list()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|service| service.id == service_id)
        .ok_or_else(|| format!("configured QiCut service {service_id} was not found"))?;
    let base = Url::parse(&service.base_url)
        .map_err(|error| format!("configured Keenable API URL is invalid: {error}"))?;
    if base.scheme() != "https"
        || base.host_str() != Some(QICUT_KEENABLE_API_HOST)
        || base.port().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
        || !matches!(base.path(), "" | "/")
        || base.query().is_some()
        || base.fragment().is_some()
    {
        return Err(format!(
            "the selected service must use the exact HTTPS origin {QICUT_KEENABLE_API_ORIGIN}"
        ));
    }
    if service.has_key
        && !service
            .auth_header
            .split_once(':')
            .is_some_and(|(name, value)| {
                name.trim().eq_ignore_ascii_case("x-api-key") && value.trim() == "{key}"
            })
    {
        return Err("a keyed Keenable service must use `X-API-Key: {key}`".to_owned());
    }
    Ok(QiCutKeenableService {
        has_key: service.has_key,
    })
}

fn qicut_keenable_queries(queries: &[String]) -> Result<Vec<String>, String> {
    if queries.is_empty() || queries.len() > QICUT_KEENABLE_MAX_INPUT_ITEMS {
        return Err(format!(
            "query must contain 1-{QICUT_KEENABLE_MAX_INPUT_ITEMS} search phrases"
        ));
    }
    let queries = queries
        .iter()
        .map(|query| query.trim())
        .filter(|query| !query.is_empty())
        .map(|query| {
            if query.chars().count() > QICUT_KEENABLE_MAX_QUERY_CHARS
                || query.chars().any(char::is_control)
            {
                Err(format!(
                    "each query must contain at most {QICUT_KEENABLE_MAX_QUERY_CHARS} printable characters"
                ))
            } else {
                Ok(query.to_owned())
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if queries.is_empty() {
        return Err("query must contain at least one non-empty search phrase".to_owned());
    }
    Ok(queries)
}

fn qicut_keenable_public_suffix(service: QiCutKeenableService) -> &'static str {
    if service.has_key { "" } else { "/public" }
}

fn qicut_keenable_billing_note(service: QiCutKeenableService) -> &'static str {
    if service.has_key {
        "Keenable usage is billed against the configured API key."
    } else {
        "Uses Keenable's public keyless endpoint, subject to its public rate limit."
    }
}

fn qicut_keenable_request(
    services: &QiCutServiceStore,
    service_id: &str,
    method: &str,
    path: &str,
    body: Option<&Value>,
) -> Result<Value, String> {
    let encoded = body
        .map(serde_json::to_vec)
        .transpose()
        .map_err(|error| format!("Keenable request JSON could not be encoded: {error}"))?;
    if encoded.as_ref().is_some_and(|body| body.len() > 64 << 10) {
        return Err("Keenable request exceeded QiCut's 64 KiB request limit".to_owned());
    }
    let headers = vec![
        ("Accept".to_owned(), "application/json".to_owned()),
        ("X-Keenable-Title".to_owned(), "QiCut".to_owned()),
    ];
    let response = services
        .call_fixed_origin_bounded(
            service_id,
            QICUT_KEENABLE_API_ORIGIN,
            QiCutServiceRequest {
                method,
                path,
                headers: &headers,
                content_type: body.map(|_| "application/json"),
                body: encoded.as_deref(),
                response_completion: None,
            },
            QICUT_KEENABLE_RESPONSE_LIMIT,
        )
        .map_err(|error| error.to_string())?;
    if !(200..300).contains(&response.status) {
        let message = serde_json::from_slice::<Value>(&response.body)
            .ok()
            .and_then(|answer| {
                answer
                    .get("message")
                    .or_else(|| answer.get("error"))
                    .and_then(Value::as_str)
                    .map(|message| {
                        qicut_keenable_text(Some(&Value::String(message.to_owned())), 500)
                    })
            })
            .filter(|message| !message.is_empty())
            .map(|message| format!(": {message}"))
            .unwrap_or_default();
        return Err(if response.status == 402 {
            format!("Keenable account balance or public rate limit was reached (HTTP 402){message}")
        } else {
            format!("Keenable API returned HTTP {}{message}", response.status)
        });
    }
    let content_type = response
        .content_type
        .as_deref()
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim();
    if !content_type.eq_ignore_ascii_case("application/json")
        && !content_type.to_ascii_lowercase().ends_with("+json")
    {
        return Err(format!("Keenable response is not JSON ({content_type})"));
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| format!("Keenable response JSON is invalid: {error}"))
}

fn qicut_keenable_search_hit(result: &Value) -> Option<Value> {
    let url = result.get("url").and_then(Value::as_str)?;
    if !super::qicut_tavily_search::qicut_tavily_page_url_is_valid(url) {
        return None;
    }
    let excerpt = result
        .get("snippet")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let excerpt = excerpt.split_whitespace().collect::<Vec<_>>().join(" ");
    Some(json!({
        "title": qicut_keenable_text(result.get("title"), 512),
        "url": url,
        "excerpt": qicut_keenable_truncate(&excerpt, QICUT_KEENABLE_MAX_EXCERPT_CHARS)
    }))
}

fn qicut_keenable_text(value: Option<&Value>, max_chars: usize) -> String {
    let Some(value) = value.and_then(Value::as_str) else {
        return String::new();
    };
    let clean = value
        .chars()
        .map(|character| {
            if character == '\n'
                || character == '\r'
                || character == '\t'
                || !character.is_control()
            {
                character
            } else {
                '\u{fffd}'
            }
        })
        .collect::<String>();
    qicut_keenable_truncate(clean.trim(), max_chars)
}

fn qicut_keenable_truncate(value: &str, max_chars: usize) -> String {
    let mut characters = value.chars();
    let mut result = characters.by_ref().take(max_chars).collect::<String>();
    if characters.next().is_some() {
        result.push('…');
    }
    result
}

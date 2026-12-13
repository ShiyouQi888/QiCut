//! Bounded Brave web search through QiCut's protected user-service registry.

use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde::Serialize;
use serde_json::{Value, json};
use url::Url;

const QICUT_BRAVE_API_HOST: &str = "api.search.brave.com";
const QICUT_BRAVE_RESPONSE_LIMIT: u64 = 8 << 20;
const QICUT_BRAVE_MAX_QUERIES: usize = 3;
const QICUT_BRAVE_MAX_INPUT_QUERIES: usize = 32;
const QICUT_BRAVE_MAX_QUERY_CHARS: usize = 600;
const QICUT_BRAVE_HITS_PER_QUERY: usize = 8;
const QICUT_BRAVE_MAX_EXCERPT_CHARS: usize = 300;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct QiCutBraveSearchHit {
    title: String,
    url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    published_at: Option<String>,
    excerpt: String,
}

#[derive(Debug, Serialize)]
struct QiCutBraveSearchRow {
    query: String,
    hits: Vec<QiCutBraveSearchHit>,
}

pub fn qicut_brave_search(
    services: &QiCutServiceStore,
    service_id: &str,
    queries: &[String],
) -> Result<Value, String> {
    qicut_brave_validate_service(services, service_id)?;
    if queries.is_empty() || queries.len() > QICUT_BRAVE_MAX_INPUT_QUERIES {
        return Err(format!(
            "query must contain 1-{QICUT_BRAVE_MAX_INPUT_QUERIES} search phrases"
        ));
    }

    let queries = queries
        .iter()
        .map(|query| query.trim())
        .filter(|query| !query.is_empty())
        .map(|query| {
            if query.chars().count() > QICUT_BRAVE_MAX_QUERY_CHARS
                || query.chars().any(char::is_control)
            {
                Err(format!(
                    "each query must contain at most {QICUT_BRAVE_MAX_QUERY_CHARS} printable characters"
                ))
            } else {
                Ok(query.to_owned())
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if queries.is_empty() {
        return Err("query must contain at least one non-empty search phrase".to_owned());
    }

    let (requested, ignored) = queries.split_at(queries.len().min(QICUT_BRAVE_MAX_QUERIES));
    let mut searches = Vec::with_capacity(requested.len());
    for query in requested {
        searches.push(QiCutBraveSearchRow {
            query: query.clone(),
            hits: qicut_brave_search_one(services, service_id, query)?,
        });
    }

    if searches.len() == 1 && ignored.is_empty() {
        let row = searches.remove(0);
        Ok(json!({
            "provider": "brave",
            "query": row.query,
            "hits": row.hits
        }))
    } else {
        Ok(json!({
            "provider": "brave",
            "searches": searches,
            "ignored": ignored
        }))
    }
}

fn qicut_brave_validate_service(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<(), String> {
    let service = services
        .list()
        .map_err(|error| error.to_string())?
        .into_iter()
        .find(|service| service.id == service_id)
        .ok_or_else(|| format!("configured QiCut service {service_id} was not found"))?;
    let base = Url::parse(&service.base_url)
        .map_err(|error| format!("configured Brave Search API URL is invalid: {error}"))?;
    if base.scheme() != "https"
        || base.host_str() != Some(QICUT_BRAVE_API_HOST)
        || base.port().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
        || !matches!(base.path(), "" | "/")
        || base.query().is_some()
        || base.fragment().is_some()
    {
        return Err(
            "the selected service must use the exact HTTPS origin https://api.search.brave.com"
                .to_owned(),
        );
    }
    if !service.has_key {
        return Err("the selected Brave Search service has no saved API key".to_owned());
    }
    Ok(())
}

fn qicut_brave_search_one(
    services: &QiCutServiceStore,
    service_id: &str,
    query: &str,
) -> Result<Vec<QiCutBraveSearchHit>, String> {
    let mut params = url::form_urlencoded::Serializer::new(String::new());
    params.append_pair("q", query);
    params.append_pair("count", &QICUT_BRAVE_HITS_PER_QUERY.to_string());
    params.append_pair("result_filter", "web");
    params.append_pair("text_decorations", "false");
    let path = format!("/res/v1/web/search?{}", params.finish());
    let headers = [
        ("Accept".to_owned(), "application/json".to_owned()),
        ("X-Subscription-Token".to_owned(), "{key}".to_owned()),
    ];
    let response = services
        .call_bounded(
            service_id,
            QiCutServiceRequest {
                method: "GET",
                path: &path,
                headers: &headers,
                content_type: None,
                body: None,
                response_completion: None,
            },
            QICUT_BRAVE_RESPONSE_LIMIT,
        )
        .map_err(|error| error.to_string())?;
    if !(200..300).contains(&response.status) {
        return Err(format!(
            "Brave Search API returned HTTP {}",
            response.status
        ));
    }
    let body: Value = serde_json::from_slice(&response.body)
        .map_err(|error| format!("Brave Search API returned invalid JSON: {error}"))?;
    let results = body
        .get("web")
        .and_then(|web| web.get("results"))
        .and_then(Value::as_array)
        .ok_or_else(|| "Brave Search response has no web.results array".to_owned())?;

    Ok(results
        .iter()
        .filter_map(qicut_brave_search_hit)
        .take(QICUT_BRAVE_HITS_PER_QUERY)
        .collect())
}

fn qicut_brave_search_hit(result: &Value) -> Option<QiCutBraveSearchHit> {
    let url = result.get("url").and_then(Value::as_str)?;
    if !qicut_brave_result_url_is_valid(url) {
        return None;
    }
    let title = qicut_brave_text(result.get("title"), 512);
    let excerpt = qicut_brave_text(result.get("description"), QICUT_BRAVE_MAX_EXCERPT_CHARS);
    let published_at = result
        .get("page_age")
        .map(|value| qicut_brave_text(Some(value), 128))
        .filter(|value| !value.is_empty());
    Some(QiCutBraveSearchHit {
        title,
        url: url.to_owned(),
        published_at,
        excerpt,
    })
}

fn qicut_brave_result_url_is_valid(value: &str) -> bool {
    if value.len() > 4096 || value.chars().any(char::is_control) {
        return false;
    }
    Url::parse(value).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && url.host_str().is_some()
            && url.username().is_empty()
            && url.password().is_none()
    })
}

fn qicut_brave_text(value: Option<&Value>, max_chars: usize) -> String {
    let Some(value) = value.and_then(Value::as_str) else {
        return String::new();
    };
    let normalized = value.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut characters = normalized.chars();
    let mut result = characters.by_ref().take(max_chars).collect::<String>();
    if characters.next().is_some() {
        result.push('…');
    }
    result
}

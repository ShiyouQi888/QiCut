//! Bounded Tavily search and extraction through QiCut's protected user-service registry.

use qicut_services::{QiCutServiceRequest, QiCutServiceStore};
use serde::Serialize;
use serde_json::{Value, json};
use std::net::{IpAddr, Ipv4Addr};
use url::Url;

const QICUT_TAVILY_API_HOST: &str = "api.tavily.com";
const QICUT_TAVILY_RESPONSE_LIMIT: u64 = 8 << 20;
const QICUT_TAVILY_MAX_QUERIES: usize = 3;
const QICUT_TAVILY_MAX_URLS: usize = 3;
const QICUT_TAVILY_MAX_INPUT_ITEMS: usize = 32;
const QICUT_TAVILY_MAX_QUERY_CHARS: usize = 1_200;
const QICUT_TAVILY_HITS_PER_QUERY: usize = 8;
const QICUT_TAVILY_MAX_EXCERPT_CHARS: usize = 300;
const QICUT_TAVILY_MAX_PAGE_CHARS: usize = 20_000;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct QiCutTavilySearchHit {
    title: String,
    url: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    published_at: Option<String>,
    excerpt: String,
}

#[derive(Debug, Serialize)]
struct QiCutTavilySearchRow {
    query: String,
    hits: Vec<QiCutTavilySearchHit>,
}

#[derive(Debug, Serialize)]
struct QiCutTavilyExtractedPage {
    url: String,
    title: String,
    text: String,
}

#[derive(Debug, Serialize)]
struct QiCutTavilyFailedPage {
    url: String,
    why: String,
}

pub fn qicut_tavily_search(
    services: &QiCutServiceStore,
    service_id: &str,
    queries: &[String],
    depth: Option<&str>,
) -> Result<Value, String> {
    qicut_tavily_validate_service(services, service_id)?;
    if queries.is_empty() || queries.len() > QICUT_TAVILY_MAX_INPUT_ITEMS {
        return Err(format!(
            "query must contain 1-{QICUT_TAVILY_MAX_INPUT_ITEMS} search phrases"
        ));
    }
    let depth = depth.unwrap_or("basic");
    if !matches!(depth, "basic" | "advanced") {
        return Err("search_depth must be basic or advanced".to_owned());
    }

    let queries = queries
        .iter()
        .map(|query| query.trim())
        .filter(|query| !query.is_empty())
        .map(|query| {
            if query.chars().count() > QICUT_TAVILY_MAX_QUERY_CHARS
                || query.chars().any(char::is_control)
            {
                Err(format!(
                    "each query must contain at most {QICUT_TAVILY_MAX_QUERY_CHARS} printable characters"
                ))
            } else {
                Ok(query.to_owned())
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if queries.is_empty() {
        return Err("query must contain at least one non-empty search phrase".to_owned());
    }

    let (requested, ignored) = queries.split_at(queries.len().min(QICUT_TAVILY_MAX_QUERIES));
    let mut searches = Vec::with_capacity(requested.len());
    for query in requested {
        let body = json!({
            "query": query,
            "search_depth": depth,
            "max_results": QICUT_TAVILY_HITS_PER_QUERY,
            "topic": "general"
        });
        let response = qicut_tavily_post(services, service_id, "/search", &body)?;
        let results = response
            .get("results")
            .and_then(Value::as_array)
            .ok_or_else(|| "Tavily search response has no results array".to_owned())?;
        searches.push(QiCutTavilySearchRow {
            query: query.clone(),
            hits: results
                .iter()
                .filter_map(qicut_tavily_search_hit)
                .take(QICUT_TAVILY_HITS_PER_QUERY)
                .collect(),
        });
    }

    if searches.len() == 1 && ignored.is_empty() {
        let row = searches.remove(0);
        Ok(json!({
            "provider": "tavily",
            "query": row.query,
            "hits": row.hits
        }))
    } else {
        Ok(json!({
            "provider": "tavily",
            "searches": searches,
            "ignored": ignored
        }))
    }
}

pub fn qicut_tavily_extract(
    services: &QiCutServiceStore,
    service_id: &str,
    urls: &[String],
) -> Result<Value, String> {
    qicut_tavily_validate_service(services, service_id)?;
    if urls.is_empty() || urls.len() > QICUT_TAVILY_MAX_INPUT_ITEMS {
        return Err(format!(
            "url must contain 1-{QICUT_TAVILY_MAX_INPUT_ITEMS} web addresses"
        ));
    }
    let urls = urls
        .iter()
        .map(|url| url.trim())
        .filter(|url| !url.is_empty())
        .map(|url| {
            if qicut_tavily_page_url_is_valid(url) {
                Ok(url.to_owned())
            } else {
                Err(
                    "url entries must be valid HTTP or HTTPS addresses without credentials"
                        .to_owned(),
                )
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if urls.is_empty() {
        return Err("url must contain at least one web address".to_owned());
    }

    let (requested, ignored) = urls.split_at(urls.len().min(QICUT_TAVILY_MAX_URLS));
    let body = json!({
        "urls": requested,
        "format": "markdown",
        "extract_depth": "basic"
    });
    let response = qicut_tavily_post(services, service_id, "/extract", &body)?;
    let mut pages = Vec::new();
    let mut failed = Vec::new();
    if let Some(results) = response.get("results").and_then(Value::as_array) {
        for result in results {
            let Some(url) = result.get("url").and_then(Value::as_str) else {
                continue;
            };
            if !requested.iter().any(|requested_url| requested_url == url)
                || !qicut_tavily_page_url_is_valid(url)
            {
                continue;
            }
            let raw_content = result
                .get("raw_content")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let (title, text) = qicut_tavily_markdown(raw_content);
            if text.is_empty() {
                failed.push(QiCutTavilyFailedPage {
                    url: url.to_owned(),
                    why: "Tavily read no text from it.".to_owned(),
                });
            } else {
                pages.push(QiCutTavilyExtractedPage {
                    url: url.to_owned(),
                    title,
                    text: qicut_tavily_truncate(&text, QICUT_TAVILY_MAX_PAGE_CHARS),
                });
            }
        }
    } else {
        return Err("Tavily extract response has no results array".to_owned());
    }

    if let Some(results) = response.get("failed_results").and_then(Value::as_array) {
        for result in results {
            let Some(url) = result.get("url").and_then(Value::as_str) else {
                continue;
            };
            if !requested.iter().any(|requested_url| requested_url == url)
                || pages.iter().any(|page| page.url == url)
                || failed.iter().any(|page| page.url == url)
            {
                continue;
            }
            failed.push(QiCutTavilyFailedPage {
                url: url.to_owned(),
                why: qicut_tavily_text(result.get("error"), 300)
                    .trim()
                    .to_owned(),
            });
        }
    }
    for url in requested {
        if !pages.iter().any(|page| page.url == *url) && !failed.iter().any(|page| page.url == *url)
        {
            failed.push(QiCutTavilyFailedPage {
                url: url.clone(),
                why: "Tavily read no text from it.".to_owned(),
            });
        }
    }
    if pages.is_empty() {
        return Err(format!(
            "Tavily extracted no pages: {}",
            failed
                .iter()
                .map(|page| format!("{}: {}", page.url, page.why))
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }
    Ok(json!({
        "provider": "tavily",
        "pages": pages,
        "failed": failed,
        "ignored": ignored
    }))
}

fn qicut_tavily_validate_service(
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
        .map_err(|error| format!("configured Tavily API URL is invalid: {error}"))?;
    if base.scheme() != "https"
        || base.host_str() != Some(QICUT_TAVILY_API_HOST)
        || base.port().is_some()
        || !base.username().is_empty()
        || base.password().is_some()
        || !matches!(base.path(), "" | "/")
        || base.query().is_some()
        || base.fragment().is_some()
    {
        return Err(
            "the selected service must use the exact HTTPS origin https://api.tavily.com"
                .to_owned(),
        );
    }
    if !service.has_key {
        return Err("the selected Tavily service has no saved API key".to_owned());
    }
    Ok(())
}

fn qicut_tavily_post(
    services: &QiCutServiceStore,
    service_id: &str,
    path: &str,
    body: &Value,
) -> Result<Value, String> {
    let body = serde_json::to_vec(body)
        .map_err(|error| format!("Tavily request could not be serialized: {error}"))?;
    if body.len() > 64 << 10 {
        return Err("Tavily request exceeded the 64 KiB request limit".to_owned());
    }
    let headers = [
        ("Accept".to_owned(), "application/json".to_owned()),
        ("Content-Type".to_owned(), "application/json".to_owned()),
        ("Authorization".to_owned(), "Bearer {key}".to_owned()),
    ];
    let response = services
        .call_bounded(
            service_id,
            QiCutServiceRequest {
                method: "POST",
                path,
                headers: &headers,
                content_type: Some("application/json"),
                body: Some(&body),
                response_completion: None,
            },
            QICUT_TAVILY_RESPONSE_LIMIT,
        )
        .map_err(|error| error.to_string())?;
    if !(200..300).contains(&response.status) {
        let status = response.status;
        return Err(if matches!(status, 432 | 433) {
            "Tavily account balance or usage limit was reached".to_owned()
        } else {
            format!("Tavily API returned HTTP {status}")
        });
    }
    serde_json::from_slice(&response.body)
        .map_err(|error| format!("Tavily API returned invalid JSON: {error}"))
}

fn qicut_tavily_search_hit(result: &Value) -> Option<QiCutTavilySearchHit> {
    let url = result.get("url").and_then(Value::as_str)?;
    if !qicut_tavily_page_url_is_valid(url) {
        return None;
    }
    let published_at = result
        .get("published_date")
        .map(|value| qicut_tavily_text(Some(value), 128))
        .filter(|value| !value.is_empty());
    Some(QiCutTavilySearchHit {
        title: qicut_tavily_text(result.get("title"), 512),
        url: url.to_owned(),
        published_at,
        excerpt: qicut_tavily_text(result.get("content"), QICUT_TAVILY_MAX_EXCERPT_CHARS),
    })
}

pub(super) fn qicut_tavily_page_url_is_valid(value: &str) -> bool {
    if value.len() > 4096 || value.chars().any(char::is_control) {
        return false;
    }
    let Ok(url) = Url::parse(value) else {
        return false;
    };
    let standard_port = match url.scheme() {
        "http" => 80,
        "https" => 443,
        _ => return false,
    };
    if !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some_and(|port| port != standard_port)
    {
        return false;
    }
    let Some(host) = url.host_str() else {
        return false;
    };
    let host = host
        .trim_matches(['[', ']'])
        .trim_end_matches('.')
        .to_ascii_lowercase();
    if matches!(
        host.as_str(),
        "localhost" | "localhost.localdomain" | "local" | "internal" | "lan" | "home.arpa"
    ) || [
        ".localhost",
        ".local",
        ".internal",
        ".lan",
        ".test",
        ".invalid",
    ]
    .iter()
    .any(|suffix| host.ends_with(suffix))
    {
        return false;
    }
    if let Ok(address) = host.parse::<IpAddr>() {
        return qicut_tavily_public_ip(address);
    }
    host.contains('.')
}

fn qicut_tavily_public_ip(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => qicut_tavily_public_ipv4(address),
        IpAddr::V6(address) => {
            if let Some(mapped) = address.to_ipv4_mapped() {
                return qicut_tavily_public_ipv4(mapped);
            }
            !address.is_loopback()
                && !address.is_unspecified()
                && !address.is_multicast()
                && !address.is_unique_local()
                && !address.is_unicast_link_local()
        }
    }
}

fn qicut_tavily_public_ipv4(address: Ipv4Addr) -> bool {
    let [first, second, third, _] = address.octets();
    !(address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || address.is_broadcast()
        || address.is_unspecified()
        || address.is_multicast()
        || (first == 100 && (64..=127).contains(&second))
        || (first == 192 && second == 0 && (third == 0 || third == 2))
        || (first == 198 && (second == 18 || second == 19 || second == 51))
        || (first == 203 && second == 0 && third == 113)
        || first >= 240)
}

fn qicut_tavily_markdown(markdown: &str) -> (String, String) {
    let mut lines = markdown.trim().lines();
    let first = lines.next().unwrap_or_default().trim();
    let level = first
        .chars()
        .take_while(|character| *character == '#')
        .count();
    if (1..=2).contains(&level) && first.chars().nth(level).is_some_and(char::is_whitespace) {
        let title = first[level..].trim().to_owned();
        let text = lines.collect::<Vec<_>>().join("\n").trim().to_owned();
        (
            qicut_tavily_truncate(&title, 512),
            qicut_tavily_clean_page_text(&text),
        )
    } else {
        (String::new(), qicut_tavily_clean_page_text(markdown))
    }
}

fn qicut_tavily_clean_page_text(value: &str) -> String {
    value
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
        .collect::<String>()
        .trim()
        .to_owned()
}

fn qicut_tavily_truncate(value: &str, max_chars: usize) -> String {
    let mut characters = value.chars();
    let mut result = characters.by_ref().take(max_chars).collect::<String>();
    if characters.next().is_some() {
        result.push('…');
    }
    result
}

fn qicut_tavily_text(value: Option<&Value>, max_chars: usize) -> String {
    let Some(value) = value.and_then(Value::as_str) else {
        return String::new();
    };
    let normalized = value.split_whitespace().collect::<Vec<_>>().join(" ");
    qicut_tavily_truncate(&normalized, max_chars)
}

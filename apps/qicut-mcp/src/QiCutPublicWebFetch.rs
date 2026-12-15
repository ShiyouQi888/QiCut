//! Read bounded public web pages without a browser and retain them as project research files.

use std::{
    cell::RefCell,
    fs,
    io::Write,
    net::IpAddr,
    path::{Path, PathBuf},
    time::Duration,
};

use html5ever::{
    tendril::StrTendril,
    tokenizer::{
        BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts, states,
    },
};
use qicut_core::qicut_acquire_project_lock;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::Builder;
use ureq::unversioned::{
    resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
    transport::{DefaultConnector, NextTimeout},
};
use ureq::{Agent, config::Config};
use url::{Host, Url};

const QICUT_PUBLIC_WEB_MAX_INPUT_URLS: usize = 32;
const QICUT_PUBLIC_WEB_MAX_PAGES: usize = 3;
const QICUT_PUBLIC_WEB_MAX_REDIRECTS: usize = 5;
const QICUT_PUBLIC_WEB_MAX_PAGE_BYTES: u64 = 5 << 20;
const QICUT_PUBLIC_WEB_MAX_RETURN_CHARS: usize = 20_000;
const QICUT_PUBLIC_WEB_EXCERPT_CHARS: usize = 400;
const QICUT_PUBLIC_WEB_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Serialize)]
struct QiCutPublicWebPage {
    src: String,
    url: String,
    title: String,
    chars: usize,
    head: String,
    text: String,
}

#[derive(Debug, Serialize)]
struct QiCutPublicWebFailure {
    url: String,
    why: String,
}

#[derive(Debug)]
struct QiCutPublicOnlyResolver;

impl Resolver for QiCutPublicOnlyResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let resolved = DefaultResolver::default().resolve(uri, config, timeout)?;
        let mut public_addresses = self.empty();
        for address in resolved.iter() {
            if qicut_public_ip_is_global(address.ip()) {
                public_addresses.push(*address);
            }
        }
        if public_addresses.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(public_addresses)
    }
}

#[derive(Default)]
struct QiCutPublicWebText {
    body: String,
    title: String,
    title_active: bool,
    skipped_elements: Vec<String>,
}

struct QiCutPublicWebTokenSink {
    text: RefCell<QiCutPublicWebText>,
}

impl TokenSink for QiCutPublicWebTokenSink {
    type Handle = ();

    fn process_token(&self, token: Token, _line_number: u64) -> TokenSinkResult<Self::Handle> {
        let mut text = self.text.borrow_mut();
        match token {
            Token::TagToken(tag) if tag.kind == TagKind::StartTag => {
                let name = tag.name.to_string();
                if name == "title" {
                    text.title_active = true;
                    return TokenSinkResult::RawData(states::Rcdata);
                }
                if text.title_active {
                    return TokenSinkResult::Continue;
                }
                if !text.skipped_elements.is_empty() {
                    if !tag.self_closing && !qicut_public_web_void_element(&name) {
                        text.skipped_elements.push(name.clone());
                    }
                    return if name == "script" {
                        TokenSinkResult::RawData(states::ScriptData)
                    } else if name == "style" {
                        TokenSinkResult::RawData(states::Rawtext)
                    } else {
                        TokenSinkResult::Continue
                    };
                }
                if qicut_public_web_skipped_element(&name) {
                    if !tag.self_closing && !qicut_public_web_void_element(&name) {
                        text.skipped_elements.push(name.clone());
                    }
                    return if name == "script" {
                        TokenSinkResult::RawData(states::ScriptData)
                    } else if matches!(name.as_str(), "style" | "iframe") {
                        TokenSinkResult::RawData(states::Rawtext)
                    } else {
                        TokenSinkResult::Continue
                    };
                }
                if let Some(level) = name
                    .strip_prefix('h')
                    .and_then(|level| level.parse::<u8>().ok())
                    .filter(|level| (1..=6).contains(level))
                {
                    text.body.push_str("\n\n");
                    text.body.push_str(&"#".repeat(usize::from(level)));
                    text.body.push(' ');
                } else if name == "li" {
                    text.body.push_str("\n- ");
                } else if name == "br" {
                    text.body.push('\n');
                } else if qicut_public_web_block_element(&name) {
                    text.body.push_str("\n\n");
                }
            }
            Token::TagToken(tag) if tag.kind == TagKind::EndTag => {
                let name = tag.name.to_string();
                if name == "title" {
                    text.title_active = false;
                    return TokenSinkResult::Continue;
                }
                if !text.skipped_elements.is_empty() {
                    if let Some(index) = text
                        .skipped_elements
                        .iter()
                        .rposition(|element| element == &name)
                    {
                        text.skipped_elements.truncate(index);
                    }
                    return TokenSinkResult::Continue;
                }
                if qicut_public_web_block_element(&name) || qicut_public_web_heading(&name) {
                    text.body.push_str("\n\n");
                }
            }
            Token::CharacterTokens(characters) => {
                if text.title_active {
                    text.title.push_str(&characters);
                } else if text.skipped_elements.is_empty() {
                    text.body.push_str(&characters);
                }
            }
            Token::DoctypeToken(_)
            | Token::CommentToken(_)
            | Token::NullCharacterToken
            | Token::EOFToken
            | Token::ParseError(_)
            | Token::TagToken(_) => {}
        }
        TokenSinkResult::Continue
    }
}

struct QiCutFetchedPage {
    display_url: String,
    title: String,
    text: String,
}

/// Fetch up to three public pages, save their bounded text under project assets, and return text to the AI caller.
pub fn qicut_public_web_fetch(project_root: &Path, urls: &[String]) -> Result<Value, String> {
    if urls.is_empty() || urls.len() > QICUT_PUBLIC_WEB_MAX_INPUT_URLS {
        return Err(format!(
            "url must contain 1-{QICUT_PUBLIC_WEB_MAX_INPUT_URLS} web addresses"
        ));
    }

    let urls = urls
        .iter()
        .map(|url| url.trim())
        .filter(|url| !url.is_empty())
        .map(|url| qicut_public_web_validate_url(url).map(|_| url.to_owned()))
        .collect::<Result<Vec<_>, _>>()?;
    if urls.is_empty() {
        return Err("url must contain at least one web address".to_owned());
    }

    let (requested, ignored) = urls.split_at(urls.len().min(QICUT_PUBLIC_WEB_MAX_PAGES));
    let agent = qicut_public_web_agent();
    let mut fetched = Vec::with_capacity(requested.len());
    let mut failed = Vec::new();
    for url in requested {
        match qicut_public_web_read_page(&agent, url) {
            Ok(page) => fetched.push(page),
            Err(why) => failed.push(QiCutPublicWebFailure {
                url: qicut_public_web_display_url(url),
                why,
            }),
        }
    }
    if fetched.is_empty() {
        return Err(format!(
            "could not read any public page: {}",
            failed
                .iter()
                .map(|page| format!("{}: {}", page.url, page.why))
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }

    let _project_lock = qicut_acquire_project_lock(project_root)
        .map_err(|error| format!("could not lock the QiCut project: {error}"))?;
    let fetch_directory = qicut_public_web_fetch_directory(project_root)?;
    let mut pages = Vec::with_capacity(fetched.len());
    for page in fetched {
        let source_hash = qicut_public_web_hash(page.display_url.as_bytes());
        let markdown = qicut_public_web_markdown(&page.display_url, &page.title, &page.text);
        let content_hash = qicut_public_web_hash(markdown.as_bytes());
        let file_name = format!("page-{}-{}.md", &source_hash[..16], &content_hash[..16]);
        let path = fetch_directory.join(&file_name);
        qicut_public_web_write_once(&path, markdown.as_bytes())?;
        let preview = qicut_public_web_truncate(&page.text, QICUT_PUBLIC_WEB_MAX_RETURN_CHARS);
        let head = qicut_public_web_truncate(&page.text, QICUT_PUBLIC_WEB_EXCERPT_CHARS);
        pages.push(QiCutPublicWebPage {
            src: format!("assets/fetch/{file_name}"),
            url: page.display_url,
            title: page.title,
            chars: page.text.chars().count(),
            head,
            text: preview,
        });
    }

    Ok(json!({
        "provider": "public_web",
        "pages": pages,
        "failed": failed,
        "ignored": ignored.iter().map(|url| qicut_public_web_display_url(url)).collect::<Vec<_>>()
    }))
}

fn qicut_public_web_agent() -> Agent {
    let config = Config::builder()
        .proxy(None)
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(QICUT_PUBLIC_WEB_TIMEOUT))
        .build();
    Agent::with_parts(config, DefaultConnector::new(), QiCutPublicOnlyResolver)
}

fn qicut_public_web_read_page(agent: &Agent, url: &str) -> Result<QiCutFetchedPage, String> {
    let requested_url = qicut_public_web_validate_url(url)?;
    let mut current = requested_url.clone();
    for redirect_count in 0..=QICUT_PUBLIC_WEB_MAX_REDIRECTS {
        qicut_public_web_validate_url(current.as_str())?;
        let response = agent
            .get(current.as_str())
            .header(
                "accept",
                "text/html,application/xhtml+xml,text/plain,text/markdown;q=0.9,*/*;q=0.5",
            )
            .header("user-agent", "QiCut public page reader/1.0")
            .call()
            .map_err(|_| "page request failed".to_owned())?;
        let status = response.status().as_u16();
        if (300..400).contains(&status) {
            if redirect_count == QICUT_PUBLIC_WEB_MAX_REDIRECTS {
                return Err("page redirected too many times".to_owned());
            }
            let location = response
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok())
                .ok_or_else(|| "redirect did not include a valid Location header".to_owned())?;
            current = current
                .join(location)
                .map_err(|error| format!("redirect URL is invalid: {error}"))?;
            qicut_public_web_validate_url(current.as_str())?;
            continue;
        }
        if !(200..300).contains(&status) {
            return Err(format!("page answered HTTP {status}"));
        }

        let content_type = response
            .headers()
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .split(';')
            .next()
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        if !content_type.is_empty()
            && !matches!(
                content_type.as_str(),
                "text/html"
                    | "application/xhtml+xml"
                    | "text/plain"
                    | "text/markdown"
                    | "text/x-markdown"
            )
        {
            return Err(format!("page is not readable text ({content_type})"));
        }

        let bytes = response
            .into_body()
            .with_config()
            .limit(QICUT_PUBLIC_WEB_MAX_PAGE_BYTES)
            .read_to_vec()
            .map_err(|_| "page body could not be read within the 5 MiB limit".to_owned())?;
        let html = String::from_utf8_lossy(&bytes);
        let (title, text) = if content_type == "text/plain"
            || content_type.contains("markdown")
            || (!content_type.is_empty() && !content_type.contains("html"))
        {
            (String::new(), qicut_public_web_normalize_text(&html))
        } else {
            qicut_public_web_extract_html(&html)
        };
        if text.is_empty() {
            return Err("page has no readable text".to_owned());
        }
        let display_url = qicut_public_web_display_url(current.as_str());
        return Ok(QiCutFetchedPage {
            display_url,
            title,
            text,
        });
    }
    Err("page redirected too many times".to_owned())
}

fn qicut_public_web_validate_url(value: &str) -> Result<Url, String> {
    if value.len() > 8_192 || value.chars().any(char::is_control) {
        return Err("web address must contain at most 8192 printable bytes".to_owned());
    }
    let mut url = Url::parse(value).map_err(|_| "not a valid web address".to_owned())?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return Err("only public HTTP/HTTPS pages on their standard ports are read".to_owned());
    }
    let host = url
        .host()
        .ok_or_else(|| "web address has no host".to_owned())?;
    match host {
        Host::Ipv4(ip) if !qicut_public_ip_is_global(IpAddr::V4(ip)) => {
            return Err(
                "private, loopback, link-local, and reserved addresses are refused".to_owned(),
            );
        }
        Host::Ipv6(ip) if !qicut_public_ip_is_global(IpAddr::V6(ip)) => {
            return Err(
                "private, loopback, link-local, and reserved addresses are refused".to_owned(),
            );
        }
        Host::Domain(domain) => {
            let domain = domain.trim_end_matches('.').to_ascii_lowercase();
            if !domain.contains('.')
                || [
                    "localhost",
                    "local",
                    "internal",
                    "lan",
                    "home.arpa",
                    "test",
                    "invalid",
                ]
                .iter()
                .any(|suffix| domain == *suffix || domain.ends_with(&format!(".{suffix}")))
            {
                return Err("internal or single-label hosts are refused".to_owned());
            }
        }
        _ => {}
    }
    url.set_fragment(None);
    Ok(url)
}

fn qicut_public_ip_is_global(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !(ip.is_private()
                || ip.is_loopback()
                || ip.is_link_local()
                || ip.is_broadcast()
                || ip.is_multicast()
                || ip.is_unspecified()
                || a == 0
                || (a == 100 && (64..=127).contains(&b))
                || (a == 192 && b == 0 && c == 0)
                || (a == 192 && b == 0 && c == 2)
                || (a == 192 && b == 88 && c == 99)
                || (a == 198 && (b == 18 || b == 19))
                || (a == 198 && b == 51 && c == 100)
                || (a == 203 && b == 0 && c == 113)
                || a >= 224)
        }
        IpAddr::V6(ip) => {
            let segments = ip.segments();
            let first = segments[0];
            let mapped = ip.to_ipv4_mapped();
            mapped.is_none()
                && !ip.is_loopback()
                && !ip.is_unspecified()
                && !ip.is_multicast()
                && first & 0xfe00 != 0xfc00
                && first & 0xffc0 != 0xfe80
                && first & 0xe000 == 0x2000
                && !(segments[0] == 0x2001 && segments[1] <= 0x01ff)
                && first != 0x2002
                && !(first == 0x3fff && segments[1] & 0xf000 == 0)
        }
    }
}

fn qicut_public_web_extract_html(html: &str) -> (String, String) {
    let sink = QiCutPublicWebTokenSink {
        text: RefCell::new(QiCutPublicWebText::default()),
    };
    let tokenizer = Tokenizer::new(sink, TokenizerOpts::default());
    let input = BufferQueue::default();
    input.push_back(StrTendril::from(html));
    let _ = tokenizer.feed(&input);
    tokenizer.end();
    let parsed = tokenizer.sink.text.into_inner();
    (
        qicut_public_web_truncate(&qicut_public_web_normalize_text(&parsed.title), 500),
        qicut_public_web_normalize_text(&parsed.body),
    )
}

fn qicut_public_web_normalize_text(value: &str) -> String {
    let mut output =
        String::with_capacity(value.len().min(QICUT_PUBLIC_WEB_MAX_PAGE_BYTES as usize));
    let mut previous_blank = true;
    for line in value.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            if !previous_blank && !output.is_empty() {
                output.push_str("\n\n");
            }
            previous_blank = true;
            continue;
        }
        if !output.is_empty() && !output.ends_with("\n\n") {
            output.push('\n');
        }
        output.push_str(&line);
        previous_blank = false;
    }
    output.trim().to_owned()
}

fn qicut_public_web_skipped_element(name: &str) -> bool {
    matches!(
        name,
        "script"
            | "style"
            | "noscript"
            | "svg"
            | "template"
            | "iframe"
            | "head"
            | "nav"
            | "footer"
            | "aside"
            | "button"
            | "select"
    )
}

fn qicut_public_web_block_element(name: &str) -> bool {
    matches!(
        name,
        "p" | "div"
            | "section"
            | "article"
            | "header"
            | "main"
            | "blockquote"
            | "pre"
            | "table"
            | "tr"
            | "ul"
            | "ol"
            | "dl"
            | "dt"
            | "dd"
            | "figure"
            | "figcaption"
            | "hr"
    )
}

fn qicut_public_web_heading(name: &str) -> bool {
    matches!(name, "h1" | "h2" | "h3" | "h4" | "h5" | "h6")
}

fn qicut_public_web_void_element(name: &str) -> bool {
    matches!(
        name,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn qicut_public_web_markdown(url: &str, title: &str, text: &str) -> String {
    let mut markdown = format!("Source URL: {url}\n\n");
    if !title.is_empty() {
        markdown.push_str("# ");
        markdown.push_str(&title.replace(['\r', '\n'], " "));
        markdown.push_str("\n\n");
    }
    markdown.push_str(text.trim());
    markdown.push('\n');
    markdown
}

fn qicut_public_web_fetch_directory(project_root: &Path) -> Result<PathBuf, String> {
    let root_metadata = fs::symlink_metadata(project_root)
        .map_err(|error| format!("could not inspect project folder: {error}"))?;
    if !root_metadata.is_dir() || root_metadata.file_type().is_symlink() {
        return Err("QiCut project folder is not a regular directory".to_owned());
    }
    let assets = project_root.join("assets");
    qicut_public_web_ensure_directory(&assets)?;
    let fetch = assets.join("fetch");
    qicut_public_web_ensure_directory(&fetch)?;
    Ok(fetch)
}

fn qicut_public_web_ensure_directory(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => Ok(()),
        Ok(_) => Err(format!(
            "project research path is not a regular directory: {}",
            path.display()
        )),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => fs::create_dir(path)
            .map_err(|error| format!("could not create project research folder: {error}")),
        Err(error) => Err(format!(
            "could not inspect project research folder: {error}"
        )),
    }
}

fn qicut_public_web_write_once(path: &Path, bytes: &[u8]) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                return Err("existing project research path is not a regular file".to_owned());
            }
            return qicut_public_web_read_existing(path, bytes);
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            return Err(format!("could not inspect project research file: {error}"));
        }
    }

    let directory = path
        .parent()
        .ok_or_else(|| "project research file has no parent folder".to_owned())?;
    let mut temporary = Builder::new()
        .prefix(".qicut-web-fetch-")
        .tempfile_in(directory)
        .map_err(|error| format!("could not stage project research file: {error}"))?;
    temporary
        .write_all(bytes)
        .and_then(|()| temporary.as_file().sync_all())
        .map_err(|error| format!("could not write project research file: {error}"))?;
    match temporary.persist_noclobber(path) {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
            qicut_public_web_read_existing(path, bytes)
        }
        Err(error) => Err(format!(
            "could not commit project research file: {}",
            error.error
        )),
    }
}

fn qicut_public_web_read_existing(path: &Path, expected: &[u8]) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path)
        .map_err(|error| format!("could not inspect existing project research file: {error}"))?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("existing project research path is not a regular file".to_owned());
    }
    let existing = fs::read(path)
        .map_err(|error| format!("could not verify existing project research file: {error}"))?;
    if existing == expected {
        Ok(())
    } else {
        Err("project research file content conflicts with its stable ID".to_owned())
    }
}

fn qicut_public_web_display_url(value: &str) -> String {
    match qicut_public_web_validate_url(value) {
        Ok(mut url) => {
            url.set_fragment(None);
            if url.query().is_some() {
                let safe_pairs = url
                    .query_pairs()
                    .map(|(key, value)| {
                        let safe_value = if qicut_public_web_query_key_is_sensitive(&key) {
                            "[redacted]".to_owned()
                        } else {
                            value.into_owned()
                        };
                        (key.into_owned(), safe_value)
                    })
                    .collect::<Vec<_>>();
                let mut query = url.query_pairs_mut();
                query.clear();
                for (key, value) in safe_pairs {
                    query.append_pair(&key, &value);
                }
            }
            url.to_string()
        }
        Err(_) => "[invalid public URL]".to_owned(),
    }
}

fn qicut_public_web_query_key_is_sensitive(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "token",
        "secret",
        "password",
        "passwd",
        "authorization",
        "auth",
        "signature",
        "credential",
        "session",
        "cookie",
        "api_key",
        "apikey",
        "access_key",
        "accesskey",
        "jwt",
        "code",
    ]
    .iter()
    .any(|sensitive| key == *sensitive || key.contains(sensitive))
}

fn qicut_public_web_hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn qicut_public_web_truncate(value: &str, maximum: usize) -> String {
    let mut output = value.chars().take(maximum).collect::<String>();
    if value.chars().count() > maximum {
        output.push('…');
    }
    output
}

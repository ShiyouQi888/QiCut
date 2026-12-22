//! Shared validation and fingerprints for caller-supplied public video references.

use std::collections::HashSet;

use sha2::{Digest, Sha256};
use url::{Host, Url};

pub(super) const QICUT_PUBLIC_VIDEO_REFERENCE_URL_LIMIT: usize = 10;
pub(super) const QICUT_PUBLIC_VIDEO_REFERENCE_URL_BYTES_LIMIT: usize = 8 << 10;
pub(super) const QICUT_PUBLIC_VIDEO_REFERENCE_URL_TOTAL_BYTES_LIMIT: usize = 64 << 10;

pub(super) fn qicut_normalize_public_video_reference_urls(
    urls: &[String],
) -> Result<Vec<String>, String> {
    if urls.len() > QICUT_PUBLIC_VIDEO_REFERENCE_URL_LIMIT {
        return Err(format!(
            "at most {QICUT_PUBLIC_VIDEO_REFERENCE_URL_LIMIT} public video URLs are allowed"
        ));
    }
    let mut normalized = Vec::with_capacity(urls.len());
    let mut total_input_bytes = 0usize;
    let mut total_bytes = 0usize;
    for raw in urls {
        if raw.len() > QICUT_PUBLIC_VIDEO_REFERENCE_URL_BYTES_LIMIT
            || raw.chars().any(char::is_control)
        {
            return Err("each reference video URL must be at most 8192 printable bytes".to_owned());
        }
        total_input_bytes = total_input_bytes
            .checked_add(raw.len())
            .ok_or_else(|| "reference video URLs exceed the aggregate byte limit".to_owned())?;
        if total_input_bytes > QICUT_PUBLIC_VIDEO_REFERENCE_URL_TOTAL_BYTES_LIMIT {
            return Err("reference video URLs exceed the 64 KiB aggregate limit".to_owned());
        }
        let url = Url::parse(raw)
            .map_err(|_| "reference video URLs must be absolute public HTTPS URLs".to_owned())?;
        let host = url
            .host_str()
            .ok_or_else(|| "reference video URLs must have a public DNS host".to_owned())?;
        let domain = host.trim_end_matches('.');
        let lower_domain = domain.to_ascii_lowercase();
        if url.scheme() != "https"
            || !url.username().is_empty()
            || url.password().is_some()
            || url.fragment().is_some()
            || url.port_or_known_default() != Some(443)
            || !matches!(url.host(), Some(Host::Domain(_)))
            || !lower_domain.contains('.')
            || [
                "localhost",
                "localdomain",
                "local",
                "internal",
                "intranet",
                "test",
                "example",
                "invalid",
                "lan",
                "home",
                "corp",
                "private",
                "home.arpa",
                "onion",
            ]
            .iter()
            .any(|suffix| lower_domain == *suffix || lower_domain.ends_with(&format!(".{suffix}")))
        {
            return Err(
                "reference video URLs must use public HTTPS DNS hosts without credentials, fragments, or nonstandard ports"
                    .to_owned(),
            );
        }
        let value = url.to_string();
        if value.len() > QICUT_PUBLIC_VIDEO_REFERENCE_URL_BYTES_LIMIT {
            return Err(
                "each normalized reference video URL must be at most 8192 bytes".to_owned(),
            );
        }
        total_bytes = total_bytes
            .checked_add(value.len())
            .ok_or_else(|| "reference video URLs exceed the aggregate byte limit".to_owned())?;
        if total_bytes > QICUT_PUBLIC_VIDEO_REFERENCE_URL_TOTAL_BYTES_LIMIT {
            return Err("reference video URLs exceed the 64 KiB aggregate limit".to_owned());
        }
        normalized.push(value);
    }
    if normalized.iter().collect::<HashSet<_>>().len() != normalized.len() {
        return Err("reference video URLs must be unique after URL normalization".to_owned());
    }
    Ok(normalized)
}

pub(super) fn qicut_public_video_reference_url_sha256s(
    urls: &[String],
) -> Result<Vec<String>, String> {
    qicut_normalize_public_video_reference_urls(urls).map(|urls| {
        urls.iter()
            .map(|url| format!("{:x}", Sha256::digest(url.as_bytes())))
            .collect()
    })
}

pub(super) fn qicut_public_video_reference_url_hashes_are_valid(hashes: &[String]) -> bool {
    hashes.len() <= QICUT_PUBLIC_VIDEO_REFERENCE_URL_LIMIT
        && hashes.iter().all(|hash| {
            hash.len() == 64
                && hash
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        })
        && hashes.iter().collect::<HashSet<_>>().len() == hashes.len()
}

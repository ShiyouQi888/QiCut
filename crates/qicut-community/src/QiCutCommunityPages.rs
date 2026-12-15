//! Verified metadata and poster previews for OpenFilm community page packages.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutCommunityPageItem {
    /// Exact, versioned package ID accepted by `media.community_preview` and page application.
    pub id: String,
    pub community_asset_id: String,
    pub source_id: String,
    pub category: String,
    pub revision: String,
    pub version: u64,
    pub name: BTreeMap<String, String>,
    pub about: String,
    pub tags: Vec<String>,
    pub by: String,
    pub group_id: String,
    pub group_name: BTreeMap<String, String>,
    pub group_by: String,
    pub license: Option<String>,
    pub duration_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slots: Option<u8>,
    pub package_file_count: usize,
    pub package_size_bytes: u64,
    pub poster_file_size_bytes: u64,
    pub poster_file_sha256: String,
    /// True when QiCut has a native page-application operation for this category.
    pub native_application_supported: bool,
}

#[derive(Clone, Debug)]
pub(super) struct QiCutCommunityPageRecord {
    pub item: QiCutCommunityPageItem,
    pub poster_sha256: String,
    pub poster_bytes: u64,
    pub saved_file: super::QiCutCommunityBlobManifest,
    pub overlay_file: Option<super::QiCutCommunityBlobManifest>,
    /// Catalog-pinned files available to the bounded native template importer.
    pub package_files: BTreeMap<String, super::QiCutCommunityBlobManifest>,
}

pub(super) fn qicut_decode_community_page_item(
    raw: &Value,
    source_id: &str,
    category: &str,
    packs: &HashMap<String, super::QiCutCommunityPack>,
    group_origins: &mut HashMap<String, bool>,
) -> Result<QiCutCommunityPageRecord, String> {
    if !matches!(category, "effect" | "transition" | "template") {
        return Err("community page category is unsupported".to_owned());
    }
    let version = super::qicut_required_u64(raw, "version", "community page version")?;
    if version == 0 || version > 9_007_199_254_740_991 {
        return Err("community page version must be positive".to_owned());
    }
    let revision = super::qicut_required_sha(raw, "revision", "community page revision")?;
    let by = super::qicut_required_string(raw, "by", 39, "community page creator")?;
    if !super::qicut_valid_creator(&by) {
        return Err("community page creator is invalid".to_owned());
    }
    let name = super::qicut_required_localized_names(raw.get("name"), "community page name")?;
    let about = super::qicut_required_string(raw, "about", 300, "community page description")?;
    let tags = super::qicut_decode_tags(raw.get("tags"))?;
    let duration_ms = super::qicut_required_u64(raw, "durationMs", "community page duration")?;
    if duration_ms == 0 || duration_ms > 3_600_000 {
        return Err("community page duration must be positive and at most one hour".to_owned());
    }

    let files = raw
        .get("files")
        .and_then(Value::as_object)
        .ok_or_else(|| "community page package files are missing".to_owned())?;
    let slots = if category == "template" {
        let slots = raw
            .get("slots")
            .and_then(Value::as_u64)
            .filter(|slots| *slots <= 24)
            .ok_or_else(|| "community template slots must be an integer from 0 to 24".to_owned())?
            as u8;
        let mut page_file_count = 0usize;
        for name in files.keys() {
            if name == "saved.json" || name == "poster.jpg" || name == "preview.mp4" {
                continue;
            }
            let Some(rest) = name.strip_prefix("files/") else {
                return Err("community template contains an unexpected file path".to_owned());
            };
            let Some((slug, extension)) = rest.rsplit_once('.') else {
                return Err("community template contains an invalid page filename".to_owned());
            };
            if slug.is_empty()
                || slug.len() > 31
                || !slug
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
                || !slug.as_bytes()[0].is_ascii_lowercase() && !slug.as_bytes()[0].is_ascii_digit()
                || !matches!(extension, "html" | "jpg")
            {
                return Err("community template contains an invalid page filename".to_owned());
            }
            page_file_count += 1;
        }
        if page_file_count > 29 {
            return Err("community template contains more than 29 page files".to_owned());
        }
        Some(slots)
    } else {
        None
    };

    let required = if category == "template" {
        ["saved.json", "poster.jpg", "preview.mp4"]
            .into_iter()
            .collect::<Vec<_>>()
    } else {
        [
            "saved.json",
            "files/overlay.html",
            "poster.jpg",
            "preview.mp4",
        ]
        .into_iter()
        .collect::<Vec<_>>()
    };
    if required.iter().any(|key| !files.contains_key(*key)) {
        return Err("community page package is missing a required file".to_owned());
    }
    let expected_count = if category == "template" {
        files.keys().filter(|key| key.starts_with("files/")).count() + 3
    } else {
        4
    };
    if files.len() != expected_count {
        return Err("community page package contains an unexpected file".to_owned());
    }

    let mut package_size_bytes = 0u64;
    let mut poster = None;
    let mut saved = None;
    let mut overlay = None;
    let mut package_files = BTreeMap::new();
    for (file_name, file) in files {
        let manifest =
            super::qicut_decode_community_blob(file, super::QICUT_COMMUNITY_MAX_FILE_BYTES)?;
        package_size_bytes = package_size_bytes
            .checked_add(manifest.bytes)
            .ok_or_else(|| "community page package size exceeds the supported range".to_owned())?;
        if file_name == "poster.jpg" {
            poster = Some(manifest.clone());
        } else if file_name == "saved.json" {
            saved = Some(manifest.clone());
        } else if file_name == "files/overlay.html" {
            overlay = Some(manifest.clone());
        }
        package_files.insert(file_name.clone(), manifest);
    }
    let poster = poster.ok_or_else(|| "community page poster is missing".to_owned())?;
    let saved_file = saved.ok_or_else(|| "community page saved.json is missing".to_owned())?;
    let overlay_file = if category == "template" {
        None
    } else {
        Some(overlay.ok_or_else(|| "community page overlay.html is missing".to_owned())?)
    };

    let (group_id, group_name, group_by, license) = if let Some(pack) = packs.get(source_id) {
        if !pack.by.eq_ignore_ascii_case(&by) || !pack.item_ids.iter().any(|item| item == source_id)
        {
            return Err(
                "community page pack creator or membership does not match its item".to_owned(),
            );
        }
        (
            format!("{}/{}", pack.by.to_lowercase(), pack.id),
            pack.name.clone(),
            pack.by.clone(),
            pack.license.clone(),
        )
    } else {
        (
            format!("{}/{}", by.to_lowercase(), source_id.replace('/', "-")),
            name.clone(),
            by.clone(),
            None,
        )
    };
    let is_pack_group = packs.contains_key(source_id);
    match group_origins.get(&group_id) {
        Some(true) if is_pack_group => {}
        Some(_) => return Err("community catalog contains a duplicate page group ID".to_owned()),
        None => {
            group_origins.insert(group_id.clone(), is_pack_group);
        }
    }

    let id = format!("community/v1/{source_id}-v{version}-{revision}");
    Ok(QiCutCommunityPageRecord {
        item: QiCutCommunityPageItem {
            id: id.clone(),
            community_asset_id: id,
            source_id: source_id.to_owned(),
            category: category.to_owned(),
            revision,
            version,
            name,
            about,
            tags,
            by,
            group_id,
            group_name,
            group_by,
            license,
            duration_ms,
            slots,
            package_file_count: files.len(),
            package_size_bytes,
            poster_file_size_bytes: poster.bytes,
            poster_file_sha256: poster.sha256.clone(),
            native_application_supported: true,
        },
        poster_sha256: poster.sha256,
        poster_bytes: poster.bytes,
        saved_file,
        overlay_file,
        package_files,
    })
}

pub(super) fn qicut_validate_community_page_saved_json(
    bytes: &[u8],
    expected_duration_ms: u64,
) -> Result<(), String> {
    let saved: Value = serde_json::from_slice(bytes)
        .map_err(|_| "community page saved.json is not valid JSON".to_owned())?;
    if saved.get("version").and_then(Value::as_u64) != Some(2)
        || saved.get("kind").and_then(Value::as_str) != Some("clip")
        || saved.get("durationMs").and_then(Value::as_u64) != Some(expected_duration_ms)
        || saved
            .get("clip")
            .and_then(Value::as_object)
            .and_then(|clip| clip.get("src"))
            .and_then(Value::as_str)
            != Some("overlay.html")
    {
        return Err(
            "community effect/transition saved.json does not match the validated page schema"
                .to_owned(),
        );
    }
    Ok(())
}

pub(super) fn qicut_community_page_search_text(item: &QiCutCommunityPageItem) -> String {
    item.name
        .values()
        .cloned()
        .chain(item.tags.iter().cloned())
        .chain([
            item.about.clone(),
            item.by.clone(),
            item.group_id.clone(),
            item.group_by.clone(),
            item.category.clone(),
            item.source_id.replace(['/', '-'], " "),
        ])
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

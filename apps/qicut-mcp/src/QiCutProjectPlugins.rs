//! Bounded, read-only discovery for OpenFilm-shaped project plugins.
//!
//! This module reads metadata and Agent Skill markdown only. It never loads HTML,
//! JavaScript, package scripts, stdio commands, or plugin-provided MCP headers.

use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use qicut_services::QiCutServiceSummary;
use serde::Serialize;
use serde_json::{Map, Value, json};
use url::Url;

const QICUT_PLUGIN_ID_MAX_BYTES: usize = 32;
const QICUT_PLUGIN_SKILL_NAME_MAX_BYTES: usize = 64;
const QICUT_PROJECT_PLUGIN_MAX_COUNT: usize = 64;
const QICUT_PROJECT_PLUGIN_MAX_ENTRIES: usize = 256;
const QICUT_PROJECT_PLUGIN_FILE_MAX_BYTES: u64 = 64 * 1024;
const QICUT_PROJECT_PLUGIN_TOTAL_MAX_BYTES: u64 = 8 * 1024 * 1024;
const QICUT_PROJECT_PLUGIN_SKILL_MAX_BYTES: u64 = 512 * 1024;
const QICUT_PROJECT_PLUGIN_SKILL_MAX_COUNT: usize = 64;
const QICUT_PROJECT_PLUGIN_SKILL_TOTAL_MAX_COUNT: usize = 256;

#[derive(Clone, Debug, Serialize)]
pub struct QiCutProjectPluginListing {
    pub plugins: Vec<QiCutProjectPlugin>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutProjectPlugin {
    pub id: String,
    pub title: Value,
    pub summary: Value,
    pub about: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    pub details: Value,
    pub examples: Value,
    pub profile: Value,
    pub skills: Vec<String>,
    pub requires: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workbench: Option<String>,
    pub tab: Value,
    pub mcp_servers: Vec<QiCutProjectPluginMcpServer>,
    pub root_skill_available: bool,
    pub nested_skills: Vec<String>,
    pub has_index_html: bool,
    pub has_package_json: bool,
    pub runtime_supported: bool,
    pub unsupported_features: Vec<&'static str>,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutProjectPluginMcpServer {
    pub name: String,
    pub transport: &'static str,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connector_id: Option<String>,
    pub headers_present_but_ignored: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

/// Discover plugin metadata beside project-local skills without executing plugin code.
pub fn qicut_list_project_plugins(
    project_root: &Path,
    services: &[QiCutServiceSummary],
) -> Result<QiCutProjectPluginListing, String> {
    let Some(skills_root) = super::qicut_project_skills::qicut_project_skills_root(project_root)
    else {
        return Ok(QiCutProjectPluginListing {
            plugins: Vec::new(),
            truncated: false,
        });
    };

    let entries = fs::read_dir(&skills_root).map_err(|error| error.to_string())?;
    let mut directories = entries
        .filter_map(Result::ok)
        .take(QICUT_PROJECT_PLUGIN_MAX_ENTRIES + 1)
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    let mut truncated = directories.len() > QICUT_PROJECT_PLUGIN_MAX_ENTRIES;
    directories.truncate(QICUT_PROJECT_PLUGIN_MAX_ENTRIES);
    directories.sort();

    let mut plugins = Vec::new();
    let mut total_bytes = 0_u64;
    let mut nested_skill_count = 0_usize;
    for directory in directories {
        if plugins.len() >= QICUT_PROJECT_PLUGIN_MAX_COUNT
            || total_bytes >= QICUT_PROJECT_PLUGIN_TOTAL_MAX_BYTES
        {
            truncated = true;
            break;
        }
        let Some(id) = directory.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if !qicut_plugin_id_is_valid(id) {
            continue;
        }
        let Some(plugin_folder) = qicut_safe_directory(&skills_root, &directory) else {
            continue;
        };
        let Some(manifest_path) = qicut_safe_file(&plugin_folder, "openfilm.json") else {
            continue;
        };
        let Some(manifest_bytes) =
            qicut_read_bounded(&manifest_path, QICUT_PROJECT_PLUGIN_FILE_MAX_BYTES)
        else {
            continue;
        };
        if total_bytes.saturating_add(manifest_bytes.len() as u64)
            > QICUT_PROJECT_PLUGIN_TOTAL_MAX_BYTES
        {
            truncated = true;
            continue;
        }
        let Ok(manifest) = serde_json::from_slice::<Value>(&manifest_bytes) else {
            continue;
        };
        let title = qicut_localized_strings(manifest.get("title"), 300);
        if title.is_empty() {
            continue;
        }
        total_bytes += manifest_bytes.len() as u64;

        let mcp_servers = if let Some(config_path) = qicut_safe_file(&plugin_folder, ".mcp.json") {
            if let Some(config_bytes) =
                qicut_read_bounded(&config_path, QICUT_PROJECT_PLUGIN_FILE_MAX_BYTES)
            {
                if total_bytes.saturating_add(config_bytes.len() as u64)
                    <= QICUT_PROJECT_PLUGIN_TOTAL_MAX_BYTES
                {
                    total_bytes += config_bytes.len() as u64;
                    serde_json::from_slice::<Value>(&config_bytes)
                        .ok()
                        .map(|config| qicut_plugin_mcp_servers(&config, services))
                        .unwrap_or_default()
                } else {
                    truncated = true;
                    Vec::new()
                }
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };

        let skills = qicut_slug_array(manifest.get("skills"));
        let (nested_skills, nested_skills_truncated) = qicut_existing_nested_skills(
            &plugin_folder,
            &skills,
            QICUT_PROJECT_PLUGIN_SKILL_TOTAL_MAX_COUNT
                .saturating_sub(nested_skill_count)
                .min(QICUT_PROJECT_PLUGIN_SKILL_MAX_COUNT),
        );
        nested_skill_count = nested_skill_count.saturating_add(nested_skills.len());
        truncated |= nested_skills_truncated;
        let root_skill_available = qicut_plugin_skill_file(&plugin_folder).is_some();
        let has_index_html = qicut_safe_file(&plugin_folder, "index.html").is_some();
        let has_package_json = qicut_safe_file(&plugin_folder, "package.json").is_some();
        let workbench = manifest
            .get("workbench")
            .and_then(Value::as_str)
            .filter(|name| qicut_plugin_id_is_valid(name))
            .map(str::to_owned);
        let mut unsupported_features = Vec::new();
        if has_index_html || has_package_json || workbench.is_some() {
            unsupported_features.push("browser_workbench_runtime");
        }
        if has_package_json {
            unsupported_features.push("package_commands_and_scripts");
        }
        if has_index_html {
            unsupported_features.push("html_entrypoint");
        }
        if mcp_servers.iter().any(|server| server.transport == "stdio") {
            unsupported_features.push("local_stdio_processes");
        }

        plugins.push(QiCutProjectPlugin {
            id: id.to_owned(),
            title: Value::Object(title),
            summary: Value::Object(qicut_localized_strings(manifest.get("summary"), 300)),
            about: qicut_trimmed_string(manifest.get("about"), 200),
            icon: manifest
                .get("icon")
                .and_then(Value::as_str)
                .filter(|icon| qicut_icon_is_valid(icon))
                .map(str::to_owned),
            details: Value::Object(qicut_localized_strings(manifest.get("details"), 1000)),
            examples: qicut_examples(manifest.get("examples")),
            profile: qicut_profile(&manifest),
            skills,
            requires: qicut_slug_array(manifest.get("requires")),
            workbench,
            tab: qicut_tab(manifest.get("tab")),
            mcp_servers,
            root_skill_available,
            nested_skills,
            has_index_html,
            has_package_json,
            runtime_supported: false,
            unsupported_features,
        });
    }
    Ok(QiCutProjectPluginListing { plugins, truncated })
}

/// Read an individual plugin's validated metadata by stable project-local plugin ID.
pub fn qicut_read_project_plugin(
    project_root: &Path,
    plugin_id: &str,
    services: &[QiCutServiceSummary],
) -> Result<Option<QiCutProjectPlugin>, String> {
    if !qicut_plugin_id_is_valid(plugin_id) {
        return Ok(None);
    }
    let listing = qicut_list_project_plugins(project_root, services)?;
    Ok(listing
        .plugins
        .into_iter()
        .find(|plugin| plugin.id == plugin_id))
}

/// Read one plugin-contributed Agent Skill. `skill_name == "root"` reads plugin/SKILL.md.
pub fn qicut_read_project_plugin_skill(
    project_root: &Path,
    plugin_id: &str,
    skill_name: &str,
) -> Result<Option<String>, String> {
    if !qicut_plugin_id_is_valid(plugin_id)
        || (skill_name != "root" && !qicut_plugin_skill_name_is_valid(skill_name))
    {
        return Ok(None);
    }
    let listing = qicut_list_project_plugins(project_root, &[])?;
    let Some(plugin) = listing.plugins.iter().find(|plugin| plugin.id == plugin_id) else {
        return Ok(None);
    };
    if (skill_name == "root" && !plugin.root_skill_available)
        || (skill_name != "root" && !plugin.nested_skills.iter().any(|name| name == skill_name))
    {
        return Ok(None);
    }
    let Some(skills_root) = super::qicut_project_skills::qicut_project_skills_root(project_root)
    else {
        return Ok(None);
    };
    let Some(plugin_folder) = qicut_safe_directory(&skills_root, &skills_root.join(plugin_id))
    else {
        return Ok(None);
    };

    if skill_name == "root" {
        let Some(path) = qicut_plugin_skill_file(&plugin_folder) else {
            return Ok(None);
        };
        return Ok(
            qicut_read_bounded(&path, QICUT_PROJECT_PLUGIN_SKILL_MAX_BYTES)
                .and_then(|bytes| String::from_utf8(bytes).ok()),
        );
    }

    let Some(plugin_skills) = qicut_safe_directory(&plugin_folder, &plugin_folder.join("skills"))
    else {
        return Ok(None);
    };
    let Some(skill_folder) = qicut_safe_directory(&plugin_skills, &plugin_skills.join(skill_name))
    else {
        return Ok(None);
    };
    let Some(path) = qicut_plugin_skill_file(&skill_folder) else {
        return Ok(None);
    };
    Ok(
        qicut_read_bounded(&path, QICUT_PROJECT_PLUGIN_SKILL_MAX_BYTES)
            .and_then(|bytes| String::from_utf8(bytes).ok()),
    )
}

fn qicut_safe_directory(root: &Path, requested: &Path) -> Option<PathBuf> {
    let metadata = fs::symlink_metadata(requested).ok()?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return None;
    }
    let canonical = fs::canonicalize(requested).ok()?;
    canonical.starts_with(root).then_some(canonical)
}

fn qicut_safe_file(parent: &Path, file_name: &str) -> Option<PathBuf> {
    let requested = parent.join(file_name);
    let metadata = fs::symlink_metadata(&requested).ok()?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return None;
    }
    let canonical_parent = fs::canonicalize(parent).ok()?;
    let canonical = fs::canonicalize(requested).ok()?;
    canonical.starts_with(canonical_parent).then_some(canonical)
}

fn qicut_plugin_skill_file(parent: &Path) -> Option<PathBuf> {
    let path = qicut_safe_file(parent, "SKILL.md")?;
    (fs::metadata(&path).ok()?.len() <= QICUT_PROJECT_PLUGIN_SKILL_MAX_BYTES).then_some(path)
}

fn qicut_read_bounded(path: &Path, maximum: u64) -> Option<Vec<u8>> {
    let metadata = fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() || metadata.file_type().is_symlink() || metadata.len() > maximum {
        return None;
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    fs::File::open(path)
        .ok()?
        .take(maximum.saturating_add(1))
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= maximum).then_some(bytes)
}

fn qicut_plugin_mcp_servers(
    config: &Value,
    services: &[QiCutServiceSummary],
) -> Vec<QiCutProjectPluginMcpServer> {
    let Some(servers) = config.get("mcpServers").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut output = Vec::new();
    for (name, server) in servers.iter().take(8) {
        if !qicut_server_name_is_valid(name) || !server.is_object() {
            continue;
        }
        match server.get("type").and_then(Value::as_str) {
            Some("http") => {
                let connector_id = server
                    .get("url")
                    .and_then(Value::as_str)
                    .and_then(qicut_safe_mcp_endpoint)
                    .and_then(|endpoint| {
                        services
                            .iter()
                            .find(|service| qicut_same_mcp_endpoint(&service.base_url, &endpoint))
                            .map(|service| service.id.clone())
                    });
                let reason = connector_id
                    .is_none()
                    .then_some("endpoint_not_configured_or_invalid");
                output.push(QiCutProjectPluginMcpServer {
                    name: name.clone(),
                    transport: "http",
                    available: connector_id.is_some(),
                    connector_id,
                    headers_present_but_ignored: server
                        .get("headers")
                        .and_then(Value::as_object)
                        .is_some_and(|headers| !headers.is_empty()),
                    reason,
                });
            }
            Some("stdio") => output.push(QiCutProjectPluginMcpServer {
                name: name.clone(),
                transport: "stdio",
                available: false,
                connector_id: None,
                headers_present_but_ignored: false,
                reason: Some("local_process_execution_is_unsupported"),
            }),
            _ => {}
        }
    }
    output
}

fn qicut_safe_mcp_endpoint(value: &str) -> Option<String> {
    if value.len() > 4096
        || value.chars().any(char::is_control)
        || value.chars().any(char::is_whitespace)
    {
        return None;
    }
    let authority = value.split_once("://")?.1.split(['/', '?', '#']).next()?;
    if authority.contains('@') {
        return None;
    }
    let mut url = Url::parse(value).ok()?;
    if !matches!(url.scheme(), "https" | "http")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.path().to_ascii_lowercase().contains("%2e")
        || url
            .path()
            .split('/')
            .any(|part| part == "." || part == "..")
        || (url.scheme() == "http" && !qicut_is_loopback_host(url.host_str()))
    {
        return None;
    }
    let path = url.path().trim_end_matches('/').to_owned();
    url.set_path(&path);
    Some(url.to_string().trim_end_matches('/').to_owned())
}

fn qicut_same_mcp_endpoint(configured: &str, manifest_endpoint: &str) -> bool {
    qicut_safe_mcp_endpoint(configured).as_deref() == Some(manifest_endpoint)
}

fn qicut_is_loopback_host(host: Option<&str>) -> bool {
    host.is_some_and(|host| {
        host.eq_ignore_ascii_case("localhost")
            || host
                .parse::<std::net::IpAddr>()
                .is_ok_and(|address| address.is_loopback())
    })
}

fn qicut_existing_nested_skills(
    plugin_folder: &Path,
    declared: &[String],
    remaining_limit: usize,
) -> (Vec<String>, bool) {
    if declared.is_empty() {
        return (Vec::new(), false);
    }
    if remaining_limit == 0 {
        return (Vec::new(), true);
    }
    let Some(skills_folder) = qicut_safe_directory(plugin_folder, &plugin_folder.join("skills"))
    else {
        return (Vec::new(), false);
    };
    let Ok(entries) = fs::read_dir(&skills_folder) else {
        return (Vec::new(), false);
    };
    let mut directories = entries
        .filter_map(Result::ok)
        .take(QICUT_PROJECT_PLUGIN_MAX_ENTRIES + 1)
        .collect::<Vec<_>>();
    let mut truncated = directories.len() > QICUT_PROJECT_PLUGIN_MAX_ENTRIES;
    directories.truncate(QICUT_PROJECT_PLUGIN_MAX_ENTRIES);
    let mut names = Vec::new();
    for entry in directories {
        let Some(name) = entry.file_name().into_string().ok() else {
            continue;
        };
        if !qicut_plugin_skill_name_is_valid(&name) || !declared.contains(&name) {
            continue;
        }
        let Some(folder) = qicut_safe_directory(&skills_folder, &entry.path()) else {
            continue;
        };
        if qicut_plugin_skill_file(&folder).is_none() {
            continue;
        }
        if names.len() >= remaining_limit {
            truncated = true;
            break;
        }
        names.push(name);
    }
    names.sort();
    (names, truncated)
}

fn qicut_plugin_id_is_valid(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= QICUT_PLUGIN_ID_MAX_BYTES
        && value.as_bytes()[0].is_ascii_lowercase()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn qicut_plugin_skill_name_is_valid(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= QICUT_PLUGIN_SKILL_NAME_MAX_BYTES
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn qicut_server_name_is_valid(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && (value.as_bytes()[0].is_ascii_lowercase() || value.as_bytes()[0].is_ascii_digit())
        && value.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' || byte == b'-'
        })
}

fn qicut_icon_is_valid(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 24
        && value.as_bytes()[0].is_ascii_lowercase()
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
}

fn qicut_localized_strings(value: Option<&Value>, maximum: usize) -> Map<String, Value> {
    let mut output = Map::new();
    let Some(values) = value.and_then(Value::as_object) else {
        return output;
    };
    for (language, text) in values {
        if !qicut_language_tag_is_valid(language) {
            continue;
        }
        let Some(text) = text.as_str() else {
            continue;
        };
        let text = qicut_sanitize_text(text, maximum);
        if !text.is_empty() {
            output.insert(language.clone(), Value::String(text));
        }
    }
    output
}

fn qicut_language_tag_is_valid(value: &str) -> bool {
    let mut parts = value.split('-');
    let Some(language) = parts.next() else {
        return false;
    };
    language.len() == 2
        && language.bytes().all(|byte| byte.is_ascii_lowercase())
        && parts.all(|part| {
            (2..=4).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_alphabetic())
        })
}

fn qicut_trimmed_string(value: Option<&Value>, maximum: usize) -> String {
    value
        .and_then(Value::as_str)
        .map(|text| qicut_sanitize_text(text, maximum))
        .unwrap_or_default()
}

fn qicut_sanitize_text(text: &str, maximum: usize) -> String {
    let text = text
        .chars()
        .filter(|character| {
            !character.is_control()
                && !matches!(*character as u32, 0x202A..=0x202E | 0x2066..=0x2069)
        })
        .collect::<String>();
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(maximum)
        .collect()
}

fn qicut_slug_array(value: Option<&Value>) -> Vec<String> {
    let Some(values) = value.and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut output = BTreeSet::new();
    for value in values.iter().filter_map(Value::as_str).take(64) {
        if qicut_plugin_skill_name_is_valid(value) {
            output.insert(value.to_owned());
        }
    }
    output.into_iter().collect()
}

fn qicut_examples(value: Option<&Value>) -> Value {
    let Some(languages) = value.and_then(Value::as_object) else {
        return json!({});
    };
    let mut output = Map::new();
    for (language, examples) in languages {
        if !qicut_language_tag_is_valid(language) {
            continue;
        }
        let Some(examples) = examples.as_array() else {
            continue;
        };
        let mut accepted = Vec::new();
        for example in examples.iter().take(4) {
            if let Some(text) = example.as_str() {
                let say = qicut_sanitize_text(text, 200);
                if !say.is_empty() {
                    accepted.push(Value::String(say));
                }
            } else if let Some(object) = example.as_object() {
                let say = qicut_trimmed_string(object.get("say"), 200);
                if say.is_empty() {
                    continue;
                }
                let does = qicut_trimmed_string(object.get("does"), 200);
                accepted.push(if does.is_empty() {
                    Value::String(say)
                } else {
                    json!({"say": say, "does": does})
                });
            }
        }
        if !accepted.is_empty() {
            output.insert(language.clone(), Value::Array(accepted));
        }
    }
    Value::Object(output)
}

fn qicut_profile(manifest: &Value) -> Value {
    let mut profile = Map::new();
    if let Some(category) = manifest.get("category").and_then(Value::as_str)
        && ["material", "edit", "picture", "sound", "recipe", "tool"].contains(&category)
    {
        profile.insert("category".to_owned(), Value::String(category.to_owned()));
    }
    for field in ["difficulty", "ease"] {
        if let Some(value) = manifest
            .get(field)
            .and_then(Value::as_u64)
            .filter(|value| (1..=5).contains(value))
        {
            profile.insert(field.to_owned(), json!(value));
        }
    }
    if let Some(cost) = manifest.get("cost").and_then(Value::as_str)
        && ["free", "generation"].contains(&cost)
    {
        profile.insert("cost".to_owned(), Value::String(cost.to_owned()));
    }
    let audience = qicut_localized_strings(manifest.get("audience"), 300);
    if !audience.is_empty() {
        profile.insert("audience".to_owned(), Value::Object(audience));
    }
    Value::Object(profile)
}

fn qicut_tab(value: Option<&Value>) -> Value {
    if value == Some(&Value::Bool(true)) {
        return json!({"enabled": true});
    }
    let Some(value) = value.and_then(Value::as_object) else {
        return json!({"enabled": false});
    };
    let mut tab = Map::new();
    tab.insert("enabled".to_owned(), Value::Bool(true));
    let title = qicut_localized_strings(value.get("title"), 300);
    if !title.is_empty() {
        tab.insert("title".to_owned(), Value::Object(title));
    }
    if let Some(icon) = value
        .get("icon")
        .and_then(Value::as_str)
        .filter(|icon| qicut_icon_is_valid(icon))
    {
        tab.insert("icon".to_owned(), Value::String(icon.to_owned()));
    }
    Value::Object(tab)
}

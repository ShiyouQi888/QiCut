//! Bounded discovery and constrained package management for OpenFilm-shaped project plugins.
//!
//! Package installs and updates write metadata, Agent Skill markdown, and configured-service references.
//! This module never loads HTML, JavaScript, package scripts, stdio commands, or plugin-provided
//! MCP headers. Package writes hold the same project lock as transactional edits.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use qicut_services::{QiCutMcpStdioServer, QiCutMcpStdioStore, QiCutServiceSummary};
use serde::Serialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use url::Url;

#[path = "QiCutDeclarativeWorkbench.rs"]
pub mod qicut_declarative_workbench;

const QICUT_PLUGIN_ID_MAX_BYTES: usize = 32;
const QICUT_PLUGIN_SKILL_NAME_MAX_BYTES: usize = 64;
const QICUT_PROJECT_PLUGIN_MAX_COUNT: usize = 64;
const QICUT_PROJECT_PLUGIN_MAX_ENTRIES: usize = 256;
const QICUT_PROJECT_PLUGIN_FILE_MAX_BYTES: u64 = 64 * 1024;
const QICUT_PROJECT_PLUGIN_TOTAL_MAX_BYTES: u64 = 8 * 1024 * 1024;
const QICUT_PROJECT_PLUGIN_SKILL_MAX_BYTES: u64 = 512 * 1024;
const QICUT_PROJECT_PLUGIN_SKILL_MAX_COUNT: usize = 64;
const QICUT_PROJECT_PLUGIN_SKILL_TOTAL_MAX_COUNT: usize = 256;
const QICUT_PROJECT_PLUGIN_DISABLED_FILE: &str = ".qicut-disabled";

/// Borrowed, already bounded payload used by install and update operations.
pub struct QiCutProjectPluginPackage<'a> {
    pub plugin_id: &'a str,
    pub manifest_json: &'a str,
    pub root_skill: Option<&'a str>,
    pub nested_skills: &'a [(String, String)],
    pub mcp_servers: &'a [(String, String)],
    pub local_mcp_servers: &'a [(String, String)],
    pub services: &'a [QiCutServiceSummary],
    pub trusted_local_servers: &'a [QiCutMcpStdioServer],
}

/// Validate an OpenFilm-shaped plugin manifest without installing it or resolving external files.
pub fn qicut_validate_project_plugin_manifest_json(
    plugin_id: &str,
    manifest_json: &str,
) -> Result<Value, String> {
    if !qicut_plugin_id_is_valid(plugin_id) {
        return Err("plugin_id must be a lowercase slug of 1 through 32 characters".to_owned());
    }
    if manifest_json.len() > QICUT_PROJECT_PLUGIN_FILE_MAX_BYTES as usize {
        return Err("plugin manifest exceeds the 64 KiB limit".to_owned());
    }
    let manifest: Value = serde_json::from_str(manifest_json)
        .map_err(|error| format!("plugin manifest is invalid JSON: {error}"))?;
    if !manifest.is_object() {
        return Err("plugin manifest must be a JSON object".to_owned());
    }
    let title = qicut_localized_strings(manifest.get("title"), 300);
    if title.is_empty() {
        return Err("plugin manifest requires at least one localized title".to_owned());
    }
    let requires = qicut_plugin_requires(manifest.get("requires"))?;
    let native_workbench =
        qicut_declarative_workbench::QiCutDeclarativeWorkbench::qicut_parse(&manifest)?;
    let native_workbench_actions = native_workbench.as_ref().map_or_else(Vec::new, |workbench| {
        workbench
            .actions
            .iter()
            .map(|action| {
                json!({
                    "id": action.id,
                    "title": action.title,
                    "effect_count": action.effects.len(),
                    "animation_properties": action.animations.iter().map(|animation| animation.property).collect::<Vec<_>>(),
                    "has_transform": action.transform.is_some()
                })
            })
            .collect()
    });
    Ok(json!({
        "valid": true,
        "plugin_id": plugin_id,
        "manifest_sha256": qicut_manifest_sha256(manifest_json.as_bytes()),
        "manifest_bytes": manifest_json.len(),
        "title": title,
        "category": qicut_trimmed_string(manifest.get("category"), 64),
        "workbench": manifest.get("workbench").and_then(Value::as_str),
        "requires": requires,
        "declared_skills": qicut_slug_array(manifest.get("skills")),
        "native_workbench_version": native_workbench.as_ref().map(|workbench| workbench.version),
        "native_workbench_actions": native_workbench_actions,
        "manifest_only": true,
        "package_install_still_checks_skills_and_mcp_bindings": true,
        "executable_code_supported": false
    }))
}

/// Read and validate a bounded plugin manifest from an explicit local developer path.
pub fn qicut_validate_project_plugin_manifest_file(
    plugin_id: &str,
    manifest_path: &Path,
) -> Result<Value, String> {
    let file = fs::File::open(manifest_path).map_err(|error| error.to_string())?;
    if !file
        .metadata()
        .map_err(|error| error.to_string())?
        .is_file()
    {
        return Err("plugin manifest path must name a regular file".to_owned());
    }
    let mut manifest_json = String::new();
    file.take(QICUT_PROJECT_PLUGIN_FILE_MAX_BYTES + 1)
        .read_to_string(&mut manifest_json)
        .map_err(|error| format!("plugin manifest could not be read as UTF-8: {error}"))?;
    qicut_validate_project_plugin_manifest_json(plugin_id, &manifest_json)
}

/// Return the stable, data-only authoring contract used by MCP and the native plugin loader.
pub fn qicut_project_plugin_sdk_schema() -> Result<Value, String> {
    let workbench_schema = serde_json::to_value(schemars::schema_for!(
        qicut_declarative_workbench::QiCutDeclarativeWorkbench
    ))
    .map_err(|error| format!("native workbench schema could not be serialized: {error}"))?;
    Ok(json!({
        "sdk_schema_version": 2,
        "manifest_file": "openfilm.json",
        "plugin_id": {"format": "lowercase-slug", "min_bytes": 1, "max_bytes": QICUT_PLUGIN_ID_MAX_BYTES},
        "manifest_max_bytes": QICUT_PROJECT_PLUGIN_FILE_MAX_BYTES,
        "required_manifest_fields": ["title"],
        "native_workbench": {
            "manifest_field": "native_workbench",
            "json_schema": workbench_schema,
            "supported_versions": [1, 2, 3, 4, 5],
            "max_actions": 32,
            "max_effects_per_action": 16,
            "max_animation_tracks_per_action": 16,
            "max_keyframes_per_track": 128,
            "max_transform_patches_per_action": 1
        },
        "validation_scope": "manifest_json_only; installation also validates package skills and MCP bindings",
        "executable_code_supported": false,
        "browser_runtime_required": false
    }))
}

/// Install a project-local package without running plugin-provided code.
pub fn qicut_install_project_plugin(
    project_root: &Path,
    package: QiCutProjectPluginPackage<'_>,
) -> Result<Value, String> {
    qicut_write_project_plugin_package(project_root, package, None)
}

/// Import an OpenFilm plugin folder by copying only its manifest, declared skills, and QiCut-bound MCP references.
/// Browser pages, scripts, process commands, package files, and arbitrary companions are ignored.
pub fn qicut_install_project_plugin_from_directory(
    project_root: &Path,
    source_directory: &Path,
    services: &[QiCutServiceSummary],
    trusted_local_servers: &[QiCutMcpStdioServer],
) -> Result<Value, String> {
    let source_metadata =
        fs::symlink_metadata(source_directory).map_err(|error| error.to_string())?;
    if !source_metadata.is_dir() || source_metadata.file_type().is_symlink() {
        return Err("plugin source must be a real local directory, not a symlink".to_owned());
    }
    let source_root = fs::canonicalize(source_directory).map_err(|error| error.to_string())?;
    let plugin_id = source_root
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "plugin source folder must have a valid UTF-8 name".to_owned())?;
    if !qicut_plugin_id_is_valid(plugin_id) {
        return Err(
            "plugin source folder name must be a lowercase slug of 1 through 32 characters"
                .to_owned(),
        );
    }

    let manifest_path = qicut_safe_file(&source_root, "openfilm.json")
        .ok_or_else(|| "plugin source folder has no safe openfilm.json".to_owned())?;
    let manifest_bytes = qicut_read_bounded(&manifest_path, QICUT_PROJECT_PLUGIN_FILE_MAX_BYTES)
        .ok_or_else(|| "plugin manifest is unsafe or exceeds the 64 KiB limit".to_owned())?;
    let manifest_json = String::from_utf8(manifest_bytes)
        .map_err(|error| format!("plugin manifest is not valid UTF-8: {error}"))?;
    let mut source_payload_bytes = manifest_json.len() as u64;
    let manifest: Value = serde_json::from_str(&manifest_json)
        .map_err(|error| format!("plugin manifest is invalid JSON: {error}"))?;

    let root_skill = qicut_read_plugin_skill_content(&source_root)?;
    if let Some(content) = &root_skill {
        source_payload_bytes = source_payload_bytes.saturating_add(content.len() as u64);
    }
    if source_payload_bytes > QICUT_PROJECT_PLUGIN_TOTAL_MAX_BYTES {
        return Err("plugin source package exceeds the 8 MiB total payload limit".to_owned());
    }
    let declared_skills = qicut_slug_array(manifest.get("skills"));
    if declared_skills.len() > QICUT_PROJECT_PLUGIN_SKILL_MAX_COUNT {
        return Err("plugin declares more than 64 nested skills".to_owned());
    }
    let mut nested_skills = Vec::with_capacity(declared_skills.len());
    for name in declared_skills {
        let skills_root = qicut_safe_directory(&source_root, &source_root.join("skills"))
            .ok_or_else(|| format!("plugin nested skill directory is missing or unsafe: {name}"))?;
        let skill_folder = qicut_safe_directory(&skills_root, &skills_root.join(&name))
            .ok_or_else(|| format!("plugin nested skill directory is missing or unsafe: {name}"))?;
        let content = qicut_read_plugin_skill_content(&skill_folder)?
            .ok_or_else(|| format!("plugin nested skill {name} has no SKILL.md"))?;
        source_payload_bytes = source_payload_bytes.saturating_add(content.len() as u64);
        if source_payload_bytes > QICUT_PROJECT_PLUGIN_TOTAL_MAX_BYTES {
            return Err("plugin source package exceeds the 8 MiB total payload limit".to_owned());
        }
        nested_skills.push((name, content));
    }

    let mut mcp_servers = Vec::new();
    let mut local_mcp_servers = Vec::new();
    let mcp_config_path = match fs::symlink_metadata(source_root.join(".mcp.json")) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => Some(
            qicut_safe_file(&source_root, ".mcp.json")
                .ok_or_else(|| "plugin .mcp.json is not a safe file".to_owned())?,
        ),
        Ok(_) => return Err("plugin .mcp.json must be a regular file, not a symlink".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.to_string()),
    };
    if let Some(config_path) = mcp_config_path {
        let bytes = qicut_read_bounded(&config_path, QICUT_PROJECT_PLUGIN_FILE_MAX_BYTES)
            .ok_or_else(|| "plugin .mcp.json is unsafe or exceeds the 64 KiB limit".to_owned())?;
        let config: Value = serde_json::from_slice(&bytes)
            .map_err(|error| format!("plugin .mcp.json is invalid JSON: {error}"))?;
        let servers = config
            .get("mcpServers")
            .and_then(Value::as_object)
            .ok_or_else(|| "plugin .mcp.json requires an mcpServers object".to_owned())?;
        if servers.len() > 8 {
            return Err("plugin .mcp.json exceeds the eight connector limit".to_owned());
        }
        for (name, server) in servers {
            if !qicut_server_name_is_valid(name) {
                return Err(format!("plugin MCP server name is invalid: {name}"));
            }
            match server.get("type").and_then(Value::as_str) {
                Some("http") => {
                    let endpoint = server
                        .get("url")
                        .and_then(Value::as_str)
                        .and_then(qicut_safe_mcp_endpoint)
                        .ok_or_else(|| {
                            format!("plugin MCP server {name} has an invalid endpoint")
                        })?;
                    let service = services
                        .iter()
                        .find(|service| qicut_same_mcp_endpoint(&service.base_url, &endpoint))
                        .ok_or_else(|| format!("plugin MCP server {name} must exactly match a configured QiCut service"))?;
                    mcp_servers.push((name.clone(), service.id.clone()));
                }
                Some("stdio") => {
                    let server_id = server
                        .get("qicutServerId")
                        .and_then(Value::as_str)
                        .ok_or_else(|| format!("plugin MCP server {name} uses a process command; bind a user-trusted QiCut server ID instead"))?;
                    if !trusted_local_servers
                        .iter()
                        .any(|trusted| trusted.id == server_id)
                    {
                        return Err(format!(
                            "plugin MCP server {name} references an untrusted QiCut server ID"
                        ));
                    }
                    local_mcp_servers.push((name.clone(), server_id.to_owned()));
                }
                _ => {
                    return Err(format!(
                        "plugin MCP server {name} uses an unsupported transport"
                    ));
                }
            }
        }
    }

    qicut_install_project_plugin(
        project_root,
        QiCutProjectPluginPackage {
            plugin_id,
            manifest_json: &manifest_json,
            root_skill: root_skill.as_deref(),
            nested_skills: &nested_skills,
            mcp_servers: &mcp_servers,
            local_mcp_servers: &local_mcp_servers,
            services,
            trusted_local_servers,
        },
    )
}

/// Replace an installed project plugin with a validated package and keep the prior package in the archive.
pub fn qicut_update_project_plugin(
    project_root: &Path,
    package: QiCutProjectPluginPackage<'_>,
    expected_manifest_sha256: &str,
) -> Result<Value, String> {
    qicut_write_project_plugin_package(project_root, package, Some(expected_manifest_sha256))
}

fn qicut_write_project_plugin_package(
    project_root: &Path,
    package: QiCutProjectPluginPackage<'_>,
    expected_manifest_sha256: Option<&str>,
) -> Result<Value, String> {
    let replace_existing = expected_manifest_sha256.is_some();
    let QiCutProjectPluginPackage {
        plugin_id,
        manifest_json,
        root_skill,
        nested_skills,
        mcp_servers,
        local_mcp_servers,
        services,
        trusted_local_servers,
    } = package;
    if !qicut_plugin_id_is_valid(plugin_id) {
        return Err("plugin_id must be a lowercase slug of 1 through 32 characters".to_owned());
    }
    if replace_existing && !expected_manifest_sha256.is_some_and(qicut_sha256_is_valid) {
        return Err("expected_manifest_sha256 must be a 64-character lowercase SHA-256".to_owned());
    }
    qicut_validate_project_plugin_manifest_json(plugin_id, manifest_json)?;
    let manifest: Value = serde_json::from_str(manifest_json)
        .map_err(|error| format!("plugin manifest is invalid JSON: {error}"))?;

    let declared_skills = qicut_slug_array(manifest.get("skills"));
    if nested_skills.len() > QICUT_PROJECT_PLUGIN_SKILL_MAX_COUNT {
        return Err("plugin package exceeds the 64 nested-skill limit".to_owned());
    }
    let mut nested_skill_names = BTreeSet::new();
    let mut package_bytes = manifest_json.len() as u64;
    for (name, content) in nested_skills {
        if !qicut_plugin_skill_name_is_valid(name) || !nested_skill_names.insert(name.as_str()) {
            return Err(format!(
                "plugin nested skill name is invalid or duplicated: {name}"
            ));
        }
        if !declared_skills.contains(name) {
            return Err(format!(
                "nested skill '{name}' is not declared by the plugin manifest"
            ));
        }
        if content.is_empty() || content.len() as u64 > QICUT_PROJECT_PLUGIN_SKILL_MAX_BYTES {
            return Err(format!(
                "nested skill '{name}' must be non-empty and at most 512 KiB"
            ));
        }
        package_bytes = package_bytes.saturating_add(content.len() as u64);
        if package_bytes > QICUT_PROJECT_PLUGIN_TOTAL_MAX_BYTES {
            return Err("plugin package exceeds the 8 MiB total payload limit".to_owned());
        }
    }
    if nested_skill_names.len() != declared_skills.len() {
        return Err(
            "every manifest-declared nested skill must be included in the package".to_owned(),
        );
    }
    if let Some(content) = root_skill {
        if content.is_empty() || content.len() as u64 > QICUT_PROJECT_PLUGIN_SKILL_MAX_BYTES {
            return Err("root skill must be non-empty and at most 512 KiB".to_owned());
        }
        package_bytes = package_bytes.saturating_add(content.len() as u64);
        if package_bytes > QICUT_PROJECT_PLUGIN_TOTAL_MAX_BYTES {
            return Err("plugin package exceeds the 8 MiB total payload limit".to_owned());
        }
    }

    if mcp_servers.len().saturating_add(local_mcp_servers.len()) > 8 {
        return Err("plugin package exceeds the 8 MCP connector limit".to_owned());
    }
    let mut connector_names = BTreeSet::new();
    let mut connector_map = serde_json::Map::new();
    for (server_name, service_id) in mcp_servers {
        if !qicut_server_name_is_valid(server_name) || !connector_names.insert(server_name.as_str())
        {
            return Err(format!(
                "plugin MCP server name is invalid or duplicated: {server_name}"
            ));
        }
        let service = services
            .iter()
            .find(|service| service.id == *service_id)
            .ok_or_else(|| format!("QiCut service '{service_id}' is not configured"))?;
        qicut_safe_mcp_endpoint(&service.base_url).ok_or_else(|| {
            format!("plugin MCP service '{service_id}' must use a safe HTTPS or loopback URL")
        })?;
        connector_map.insert(
            server_name.clone(),
            json!({"type": "http", "url": service.base_url}),
        );
    }
    for (server_name, server_id) in local_mcp_servers {
        if !qicut_server_name_is_valid(server_name) || !connector_names.insert(server_name.as_str())
        {
            return Err(format!(
                "plugin MCP server name is invalid or duplicated: {server_name}"
            ));
        }
        if !trusted_local_servers
            .iter()
            .any(|server| server.id == *server_id)
        {
            return Err(format!(
                "QiCut local MCP server '{server_id}' is not configured for this user"
            ));
        }
        connector_map.insert(
            server_name.clone(),
            json!({"type": "stdio", "qicutServerId": server_id}),
        );
    }
    let connector_json = if connector_map.is_empty() {
        None
    } else {
        Some(
            serde_json::to_string(&json!({"mcpServers": connector_map}))
                .map_err(|error| error.to_string())?,
        )
    };
    if let Some(config) = &connector_json {
        package_bytes = package_bytes.saturating_add(config.len() as u64);
    }
    if package_bytes > QICUT_PROJECT_PLUGIN_TOTAL_MAX_BYTES {
        return Err("plugin package exceeds the 8 MiB total payload limit".to_owned());
    }

    let project_root = fs::canonicalize(project_root).map_err(|error| error.to_string())?;
    let _project_lock =
        qicut_core::qicut_acquire_project_lock(&project_root).map_err(|error| error.to_string())?;
    let skills_root = qicut_project_plugin_skills_root_for_write(&project_root)?;
    let existing_entries = fs::read_dir(&skills_root)
        .map_err(|error| error.to_string())?
        .take(QICUT_PROJECT_PLUGIN_MAX_ENTRIES)
        .count();
    if !replace_existing && existing_entries >= QICUT_PROJECT_PLUGIN_MAX_ENTRIES {
        return Err("project skills directory has reached its 256-entry limit".to_owned());
    }
    let existing_plugins = qicut_list_project_plugins(&project_root, services)?;
    if existing_plugins.truncated {
        return Err(
            "project plugin scan is truncated; resolve the existing plugin limits first".to_owned(),
        );
    }
    let mut existing_plugin_disabled = false;
    if replace_existing {
        let Some(existing_plugin) = existing_plugins
            .plugins
            .iter()
            .find(|plugin| plugin.id == plugin_id)
        else {
            return Err(format!(
                "project plugin '{plugin_id}' was not found or is unsafe"
            ));
        };
        if Some(existing_plugin.manifest_sha256.as_str()) != expected_manifest_sha256 {
            return Err(
                "plugin manifest changed since it was inspected; inspect it again before updating"
                    .to_owned(),
            );
        }
        existing_plugin_disabled = !existing_plugin.enabled;
    }
    if !replace_existing && existing_plugins.plugins.len() >= QICUT_PROJECT_PLUGIN_MAX_COUNT {
        return Err("project has reached its 64-plugin limit".to_owned());
    }

    let destination = skills_root.join(plugin_id);
    if replace_existing {
        let existing_folder = qicut_safe_directory(&skills_root, &destination)
            .ok_or_else(|| format!("project plugin '{plugin_id}' was not found or is unsafe"))?;
        if qicut_safe_file(&existing_folder, "openfilm.json").is_none() {
            return Err(format!(
                "project plugin '{plugin_id}' has no safe OpenFilm manifest"
            ));
        }
    } else if fs::symlink_metadata(&destination).is_ok() {
        return Err(format!("project plugin '{plugin_id}' already exists"));
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let staging = skills_root.join(format!(".qicut-install-{plugin_id}-{nonce}"));
    fs::create_dir(&staging).map_err(|error| error.to_string())?;

    let write_result = (|| {
        if existing_plugin_disabled {
            qicut_write_plugin_package_file(
                &staging.join(QICUT_PROJECT_PLUGIN_DISABLED_FILE),
                &[],
            )?;
        }
        qicut_write_plugin_package_file(&staging.join("openfilm.json"), manifest_json.as_bytes())?;
        if let Some(content) = root_skill {
            qicut_write_plugin_package_file(&staging.join("SKILL.md"), content.as_bytes())?;
        }
        if let Some(config) = &connector_json {
            qicut_write_plugin_package_file(&staging.join(".mcp.json"), config.as_bytes())?;
        }
        for (name, content) in nested_skills {
            let folder = staging.join("skills").join(name);
            fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
            qicut_write_plugin_package_file(&folder.join("SKILL.md"), content.as_bytes())?;
        }
        Ok::<(), String>(())
    })();
    if let Err(error) = write_result {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }
    if replace_existing {
        let current_manifest = qicut_safe_directory(&skills_root, &destination)
            .and_then(|folder| qicut_safe_file(&folder, "openfilm.json"))
            .and_then(|path| qicut_read_bounded(&path, QICUT_PROJECT_PLUGIN_FILE_MAX_BYTES));
        let current_sha256 = current_manifest.as_deref().map(qicut_manifest_sha256);
        if current_sha256.as_deref() != expected_manifest_sha256 {
            let _ = fs::remove_dir_all(&staging);
            return Err(
                "plugin manifest changed during update; the existing package was left in place"
                    .to_owned(),
            );
        }
    }
    let archived_relative_path = if replace_existing {
        let archive_root = project_root.join(".qicut-plugin-archive");
        if let Err(error) = qicut_create_project_plugin_archive_root(&project_root, &archive_root) {
            let _ = fs::remove_dir_all(&staging);
            return Err(error);
        }
        let archive_name = format!("{plugin_id}-{nonce}");
        let archive = archive_root.join(&archive_name);
        if let Err(error) = fs::rename(&destination, &archive) {
            let _ = fs::remove_dir_all(&staging);
            return Err(format!(
                "could not archive the previous plugin package: {error}"
            ));
        }
        if let Err(error) = fs::rename(&staging, &destination) {
            let rollback = fs::rename(&archive, &destination);
            let _ = fs::remove_dir_all(&staging);
            return match rollback {
                Ok(()) => Err(format!(
                    "plugin update could not be committed; the previous package was restored: {error}"
                )),
                Err(rollback_error) => Err(format!(
                    "plugin update could not be committed ({error}); the previous package remains recoverable at .qicut-plugin-archive/{archive_name} because rollback failed ({rollback_error})"
                )),
            };
        }
        Some(format!(".qicut-plugin-archive/{archive_name}"))
    } else {
        if let Err(error) = fs::rename(&staging, &destination) {
            let _ = fs::remove_dir_all(&staging);
            return Err(error.to_string());
        }
        None
    };

    Ok(json!({
        "plugin_id": plugin_id,
        "installed": !replace_existing,
        "updated": replace_existing,
        "project_relative_path": format!("skills/{plugin_id}"),
        "previous_package_archived": archived_relative_path.is_some(),
        "archive_path": archived_relative_path,
        "root_skill_installed": root_skill.is_some(),
        "nested_skill_count": nested_skills.len(),
        "remote_mcp_server_count": connector_names.len(),
        "enabled": !existing_plugin_disabled,
        "native_workbench": manifest.get("workbench").and_then(Value::as_str).and_then(QiCutNativeWorkbench::from_id),
        "runtime_supported": false,
        "arbitrary_code_executed": false
    }))
}

/// Remove a project plugin from discovery while retaining its files in a project-local archive.
pub fn qicut_uninstall_project_plugin(
    project_root: &Path,
    plugin_id: &str,
) -> Result<Value, String> {
    if !qicut_plugin_id_is_valid(plugin_id) {
        return Err("plugin_id must be a lowercase slug of 1 through 32 characters".to_owned());
    }
    let project_root = fs::canonicalize(project_root).map_err(|error| error.to_string())?;
    let _project_lock =
        qicut_core::qicut_acquire_project_lock(&project_root).map_err(|error| error.to_string())?;
    let skills_root = qicut_project_skills_root(&project_root)
        .ok_or_else(|| "project skills directory does not exist or is unsafe".to_owned())?;
    let source = skills_root.join(plugin_id);
    let plugin_folder = qicut_safe_directory(&skills_root, &source)
        .ok_or_else(|| format!("project plugin '{plugin_id}' was not found or is unsafe"))?;
    if qicut_safe_file(&plugin_folder, "openfilm.json").is_none() {
        return Err(format!(
            "project directory '{plugin_id}' does not contain a safe OpenFilm plugin manifest"
        ));
    }

    let archive_root = project_root.join(".qicut-plugin-archive");
    qicut_create_project_plugin_archive_root(&project_root, &archive_root)?;
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_nanos();
    let archive_name = format!("{plugin_id}-{nonce}");
    let archive = archive_root.join(&archive_name);
    fs::rename(&plugin_folder, &archive).map_err(|error| error.to_string())?;
    Ok(json!({
        "plugin_id": plugin_id,
        "uninstalled": true,
        "archived_relative_path": format!(".qicut-plugin-archive/{archive_name}"),
        "archive_preserved": true
    }))
}

fn qicut_project_plugin_skills_root_for_write(project_root: &Path) -> Result<PathBuf, String> {
    let requested = project_root.join("skills");
    match fs::symlink_metadata(&requested) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => return Err("project skills path is not a safe directory".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(&requested).map_err(|error| error.to_string())?;
        }
        Err(error) => return Err(error.to_string()),
    }
    let canonical = fs::canonicalize(&requested).map_err(|error| error.to_string())?;
    if !canonical.starts_with(project_root) {
        return Err("project skills directory escapes the project root".to_owned());
    }
    Ok(canonical)
}

fn qicut_create_project_plugin_archive_root(
    project_root: &Path,
    archive_root: &Path,
) -> Result<(), String> {
    match fs::symlink_metadata(archive_root) {
        Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
        Ok(_) => return Err("plugin archive path is not a safe directory".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir(archive_root).map_err(|error| error.to_string())?;
        }
        Err(error) => return Err(error.to_string()),
    }
    let canonical = fs::canonicalize(archive_root).map_err(|error| error.to_string())?;
    if !canonical.starts_with(project_root) {
        return Err("plugin archive directory escapes the project root".to_owned());
    }
    Ok(())
}

fn qicut_write_plugin_package_file(path: &Path, content: &[u8]) -> Result<(), String> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    file.write_all(content).map_err(|error| error.to_string())
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutProjectPluginListing {
    pub plugins: Vec<QiCutProjectPlugin>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutProjectPlugin {
    pub id: String,
    pub enabled: bool,
    pub manifest_sha256: String,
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
    /// Built-in native workspace corresponding to a recognized workbench ID.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub native_workbench: Option<QiCutNativeWorkbench>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declarative_workbench: Option<qicut_declarative_workbench::QiCutDeclarativeWorkbench>,
    pub tab: Value,
    pub mcp_servers: Vec<QiCutProjectPluginMcpServer>,
    pub root_skill_available: bool,
    pub nested_skills: Vec<String>,
    pub has_index_html: bool,
    pub has_package_json: bool,
    pub runtime_supported: bool,
    pub unsupported_features: Vec<&'static str>,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum QiCutNativeWorkbench {
    Canvas,
    Screening,
    Color,
    Edit,
}

impl QiCutNativeWorkbench {
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "canvas" => Some(Self::Canvas),
            "screening" => Some(Self::Screening),
            "color" => Some(Self::Color),
            "edit" => Some(Self::Edit),
            _ => None,
        }
    }
}

/// Native workbenches available for installation into a project.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct QiCutBuiltinWorkbench {
    pub id: &'static str,
    pub title: &'static str,
    pub summary: &'static str,
    pub guidance: &'static str,
}

pub const QICUT_BUILTIN_WORKBENCHES: &[QiCutBuiltinWorkbench] = &[
    QiCutBuiltinWorkbench {
        id: "canvas",
        title: "Canvas",
        summary: "Arrange storyboards and references on the project canvas.",
        guidance: "Inspect the canvas before adding or connecting nodes. Use canvas.inspect and the canvas tools to organize shots and references. Ask for approval before paid generation.",
    },
    QiCutBuiltinWorkbench {
        id: "edit",
        title: "Edit",
        summary: "Edit clips and animation on the timeline.",
        guidance: "Inspect the project and timeline before editing. Use the current revision for changes and preview the result. Preserve existing tracks unless the user requests changes.",
    },
    QiCutBuiltinWorkbench {
        id: "color",
        title: "Color",
        summary: "Grade clips and inspect color scopes.",
        guidance: "Inspect the clip and color scopes before grading. Use the color tools to adjust or match grades and preview the result. Preserve the existing color transforms unless requested.",
    },
    QiCutBuiltinWorkbench {
        id: "screening",
        title: "Screening",
        summary: "Review playback and inspect the finished timeline.",
        guidance: "Inspect the timeline and use preview.render_frame to review requested moments. Report issues with timestamps and avoid modifying the edit during review.",
    },
];

/// Install an authored QiCut workbench package without overwriting existing project content.
pub fn qicut_install_builtin_workbench(project_root: &Path, id: &str) -> Result<Value, String> {
    let workbench = QICUT_BUILTIN_WORKBENCHES
        .iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| format!("Unknown QiCut native workbench: {id}"))?;
    let manifest = json!({
        "title": {"en": workbench.title},
        "summary": {"en": workbench.summary},
        "details": {"en": workbench.guidance},
        "workbench": workbench.id,
        "category": "tool",
        "cost": "free"
    })
    .to_string();
    let skill = format!(
        "---\nname: qicut-{}\ndescription: {}\n---\n\n# QiCut {}\n\n{}\n",
        workbench.id, workbench.summary, workbench.title, workbench.guidance
    );
    qicut_install_project_plugin(
        project_root,
        QiCutProjectPluginPackage {
            plugin_id: id,
            manifest_json: &manifest,
            root_skill: Some(&skill),
            nested_skills: &[],
            mcp_servers: &[],
            local_mcp_servers: &[],
            services: &[],
            trusted_local_servers: &[],
        },
    )
}

#[derive(Clone, Debug, Serialize)]
pub struct QiCutProjectPluginMcpServer {
    pub name: String,
    pub transport: &'static str,
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connector_id: Option<String>,
    pub headers_present_but_ignored: bool,
    pub environment_present_but_ignored: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

/// Resolve enabled project plugins in dependency order for an agent session.
/// Missing, disabled and cyclic dependencies are reported before any skills are read.
pub fn qicut_resolve_project_plugin_skills(
    project_root: &Path,
    requested: &[String],
) -> Result<Vec<(String, String, String)>, String> {
    let listing = qicut_list_project_plugins(project_root, &[])?;
    if listing.truncated {
        return Err(
            "Plugin listing was truncated; dependencies cannot be resolved reliably".to_owned(),
        );
    }
    let plugins = listing
        .plugins
        .into_iter()
        .map(|plugin| (plugin.id.clone(), plugin))
        .collect::<BTreeMap<_, _>>();
    let mut ordered = Vec::new();
    let mut visiting = BTreeSet::new();
    let mut visited = BTreeSet::new();
    fn visit(
        id: &str,
        plugins: &BTreeMap<String, QiCutProjectPlugin>,
        visiting: &mut BTreeSet<String>,
        visited: &mut BTreeSet<String>,
        ordered: &mut Vec<String>,
    ) -> Result<(), String> {
        if visited.contains(id) {
            return Ok(());
        }
        let plugin = plugins
            .get(id)
            .ok_or_else(|| format!("Missing required plugin: {id}"))?;
        if !plugin.enabled {
            return Err(format!("Required plugin is disabled: {id}"));
        }
        if !visiting.insert(id.to_owned()) {
            return Err(format!("Plugin dependency cycle at {id}"));
        }
        for dependency in &plugin.requires {
            visit(dependency, plugins, visiting, visited, ordered)?;
        }
        visiting.remove(id);
        visited.insert(id.to_owned());
        ordered.push(id.to_owned());
        Ok(())
    }
    for id in requested {
        visit(id, &plugins, &mut visiting, &mut visited, &mut ordered)?;
    }
    let mut result = Vec::new();
    let mut total_bytes = 0usize;
    for id in ordered {
        let plugin = &plugins[&id];
        let names = plugin
            .root_skill_available
            .then_some("root")
            .into_iter()
            .chain(plugin.nested_skills.iter().map(String::as_str));
        for name in names {
            if result.len() >= QICUT_PROJECT_PLUGIN_SKILL_TOTAL_MAX_COUNT {
                return Err("Resolved plugin skills exceed the 256 skill limit".to_owned());
            }
            let content = qicut_read_listed_plugin_skill(project_root, plugin, name)
                .ok_or_else(|| format!("Plugin skill disappeared: {id}/{name}"))?;
            total_bytes = total_bytes.saturating_add(content.len());
            if total_bytes > QICUT_PROJECT_PLUGIN_TOTAL_MAX_BYTES as usize {
                return Err("Resolved plugin skills exceed the 8 MiB limit".to_owned());
            }
            result.push((id.clone(), name.to_owned(), content));
        }
    }
    Ok(result)
}

/// Discover plugin metadata beside project-local skills without executing plugin code.
pub fn qicut_list_project_plugins(
    project_root: &Path,
    services: &[QiCutServiceSummary],
) -> Result<QiCutProjectPluginListing, String> {
    let local_servers = QiCutMcpStdioStore::for_current_user()
        .and_then(|store| {
            store.list().map(|servers| {
                servers
                    .into_iter()
                    .filter_map(|server| store.get(&server.id).ok())
                    .collect::<Vec<_>>()
            })
        })
        .unwrap_or_default();
    let Some(skills_root) = qicut_project_skills_root(project_root) else {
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
        let manifest_sha256 = qicut_manifest_sha256(&manifest_bytes);
        let requires = qicut_plugin_requires(manifest.get("requires"))
            .map_err(|error| format!("Invalid dependencies in {}: {error}", directory.display()))?;
        let title = qicut_localized_strings(manifest.get("title"), 300);
        if title.is_empty() {
            continue;
        }
        let enabled = qicut_project_plugin_enabled(&plugin_folder)?;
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
                        .map(|config| qicut_plugin_mcp_servers(&config, services, &local_servers))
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
        let declarative_workbench =
            qicut_declarative_workbench::QiCutDeclarativeWorkbench::qicut_parse(&manifest)
                .map_err(|error| {
                    format!("Invalid workbench in {}: {error}", directory.display())
                })?;
        let mut unsupported_features = Vec::new();
        if has_index_html
            || has_package_json
            || workbench
                .as_deref()
                .is_some_and(|id| QiCutNativeWorkbench::from_id(id).is_none())
        {
            unsupported_features.push("browser_workbench_runtime");
        }
        if has_package_json {
            unsupported_features.push("package_commands_and_scripts");
        }
        if has_index_html {
            unsupported_features.push("html_entrypoint");
        }

        plugins.push(QiCutProjectPlugin {
            id: id.to_owned(),
            enabled,
            manifest_sha256,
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
            requires,
            native_workbench: workbench.as_deref().and_then(QiCutNativeWorkbench::from_id),
            declarative_workbench: declarative_workbench.clone(),
            workbench,
            tab: qicut_tab(manifest.get("tab")),
            mcp_servers,
            root_skill_available,
            nested_skills,
            has_index_html,
            has_package_json,
            runtime_supported: declarative_workbench.is_some(),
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
    Ok(qicut_read_listed_plugin_skill(
        project_root,
        plugin,
        skill_name,
    ))
}

fn qicut_read_listed_plugin_skill(
    project_root: &Path,
    plugin: &QiCutProjectPlugin,
    skill_name: &str,
) -> Option<String> {
    if !plugin.enabled {
        return None;
    }
    if (skill_name == "root" && !plugin.root_skill_available)
        || (skill_name != "root" && !plugin.nested_skills.iter().any(|name| name == skill_name))
    {
        return None;
    }
    let skills_root = qicut_project_skills_root(project_root)?;
    let plugin_folder = qicut_safe_directory(&skills_root, &skills_root.join(&plugin.id))?;

    if skill_name == "root" {
        let path = qicut_plugin_skill_file(&plugin_folder)?;
        return qicut_read_bounded(&path, QICUT_PROJECT_PLUGIN_SKILL_MAX_BYTES)
            .and_then(|bytes| String::from_utf8(bytes).ok());
    }

    let plugin_skills = qicut_safe_directory(&plugin_folder, &plugin_folder.join("skills"))?;
    let skill_folder = qicut_safe_directory(&plugin_skills, &plugin_skills.join(skill_name))?;
    let path = qicut_plugin_skill_file(&skill_folder)?;
    qicut_read_bounded(&path, QICUT_PROJECT_PLUGIN_SKILL_MAX_BYTES)
        .and_then(|bytes| String::from_utf8(bytes).ok())
}

/// Enable or disable one installed project plugin without running its workbench or package code.
pub fn qicut_set_project_plugin_enabled(
    project_root: &Path,
    plugin_id: &str,
    enabled: bool,
) -> Result<Value, String> {
    if !qicut_plugin_id_is_valid(plugin_id) {
        return Err("plugin_id must be a lowercase slug of 1 through 32 characters".to_owned());
    }
    let project_root = fs::canonicalize(project_root).map_err(|error| error.to_string())?;
    let _project_lock =
        qicut_core::qicut_acquire_project_lock(&project_root).map_err(|error| error.to_string())?;
    let skills_root = qicut_project_skills_root(&project_root)
        .ok_or_else(|| "project skills directory does not exist or is unsafe".to_owned())?;
    let plugin_folder = qicut_safe_directory(&skills_root, &skills_root.join(plugin_id))
        .ok_or_else(|| format!("project plugin '{plugin_id}' was not found or is unsafe"))?;
    if qicut_safe_file(&plugin_folder, "openfilm.json").is_none() {
        return Err(format!(
            "project plugin '{plugin_id}' has no safe OpenFilm manifest"
        ));
    }
    let marker = plugin_folder.join(QICUT_PROJECT_PLUGIN_DISABLED_FILE);
    let currently_enabled = qicut_project_plugin_enabled(&plugin_folder)?;
    if currently_enabled == enabled {
        return Ok(json!({ "plugin_id": plugin_id, "enabled": enabled, "changed": false }));
    }
    if enabled {
        fs::remove_file(&marker).map_err(|error| error.to_string())?;
    } else {
        let mut temporary =
            tempfile::NamedTempFile::new_in(&plugin_folder).map_err(|error| error.to_string())?;
        temporary
            .as_file_mut()
            .sync_all()
            .map_err(|error| error.to_string())?;
        temporary
            .persist(&marker)
            .map_err(|error| error.error.to_string())?;
    }
    Ok(json!({ "plugin_id": plugin_id, "enabled": enabled, "changed": true }))
}

fn qicut_project_plugin_enabled(plugin_folder: &Path) -> Result<bool, String> {
    let marker = plugin_folder.join(QICUT_PROJECT_PLUGIN_DISABLED_FILE);
    match fs::symlink_metadata(&marker) {
        Ok(metadata)
            if metadata.is_file() && !metadata.file_type().is_symlink() && metadata.len() == 0 =>
        {
            Ok(false)
        }
        Ok(_) => Err("project plugin enable marker is not a safe empty regular file".to_owned()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error.to_string()),
    }
}

fn qicut_read_plugin_skill_content(folder: &Path) -> Result<Option<String>, String> {
    let requested = folder.join("SKILL.md");
    let metadata = match fs::symlink_metadata(&requested) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.to_string()),
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err("plugin SKILL.md must be a regular file, not a symlink".to_owned());
    }
    let path = qicut_safe_file(folder, "SKILL.md")
        .ok_or_else(|| "plugin SKILL.md is not a safe file".to_owned())?;
    let bytes = qicut_read_bounded(&path, QICUT_PROJECT_PLUGIN_SKILL_MAX_BYTES)
        .ok_or_else(|| "plugin SKILL.md exceeds the 512 KiB limit".to_owned())?;
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|error| format!("plugin SKILL.md is not valid UTF-8: {error}"))
}

fn qicut_project_skills_root(project_root: &Path) -> Option<PathBuf> {
    let canonical_project_root = fs::canonicalize(project_root).ok()?;
    let requested = canonical_project_root.join("skills");
    let metadata = fs::symlink_metadata(&requested).ok()?;
    if !metadata.is_dir() || metadata.file_type().is_symlink() {
        return None;
    }
    let canonical = fs::canonicalize(requested).ok()?;
    canonical
        .starts_with(canonical_project_root)
        .then_some(canonical)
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
    local_servers: &[QiCutMcpStdioServer],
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
                    environment_present_but_ignored: server
                        .get("env")
                        .and_then(Value::as_object)
                        .is_some_and(|environment| !environment.is_empty()),
                    reason,
                });
            }
            Some("stdio") => {
                let connector_id = server
                    .get("qicutServerId")
                    .and_then(Value::as_str)
                    .filter(|id| local_servers.iter().any(|server| server.id == *id))
                    .map(str::to_owned);
                let reason = connector_id
                    .is_none()
                    .then_some("trusted_local_server_not_configured");
                output.push(QiCutProjectPluginMcpServer {
                    name: name.clone(),
                    transport: "stdio",
                    available: connector_id.is_some(),
                    connector_id,
                    headers_present_but_ignored: false,
                    environment_present_but_ignored: server
                        .get("env")
                        .and_then(Value::as_object)
                        .is_some_and(|environment| !environment.is_empty()),
                    reason,
                });
            }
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

fn qicut_manifest_sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn qicut_sha256_is_valid(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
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

fn qicut_plugin_requires(value: Option<&Value>) -> Result<Vec<String>, String> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let values = value
        .as_array()
        .ok_or_else(|| "requires must be an array".to_owned())?;
    if values.len() > QICUT_PROJECT_PLUGIN_MAX_COUNT {
        return Err("requires exceeds the 64 plugin limit".to_owned());
    }
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for value in values {
        let id = value
            .as_str()
            .filter(|id| qicut_plugin_id_is_valid(id))
            .ok_or_else(|| "requires contains an invalid plugin ID".to_owned())?;
        if !seen.insert(id.to_owned()) {
            return Err(format!("Duplicate required plugin: {id}"));
        }
        result.push(id.to_owned());
    }
    Ok(result)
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

use std::{
    collections::BTreeSet,
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use tempfile::Builder;
use thiserror::Error;
use zeroize::Zeroizing;

const QICUT_MCP_STDIO_SCHEMA_VERSION: u32 = 2;
const QICUT_MCP_STDIO_FILE_NAME: &str = "QiCut-MCP-Servers.json";
#[cfg(windows)]
const QICUT_MCP_STDIO_DPAPI_ENTROPY: &[u8] = b"QiCut local MCP arguments v1";
const QICUT_MCP_STDIO_REGISTRY_LIMIT: u64 = 1 << 20;
const QICUT_MCP_STDIO_SERVER_LIMIT: usize = 64;
const QICUT_MCP_STDIO_ARGUMENT_LIMIT: usize = 128;
const QICUT_MCP_STDIO_ARGUMENT_BYTES_LIMIT: usize = 64 << 10;
const QICUT_MCP_STDIO_ENVIRONMENT_LIMIT: usize = 64;

#[derive(Debug, Error)]
pub enum QiCutMcpStdioError {
    #[error("QiCut MCP server settings are unavailable: {0}")]
    SettingsUnavailable(String),
    #[error("cannot read or write QiCut MCP server settings: {0}")]
    Io(#[from] std::io::Error),
    #[error("QiCut MCP server settings are invalid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("invalid QiCut MCP server configuration: {0}")]
    InvalidConfiguration(String),
    #[error("QiCut local MCP server was not found: {0}")]
    ServerNotFound(String),
    #[error("QiCut could not protect local MCP arguments: {0}")]
    Credential(String),
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutMcpStdioRegistryFile {
    schema_version: u32,
    servers: Vec<QiCutSavedMcpStdioServer>,
}

impl Default for QiCutMcpStdioRegistryFile {
    fn default() -> Self {
        Self {
            schema_version: QICUT_MCP_STDIO_SCHEMA_VERSION,
            servers: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutSavedMcpStdioServer {
    id: String,
    name: String,
    command: String,
    protected_args: Option<String>,
    environment: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct QiCutMcpStdioServer {
    pub id: String,
    pub name: String,
    pub command: PathBuf,
    pub args: Vec<String>,
    /// Names of user environment variables explicitly passed to this server.
    pub environment: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct QiCutMcpStdioServerSummary {
    pub id: String,
    pub name: String,
    pub command: String,
    pub argument_count: usize,
    /// Names only; environment values and argument strings are never included.
    pub environment_names: Vec<String>,
}

pub struct QiCutMcpStdioServerInput {
    pub id: String,
    pub name: String,
    pub command: PathBuf,
    pub args: Vec<String>,
    pub environment: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct QiCutMcpStdioStore {
    settings_path: PathBuf,
}

impl QiCutMcpStdioStore {
    pub fn for_current_user() -> Result<Self, QiCutMcpStdioError> {
        let config_directory = if let Some(app_data) = env::var_os("APPDATA") {
            PathBuf::from(app_data).join("QiCut")
        } else if let Some(config_home) = env::var_os("XDG_CONFIG_HOME") {
            PathBuf::from(config_home).join("qicut")
        } else if let Some(home) = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")) {
            PathBuf::from(home).join(".config").join("qicut")
        } else {
            return Err(QiCutMcpStdioError::SettingsUnavailable(
                "neither APPDATA nor a user home directory is available".to_owned(),
            ));
        };
        Ok(Self {
            settings_path: config_directory.join(QICUT_MCP_STDIO_FILE_NAME),
        })
    }

    pub fn list(&self) -> Result<Vec<QiCutMcpStdioServer>, QiCutMcpStdioError> {
        self.load_registry()?
            .servers
            .into_iter()
            .map(QiCutSavedMcpStdioServer::into_server)
            .collect()
    }

    pub fn summaries(&self) -> Result<Vec<QiCutMcpStdioServerSummary>, QiCutMcpStdioError> {
        self.list().map(|servers| {
            servers
                .into_iter()
                .map(|server| QiCutMcpStdioServerSummary {
                    id: server.id,
                    name: server.name,
                    command: server.command.display().to_string(),
                    argument_count: server.args.len(),
                    environment_names: server.environment,
                })
                .collect()
        })
    }

    pub fn get(&self, id: &str) -> Result<QiCutMcpStdioServer, QiCutMcpStdioError> {
        let server = self
            .list()?
            .into_iter()
            .find(|server| server.id == id)
            .ok_or_else(|| QiCutMcpStdioError::ServerNotFound(id.to_owned()))?;
        let canonical = fs::canonicalize(&server.command).map_err(|_| {
            QiCutMcpStdioError::InvalidConfiguration(format!(
                "trusted MCP executable for '{}' is unavailable",
                server.id
            ))
        })?;
        let metadata = fs::metadata(&canonical)?;
        if !metadata.is_file()
            || canonical != server.command
            || qicut_mcp_stdio_is_script_command(&canonical)
        {
            return Err(QiCutMcpStdioError::InvalidConfiguration(format!(
                "trusted MCP executable for '{}' changed or is not a native executable",
                server.id
            )));
        }
        Ok(server)
    }

    /// Add or replace a server the user explicitly trusts to run as a child process.
    pub fn put(
        &self,
        input: QiCutMcpStdioServerInput,
    ) -> Result<QiCutMcpStdioServerSummary, QiCutMcpStdioError> {
        let server = qicut_validate_mcp_stdio_input(input)?;
        let mut registry = self.load_registry()?;
        let saved_server = QiCutSavedMcpStdioServer::from_server(&server)?;
        if let Some(existing) = registry
            .servers
            .iter_mut()
            .find(|entry| entry.id == server.id)
        {
            *existing = saved_server;
        } else {
            if registry.servers.len() >= QICUT_MCP_STDIO_SERVER_LIMIT {
                return Err(QiCutMcpStdioError::InvalidConfiguration(format!(
                    "at most {QICUT_MCP_STDIO_SERVER_LIMIT} local MCP servers may be configured"
                )));
            }
            registry.servers.push(saved_server);
        }
        registry
            .servers
            .sort_by(|left, right| left.id.cmp(&right.id));
        self.save_registry(&registry)?;
        Ok(QiCutMcpStdioServerSummary {
            id: server.id,
            name: server.name,
            command: server.command.display().to_string(),
            argument_count: server.args.len(),
            environment_names: server.environment,
        })
    }

    pub fn remove(&self, id: &str) -> Result<(), QiCutMcpStdioError> {
        if !qicut_mcp_stdio_id_is_valid(id) {
            return Err(QiCutMcpStdioError::InvalidConfiguration(
                "server ID must be a lowercase slug of 1 through 64 characters".to_owned(),
            ));
        }
        let mut registry = self.load_registry()?;
        let previous_len = registry.servers.len();
        registry.servers.retain(|server| server.id != id);
        if registry.servers.len() == previous_len {
            return Err(QiCutMcpStdioError::ServerNotFound(id.to_owned()));
        }
        self.save_registry(&registry)
    }

    fn load_registry(&self) -> Result<QiCutMcpStdioRegistryFile, QiCutMcpStdioError> {
        let metadata = match fs::metadata(&self.settings_path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(QiCutMcpStdioRegistryFile::default());
            }
            Err(error) => return Err(error.into()),
        };
        if metadata.len() > QICUT_MCP_STDIO_REGISTRY_LIMIT {
            return Err(QiCutMcpStdioError::InvalidConfiguration(
                "local MCP server registry exceeds QiCut's 1 MiB limit".to_owned(),
            ));
        }
        let raw = fs::read(&self.settings_path)?;
        let registry: QiCutMcpStdioRegistryFile = serde_json::from_slice(&raw)?;
        if registry.schema_version != QICUT_MCP_STDIO_SCHEMA_VERSION
            || registry.servers.len() > QICUT_MCP_STDIO_SERVER_LIMIT
        {
            return Err(QiCutMcpStdioError::InvalidConfiguration(
                "unsupported registry schema or too many local MCP servers".to_owned(),
            ));
        }
        let mut ids = BTreeSet::new();
        for server in &registry.servers {
            if !qicut_mcp_stdio_id_is_valid(&server.id)
                || !ids.insert(server.id.as_str())
                || server.name.trim().is_empty()
                || server.name.len() > 128
                || server.name.chars().any(char::is_control)
                || !qicut_mcp_stdio_environment_is_valid(&server.environment)
                || !Path::new(&server.command).is_absolute()
                || server.protected_args.as_ref().is_some_and(|arguments| {
                    arguments.len() > QICUT_MCP_STDIO_ARGUMENT_BYTES_LIMIT * 2
                })
            {
                return Err(QiCutMcpStdioError::InvalidConfiguration(
                    "registry contains an invalid or duplicate local MCP server".to_owned(),
                ));
            }
        }
        Ok(registry)
    }

    fn save_registry(
        &self,
        registry: &QiCutMcpStdioRegistryFile,
    ) -> Result<(), QiCutMcpStdioError> {
        let parent = self.settings_path.parent().ok_or_else(|| {
            QiCutMcpStdioError::SettingsUnavailable("settings path has no parent".to_owned())
        })?;
        fs::create_dir_all(parent)?;
        let bytes = serde_json::to_vec_pretty(registry)?;
        if bytes.len() as u64 > QICUT_MCP_STDIO_REGISTRY_LIMIT {
            return Err(QiCutMcpStdioError::InvalidConfiguration(
                "local MCP server registry exceeds QiCut's 1 MiB limit".to_owned(),
            ));
        }
        let mut temporary = Builder::new()
            .prefix("QiCut-MCP-Servers-")
            .tempfile_in(parent)?;
        temporary.write_all(&bytes)?;
        temporary.as_file().sync_all()?;
        temporary
            .persist(&self.settings_path)
            .map_err(|error| QiCutMcpStdioError::Io(error.error))?;
        Ok(())
    }
}

impl QiCutSavedMcpStdioServer {
    fn from_server(server: &QiCutMcpStdioServer) -> Result<Self, QiCutMcpStdioError> {
        Ok(Self {
            id: server.id.clone(),
            name: server.name.clone(),
            command: server.command.display().to_string(),
            protected_args: qicut_mcp_stdio_protect_args(&server.args)?,
            environment: server.environment.clone(),
        })
    }

    fn into_server(self) -> Result<QiCutMcpStdioServer, QiCutMcpStdioError> {
        let args = qicut_mcp_stdio_unprotect_args(self.protected_args.as_deref())?;
        if !qicut_mcp_stdio_args_are_valid(&args)
            || !qicut_mcp_stdio_environment_is_valid(&self.environment)
        {
            return Err(QiCutMcpStdioError::InvalidConfiguration(
                "registry contains invalid local MCP arguments or environment names".to_owned(),
            ));
        }
        Ok(QiCutMcpStdioServer {
            id: self.id,
            name: self.name,
            command: PathBuf::from(self.command),
            args,
            environment: self.environment,
        })
    }
}

fn qicut_mcp_stdio_protect_args(args: &[String]) -> Result<Option<String>, QiCutMcpStdioError> {
    if args.is_empty() {
        return Ok(None);
    }
    let plaintext = Zeroizing::new(serde_json::to_vec(args)?);
    #[cfg(windows)]
    {
        super::qicut_dpapi_protect_with_entropy(&plaintext, QICUT_MCP_STDIO_DPAPI_ENTROPY)
            .map(|ciphertext| Some(STANDARD.encode(ciphertext)))
            .map_err(|error| QiCutMcpStdioError::Credential(error.to_string()))
    }
    #[cfg(not(windows))]
    {
        let _ = plaintext;
        Err(QiCutMcpStdioError::Credential(
            "local MCP arguments are protected with Windows DPAPI; configure this server on Windows"
                .to_owned(),
        ))
    }
}

fn qicut_mcp_stdio_unprotect_args(
    protected_args: Option<&str>,
) -> Result<Vec<String>, QiCutMcpStdioError> {
    let Some(protected_args) = protected_args else {
        return Ok(Vec::new());
    };
    let ciphertext = STANDARD.decode(protected_args).map_err(|_| {
        QiCutMcpStdioError::Credential("saved local MCP arguments are not valid Base64".to_owned())
    })?;
    #[cfg(windows)]
    {
        let plaintext = Zeroizing::new(
            super::qicut_dpapi_unprotect_with_entropy(&ciphertext, QICUT_MCP_STDIO_DPAPI_ENTROPY)
                .map_err(|error| QiCutMcpStdioError::Credential(error.to_string()))?,
        );
        serde_json::from_slice(&plaintext).map_err(Into::into)
    }
    #[cfg(not(windows))]
    {
        let _ = ciphertext;
        Err(QiCutMcpStdioError::Credential(
            "local MCP arguments are protected with Windows DPAPI; read them on Windows".to_owned(),
        ))
    }
}

fn qicut_validate_mcp_stdio_input(
    mut input: QiCutMcpStdioServerInput,
) -> Result<QiCutMcpStdioServer, QiCutMcpStdioError> {
    input.id = input.id.trim().to_ascii_lowercase();
    input.name = input.name.trim().to_owned();
    if !qicut_mcp_stdio_id_is_valid(&input.id) {
        return Err(QiCutMcpStdioError::InvalidConfiguration(
            "server ID must be a lowercase slug of 1 through 64 characters".to_owned(),
        ));
    }
    if input.name.is_empty() || input.name.len() > 128 || input.name.chars().any(char::is_control) {
        return Err(QiCutMcpStdioError::InvalidConfiguration(
            "server name must be 1 to 128 characters without control characters".to_owned(),
        ));
    }
    if !qicut_mcp_stdio_args_are_valid(&input.args) {
        return Err(QiCutMcpStdioError::InvalidConfiguration(
            "server arguments exceed 128 values or 64 KiB, or contain control characters"
                .to_owned(),
        ));
    }
    input
        .environment
        .sort_by_key(|name| name.to_ascii_uppercase());
    input
        .environment
        .dedup_by(|left, right| left.eq_ignore_ascii_case(right));
    if !qicut_mcp_stdio_environment_is_valid(&input.environment) {
        return Err(QiCutMcpStdioError::InvalidConfiguration(
            "environment allowlist must contain at most 64 valid variable names".to_owned(),
        ));
    }
    if !input.command.is_absolute() {
        return Err(QiCutMcpStdioError::InvalidConfiguration(
            "local MCP command must be an absolute local executable path".to_owned(),
        ));
    }
    let command = fs::canonicalize(&input.command)?;
    let metadata = fs::metadata(&command)?;
    if !metadata.is_file() {
        return Err(QiCutMcpStdioError::InvalidConfiguration(
            "local MCP command must resolve to a regular executable file".to_owned(),
        ));
    }
    let command_text = command.to_string_lossy();
    if command_text.starts_with("\\")
        || command_text.starts_with("//")
        || qicut_mcp_stdio_is_script_command(&command)
    {
        return Err(QiCutMcpStdioError::InvalidConfiguration(
            "network paths and shell/script launchers are not accepted; configure a native executable"
                .to_owned(),
        ));
    }
    Ok(QiCutMcpStdioServer {
        id: input.id,
        name: input.name,
        command,
        args: input.args,
        environment: input.environment,
    })
}

fn qicut_mcp_stdio_is_script_command(path: &Path) -> bool {
    #[cfg(windows)]
    {
        !path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                extension.eq_ignore_ascii_case("exe") || extension.eq_ignore_ascii_case("com")
            })
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn qicut_mcp_stdio_args_are_valid(args: &[String]) -> bool {
    args.len() <= QICUT_MCP_STDIO_ARGUMENT_LIMIT
        && args.iter().all(|argument| {
            argument.len() <= QICUT_MCP_STDIO_ARGUMENT_BYTES_LIMIT
                && !argument.chars().any(char::is_control)
        })
        && args.iter().map(String::len).sum::<usize>() <= QICUT_MCP_STDIO_ARGUMENT_BYTES_LIMIT
}

fn qicut_mcp_stdio_environment_is_valid(environment: &[String]) -> bool {
    environment.len() <= QICUT_MCP_STDIO_ENVIRONMENT_LIMIT
        && environment.iter().all(|name| {
            !name.is_empty()
                && name.len() <= 128
                && name
                    .as_bytes()
                    .first()
                    .is_some_and(|byte| byte.is_ascii_alphabetic() || *byte == b'_')
                && name
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
        })
}

fn qicut_mcp_stdio_id_is_valid(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_.".contains(&byte)
        })
        && id
            .as_bytes()
            .first()
            .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
}

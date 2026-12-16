//! Bounded, per-user persistence for QiCut AI conversations.

use std::{
    env, fs,
    fs::{File, OpenOptions},
    io::Write,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tempfile::Builder;

const QICUT_AGENT_SESSION_SCHEMA_VERSION: u32 = 1;
const QICUT_AGENT_SESSION_MAX_COUNT: usize = 40;
const QICUT_AGENT_SESSION_MAX_MESSAGES: usize = 80;
const QICUT_AGENT_SESSION_MAX_MESSAGE_BYTES: usize = 256 << 10;
const QICUT_AGENT_SESSION_MAX_FILE_BYTES: usize = 8 << 20;
const QICUT_AGENT_SESSION_MAX_RUNS: usize = 32;
const QICUT_AGENT_RUN_MAX_EVENTS: usize = 32;
const QICUT_AGENT_RUN_MAX_ARGUMENT_CHARS: usize = 1_024;
const QICUT_AGENT_RUN_MAX_RESULT_CHARS: usize = 1_024;
const QICUT_AGENT_RUN_MAX_TEXT_CHARS: usize = 12_000;
const QICUT_AGENT_RUN_MAX_ERROR_CHARS: usize = 2_000;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct QiCutAgentSession {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) created_at_unix_ms: u64,
    pub(super) updated_at_unix_ms: u64,
    #[serde(default)]
    pub(super) messages: Vec<Value>,
    #[serde(default)]
    pub(super) runs: Vec<QiCutAgentRunRecord>,
    #[serde(default)]
    pub(super) agent_sessions: Vec<QiCutAgentExternalSession>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct QiCutAgentExternalSession {
    pub(super) agent_id: String,
    pub(super) session_id: String,
    #[serde(default)]
    pub(super) prompt_revision: u32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct QiCutAgentRunRecord {
    pub(super) id: String,
    pub(super) session_id: String,
    pub(super) service_id: String,
    pub(super) service_name: String,
    pub(super) model: String,
    pub(super) prompt: String,
    pub(super) started_at_unix_ms: u64,
    pub(super) finished_at_unix_ms: Option<u64>,
    pub(super) status: String,
    pub(super) events: Vec<QiCutAgentRunEvent>,
    pub(super) reply: Option<String>,
    pub(super) error: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct QiCutAgentRunEvent {
    pub(super) call_id: String,
    pub(super) tool_name: String,
    pub(super) arguments_json: String,
    pub(super) approval: String,
    pub(super) status: String,
    pub(super) result: String,
    pub(super) occurred_at_unix_ms: u64,
    #[serde(default)]
    pub(super) completed_at_unix_ms: Option<u64>,
}

impl QiCutAgentRunRecord {
    pub(super) fn new(
        session_id: &str,
        service_id: &str,
        service_name: &str,
        model: &str,
        prompt: &str,
    ) -> Result<Self, String> {
        if !qicut_agent_session_id_is_valid(session_id)
            || service_name.trim().is_empty()
            || service_name.chars().count() > 120
            || service_id.trim().is_empty()
            || service_id.chars().count() > 128
            || model.trim().is_empty()
            || model.chars().count() > 200
            || prompt.trim().is_empty()
            || prompt.chars().count() > QICUT_AGENT_RUN_MAX_TEXT_CHARS
        {
            return Err("QiCut AI run request exceeded its log limits".to_owned());
        }
        Ok(Self {
            id: qicut_agent_session_id()?,
            session_id: session_id.to_owned(),
            service_id: qicut_agent_clean_log_text(service_id, 128),
            service_name: qicut_agent_clean_log_text(service_name, 120),
            model: qicut_agent_clean_log_text(model, 200),
            prompt: qicut_agent_clean_log_text(prompt, QICUT_AGENT_RUN_MAX_TEXT_CHARS),
            started_at_unix_ms: qicut_agent_now_ms(),
            finished_at_unix_ms: None,
            status: "running".to_owned(),
            events: Vec::new(),
            reply: None,
            error: None,
        })
    }
}

impl QiCutAgentRunEvent {
    pub(super) fn new(
        call_id: String,
        tool_name: String,
        arguments_json: String,
        approval: String,
        status: String,
        result: String,
    ) -> Self {
        let now = qicut_agent_now_ms();
        let completed_at_unix_ms = matches!(
            status.as_str(),
            "succeeded" | "failed" | "denied" | "cancelled" | "interrupted"
        )
        .then_some(now);
        Self {
            call_id,
            tool_name,
            arguments_json,
            approval,
            status,
            result,
            occurred_at_unix_ms: now,
            completed_at_unix_ms,
        }
    }
}

fn qicut_agent_validate_run(mut run: QiCutAgentRunRecord) -> Result<QiCutAgentRunRecord, String> {
    if !qicut_agent_session_id_is_valid(&run.id)
        || !qicut_agent_session_id_is_valid(&run.session_id)
        || run.started_at_unix_ms == 0
        || run.events.len() > QICUT_AGENT_RUN_MAX_EVENTS
        || !matches!(
            run.status.as_str(),
            "running" | "succeeded" | "failed" | "cancelled" | "interrupted"
        )
    {
        return Err("QiCut AI run metadata is invalid".to_owned());
    }
    run.service_name = qicut_agent_clean_log_text(&run.service_name, 120);
    run.service_id = qicut_agent_clean_log_text(&run.service_id, 128);
    run.model = qicut_agent_clean_log_text(&run.model, 200);
    run.prompt = qicut_agent_clean_log_text(&run.prompt, QICUT_AGENT_RUN_MAX_TEXT_CHARS);
    if run.service_name.trim().is_empty()
        || run.service_id.trim().is_empty()
        || run.model.trim().is_empty()
        || run.prompt.trim().is_empty()
    {
        return Err("QiCut AI run requires a service, model, and prompt".to_owned());
    }
    if matches!(run.status.as_str(), "running") != run.finished_at_unix_ms.is_none() {
        return Err("QiCut AI run completion timestamp does not match its status".to_owned());
    }
    run.reply = run
        .reply
        .as_deref()
        .map(|value| qicut_agent_clean_log_text(value, QICUT_AGENT_RUN_MAX_TEXT_CHARS));
    run.error = run
        .error
        .as_deref()
        .map(|value| qicut_agent_clean_log_text(value, QICUT_AGENT_RUN_MAX_ERROR_CHARS));
    if run.status == "succeeded"
        && run
            .reply
            .as_deref()
            .is_none_or(|reply| reply.trim().is_empty())
    {
        return Err("A successful QiCut AI run must contain its final reply".to_owned());
    }
    if matches!(run.status.as_str(), "failed" | "cancelled" | "interrupted")
        && run
            .error
            .as_deref()
            .is_none_or(|error| error.trim().is_empty())
    {
        return Err("A failed QiCut AI run must contain its final error".to_owned());
    }
    for event in &mut run.events {
        event.tool_name = qicut_agent_clean_log_text(&event.tool_name, 200);
        event.arguments_json =
            qicut_agent_clean_log_text(&event.arguments_json, QICUT_AGENT_RUN_MAX_ARGUMENT_CHARS);
        event.result = qicut_agent_clean_log_text(&event.result, QICUT_AGENT_RUN_MAX_RESULT_CHARS);
        if event.tool_name.trim().is_empty()
            || event.call_id.trim().is_empty()
            || event.call_id.chars().count() > 200
            || event.occurred_at_unix_ms == 0
            || !matches!(
                event.approval.as_str(),
                "pending" | "read_only" | "approved" | "denied" | "cancelled"
            )
            || !matches!(
                event.status.as_str(),
                "awaiting_approval"
                    | "running"
                    | "succeeded"
                    | "failed"
                    | "denied"
                    | "cancelled"
                    | "interrupted"
            )
        {
            return Err("QiCut AI run contains an invalid MCP event".to_owned());
        }
        let terminal = matches!(
            event.status.as_str(),
            "succeeded" | "failed" | "denied" | "cancelled" | "interrupted"
        );
        if terminal != event.completed_at_unix_ms.is_some() {
            return Err(
                "QiCut MCP event completion timestamp does not match its status".to_owned(),
            );
        }
    }
    Ok(run)
}

fn qicut_agent_prune_run_history(document: &mut QiCutAgentSessionDocument) {
    let mut runs = document
        .sessions
        .iter()
        .flat_map(|session| {
            session
                .runs
                .iter()
                .map(|run| (run.started_at_unix_ms, run.id.clone(), session.id.clone()))
        })
        .collect::<Vec<_>>();
    runs.sort_by_key(|(started_at, id, _)| (*started_at, id.clone()));
    let excess = runs.len().saturating_sub(QICUT_AGENT_SESSION_MAX_RUNS);
    for (_, run_id, session_id) in runs.into_iter().take(excess) {
        if let Some(session) = document
            .sessions
            .iter_mut()
            .find(|session| session.id == session_id)
        {
            session.runs.retain(|run| run.id != run_id);
        }
    }
}

pub(super) fn qicut_agent_safe_arguments_json(arguments: &Value) -> String {
    fn is_sensitive_name(name: &str) -> bool {
        let normalized = name.to_ascii_lowercase().replace(['-', ' '], "_");
        [
            "authorization",
            "password",
            "passwd",
            "secret",
            "token",
            "credential",
            "api_key",
            "apikey",
            "access_key",
            "private_key",
            "cookie",
        ]
        .iter()
        .any(|needle| normalized.contains(needle))
    }

    fn redact_header(value: &Value) -> Value {
        let Some(headers) = value.as_array() else {
            return redact(value);
        };
        Value::Array(
            headers
                .iter()
                .map(|header| {
                    let name = header
                        .get("name")
                        .or_else(|| header.get("key"))
                        .and_then(Value::as_str);
                    if name.is_some_and(is_sensitive_name) {
                        json!({"name": name.unwrap_or("header"), "value": "[REDACTED]"})
                    } else {
                        redact(header)
                    }
                })
                .collect(),
        )
    }

    fn redact(value: &Value) -> Value {
        match value {
            Value::Object(object) => {
                let mut safe = serde_json::Map::new();
                for (key, value) in object {
                    let normalized = key.to_ascii_lowercase().replace(['-', ' '], "_");
                    safe.insert(
                        key.clone(),
                        if is_sensitive_name(&normalized) {
                            Value::String("[REDACTED]".to_owned())
                        } else if normalized == "headers" {
                            redact_header(value)
                        } else {
                            redact(value)
                        },
                    );
                }
                Value::Object(safe)
            }
            Value::Array(values) => Value::Array(values.iter().map(redact).collect()),
            _ => value.clone(),
        }
    }

    let redacted = redact(arguments);
    let serialized = serde_json::to_string(&redacted).unwrap_or_else(|_| "{}".to_owned());
    qicut_agent_clean_log_text(&serialized, QICUT_AGENT_RUN_MAX_ARGUMENT_CHARS)
}

fn qicut_agent_clean_log_text(text: &str, max_chars: usize) -> String {
    text.chars()
        .filter(|character| !character.is_control() || matches!(character, '\n' | '\t'))
        .take(max_chars)
        .collect()
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QiCutAgentSessionDocument {
    product: String,
    schema_version: u32,
    project_id: String,
    active_session_id: Option<String>,
    sessions: Vec<QiCutAgentSession>,
}

#[derive(Clone, Debug)]
pub(super) struct QiCutAgentSessionSnapshot {
    pub(super) active_session_id: Option<String>,
    pub(super) sessions: Vec<QiCutAgentSession>,
}

#[derive(Clone, Debug)]
pub(super) struct QiCutAgentSessionStore {
    project_id: String,
    document_path: PathBuf,
    lock_path: PathBuf,
}

impl QiCutAgentSessionStore {
    pub(super) fn for_current_user(project_id: &str) -> Result<Self, String> {
        if project_id.trim().is_empty() || project_id.len() > 256 {
            return Err("QiCut project ID is invalid for agent session storage".to_owned());
        }
        let base = if let Some(app_data) = env::var_os("APPDATA") {
            PathBuf::from(app_data).join("QiCut").join("AgentSessions")
        } else if let Some(profile) = env::var_os("USERPROFILE") {
            PathBuf::from(profile)
                .join("AppData")
                .join("Roaming")
                .join("QiCut")
                .join("AgentSessions")
        } else {
            return Err("Windows user profile storage is unavailable".to_owned());
        };
        fs::create_dir_all(&base)
            .map_err(|error| format!("Could not create QiCut agent session storage: {error}"))?;
        let base = fs::canonicalize(&base)
            .map_err(|error| format!("Could not resolve QiCut agent session storage: {error}"))?;
        let document_path = base.join(format!("{}.json", qicut_agent_project_key(project_id)));
        let lock_path = base.join(format!("{}.lock", qicut_agent_project_key(project_id)));
        Ok(Self {
            project_id: project_id.to_owned(),
            document_path,
            lock_path,
        })
    }

    pub(super) fn load(&self) -> Result<QiCutAgentSessionSnapshot, String> {
        let _lock = self.qicut_acquire_lock()?;
        let document = self.qicut_read_document()?;
        Ok(QiCutAgentSessionSnapshot {
            active_session_id: document.active_session_id,
            sessions: document.sessions,
        })
    }

    pub(super) fn recover_interrupted_runs(&self) -> Result<(), String> {
        let _lock = self.qicut_acquire_lock()?;
        let mut document = self.qicut_read_document()?;
        let mut changed = false;
        for session in &mut document.sessions {
            for run in &mut session.runs {
                if run.status == "running" {
                    run.status = "interrupted".to_owned();
                    run.finished_at_unix_ms = Some(qicut_agent_now_ms());
                    run.error = Some(
                        "QiCut closed before this AI/MCP run reached a final response".to_owned(),
                    );
                    for event in &mut run.events {
                        if matches!(event.status.as_str(), "running" | "awaiting_approval") {
                            event.status = "interrupted".to_owned();
                            event.result =
                                "QiCut closed before this MCP tool call completed".to_owned();
                            event.completed_at_unix_ms = Some(qicut_agent_now_ms());
                        }
                    }
                    changed = true;
                }
            }
        }
        if changed {
            self.qicut_write_document(&document)?;
        }
        Ok(())
    }

    pub(super) fn save_run(
        &self,
        run: QiCutAgentRunRecord,
    ) -> Result<QiCutAgentSessionSnapshot, String> {
        let _lock = self.qicut_acquire_lock()?;
        let mut document = self.qicut_read_document()?;
        let run = qicut_agent_validate_run(run)?;
        let session = document
            .sessions
            .iter_mut()
            .find(|session| session.id == run.session_id)
            .ok_or_else(|| "The QiCut AI session for this run no longer exists".to_owned())?;
        session.runs.retain(|existing| existing.id != run.id);
        session.runs.push(run);
        session
            .runs
            .sort_by_key(|run| std::cmp::Reverse(run.started_at_unix_ms));
        qicut_agent_prune_run_history(&mut document);
        self.qicut_write_document(&document)?;
        Ok(QiCutAgentSessionSnapshot {
            active_session_id: document.active_session_id,
            sessions: document.sessions,
        })
    }

    pub(super) fn create_session(
        &self,
        title: &str,
    ) -> Result<(QiCutAgentSession, QiCutAgentSessionSnapshot), String> {
        let _lock = self.qicut_acquire_lock()?;
        let mut document = self.qicut_read_document()?;
        if document.sessions.len() >= QICUT_AGENT_SESSION_MAX_COUNT {
            return Err(format!(
                "QiCut keeps at most {QICUT_AGENT_SESSION_MAX_COUNT} conversations per project; delete an old session first"
            ));
        }
        let now = qicut_agent_now_ms();
        let session = QiCutAgentSession {
            id: qicut_agent_session_id()?,
            title: qicut_agent_clean_title(title)?,
            created_at_unix_ms: now,
            updated_at_unix_ms: now,
            messages: Vec::new(),
            runs: Vec::new(),
            agent_sessions: Vec::new(),
        };
        document.active_session_id = Some(session.id.clone());
        document.sessions.push(session.clone());
        self.qicut_write_document(&document)?;
        Ok((
            session,
            QiCutAgentSessionSnapshot {
                active_session_id: document.active_session_id,
                sessions: document.sessions,
            },
        ))
    }

    pub(super) fn set_active_session(&self, session_id: &str) -> Result<(), String> {
        let _lock = self.qicut_acquire_lock()?;
        let mut document = self.qicut_read_document()?;
        if !document
            .sessions
            .iter()
            .any(|session| session.id == session_id)
        {
            return Err("The selected QiCut AI session no longer exists".to_owned());
        }
        document.active_session_id = Some(session_id.to_owned());
        self.qicut_write_document(&document)
    }

    pub(super) fn save_session(
        &self,
        session_id: &str,
        title: &str,
        messages: &[Value],
        agent_sessions: Vec<QiCutAgentExternalSession>,
    ) -> Result<QiCutAgentSessionSnapshot, String> {
        let _lock = self.qicut_acquire_lock()?;
        let mut document = self.qicut_read_document()?;
        let session = document
            .sessions
            .iter_mut()
            .find(|session| session.id == session_id)
            .ok_or_else(|| {
                "The QiCut AI session was deleted before it could be saved".to_owned()
            })?;
        session.title = qicut_agent_clean_title(title)?;
        session.updated_at_unix_ms = qicut_agent_now_ms();
        session.messages = qicut_agent_validate_messages(messages)?;
        session.agent_sessions = qicut_agent_validate_external_sessions(agent_sessions)?;
        document.active_session_id = Some(session_id.to_owned());
        document.sessions.sort_by(|left, right| {
            right
                .updated_at_unix_ms
                .cmp(&left.updated_at_unix_ms)
                .then_with(|| left.id.cmp(&right.id))
        });
        self.qicut_write_document(&document)?;
        Ok(QiCutAgentSessionSnapshot {
            active_session_id: document.active_session_id,
            sessions: document.sessions,
        })
    }

    pub(super) fn delete_session(
        &self,
        session_id: &str,
    ) -> Result<QiCutAgentSessionSnapshot, String> {
        let _lock = self.qicut_acquire_lock()?;
        let mut document = self.qicut_read_document()?;
        let original_length = document.sessions.len();
        document.sessions.retain(|session| session.id != session_id);
        if document.sessions.len() == original_length {
            return Err("The QiCut AI session no longer exists".to_owned());
        }
        if document.active_session_id.as_deref() == Some(session_id) {
            document.active_session_id =
                document.sessions.first().map(|session| session.id.clone());
        }
        self.qicut_write_document(&document)?;
        Ok(QiCutAgentSessionSnapshot {
            active_session_id: document.active_session_id,
            sessions: document.sessions,
        })
    }

    fn qicut_acquire_lock(&self) -> Result<File, String> {
        if let Ok(metadata) = fs::symlink_metadata(&self.lock_path)
            && (!metadata.is_file() || metadata.file_type().is_symlink())
        {
            return Err("QiCut agent session lock must be a regular file".to_owned());
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.lock_path)
            .map_err(|error| format!("Could not open QiCut agent session lock: {error}"))?;
        lock.lock()
            .map_err(|error| format!("Could not lock QiCut agent sessions: {error}"))?;
        Ok(lock)
    }

    fn qicut_read_document(&self) -> Result<QiCutAgentSessionDocument, String> {
        let metadata = match fs::symlink_metadata(&self.document_path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(QiCutAgentSessionDocument {
                    product: "QiCut".to_owned(),
                    schema_version: QICUT_AGENT_SESSION_SCHEMA_VERSION,
                    project_id: self.project_id.clone(),
                    active_session_id: None,
                    sessions: Vec::new(),
                });
            }
            Err(error) => {
                return Err(format!("Could not inspect QiCut agent sessions: {error}"));
            }
        };
        if !metadata.is_file()
            || metadata.file_type().is_symlink()
            || metadata.len() > QICUT_AGENT_SESSION_MAX_FILE_BYTES as u64
        {
            return Err("QiCut agent session file is not a regular bounded file".to_owned());
        }
        let bytes = fs::read(&self.document_path)
            .map_err(|error| format!("Could not read QiCut agent sessions: {error}"))?;
        let document: QiCutAgentSessionDocument = serde_json::from_slice(&bytes)
            .map_err(|error| format!("QiCut agent session file is invalid: {error}"))?;
        if document.product != "QiCut"
            || document.schema_version != QICUT_AGENT_SESSION_SCHEMA_VERSION
            || document.project_id != self.project_id
            || document.sessions.len() > QICUT_AGENT_SESSION_MAX_COUNT
        {
            return Err("QiCut agent sessions belong to another project or schema".to_owned());
        }
        let mut ids = Vec::with_capacity(document.sessions.len());
        let mut run_ids = Vec::new();
        let mut run_count = 0;
        for session in &document.sessions {
            if !qicut_agent_session_id_is_valid(&session.id)
                || session.title.trim().is_empty()
                || session.title.chars().count() > 80
                || session.messages.len() > QICUT_AGENT_SESSION_MAX_MESSAGES
                || ids.contains(&session.id)
            {
                return Err("QiCut agent session metadata is invalid".to_owned());
            }
            ids.push(session.id.clone());
            let _ = qicut_agent_validate_external_sessions(session.agent_sessions.clone())?;
            let _ = qicut_agent_validate_messages(&session.messages)?;
            if session.runs.len() > QICUT_AGENT_SESSION_MAX_RUNS {
                return Err("QiCut agent session has too many run records".to_owned());
            }
            for run in &session.runs {
                let _ = qicut_agent_validate_run(run.clone())?;
                if run.session_id != session.id || run_ids.contains(&run.id) {
                    return Err(
                        "QiCut AI run belongs to another session or has a duplicate ID".to_owned(),
                    );
                }
                run_ids.push(run.id.clone());
                run_count += 1;
            }
        }
        if run_count > QICUT_AGENT_SESSION_MAX_RUNS {
            return Err("QiCut project has too many retained AI/MCP runs".to_owned());
        }
        if document
            .active_session_id
            .as_deref()
            .is_some_and(|active| !document.sessions.iter().any(|session| session.id == active))
        {
            return Err("QiCut active agent session does not exist".to_owned());
        }
        Ok(document)
    }

    fn qicut_write_document(&self, document: &QiCutAgentSessionDocument) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(document)
            .map_err(|error| format!("Could not encode QiCut agent sessions: {error}"))?;
        if bytes.len() > QICUT_AGENT_SESSION_MAX_FILE_BYTES {
            return Err("QiCut agent sessions exceeded the 8 MiB storage limit".to_owned());
        }
        let parent = self
            .document_path
            .parent()
            .ok_or_else(|| "QiCut agent session path has no parent".to_owned())?;
        let mut temporary = Builder::new()
            .prefix(".qicut-agent-session-")
            .tempfile_in(parent)
            .map_err(|error| {
                format!("Could not create QiCut agent session transaction: {error}")
            })?;
        temporary
            .write_all(&bytes)
            .and_then(|()| temporary.as_file().sync_all())
            .map_err(|error| format!("Could not write QiCut agent sessions: {error}"))?;
        temporary
            .persist(&self.document_path)
            .map_err(|error| format!("Could not commit QiCut agent sessions: {}", error.error))?;
        Ok(())
    }
}

fn qicut_agent_validate_external_session(
    session: QiCutAgentExternalSession,
) -> Result<QiCutAgentExternalSession, String> {
    if !session.agent_id.starts_with("qicut-acp:")
        || session.agent_id.len() > 128
        || session.session_id.trim().is_empty()
        || session.session_id.chars().count() > 512
        || session
            .session_id
            .chars()
            .any(|character| character.is_control())
    {
        return Err("QiCut external agent session metadata is invalid".to_owned());
    }
    Ok(session)
}

fn qicut_agent_validate_external_sessions(
    sessions: Vec<QiCutAgentExternalSession>,
) -> Result<Vec<QiCutAgentExternalSession>, String> {
    if sessions.len() > 16 {
        return Err("QiCut agent session contains too many external agent bindings".to_owned());
    }
    let mut agent_ids = Vec::with_capacity(sessions.len());
    let mut validated = Vec::with_capacity(sessions.len());
    for session in sessions {
        let session = qicut_agent_validate_external_session(session)?;
        if agent_ids.iter().any(|id: &String| id == &session.agent_id) {
            return Err(
                "QiCut agent session contains duplicate external agent bindings".to_owned(),
            );
        }
        agent_ids.push(session.agent_id.clone());
        validated.push(session);
    }
    Ok(validated)
}

fn qicut_agent_validate_messages(messages: &[Value]) -> Result<Vec<Value>, String> {
    if messages.len() > QICUT_AGENT_SESSION_MAX_MESSAGES {
        return Err("QiCut agent session contains too many messages".to_owned());
    }
    let mut validated = Vec::with_capacity(messages.len());
    for message in messages {
        let role = message.get("role").and_then(Value::as_str);
        if !matches!(role, Some("user" | "assistant" | "tool")) {
            return Err("QiCut agent session contains an unsupported message role".to_owned());
        }
        if serde_json::to_vec(message)
            .map_err(|error| format!("Could not validate QiCut agent message: {error}"))?
            .len()
            > QICUT_AGENT_SESSION_MAX_MESSAGE_BYTES
        {
            return Err("QiCut agent message exceeded the 256 KiB limit".to_owned());
        }
        validated.push(message.clone());
    }
    Ok(validated)
}

fn qicut_agent_clean_title(title: &str) -> Result<String, String> {
    let title = title
        .chars()
        .filter(|character| !character.is_control())
        .take(80)
        .collect::<String>();
    let title = title.trim();
    if title.is_empty() {
        return Err("QiCut AI session title cannot be empty".to_owned());
    }
    Ok(title.to_owned())
}

fn qicut_agent_session_id() -> Result<String, String> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|error| format!("Could not create a QiCut AI session ID: {error}"))?;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut id = String::with_capacity(32);
    for byte in bytes {
        id.push(HEX[usize::from(byte >> 4)] as char);
        id.push(HEX[usize::from(byte & 0x0f)] as char);
    }
    Ok(id)
}

fn qicut_agent_session_id_is_valid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn qicut_agent_project_key(project_id: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in project_id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("qicut-{hash:016x}")
}

pub(super) fn qicut_agent_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .try_into()
        .unwrap_or(u64::MAX)
}

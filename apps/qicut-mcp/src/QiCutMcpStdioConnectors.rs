//! QiCut's bounded MCP client for explicitly trusted native local servers.

use std::{
    collections::HashSet,
    process::Stdio,
    time::{Duration, Instant},
};

use qicut_services::{QiCutMcpStdioServer, QiCutMcpStdioStore};
use rmcp::{
    ServiceExt,
    model::{
        CallToolRequestParams, ClientCapabilities, ClientConfig, GetTaskParams, Implementation,
        PaginatedRequestParams, Task, TaskPayload,
    },
};
use serde_json::{Map, Value, json};

pub(super) const QICUT_MCP_STDIO_TOOL_LIMIT: usize = 256;
pub(super) const QICUT_MCP_STDIO_PAGE_LIMIT: usize = 32;
pub(super) const QICUT_MCP_STDIO_RESPONSE_LIMIT: usize = 8 << 20;
pub(super) const QICUT_MCP_STDIO_ARGUMENT_LIMIT: usize = 2 << 20;
pub(super) const QICUT_MCP_STDIO_CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
pub(super) const QICUT_MCP_STDIO_CALL_TIMEOUT: Duration = Duration::from_secs(120);
pub(super) const QICUT_MCP_STDIO_CLOSE_TIMEOUT: Duration = Duration::from_secs(3);
const QICUT_MCP_STDIO_TASK_POLL_LIMIT: usize = 120;
const QICUT_MCP_STDIO_TASK_POLL_INTERVAL_DEFAULT: u64 = 1_000;
const QICUT_MCP_STDIO_TASK_POLL_INTERVAL_MIN: u64 = 100;
const QICUT_MCP_STDIO_TASK_POLL_INTERVAL_MAX: u64 = 10_000;

pub fn qicut_mcp_stdio_connector_tools(
    store: &QiCutMcpStdioStore,
    server_id: &str,
) -> Result<Value, String> {
    let server = store.get(server_id).map_err(|error| error.to_string())?;
    let runtime = qicut_mcp_stdio_runtime()?;
    runtime.block_on(qicut_mcp_stdio_list_tools(server))
}

pub fn qicut_mcp_stdio_connector_call(
    store: &QiCutMcpStdioStore,
    server_id: &str,
    tool_name: &str,
    arguments: Option<Value>,
) -> Result<Value, String> {
    if tool_name.is_empty() || tool_name.len() > 128 || tool_name.chars().any(char::is_control) {
        return Err("tool_name must be 1 to 128 printable characters".to_owned());
    }
    let arguments = arguments.unwrap_or_else(|| json!({}));
    let Some(arguments) = arguments.as_object().cloned() else {
        return Err("MCP tool arguments must be a JSON object".to_owned());
    };
    qicut_mcp_stdio_check_argument_size(&arguments)?;
    let server = store.get(server_id).map_err(|error| error.to_string())?;
    let runtime = qicut_mcp_stdio_runtime()?;
    runtime.block_on(qicut_mcp_stdio_call_tool(
        server,
        tool_name.to_owned(),
        arguments,
    ))
}

pub(super) fn qicut_mcp_stdio_runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("could not create the local MCP runtime: {error}"))
}

async fn qicut_mcp_stdio_list_tools(server: QiCutMcpStdioServer) -> Result<Value, String> {
    let (mut client, mut child) = qicut_mcp_stdio_connect(&server).await?;
    let listing = tokio::time::timeout(QICUT_MCP_STDIO_CONNECT_TIMEOUT, async {
        let mut tools = Vec::new();
        let mut cursor = None;
        let mut cursors = HashSet::new();
        loop {
            if tools.len() >= QICUT_MCP_STDIO_TOOL_LIMIT {
                break;
            }
            let page = client
                .list_tools(
                    cursor
                        .map(|cursor| PaginatedRequestParams::default().with_cursor(Some(cursor))),
                )
                .await
                .map_err(|error| format!("local MCP tools/list failed: {error}"))?;
            let next_cursor = page.next_cursor;
            for tool in page.tools {
                tools.push(serde_json::to_value(tool).map_err(|error| error.to_string())?);
                if tools.len() >= QICUT_MCP_STDIO_TOOL_LIMIT {
                    break;
                }
            }
            if tools.len() >= QICUT_MCP_STDIO_TOOL_LIMIT {
                break;
            }
            let Some(next_cursor) = next_cursor else {
                break;
            };
            if next_cursor.is_empty()
                || next_cursor.len() > 1024
                || !cursors.insert(next_cursor.clone())
                || cursors.len() > QICUT_MCP_STDIO_PAGE_LIMIT
            {
                return Err(
                    "local MCP server returned an invalid or repeated pagination cursor".to_owned(),
                );
            }
            cursor = Some(next_cursor);
        }
        qicut_mcp_stdio_check_size(&tools)?;
        Ok::<_, String>(json!({
            "connector_id": server.id,
            "protocol": "MCP stdio",
            "tool_count": tools.len(),
            "truncated": tools.len() >= QICUT_MCP_STDIO_TOOL_LIMIT,
            "tools": tools
        }))
    })
    .await
    .map_err(|_| "local MCP tools/list exceeded QiCut's 30 second limit".to_owned())?;
    let close_result = qicut_mcp_stdio_close(&mut client, &mut child).await;
    match (listing, close_result) {
        (Ok(result), Ok(_)) => Ok(result),
        (Err(error), _) => Err(error),
        (_, Err(error)) => Err(error),
    }
}

async fn qicut_mcp_stdio_call_tool(
    server: QiCutMcpStdioServer,
    tool_name: String,
    arguments: Map<String, Value>,
) -> Result<Value, String> {
    let (mut client, mut child) = qicut_mcp_stdio_connect(&server).await?;
    let result = tokio::time::timeout(QICUT_MCP_STDIO_CALL_TIMEOUT, async {
        let mut cursor = None;
        let mut cursors = HashSet::new();
        let mut found = false;
        for _ in 0..QICUT_MCP_STDIO_PAGE_LIMIT {
            let page = client
                .list_tools(
                    cursor
                        .map(|cursor| PaginatedRequestParams::default().with_cursor(Some(cursor))),
                )
                .await
                .map_err(|error| format!("local MCP tools/list failed: {error}"))?;
            found |= page
                .tools
                .iter()
                .any(|tool| tool.name.as_ref() == tool_name);
            let Some(next_cursor) = page.next_cursor else {
                break;
            };
            if next_cursor.is_empty()
                || next_cursor.len() > 1024
                || !cursors.insert(next_cursor.clone())
            {
                return Err(
                    "local MCP server returned an invalid or repeated pagination cursor".to_owned(),
                );
            }
            cursor = Some(next_cursor);
        }
        if !found {
            return Err(format!(
                "local MCP server {} does not expose tool {tool_name}",
                server.id
            ));
        }
        let response = client
            .call_tool_once(CallToolRequestParams::new(tool_name.clone()).with_arguments(arguments))
            .await
            .map_err(|error| format!("local MCP tools/call failed: {error}"))?;
        let (result, task) = match response {
            rmcp::model::CallToolResponse::Complete(result) => (
                serde_json::to_value(result).map_err(|error| error.to_string())?,
                None,
            ),
            rmcp::model::CallToolResponse::InputRequired(_) => {
                return Err("local MCP tool requested interactive client input, which QiCut does not provide".to_owned());
            }
            rmcp::model::CallToolResponse::Task(task) => {
                let (result, task) =
                    qicut_mcp_stdio_wait_task(&client, task.task).await?;
                (result, Some(task))
            }
            _ => {
                return Err("local MCP server returned an unsupported call result".to_owned());
            }
        };
        qicut_mcp_stdio_check_size(&result)?;
        let mut response = json!({
            "connector_id": server.id,
            "tool_name": tool_name,
            "result": result
        });
        if let Some(task) = task {
            response["task"] = task;
        }
        qicut_mcp_stdio_check_size(&response)?;
        Ok::<_, String>(response)
    })
    .await
    .map_err(|_| "local MCP tools/call exceeded QiCut's 120 second limit".to_owned())?;
    let close_result = qicut_mcp_stdio_close(&mut client, &mut child).await;
    match (result, close_result) {
        (Ok(result), Ok(_)) => Ok(result),
        (Err(error), _) => Err(error),
        (_, Err(error)) => Err(error),
    }
}

async fn qicut_mcp_stdio_wait_task(
    client: &rmcp::service::RunningService<rmcp::RoleClient, ClientConfig>,
    seed: Task,
) -> Result<(Value, Value), String> {
    if seed.task_id.is_empty()
        || seed.task_id.len() > 256
        || seed.task_id.chars().any(char::is_control)
    {
        return Err("local MCP server returned an invalid task ID".to_owned());
    }
    qicut_mcp_stdio_check_size(&seed)?;

    let task_id = seed.task_id.clone();
    let started = Instant::now();
    let mut ttl = seed.ttl_ms.map(Duration::from_millis);
    let mut poll_interval = qicut_mcp_stdio_task_poll_interval(seed.poll_interval_ms);
    for _ in 0..QICUT_MCP_STDIO_TASK_POLL_LIMIT {
        if ttl.is_some_and(|ttl| started.elapsed() >= ttl) {
            return Err(format!(
                "local MCP task {task_id} expired before QiCut received its result"
            ));
        }
        let sleep_interval = ttl
            .map(|ttl| poll_interval.min(ttl.saturating_sub(started.elapsed())))
            .unwrap_or(poll_interval);
        tokio::time::sleep(sleep_interval).await;
        if ttl.is_some_and(|ttl| started.elapsed() >= ttl) {
            return Err(format!(
                "local MCP task {task_id} expired before QiCut received its result"
            ));
        }
        let response = client
            .get_task(GetTaskParams::new(task_id.clone()))
            .await
            .map_err(|error| format!("local MCP tasks/get failed for {task_id}: {error}"))?;
        qicut_mcp_stdio_check_size(&response.task)?;
        let task = response.task.task;
        if task.task_id != task_id {
            return Err(format!(
                "local MCP tasks/get returned task ID {} while polling {task_id}",
                task.task_id
            ));
        }
        ttl = task.ttl_ms.map(Duration::from_millis);
        match response.task.payload {
            TaskPayload::Completed { result } => {
                let metadata = serde_json::to_value(task).map_err(|error| error.to_string())?;
                qicut_mcp_stdio_check_size(&metadata)?;
                return Ok((Value::Object(result), metadata));
            }
            TaskPayload::Failed { error } => {
                let error = Value::Object(error);
                qicut_mcp_stdio_check_size(&error)?;
                return Err(format!("local MCP task {task_id} failed: {error}"));
            }
            TaskPayload::Cancelled => {
                return Err(format!("local MCP task {task_id} was cancelled"));
            }
            TaskPayload::InputRequired { .. } => {
                return Err(format!(
                    "local MCP task {task_id} requires interactive client input, which QiCut does not provide"
                ));
            }
            TaskPayload::Working => {
                if ttl.is_some_and(|ttl| started.elapsed() >= ttl) {
                    return Err(format!(
                        "local MCP task {task_id} expired before QiCut received its result"
                    ));
                }
                poll_interval = qicut_mcp_stdio_task_poll_interval(task.poll_interval_ms);
            }
            _ => {
                return Err(format!(
                    "local MCP task {task_id} returned an unsupported status"
                ));
            }
        }
    }

    Err(format!(
        "local MCP task {task_id} remained active after QiCut's {} poll limit",
        QICUT_MCP_STDIO_TASK_POLL_LIMIT
    ))
}

fn qicut_mcp_stdio_task_poll_interval(requested_ms: Option<u64>) -> Duration {
    Duration::from_millis(
        requested_ms
            .unwrap_or(QICUT_MCP_STDIO_TASK_POLL_INTERVAL_DEFAULT)
            .clamp(
                QICUT_MCP_STDIO_TASK_POLL_INTERVAL_MIN,
                QICUT_MCP_STDIO_TASK_POLL_INTERVAL_MAX,
            ),
    )
}

pub(super) async fn qicut_mcp_stdio_connect(
    server: &QiCutMcpStdioServer,
) -> Result<
    (
        rmcp::service::RunningService<rmcp::RoleClient, ClientConfig>,
        tokio::process::Child,
    ),
    String,
> {
    let mut command = tokio::process::Command::new(&server.command);
    command
        .args(&server.args)
        .env_clear()
        .current_dir(server.command.parent().unwrap_or(server.command.as_path()))
        .kill_on_drop(true);
    for name in &server.environment {
        let value = std::env::var_os(name)
            .ok_or_else(|| format!("allowlisted environment variable {name} is not set"))?;
        command.env(name, value);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| {
            format!(
                "could not launch trusted local MCP server {}: {error}",
                server.id
            )
        })?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| "local MCP stdin was unavailable".to_owned())?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "local MCP stdout was unavailable".to_owned())?;
    let transport = rmcp::transport::async_rw::AsyncRwTransport::new(stdout, stdin);
    let client = ClientConfig::new(
        ClientCapabilities::builder().enable_tasks().build(),
        Implementation::new("QiCut", env!("CARGO_PKG_VERSION")),
    );
    tokio::time::timeout(QICUT_MCP_STDIO_CONNECT_TIMEOUT, client.serve(transport))
        .await
        .map_err(|_| "local MCP server initialization exceeded QiCut's 30 second limit".to_owned())?
        .map(|client| (client, child))
        .map_err(|error| format!("local MCP server initialization failed: {error}"))
}

pub(super) async fn qicut_mcp_stdio_close(
    client: &mut rmcp::service::RunningService<rmcp::RoleClient, ClientConfig>,
    child: &mut tokio::process::Child,
) -> Result<(), String> {
    let close_result = client
        .close_with_timeout(QICUT_MCP_STDIO_CLOSE_TIMEOUT)
        .await
        .map(|_| ())
        .map_err(|error| format!("local MCP server did not close cleanly: {error}"));
    match tokio::time::timeout(QICUT_MCP_STDIO_CLOSE_TIMEOUT, child.wait()).await {
        Ok(Ok(_)) => close_result,
        Ok(Err(error)) => Err(format!("could not wait for local MCP server exit: {error}")),
        Err(_) => {
            child
                .start_kill()
                .map_err(|error| format!("could not stop local MCP server: {error}"))?;
            child
                .wait()
                .await
                .map_err(|error| format!("could not reap local MCP server: {error}"))?;
            close_result
        }
    }
}

pub(super) fn qicut_mcp_stdio_check_size(value: &impl serde::Serialize) -> Result<(), String> {
    let encoded = serde_json::to_vec(value).map_err(|error| error.to_string())?;
    if encoded.len() > QICUT_MCP_STDIO_RESPONSE_LIMIT {
        return Err("local MCP payload exceeds QiCut's 8 MiB response limit".to_owned());
    }
    Ok(())
}

pub(super) fn qicut_mcp_stdio_check_argument_size(
    arguments: &Map<String, Value>,
) -> Result<(), String> {
    let encoded = serde_json::to_vec(arguments).map_err(|error| error.to_string())?;
    if encoded.len() > QICUT_MCP_STDIO_ARGUMENT_LIMIT {
        return Err("MCP tool arguments exceed QiCut's 2 MiB limit".to_owned());
    }
    Ok(())
}

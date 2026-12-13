//! QiCut's bounded MCP client for explicitly trusted native local servers.

use std::{collections::HashSet, process::Stdio, time::Duration};

use qicut_services::{QiCutMcpStdioServer, QiCutMcpStdioStore};
use rmcp::{
    ServiceExt,
    model::{CallToolRequestParams, PaginatedRequestParams},
};
use serde_json::{Map, Value, json};

pub(super) const QICUT_MCP_STDIO_TOOL_LIMIT: usize = 256;
pub(super) const QICUT_MCP_STDIO_PAGE_LIMIT: usize = 32;
pub(super) const QICUT_MCP_STDIO_RESPONSE_LIMIT: usize = 8 << 20;
pub(super) const QICUT_MCP_STDIO_ARGUMENT_LIMIT: usize = 2 << 20;
pub(super) const QICUT_MCP_STDIO_CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
pub(super) const QICUT_MCP_STDIO_CALL_TIMEOUT: Duration = Duration::from_secs(120);
pub(super) const QICUT_MCP_STDIO_CLOSE_TIMEOUT: Duration = Duration::from_secs(3);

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
        let result = match response {
            rmcp::model::CallToolResponse::Complete(result) => serde_json::to_value(result)
                .map_err(|error| error.to_string())?,
            rmcp::model::CallToolResponse::InputRequired(_) => {
                return Err("local MCP tool requested interactive client input, which QiCut does not provide".to_owned());
            }
            rmcp::model::CallToolResponse::Task(_) => {
                return Err("local MCP server returned a task result, which QiCut does not yet poll".to_owned());
            }
            _ => {
                return Err("local MCP server returned an unsupported call result".to_owned());
            }
        };
        qicut_mcp_stdio_check_size(&result)?;
        Ok::<_, String>(json!({
            "connector_id": server.id,
            "tool_name": tool_name,
            "result": result
        }))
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

pub(super) async fn qicut_mcp_stdio_connect(
    server: &QiCutMcpStdioServer,
) -> Result<
    (
        rmcp::service::RunningService<rmcp::RoleClient, ()>,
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
    tokio::time::timeout(QICUT_MCP_STDIO_CONNECT_TIMEOUT, ().serve(transport))
        .await
        .map_err(|_| "local MCP server initialization exceeded QiCut's 30 second limit".to_owned())?
        .map(|client| (client, child))
        .map_err(|error| format!("local MCP server initialization failed: {error}"))
}

pub(super) async fn qicut_mcp_stdio_close(
    client: &mut rmcp::service::RunningService<rmcp::RoleClient, ()>,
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

//! QiCut's bounded Streamable HTTP client for explicitly configured MCP services.

use std::{
    collections::HashSet,
    thread,
    time::{Duration, Instant},
};

use qicut_services::{
    QiCutServiceCallResponse, QiCutServiceRequest, QiCutServiceResponseCompletion,
    QiCutServiceStore,
};
use rmcp::model::ProtocolVersion;
use serde_json::{Value, json};

const QICUT_MCP_CONNECTOR_TOOL_LIMIT: usize = 256;
const QICUT_MCP_CONNECTOR_PAGE_LIMIT: usize = 32;
const QICUT_MCP_CONNECTOR_RESPONSE_LIMIT: usize = 8 << 20;
const QICUT_MCP_CONNECTOR_ARGUMENT_LIMIT: usize = 2 << 20;
const QICUT_MCP_CONNECTOR_CURSOR_LIMIT: usize = 1024;
const QICUT_MCP_CONNECTOR_CALL_TIMEOUT: Duration = Duration::from_secs(120);
const QICUT_MCP_CONNECTOR_TASK_POLL_LIMIT: usize = 120;
const QICUT_MCP_CONNECTOR_TASK_POLL_INTERVAL_DEFAULT: u64 = 1_000;
const QICUT_MCP_CONNECTOR_TASK_POLL_INTERVAL_MIN: u64 = 100;
const QICUT_MCP_CONNECTOR_TASK_POLL_INTERVAL_MAX: u64 = 10_000;

#[derive(Clone, Debug)]
struct QiCutMcpConnection {
    service_id: String,
    session_id: Option<String>,
    protocol_version: String,
    next_request_id: u64,
    response_bytes: usize,
    deadline: Option<Instant>,
}

#[derive(Debug)]
struct QiCutMcpRpcResponse {
    result: Value,
}

pub fn qicut_mcp_connector_tools(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<Value, String> {
    let mut connection = qicut_mcp_connector_open(services, service_id)?;
    let (tools, truncated) = qicut_mcp_connector_list_tools(services, &mut connection)?;
    Ok(json!({
        "connector_id": service_id,
        "protocol": "MCP Streamable HTTP",
        "protocol_version": connection.protocol_version,
        "tool_count": tools.len(),
        "truncated": truncated,
        "tools": tools
    }))
}

pub fn qicut_mcp_connector_call(
    services: &QiCutServiceStore,
    service_id: &str,
    tool_name: &str,
    arguments: Option<Value>,
) -> Result<Value, String> {
    if tool_name.is_empty() || tool_name.len() > 128 || tool_name.chars().any(char::is_control) {
        return Err("tool_name must be 1 to 128 printable characters".to_owned());
    }
    let arguments = arguments.unwrap_or_else(|| json!({}));
    if !arguments.is_object() {
        return Err("MCP tool arguments must be a JSON object".to_owned());
    }
    qicut_mcp_connector_check_argument_size(&arguments)?;

    let deadline = Instant::now() + QICUT_MCP_CONNECTOR_CALL_TIMEOUT;
    let mut connection =
        qicut_mcp_connector_open_with_deadline(services, service_id, Some(deadline))?;
    let (tools, _) = qicut_mcp_connector_list_tools(services, &mut connection)?;
    if !tools
        .iter()
        .any(|tool| tool.get("name").and_then(Value::as_str) == Some(tool_name))
    {
        return Err(format!(
            "MCP connector {service_id} does not currently expose tool {tool_name}"
        ));
    }
    let response = qicut_mcp_connector_request(
        services,
        &mut connection,
        "tools/call",
        json!({ "name": tool_name, "arguments": arguments }),
        false,
    )?;
    let (result, task) =
        qicut_mcp_connector_wait_for_task(services, &mut connection, response.result)?;
    let mut response = json!({
        "connector_id": service_id,
        "tool_name": tool_name,
        "protocol_version": connection.protocol_version,
        "result": result
    });
    if let Some(task) = task {
        response["task"] = task;
    }
    qicut_mcp_connector_check_size(&response)?;
    Ok(response)
}

pub fn qicut_mcp_connector_prompts(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<Value, String> {
    let mut connection = qicut_mcp_connector_open(services, service_id)?;
    let (prompts, truncated) =
        qicut_mcp_connector_list_items(services, &mut connection, "prompts/list", "prompts")?;
    let prompts = prompts
        .into_iter()
        .filter_map(|prompt| {
            qicut_mcp_connector_pick_fields(&prompt, &["name", "title", "description", "arguments"])
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "connector_id": service_id,
        "protocol_version": connection.protocol_version,
        "prompt_count": prompts.len(),
        "truncated": truncated,
        "prompts": prompts
    }))
}

pub fn qicut_mcp_connector_get_prompt(
    services: &QiCutServiceStore,
    service_id: &str,
    prompt_name: &str,
    arguments: Option<Value>,
) -> Result<Value, String> {
    if prompt_name.is_empty()
        || prompt_name.len() > 128
        || prompt_name.chars().any(char::is_control)
    {
        return Err("prompt_name must be 1 to 128 printable characters".to_owned());
    }
    let arguments = arguments.unwrap_or_else(|| json!({}));
    if !arguments.is_object()
        || arguments
            .as_object()
            .is_some_and(|values| values.values().any(|value| !value.is_string()))
    {
        return Err("MCP prompt arguments must be a JSON object of string values".to_owned());
    }
    qicut_mcp_connector_check_argument_size(&arguments)?;

    let mut connection = qicut_mcp_connector_open(services, service_id)?;
    let (prompts, _) =
        qicut_mcp_connector_list_items(services, &mut connection, "prompts/list", "prompts")?;
    if !prompts
        .iter()
        .any(|prompt| prompt.get("name").and_then(Value::as_str) == Some(prompt_name))
    {
        return Err(format!(
            "MCP connector {service_id} does not currently expose prompt {prompt_name}"
        ));
    }
    let response = qicut_mcp_connector_request(
        services,
        &mut connection,
        "prompts/get",
        json!({ "name": prompt_name, "arguments": arguments }),
        false,
    )?;
    Ok(json!({
        "connector_id": service_id,
        "prompt_name": prompt_name,
        "protocol_version": connection.protocol_version,
        "result": response.result
    }))
}

pub fn qicut_mcp_connector_resources(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<Value, String> {
    let mut connection = qicut_mcp_connector_open(services, service_id)?;
    let (resources, resources_truncated) =
        qicut_mcp_connector_list_items(services, &mut connection, "resources/list", "resources")?;
    let resources = resources
        .into_iter()
        .filter_map(|resource| {
            qicut_mcp_connector_pick_fields(
                &resource,
                &["uri", "name", "title", "description", "mimeType", "size"],
            )
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "connector_id": service_id,
        "protocol_version": connection.protocol_version,
        "resource_count": resources.len(),
        "truncated": resources_truncated,
        "resources": resources
    }))
}

pub fn qicut_mcp_connector_resource_templates(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<Value, String> {
    let mut connection = qicut_mcp_connector_open(services, service_id)?;
    let (templates, truncated) = qicut_mcp_connector_list_items(
        services,
        &mut connection,
        "resources/templates/list",
        "resourceTemplates",
    )?;
    let templates = templates
        .into_iter()
        .filter_map(|template| {
            qicut_mcp_connector_pick_fields(
                &template,
                &["uriTemplate", "name", "title", "description", "mimeType"],
            )
        })
        .collect::<Vec<_>>();
    Ok(json!({
        "connector_id": service_id,
        "protocol_version": connection.protocol_version,
        "template_count": templates.len(),
        "truncated": truncated,
        "resource_templates": templates
    }))
}

pub fn qicut_mcp_connector_read_resource(
    services: &QiCutServiceStore,
    service_id: &str,
    uri: &str,
) -> Result<Value, String> {
    if uri.is_empty() || uri.len() > 4096 || uri.chars().any(char::is_control) {
        return Err("resource URI must be 1 to 4096 printable characters".to_owned());
    }
    let mut connection = qicut_mcp_connector_open(services, service_id)?;
    let (resources, _) =
        qicut_mcp_connector_list_items(services, &mut connection, "resources/list", "resources")?;
    if !resources
        .iter()
        .any(|resource| resource.get("uri").and_then(Value::as_str) == Some(uri))
    {
        return Err(format!(
            "MCP connector {service_id} does not currently expose resource {uri}"
        ));
    }
    let response = qicut_mcp_connector_request(
        services,
        &mut connection,
        "resources/read",
        json!({ "uri": uri }),
        false,
    )?;
    Ok(json!({
        "connector_id": service_id,
        "uri": uri,
        "protocol_version": connection.protocol_version,
        "result": response.result
    }))
}

fn qicut_mcp_connector_check_argument_size(arguments: &Value) -> Result<(), String> {
    let encoded = serde_json::to_vec(arguments)
        .map_err(|error| format!("could not encode MCP arguments: {error}"))?;
    if encoded.len() > QICUT_MCP_CONNECTOR_ARGUMENT_LIMIT {
        return Err(format!(
            "MCP arguments exceed {} MiB",
            QICUT_MCP_CONNECTOR_ARGUMENT_LIMIT >> 20
        ));
    }
    Ok(())
}

fn qicut_mcp_connector_wait_for_task(
    services: &QiCutServiceStore,
    connection: &mut QiCutMcpConnection,
    initial_result: Value,
) -> Result<(Value, Option<Value>), String> {
    if initial_result.get("resultType").and_then(Value::as_str) != Some("task") {
        return Ok((initial_result, None));
    }
    qicut_mcp_connector_check_size(&initial_result)?;

    let task_id = qicut_mcp_connector_task_id(&initial_result)?;
    let started = Instant::now();
    let mut ttl = qicut_mcp_connector_task_duration(&initial_result, "ttlMs")?;
    let mut poll_interval = qicut_mcp_connector_task_poll_interval(&initial_result)?;
    for _ in 0..QICUT_MCP_CONNECTOR_TASK_POLL_LIMIT {
        qicut_mcp_connector_task_check_deadlines(connection, started, ttl, &task_id)?;
        let mut delay = poll_interval;
        if let Some(ttl) = ttl {
            delay = delay.min(ttl.saturating_sub(started.elapsed()));
        }
        if let Some(deadline) = connection.deadline {
            delay = delay.min(deadline.saturating_duration_since(Instant::now()));
        }
        thread::sleep(delay);
        qicut_mcp_connector_task_check_deadlines(connection, started, ttl, &task_id)?;

        let response = qicut_mcp_connector_request(
            services,
            connection,
            "tasks/get",
            json!({ "taskId": task_id }),
            false,
        )?;
        qicut_mcp_connector_check_size(&response.result)?;
        if response.result.get("resultType").and_then(Value::as_str) != Some("complete") {
            return Err(format!(
                "remote MCP tasks/get returned an invalid result type for task {task_id}"
            ));
        }
        let returned_task_id = qicut_mcp_connector_task_id(&response.result)?;
        if returned_task_id != task_id {
            return Err(format!(
                "remote MCP tasks/get returned task ID {returned_task_id} while polling {task_id}"
            ));
        }
        ttl = qicut_mcp_connector_task_duration(&response.result, "ttlMs")?;
        match response
            .result
            .get("status")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("remote MCP task {task_id} returned no status"))?
        {
            "completed" => {
                let result = response
                    .result
                    .get("result")
                    .filter(|result| result.is_object())
                    .cloned()
                    .ok_or_else(|| {
                        format!("remote MCP task {task_id} completed without an object result")
                    })?;
                let metadata = qicut_mcp_connector_task_metadata(&response.result);
                qicut_mcp_connector_check_size(&metadata)?;
                return Ok((result, Some(metadata)));
            }
            "failed" => {
                let error = response.result.get("error").cloned().unwrap_or(Value::Null);
                if !error.is_object() {
                    return Err(format!(
                        "remote MCP task {task_id} failed without an error object"
                    ));
                }
                return Err(format!("remote MCP task {task_id} failed: {error}"));
            }
            "cancelled" => {
                return Err(format!("remote MCP task {task_id} was cancelled"));
            }
            "input_required" => {
                return Err(format!(
                    "remote MCP task {task_id} requires interactive client input, which QiCut does not provide"
                ));
            }
            "working" => {
                poll_interval = qicut_mcp_connector_task_poll_interval(&response.result)?;
            }
            status => {
                return Err(format!(
                    "remote MCP task {task_id} returned unsupported status {status}"
                ));
            }
        }
    }

    Err(format!(
        "remote MCP task {task_id} remained active after QiCut's {} poll limit",
        QICUT_MCP_CONNECTOR_TASK_POLL_LIMIT
    ))
}

fn qicut_mcp_connector_task_id(task: &Value) -> Result<String, String> {
    let task_id = task
        .get("taskId")
        .and_then(Value::as_str)
        .ok_or_else(|| "remote MCP server returned a task without a string taskId".to_owned())?;
    if task_id.is_empty() || task_id.len() > 256 || task_id.chars().any(char::is_control) {
        return Err("remote MCP server returned an invalid taskId".to_owned());
    }
    Ok(task_id.to_owned())
}

fn qicut_mcp_connector_task_duration(
    task: &Value,
    field: &str,
) -> Result<Option<Duration>, String> {
    match task.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_u64()
            .map(Duration::from_millis)
            .map(Some)
            .ok_or_else(|| format!("remote MCP task has invalid {field}")),
    }
}

fn qicut_mcp_connector_task_poll_interval(task: &Value) -> Result<Duration, String> {
    let requested_ms = match task.get("pollIntervalMs") {
        None | Some(Value::Null) => QICUT_MCP_CONNECTOR_TASK_POLL_INTERVAL_DEFAULT,
        Some(value) => value
            .as_u64()
            .ok_or_else(|| "remote MCP task has invalid pollIntervalMs".to_owned())?,
    };
    Ok(Duration::from_millis(requested_ms.clamp(
        QICUT_MCP_CONNECTOR_TASK_POLL_INTERVAL_MIN,
        QICUT_MCP_CONNECTOR_TASK_POLL_INTERVAL_MAX,
    )))
}

fn qicut_mcp_connector_task_check_deadlines(
    connection: &QiCutMcpConnection,
    started: Instant,
    ttl: Option<Duration>,
    task_id: &str,
) -> Result<(), String> {
    if ttl.is_some_and(|ttl| started.elapsed() >= ttl) {
        return Err(format!(
            "remote MCP task {task_id} expired before QiCut received its result"
        ));
    }
    if connection
        .deadline
        .is_some_and(|deadline| Instant::now() >= deadline)
    {
        return Err(format!(
            "remote MCP connector call exceeded QiCut's {} second deadline",
            QICUT_MCP_CONNECTOR_CALL_TIMEOUT.as_secs()
        ));
    }
    Ok(())
}

fn qicut_mcp_connector_task_metadata(task: &Value) -> Value {
    qicut_mcp_connector_pick_fields(
        task,
        &[
            "taskId",
            "status",
            "statusMessage",
            "createdAt",
            "lastUpdatedAt",
            "ttlMs",
            "pollIntervalMs",
        ],
    )
    .unwrap_or_else(|| json!({}))
}

fn qicut_mcp_connector_check_size(value: &impl serde::Serialize) -> Result<(), String> {
    let encoded = serde_json::to_vec(value)
        .map_err(|error| format!("could not encode remote MCP response: {error}"))?;
    if encoded.len() > QICUT_MCP_CONNECTOR_RESPONSE_LIMIT {
        return Err(format!(
            "remote MCP payload exceeds {} MiB",
            QICUT_MCP_CONNECTOR_RESPONSE_LIMIT >> 20
        ));
    }
    Ok(())
}

fn qicut_mcp_connector_pick_fields(value: &Value, allowed: &[&str]) -> Option<Value> {
    let object = value.as_object()?;
    let mut selected = serde_json::Map::new();
    for key in allowed {
        if let Some(value) = object.get(*key) {
            selected.insert((*key).to_owned(), value.clone());
        }
    }
    Some(Value::Object(selected))
}

fn qicut_mcp_connector_open(
    services: &QiCutServiceStore,
    service_id: &str,
) -> Result<QiCutMcpConnection, String> {
    qicut_mcp_connector_open_with_deadline(services, service_id, None)
}

fn qicut_mcp_connector_open_with_deadline(
    services: &QiCutServiceStore,
    service_id: &str,
    deadline: Option<Instant>,
) -> Result<QiCutMcpConnection, String> {
    if !services
        .list()
        .map_err(|error| error.to_string())?
        .iter()
        .any(|service| service.id == service_id)
    {
        return Err(format!(
            "configured QiCut service {service_id} was not found"
        ));
    }
    let mut connection = QiCutMcpConnection {
        service_id: service_id.to_owned(),
        session_id: None,
        protocol_version: ProtocolVersion::LATEST_WITH_INITIALIZE.as_str().to_owned(),
        next_request_id: 1,
        response_bytes: 0,
        deadline,
    };
    let handshake_version = ProtocolVersion::LATEST_WITH_INITIALIZE.as_str();
    let response = qicut_mcp_connector_request(
        services,
        &mut connection,
        "initialize",
        json!({
            "protocolVersion": handshake_version,
            "capabilities": {"extensions": {"io.modelcontextprotocol/tasks": {}}},
            "clientInfo": { "name": "QiCut", "version": env!("CARGO_PKG_VERSION") }
        }),
        false,
    )?;
    let server_version = response
        .result
        .get("protocolVersion")
        .and_then(Value::as_str)
        .ok_or_else(|| "MCP initialize response has no protocolVersion".to_owned())?;
    if server_version.is_empty()
        || server_version.len() > 32
        || server_version.chars().any(char::is_control)
    {
        return Err("MCP server returned an invalid protocolVersion".to_owned());
    }
    connection.protocol_version = server_version.to_owned();
    qicut_mcp_connector_request(
        services,
        &mut connection,
        "notifications/initialized",
        Value::Null,
        true,
    )?;
    Ok(connection)
}

fn qicut_mcp_connector_list_tools(
    services: &QiCutServiceStore,
    connection: &mut QiCutMcpConnection,
) -> Result<(Vec<Value>, bool), String> {
    let mut cursor = None::<String>;
    let mut seen_cursors = HashSet::new();
    let mut tools = Vec::new();
    let mut names = HashSet::new();
    let mut truncated = false;

    for page in 0..QICUT_MCP_CONNECTOR_PAGE_LIMIT {
        let mut params = serde_json::Map::new();
        if let Some(cursor_value) = cursor.take() {
            params.insert("cursor".to_owned(), Value::String(cursor_value));
        }
        let response = qicut_mcp_connector_request(
            services,
            connection,
            "tools/list",
            Value::Object(params),
            false,
        )?;
        let page_tools = response
            .result
            .get("tools")
            .and_then(Value::as_array)
            .ok_or_else(|| "MCP tools/list result has no tools array".to_owned())?;
        let has_next_cursor = response
            .result
            .get("nextCursor")
            .and_then(Value::as_str)
            .is_some_and(|cursor| !cursor.is_empty());
        for (index, tool) in page_tools.iter().enumerate() {
            let Some(name) = tool.get("name").and_then(Value::as_str) else {
                continue;
            };
            if name.is_empty()
                || name.len() > 128
                || name.chars().any(char::is_control)
                || !tool.get("inputSchema").is_some_and(Value::is_object)
                || !names.insert(name.to_owned())
            {
                continue;
            }
            let mut safe_tool = serde_json::Map::new();
            for key in [
                "name",
                "title",
                "description",
                "inputSchema",
                "outputSchema",
                "annotations",
            ] {
                if let Some(value) = tool.get(key) {
                    safe_tool.insert(key.to_owned(), value.clone());
                }
            }
            tools.push(Value::Object(safe_tool));
            if tools.len() == QICUT_MCP_CONNECTOR_TOOL_LIMIT {
                truncated = index + 1 < page_tools.len() || has_next_cursor;
                return Ok((tools, truncated));
            }
        }
        let next_cursor = response
            .result
            .get("nextCursor")
            .and_then(Value::as_str)
            .filter(|cursor| !cursor.is_empty())
            .map(str::to_owned);
        let Some(next_cursor) = next_cursor else {
            break;
        };
        if next_cursor.len() > QICUT_MCP_CONNECTOR_CURSOR_LIMIT
            || !seen_cursors.insert(next_cursor.clone())
        {
            return Err("MCP server returned an invalid or repeated tools/list cursor".to_owned());
        }
        if page + 1 == QICUT_MCP_CONNECTOR_PAGE_LIMIT {
            truncated = true;
            break;
        }
        cursor = Some(next_cursor);
    }
    Ok((tools, truncated))
}

fn qicut_mcp_connector_list_items(
    services: &QiCutServiceStore,
    connection: &mut QiCutMcpConnection,
    method: &str,
    collection_key: &str,
) -> Result<(Vec<Value>, bool), String> {
    let mut cursor = None::<String>;
    let mut seen_cursors = HashSet::new();
    let mut items = Vec::new();
    let mut truncated = false;

    for page in 0..QICUT_MCP_CONNECTOR_PAGE_LIMIT {
        let mut params = serde_json::Map::new();
        if let Some(cursor_value) = cursor.take() {
            params.insert("cursor".to_owned(), Value::String(cursor_value));
        }
        let response = qicut_mcp_connector_request(
            services,
            connection,
            method,
            Value::Object(params),
            false,
        )?;
        let page_items = response
            .result
            .get(collection_key)
            .and_then(Value::as_array)
            .ok_or_else(|| format!("MCP {method} result has no {collection_key} array"))?;
        for item in page_items {
            if items.len() == QICUT_MCP_CONNECTOR_TOOL_LIMIT {
                truncated = true;
                return Ok((items, truncated));
            }
            items.push(item.clone());
        }
        let next_cursor = response
            .result
            .get("nextCursor")
            .and_then(Value::as_str)
            .filter(|cursor| !cursor.is_empty())
            .map(str::to_owned);
        if items.len() == QICUT_MCP_CONNECTOR_TOOL_LIMIT && next_cursor.is_some() {
            truncated = true;
            break;
        }
        let Some(next_cursor) = next_cursor else {
            break;
        };
        if next_cursor.len() > QICUT_MCP_CONNECTOR_CURSOR_LIMIT
            || !seen_cursors.insert(next_cursor.clone())
        {
            return Err(format!(
                "MCP {method} returned an invalid or repeated pagination cursor"
            ));
        }
        if page + 1 == QICUT_MCP_CONNECTOR_PAGE_LIMIT {
            truncated = true;
            break;
        }
        cursor = Some(next_cursor);
    }
    Ok((items, truncated))
}

fn qicut_mcp_connector_request(
    services: &QiCutServiceStore,
    connection: &mut QiCutMcpConnection,
    method: &str,
    params: Value,
    notification: bool,
) -> Result<QiCutMcpRpcResponse, String> {
    let request_id = if notification {
        None
    } else {
        let id = connection.next_request_id;
        connection.next_request_id = id
            .checked_add(1)
            .ok_or_else(|| "MCP request ID overflow".to_owned())?;
        Some(id)
    };
    let mut request = serde_json::Map::new();
    request.insert("jsonrpc".to_owned(), json!("2.0"));
    if let Some(id) = request_id {
        request.insert("id".to_owned(), json!(id));
    }
    request.insert("method".to_owned(), json!(method));
    if !notification || !params.is_null() {
        request.insert("params".to_owned(), params);
    }
    let body = serde_json::to_vec(&Value::Object(request))
        .map_err(|error| format!("could not encode MCP request: {error}"))?;
    let mut headers = vec![(
        "Accept".to_owned(),
        "application/json, text/event-stream".to_owned(),
    )];
    if method != "initialize" && connection.protocol_version.as_str() >= "2025-03-26" {
        headers.push((
            "MCP-Protocol-Version".to_owned(),
            connection.protocol_version.clone(),
        ));
    }
    if let Some(session_id) = &connection.session_id {
        headers.push(("MCP-Session-Id".to_owned(), session_id.clone()));
    }
    let remaining_response_bytes = QICUT_MCP_CONNECTOR_RESPONSE_LIMIT
        .checked_sub(connection.response_bytes)
        .filter(|remaining| *remaining > 0)
        .ok_or_else(|| "remote MCP transaction exhausted its response-size limit".to_owned())?;
    let service_request = QiCutServiceRequest {
        method: "POST",
        path: "",
        headers: &headers,
        content_type: Some("application/json"),
        body: Some(&body),
        response_completion: request_id.map(QiCutServiceResponseCompletion::McpJsonRpcResponseId),
    };
    let response = if let Some(deadline) = connection.deadline {
        let timeout = deadline.saturating_duration_since(Instant::now());
        if timeout < Duration::from_millis(1) {
            return Err(format!(
                "remote MCP connector call exceeded QiCut's {} second deadline",
                QICUT_MCP_CONNECTOR_CALL_TIMEOUT.as_secs()
            ));
        }
        services.call_bounded_with_timeout(
            &connection.service_id,
            service_request,
            remaining_response_bytes as u64,
            timeout,
        )
    } else {
        services.call_bounded(
            &connection.service_id,
            service_request,
            remaining_response_bytes as u64,
        )
    }
    .map_err(|error| error.to_string())?;
    connection.response_bytes = connection
        .response_bytes
        .checked_add(response.body.len())
        .ok_or_else(|| "remote MCP response byte count overflow".to_owned())?;
    if connection.response_bytes > QICUT_MCP_CONNECTOR_RESPONSE_LIMIT {
        return Err(format!(
            "remote MCP transaction exceeds {} MiB total response data",
            QICUT_MCP_CONNECTOR_RESPONSE_LIMIT >> 20
        ));
    }
    if let Some(session_id) = &response.session_id {
        if session_id.is_empty()
            || session_id.len() > 4096
            || session_id.chars().any(char::is_control)
        {
            return Err("MCP server returned an invalid MCP-Session-Id header".to_owned());
        }
        connection.session_id = Some(session_id.clone());
    }
    if notification {
        if !(200..300).contains(&response.status) {
            return Err(qicut_mcp_connector_status_error(&response));
        }
        return Ok(QiCutMcpRpcResponse {
            result: Value::Null,
        });
    }
    if response.status != 200 {
        return Err(qicut_mcp_connector_status_error(&response));
    }
    let request_id = request_id.expect("non-notification MCP requests have an ID");
    let message = qicut_mcp_connector_response_message(&response, request_id)?;
    if let Some(error) = message.get("error") {
        let code = error
            .get("code")
            .and_then(Value::as_i64)
            .map_or_else(|| "unknown".to_owned(), |code| code.to_string());
        let text = error
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("remote MCP server returned a JSON-RPC error");
        return Err(format!("remote MCP error {code}: {text}"));
    }
    let result = message
        .get("result")
        .cloned()
        .ok_or_else(|| "remote MCP response has no result object".to_owned())?;
    Ok(QiCutMcpRpcResponse { result })
}

fn qicut_mcp_connector_status_error(response: &QiCutServiceCallResponse) -> String {
    format!(
        "remote MCP endpoint returned HTTP {}{}",
        response.status,
        response
            .content_type
            .as_deref()
            .map(|content_type| format!(" ({content_type})"))
            .unwrap_or_default()
    )
}

fn qicut_mcp_connector_response_message(
    response: &QiCutServiceCallResponse,
    request_id: u64,
) -> Result<Value, String> {
    if response.body.len() > QICUT_MCP_CONNECTOR_RESPONSE_LIMIT {
        return Err(format!(
            "remote MCP response exceeds {} MiB",
            QICUT_MCP_CONNECTOR_RESPONSE_LIMIT >> 20
        ));
    }
    let content_type = response
        .content_type
        .as_deref()
        .unwrap_or_default()
        .split(';')
        .next()
        .unwrap_or_default()
        .trim();
    if content_type.eq_ignore_ascii_case("application/json") {
        let message: Value = serde_json::from_slice(&response.body)
            .map_err(|error| format!("invalid remote MCP JSON response: {error}"))?;
        return qicut_mcp_connector_match_response(message, request_id);
    }
    if !content_type.eq_ignore_ascii_case("text/event-stream") {
        return Err(format!(
            "remote MCP response used unsupported content type {content_type:?}"
        ));
    }
    let text = std::str::from_utf8(&response.body)
        .map_err(|error| format!("remote MCP event stream is not UTF-8: {error}"))?;
    let mut data_lines = Vec::new();
    for line in text.lines().chain(std::iter::once("")) {
        if line.is_empty() {
            if data_lines.is_empty() {
                continue;
            }
            let payload = data_lines.join("\n");
            data_lines.clear();
            if let Ok(message) = serde_json::from_str::<Value>(&payload)
                && message.get("id").and_then(Value::as_u64) == Some(request_id)
            {
                return qicut_mcp_connector_match_response(message, request_id);
            }
        } else if let Some(data) = line.strip_prefix("data:") {
            data_lines.push(data.strip_prefix(' ').unwrap_or(data).to_owned());
        }
    }
    Err(format!(
        "remote MCP event stream did not contain a response for request {request_id}"
    ))
}

fn qicut_mcp_connector_match_response(message: Value, request_id: u64) -> Result<Value, String> {
    if message.get("jsonrpc").and_then(Value::as_str) != Some("2.0")
        || message.get("id").and_then(Value::as_u64) != Some(request_id)
    {
        return Err(format!(
            "remote MCP response did not match request {request_id}"
        ));
    }
    Ok(message)
}

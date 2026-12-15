//! Bounded prompt and resource operations for trusted local MCP servers.

use qicut_services::QiCutMcpStdioStore;
use rmcp::model::{GetPromptRequestParams, PaginatedRequestParams, ReadResourceRequestParams};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::qicut_mcp_stdio_connectors::{
    QICUT_MCP_STDIO_CALL_TIMEOUT, QICUT_MCP_STDIO_CONNECT_TIMEOUT, QICUT_MCP_STDIO_PAGE_LIMIT,
    QICUT_MCP_STDIO_TOOL_LIMIT, qicut_mcp_stdio_check_argument_size, qicut_mcp_stdio_check_size,
    qicut_mcp_stdio_close, qicut_mcp_stdio_connect, qicut_mcp_stdio_runtime,
};

macro_rules! qicut_mcp_stdio_collect_pages {
    ($client:ident, $method:ident, $field:ident) => {{
        let mut items = Vec::new();
        let mut cursor = None;
        let mut cursors = std::collections::HashSet::new();
        let mut truncated = false;
        for page_index in 0..QICUT_MCP_STDIO_PAGE_LIMIT {
            let page = $client
                .$method(
                    cursor
                        .map(|cursor| PaginatedRequestParams::default().with_cursor(Some(cursor))),
                )
                .await
                .map_err(|error| format!("local MCP {} failed: {error}", stringify!($method)))?;
            let next_cursor = page.next_cursor;
            let remaining = QICUT_MCP_STDIO_TOOL_LIMIT.saturating_sub(items.len());
            let page_items = page.$field;
            truncated |= page_items.len() > remaining;
            items.extend(page_items.into_iter().take(remaining));
            let Some(next_cursor) = next_cursor else {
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
            if items.len() >= QICUT_MCP_STDIO_TOOL_LIMIT {
                truncated = true;
                break;
            }
            cursor = Some(next_cursor);
            if page_index + 1 == QICUT_MCP_STDIO_PAGE_LIMIT {
                truncated = true;
            }
        }
        (items, truncated)
    }};
}

pub fn qicut_mcp_stdio_connector_prompts(
    store: &QiCutMcpStdioStore,
    server_id: &str,
) -> Result<Value, String> {
    let server = store.get(server_id).map_err(|error| error.to_string())?;
    qicut_mcp_stdio_runtime()?.block_on(qicut_mcp_stdio_list_prompts(server))
}

pub fn qicut_mcp_stdio_connector_get_prompt(
    store: &QiCutMcpStdioStore,
    server_id: &str,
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
    let Some(arguments) = arguments.as_object().cloned() else {
        return Err("MCP prompt arguments must be a JSON object of strings".to_owned());
    };
    if arguments.values().any(|value| !value.is_string()) {
        return Err("MCP prompt arguments must be a JSON object of strings".to_owned());
    }
    qicut_mcp_stdio_check_argument_size(&arguments)?;
    let server = store.get(server_id).map_err(|error| error.to_string())?;
    qicut_mcp_stdio_runtime()?.block_on(qicut_mcp_stdio_get_prompt(
        server,
        prompt_name.to_owned(),
        arguments,
    ))
}

pub fn qicut_mcp_stdio_connector_resources(
    store: &QiCutMcpStdioStore,
    server_id: &str,
) -> Result<Value, String> {
    let server = store.get(server_id).map_err(|error| error.to_string())?;
    qicut_mcp_stdio_runtime()?.block_on(qicut_mcp_stdio_list_resources(server))
}

pub fn qicut_mcp_stdio_connector_resource_templates(
    store: &QiCutMcpStdioStore,
    server_id: &str,
) -> Result<Value, String> {
    let server = store.get(server_id).map_err(|error| error.to_string())?;
    qicut_mcp_stdio_runtime()?.block_on(qicut_mcp_stdio_list_resource_templates(server))
}

pub fn qicut_mcp_stdio_connector_read_resource(
    store: &QiCutMcpStdioStore,
    server_id: &str,
    uri: &str,
) -> Result<Value, String> {
    if uri.is_empty() || uri.len() > 4096 || uri.chars().any(char::is_control) {
        return Err("resource URI must be 1 to 4096 printable characters".to_owned());
    }
    let server = store.get(server_id).map_err(|error| error.to_string())?;
    qicut_mcp_stdio_runtime()?.block_on(qicut_mcp_stdio_read_resource(server, uri.to_owned()))
}

async fn qicut_mcp_stdio_list_prompts(
    server: qicut_services::QiCutMcpStdioServer,
) -> Result<Value, String> {
    let (mut client, mut child) = qicut_mcp_stdio_connect(&server).await?;
    let result = tokio::time::timeout(QICUT_MCP_STDIO_CONNECT_TIMEOUT, async {
        let (prompts, truncated) = qicut_mcp_stdio_collect_pages!(client, list_prompts, prompts);
        let prompts = prompts
            .iter()
            .filter_map(|prompt| {
                let prompt = serde_json::to_value(prompt).ok()?;
                qicut_mcp_stdio_pick_fields(&prompt, &["name", "title", "description", "arguments"])
            })
            .collect::<Vec<_>>();
        let value = json!({
            "connector_id": server.id,
            "protocol": "MCP stdio",
            "prompt_count": prompts.len(),
            "truncated": truncated,
            "prompts": prompts
        });
        qicut_mcp_stdio_check_size(&value)?;
        Ok::<_, String>(value)
    })
    .await
    .map_err(|_| "local MCP prompts/list exceeded QiCut's 30 second limit".to_owned())?;
    qicut_mcp_stdio_finish(result, &mut client, &mut child).await
}

async fn qicut_mcp_stdio_get_prompt(
    server: qicut_services::QiCutMcpStdioServer,
    prompt_name: String,
    arguments: Map<String, Value>,
) -> Result<Value, String> {
    let (mut client, mut child) = qicut_mcp_stdio_connect(&server).await?;
    let result = tokio::time::timeout(QICUT_MCP_STDIO_CALL_TIMEOUT, async {
        let (prompts, _) = qicut_mcp_stdio_collect_pages!(client, list_prompts, prompts);
        if !prompts.iter().any(|prompt| prompt.name == prompt_name) {
            return Err(format!(
                "local MCP server {} does not expose prompt {prompt_name}",
                server.id
            ));
        }
        let response = client
            .get_prompt_once(
                GetPromptRequestParams::new(prompt_name.clone()).with_arguments(arguments),
            )
            .await
            .map_err(|error| format!("local MCP prompts/get failed: {error}"))?;
        let result = match response {
            rmcp::model::GetPromptResponse::Complete(result) => {
                serde_json::to_value(result).map_err(|error| error.to_string())?
            }
            rmcp::model::GetPromptResponse::InputRequired(_) => {
                return Err("local MCP prompt requested interactive client input, which QiCut does not provide".to_owned());
            }
            _ => return Err("local MCP server returned an unsupported prompt result".to_owned()),
        };
        qicut_mcp_stdio_check_size(&result)?;
        Ok::<_, String>(json!({
            "connector_id": server.id,
            "prompt_name": prompt_name,
            "result": result
        }))
    })
    .await
    .map_err(|_| "local MCP prompts/get exceeded QiCut's 120 second limit".to_owned())?;
    qicut_mcp_stdio_finish(result, &mut client, &mut child).await
}

async fn qicut_mcp_stdio_list_resources(
    server: qicut_services::QiCutMcpStdioServer,
) -> Result<Value, String> {
    let (mut client, mut child) = qicut_mcp_stdio_connect(&server).await?;
    let result = tokio::time::timeout(QICUT_MCP_STDIO_CONNECT_TIMEOUT, async {
        let (resources, truncated) =
            qicut_mcp_stdio_collect_pages!(client, list_resources, resources);
        let resources = resources
            .iter()
            .filter_map(|resource| {
                let resource = serde_json::to_value(resource).ok()?;
                qicut_mcp_stdio_pick_fields(
                    &resource,
                    &["uri", "name", "title", "description", "mimeType", "size"],
                )
            })
            .collect::<Vec<_>>();
        let value = json!({
            "connector_id": server.id,
            "protocol": "MCP stdio",
            "resource_count": resources.len(),
            "truncated": truncated,
            "resources": resources
        });
        qicut_mcp_stdio_check_size(&value)?;
        Ok::<_, String>(value)
    })
    .await
    .map_err(|_| "local MCP resources/list exceeded QiCut's 30 second limit".to_owned())?;
    qicut_mcp_stdio_finish(result, &mut client, &mut child).await
}

async fn qicut_mcp_stdio_list_resource_templates(
    server: qicut_services::QiCutMcpStdioServer,
) -> Result<Value, String> {
    let (mut client, mut child) = qicut_mcp_stdio_connect(&server).await?;
    let result = tokio::time::timeout(QICUT_MCP_STDIO_CONNECT_TIMEOUT, async {
        let (templates, truncated) =
            qicut_mcp_stdio_collect_pages!(client, list_resource_templates, resource_templates);
        let templates = templates
            .iter()
            .filter_map(|template| {
                let template = serde_json::to_value(template).ok()?;
                qicut_mcp_stdio_pick_fields(
                    &template,
                    &["uriTemplate", "name", "title", "description", "mimeType"],
                )
            })
            .collect::<Vec<_>>();
        let value = json!({
            "connector_id": server.id,
            "protocol": "MCP stdio",
            "template_count": templates.len(),
            "truncated": truncated,
            "resource_templates": templates
        });
        qicut_mcp_stdio_check_size(&value)?;
        Ok::<_, String>(value)
    })
    .await
    .map_err(|_| {
        "local MCP resources/templates/list exceeded QiCut's 30 second limit".to_owned()
    })?;
    qicut_mcp_stdio_finish(result, &mut client, &mut child).await
}

async fn qicut_mcp_stdio_read_resource(
    server: qicut_services::QiCutMcpStdioServer,
    uri: String,
) -> Result<Value, String> {
    let (mut client, mut child) = qicut_mcp_stdio_connect(&server).await?;
    let result = tokio::time::timeout(QICUT_MCP_STDIO_CALL_TIMEOUT, async {
        let (resources, _) = qicut_mcp_stdio_collect_pages!(client, list_resources, resources);
        if !resources.iter().any(|resource| resource.uri == uri) {
            return Err(format!(
                "local MCP server {} does not currently expose resource {uri}",
                server.id
            ));
        }
        let response = client
            .read_resource_once(ReadResourceRequestParams::new(uri.clone()))
            .await
            .map_err(|error| format!("local MCP resources/read failed: {error}"))?;
        let result = match response {
            rmcp::model::ReadResourceResponse::Complete(result) => {
                serde_json::to_value(result).map_err(|error| error.to_string())?
            }
            rmcp::model::ReadResourceResponse::InputRequired(_) => {
                return Err("local MCP resource requested interactive client input, which QiCut does not provide".to_owned());
            }
            _ => return Err("local MCP server returned an unsupported resource result".to_owned()),
        };
        qicut_mcp_stdio_check_size(&result)?;
        Ok::<_, String>(json!({
            "connector_id": server.id,
            "uri": uri,
            "result": result
        }))
    })
    .await
    .map_err(|_| "local MCP resources/read exceeded QiCut's 120 second limit".to_owned())?;
    qicut_mcp_stdio_finish(result, &mut client, &mut child).await
}

async fn qicut_mcp_stdio_finish<T: Serialize>(
    result: Result<T, String>,
    client: &mut rmcp::service::RunningService<rmcp::RoleClient, rmcp::model::ClientConfig>,
    child: &mut tokio::process::Child,
) -> Result<T, String> {
    let close_result = qicut_mcp_stdio_close(client, child).await;
    match (result, close_result) {
        (Ok(result), Ok(())) => Ok(result),
        (Err(error), _) => Err(error),
        (_, Err(error)) => Err(error),
    }
}

fn qicut_mcp_stdio_pick_fields(value: &Value, allowed: &[&str]) -> Option<Value> {
    let object = value.as_object()?;
    let mut selected = Map::new();
    for name in allowed {
        if let Some(value) = object.get(*name) {
            selected.insert((*name).to_owned(), value.clone());
        }
    }
    Some(Value::Object(selected))
}

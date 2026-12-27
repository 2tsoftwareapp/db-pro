use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// A JSON-RPC 2.0 request or notification read from stdin. `id` is absent for a notification,
/// which gets no response — most importantly `notifications/initialized`, which every MCP
/// client sends right after a successful `initialize`.
#[derive(Debug, Deserialize)]
pub struct Request {
    #[serde(default)]
    pub id: Option<Value>,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

pub fn success(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

pub fn error(id: Value, code: i64, message: impl Into<String>) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message.into()}})
}

pub const PARSE_ERROR: i64 = -32700;
pub const INVALID_REQUEST: i64 = -32600;
pub const METHOD_NOT_FOUND: i64 = -32601;
pub const INVALID_PARAMS: i64 = -32602;

pub fn initialize_result(client_protocol_version: Option<&str>) -> Value {
    json!({
        "protocolVersion": client_protocol_version.unwrap_or("2025-06-18"),
        "capabilities": {"tools": {}},
        "serverInfo": {"name": "db-pro-mcp", "version": env!("CARGO_PKG_VERSION")},
    })
}

/// One MCP tool's JSON-RPC `tools/list` entry: name, description, and JSON Schema for its
/// arguments.
#[derive(Serialize)]
pub struct ToolDef {
    pub name: &'static str,
    pub description: &'static str,
    #[serde(rename = "inputSchema")]
    pub input_schema: Value,
}

pub fn tools_list_result(tools: &[ToolDef]) -> Value {
    json!({"tools": tools})
}

/// Wraps a tool's own result (or error) in the `tools/call` content envelope every MCP client
/// expects: a single text block, plus `isError` when the tool itself failed.
pub fn tool_call_result(text: String, is_error: bool) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

#[path = "mcp/audit.rs"]
mod audit;
#[path = "mcp/protocol.rs"]
mod protocol;
#[path = "mcp/tools.rs"]
mod tools;

use std::io::Write;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::Args;
use db_pro_runtime::DbProRuntime;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};

use crate::connection_lookup;
use crate::exit_code::{report, CliExitCode};
use protocol::Request;

#[derive(Args)]
pub struct McpArgs {
    /// Connection id (see `connections list`) or its exact saved name.
    #[arg(long)]
    connection: String,
    /// Fail a `run_readonly_query` or `explain_query` call that has not completed within this many milliseconds.
    /// The statement is then cancelled, which can delay the reply by up to 2 more seconds.
    #[arg(long, default_value_t = 30_000)]
    timeout_ms: u64,
    /// Row cap applied to every `run_readonly_query` call.
    #[arg(long, default_value_t = 1_000)]
    max_rows: u64,
}

/// Serves MCP tool calls over stdio for one saved connection: `list_schemas`,
/// `describe_table`, `explain_query`, and `run_readonly_query`. Every call that is not a
/// plain read is rejected — there is no flag to relax this in this version (see the PR body
/// for why).
pub async fn run(app: &DbProRuntime, args: McpArgs) -> ExitCode {
    let found = match connection_lookup::resolve(app, &args.connection).await {
        Ok(found) => found,
        Err(error) => return error.report(),
    };
    let connection_id = found.id.to_string();
    if let Err(error) = app.connection_api().connect(&connection_id).await {
        return report(&error);
    }

    serve_stdio(Session {
        app,
        connection_id: &connection_id,
        driver: found.config.driver,
        tool_defs: tools::definitions(),
        timeout: Duration::from_millis(args.timeout_ms),
        max_rows: args.max_rows,
        client_name: String::from("unknown"),
    })
    .await;
    CliExitCode::Success.into()
}

/// Everything a request needs, plus the client name learned from `initialize`.
struct Session<'a> {
    app: &'a DbProRuntime,
    connection_id: &'a str,
    driver: db_pro_core::domain::connection::DriverType,
    tool_defs: Vec<protocol::ToolDef>,
    timeout: Duration,
    max_rows: u64,
    client_name: String,
}

/// Reads one JSON-RPC message per line from stdin until it closes and writes each response to
/// stdout.
async fn serve_stdio(mut session: Session<'_>) {
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = std::io::stdout();
    loop {
        let line = match lines.next_line().await {
            Ok(Some(line)) => line,
            Ok(None) => break,
            Err(error) => {
                // stderr only: stdout carries the JSON-RPC stream.
                eprintln!("error: MCP server stopped, could not read stdin: {error}");
                break;
            }
        };
        if let Some(response) = session.respond_to_line(&line).await {
            write_response(&mut stdout, response);
        }
    }
}

fn write_response(stdout: &mut impl Write, response: Value) {
    let _ = writeln!(stdout, "{response}");
    let _ = stdout.flush();
}

impl Session<'_> {
    /// Handles one input line. A blank line or a notification (no `id`) gets no response.
    async fn respond_to_line(&mut self, line: &str) -> Option<Value> {
        if line.trim().is_empty() {
            return None;
        }
        let message: Value = match serde_json::from_str(line) {
            Ok(message) => message,
            Err(error) => return Some(protocol::error(Value::Null, protocol::PARSE_ERROR, error.to_string())),
        };
        let id = message.get("id").cloned().unwrap_or(Value::Null);
        let request: Request = match serde_json::from_value(message) {
            Ok(request) => request,
            Err(error) => return Some(protocol::error(id, protocol::INVALID_REQUEST, error.to_string())),
        };

        if request.method == "initialize" {
            self.client_name = request
                .params
                .get("clientInfo")
                .and_then(|info| info.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
        }

        let id = request.id?;
        Some(self.handle(id, &request.method, &request.params).await)
    }

    async fn handle(&self, id: Value, method: &str, params: &Value) -> Value {
        match method {
            "initialize" => {
                let client_version = params.get("protocolVersion").and_then(Value::as_str);
                protocol::success(id, protocol::initialize_result(client_version))
            }
            "ping" => protocol::success(id, json!({})),
            "tools/list" => protocol::success(id, protocol::tools_list_result(&self.tool_defs)),
            "tools/call" => self.handle_tool_call(id, params).await,
            other => protocol::error(id, protocol::METHOD_NOT_FOUND, format!("unknown method \"{other}\"")),
        }
    }

    async fn handle_tool_call(&self, id: Value, params: &Value) -> Value {
        let Some(tool) = params.get("name").and_then(Value::as_str) else {
            return protocol::error(id, protocol::INVALID_PARAMS, "missing tool name");
        };
        let empty = json!({});
        let arguments = params.get("arguments").unwrap_or(&empty);
        let detail = tools::audit_detail(tool, arguments);

        let started = Instant::now();
        let outcome = tools::dispatch(
            self.app,
            self.connection_id,
            self.driver,
            tool,
            arguments,
            self.timeout,
            self.max_rows,
        )
        .await;
        audit::record(
            self.app.data_dir(),
            &audit::Entry {
                client: &self.client_name,
                connection_id: self.connection_id,
                tool,
                detail: &detail,
                duration: started.elapsed(),
                ok: outcome.is_ok(),
            },
        );

        match outcome {
            Ok(result) => protocol::success(id, protocol::tool_call_result(result.to_string(), false)),
            Err(message) => protocol::success(id, protocol::tool_call_result(message, true)),
        }
    }
}

#[cfg(test)]
#[path = "tests/mcp_tests.rs"]
mod tests;

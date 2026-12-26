#[path = "mcp/audit.rs"]
mod audit;
#[path = "mcp/protocol.rs"]
mod protocol;
#[path = "mcp/tools.rs"]
mod tools;

use std::io::{BufRead, Write};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use clap::Args;
use db_pro_runtime::DbProRuntime;
use serde_json::{json, Value};

use crate::connection_lookup;
use crate::exit_code::{report, CliExitCode};
use protocol::Request;

#[derive(Args)]
pub struct McpArgs {
    /// Connection id (see `connections list`) or its exact saved name.
    #[arg(long)]
    connection: String,
    /// Fail a `run_readonly_query` call that has not completed within this many milliseconds.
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
        Err(message) => {
            eprintln!("error: {message}");
            return CliExitCode::Usage.into();
        }
    };
    let connection_id = found.id.to_string();
    if let Err(error) = app.connection_api().connect(&connection_id).await {
        return report(&error);
    }

    let tool_defs = tools::definitions();
    let timeout = Duration::from_millis(args.timeout_ms);
    serve_stdio(
        app,
        &connection_id,
        found.config.driver,
        &tool_defs,
        timeout,
        args.max_rows,
    )
    .await;
    CliExitCode::Success.into()
}

/// Reads one JSON-RPC message per line from stdin until it closes, dispatching each request
/// and writing its response to stdout; a notification (no `id`) gets no response.
async fn serve_stdio(
    app: &DbProRuntime,
    connection_id: &str,
    driver: db_pro_core::domain::connection::DriverType,
    tool_defs: &[protocol::ToolDef],
    timeout: Duration,
    max_rows: u64,
) {
    let mut client_name = String::from("unknown");
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let request: Request = match serde_json::from_str(&line) {
            Ok(request) => request,
            Err(error) => {
                write_response(
                    &mut stdout,
                    protocol::error(Value::Null, protocol::INVALID_PARAMS, error.to_string()),
                );
                continue;
            }
        };

        if request.method == "initialize" {
            client_name = request
                .params
                .get("clientInfo")
                .and_then(|info| info.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .to_owned();
        }

        let Some(id) = request.id else {
            continue;
        };

        let response = handle(
            app,
            connection_id,
            driver,
            tool_defs,
            &client_name,
            timeout,
            max_rows,
            id.clone(),
            &request.method,
            &request.params,
        )
        .await;
        write_response(&mut stdout, response);
    }
}

fn write_response(stdout: &mut impl Write, response: Value) {
    let _ = writeln!(stdout, "{response}");
    let _ = stdout.flush();
}

#[allow(clippy::too_many_arguments)]
async fn handle(
    app: &DbProRuntime,
    connection_id: &str,
    driver: db_pro_core::domain::connection::DriverType,
    tool_defs: &[protocol::ToolDef],
    client_name: &str,
    timeout: Duration,
    max_rows: u64,
    id: Value,
    method: &str,
    params: &Value,
) -> Value {
    match method {
        "initialize" => {
            let client_version = params.get("protocolVersion").and_then(Value::as_str);
            protocol::success(id, protocol::initialize_result(client_version))
        }
        "tools/list" => protocol::success(id, protocol::tools_list_result(tool_defs)),
        "tools/call" => handle_tool_call(app, connection_id, driver, client_name, timeout, max_rows, id, params).await,
        other => protocol::error(id, protocol::METHOD_NOT_FOUND, format!("unknown method \"{other}\"")),
    }
}

#[allow(clippy::too_many_arguments)]
async fn handle_tool_call(
    app: &DbProRuntime,
    connection_id: &str,
    driver: db_pro_core::domain::connection::DriverType,
    client_name: &str,
    timeout: Duration,
    max_rows: u64,
    id: Value,
    params: &Value,
) -> Value {
    let Some(tool) = params.get("name").and_then(Value::as_str) else {
        return protocol::error(id, protocol::INVALID_PARAMS, "missing tool name");
    };
    let empty = json!({});
    let arguments = params.get("arguments").unwrap_or(&empty);
    let detail = tools::audit_detail(tool, arguments);

    let started = Instant::now();
    let outcome = tools::dispatch(app, connection_id, driver, tool, arguments, timeout, max_rows).await;
    let ok = outcome.is_ok();
    audit::record(app.data_dir(), client_name, tool, &detail, started.elapsed(), ok);

    match outcome {
        Ok(result) => protocol::success(id, protocol::tool_call_result(result.to_string(), false)),
        Err(message) => protocol::success(id, protocol::tool_call_result(message, true)),
    }
}

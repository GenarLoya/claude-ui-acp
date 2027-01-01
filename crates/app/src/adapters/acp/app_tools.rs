//! Serves the app's tools to Claude Code as an MCP server over the ACP
//! connection, so that no port or other program is needed.

use agent_client_protocol::v1::schema::{
    InitializeResponse, McpError, McpServer, McpServerAcp, MessageMcpRequest, MessageMcpResponse,
    Meta,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use domain::app_tool::{self, AppCall, AppResult};
use serde_json::{Value, json};

/// Each connection has one session, so one id is enough.
const SERVER_ID: &str = "claude-ui-tools";

/// The version of MCP that has no handshake.
const VERSION: &str = "2026-07-28";

/// How long Claude Code may keep the list of tools, which never changes.
const KEEP_MS: u64 = 3_600_000;

/// What a session start says about the tools.
#[derive(Clone, Default)]
pub struct Offer {
    pub servers: Vec<McpServer>,
    pub meta: Option<Meta>,
}

/// Offers the tools if the app wants to and the adapter can reach them.
pub fn offer(initialized: &InitializeResponse, wanted: bool) -> Offer {
    if !wanted || !initialized.agent_capabilities.mcp_capabilities.acp {
        return Offer::default();
    }
    let options = json!({ "options": { "allowedTools": app_tool::allowed() } });
    Offer {
        servers: vec![McpServer::Acp(McpServerAcp::new(
            app_tool::SERVER,
            SERVER_ID,
        ))],
        meta: Some(Meta::from_iter([("claudeCode".into(), options)])),
    }
}

/// What to do with an MCP request.
pub enum Asked {
    Answer(MessageMcpResponse),
    Call(AppCall),
}

pub fn read(request: MessageMcpRequest) -> Asked {
    let mut params = request.params.unwrap_or_default();
    Asked::Answer(match request.method.as_str() {
        "server/discover" => MessageMcpResponse::success(json!({
            "resultType": "complete",
            "supportedVersions": [VERSION],
            "capabilities": { "tools": {} },
            "instructions": app_tool::INSTRUCTIONS,
            "ttlMs": KEEP_MS,
            "cacheScope": "private",
            "_meta": { "io.modelcontextprotocol/serverInfo": {
                "name": app_tool::SERVER,
                "version": env!("CARGO_PKG_VERSION"),
            } },
        })),
        "tools/list" => MessageMcpResponse::success(json!({
            "resultType": "complete",
            "tools": app_tool::list(),
            "ttlMs": KEEP_MS,
            "cacheScope": "private",
        })),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str);
            let Some(name) = name
                .filter(|name| app_tool::exists(name))
                .map(str::to_owned)
            else {
                return Asked::Answer(error(-32602, "There is no such tool"));
            };
            let arguments = params.remove("arguments").unwrap_or_default();
            match AppCall::parse(&name, arguments) {
                Ok(call) => return Asked::Call(call),
                // As a result, Claude sees it and can call again.
                Err(reason) => result(AppResult::failed(reason)),
            }
        }
        _ => error(-32601, "Method not found"),
    })
}

fn error(code: i32, message: &str) -> MessageMcpResponse {
    MessageMcpResponse::error(McpError::new(code, message))
}

pub fn result(result: AppResult) -> MessageMcpResponse {
    let mut content = vec![json!({ "type": "text", "text": result.text })];
    if let Some(picture) = result.picture {
        content.push(json!({
            "type": "image",
            "mimeType": "image/png",
            "data": STANDARD.encode(picture),
        }));
    }
    MessageMcpResponse::success(json!({
        "resultType": "complete",
        "content": content,
        "isError": result.failed,
    }))
}

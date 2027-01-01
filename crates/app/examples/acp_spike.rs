//! Records what the Claude Code ACP adapter sends during a few short turns.
//!
//! Usage: `acp_spike <session-cwd> <output-dir> [prompt]...`
//!
//! The session asks before each change, and the spike allows every request once.
//! It offers the app's tools, and answers a call with the call itself, after the
//! seconds that `run_in_terminal` waits.
//!
//! The first prompt goes to a new session, the second to the same one resumed, and
//! the others to a fork of it.
//!
//! Prints every JSON-RPC line and writes `transcript.jsonl` and `quota_status.json`
//! to the output directory. The raw transcript can hold account data and local
//! paths: review it before saving it as a test fixture.

use std::{
    env,
    error::Error,
    fs::{self, File},
    io::Write as _,
    path::PathBuf,
    sync::Mutex,
};

use agent_client_protocol::{
    AcpAgent, Agent, Client, LineDirection, UntypedMessage,
    schema::ProtocolVersion,
    v1::{
        ConnectionTo,
        schema::{
            ContentBlock, ForkSessionRequest, InitializeRequest, MessageMcpRequest,
            NewSessionRequest, PermissionOptionKind, PromptRequest, RequestPermissionOutcome,
            RequestPermissionRequest, RequestPermissionResponse, ResumeSessionRequest,
            SelectedPermissionOutcome, SetSessionModeRequest, TextContent,
        },
    },
};
use claude_ui::adapters::acp::{adapter_command, app_tools, client_capabilities};
use domain::app_tool::{AppCall, AppResult};
use serde_json::{Value, json};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1).map(PathBuf::from);
    let (Some(cwd), Some(out)) = (args.next(), args.next()) else {
        return Err("usage: acp_spike <session-cwd> <output-dir>".into());
    };
    let mut prompts: Vec<_> = args
        .map(|text| text.to_string_lossy().into_owned())
        .collect();
    if prompts.is_empty() {
        prompts.push("say hi".into());
    }
    let cwd = std::path::absolute(cwd)?;
    fs::create_dir_all(&cwd)?;
    fs::create_dir_all(&out)?;

    let configured = env::var_os("CLAUDE_UI_ACP_ADAPTER").map(PathBuf::from);
    let config = adapter_command(configured.as_deref(), env::var_os("PATH").as_deref());
    println!(
        "adapter: {} {:?}",
        config.command().display(),
        config.arguments()
    );

    let transcript = Mutex::new(File::create(out.join("transcript.jsonl"))?);
    let agent = AcpAgent::new(config).with_debug(move |line, direction| {
        let from = match direction {
            LineDirection::Stdin => "client",
            LineDirection::Stdout => "agent",
            LineDirection::Stderr => return eprintln!("stderr: {line}"),
        };
        println!("{from}: {line}");
        if let Ok(message) = serde_json::from_str::<Value>(line) {
            let mut file = transcript.lock().expect("transcript lock");
            writeln!(file, "{}", json!({ "from": from, "message": message }))
                .expect("write transcript");
        }
    });

    let quota = futures::executor::block_on(
        Client
            .v1()
            .name("claude-ui-spike")
            .on_receive_request(
                async move |request: RequestPermissionRequest, responder, _cx| {
                    let allow = request
                        .options
                        .iter()
                        .find(|option| option.kind == PermissionOptionKind::AllowOnce);
                    let outcome = match allow {
                        Some(option) => RequestPermissionOutcome::Selected(
                            SelectedPermissionOutcome::new(option.option_id.clone()),
                        ),
                        None => RequestPermissionOutcome::Cancelled,
                    };
                    responder.respond(RequestPermissionResponse::new(outcome))
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_request(
                async move |request: MessageMcpRequest, responder, _cx| match app_tools::read(
                    request,
                ) {
                    app_tools::Asked::Answer(answer) => responder.respond(answer),
                    app_tools::Asked::Call(call) => {
                        std::thread::spawn(move || {
                            if let AppCall::RunInTerminal { wait_seconds, .. } = &call {
                                std::thread::sleep(wait_seconds.0);
                            }
                            let result = AppResult::done(format!("{call:?}"));
                            responder.respond(app_tools::result(result))
                        });
                        Ok(())
                    }
                },
                agent_client_protocol::on_receive_request!(),
            )
            .on_receive_notification(
                // Already printed and recorded by the debug callback.
                async move |_: UntypedMessage, _cx| Ok(()),
                agent_client_protocol::on_receive_notification!(),
            )
            .connect_with(agent, async move |cx: ConnectionTo<Agent>| {
                let initialized = cx
                    .send_request(
                        InitializeRequest::new(ProtocolVersion::V1)
                            .client_capabilities(client_capabilities()),
                    )
                    .block_task()
                    .await?;
                let tools = app_tools::offer(&initialized, true);
                println!("app tools: {}", !tools.servers.is_empty());
                let new = NewSessionRequest::new(cwd.clone())
                    .mcp_servers(tools.servers.clone())
                    .meta(tools.meta.clone());
                let mut session = cx.send_request(new).block_task().await?.session_id;
                for (index, prompt) in prompts.into_iter().enumerate() {
                    if index == 1 {
                        let resume = ResumeSessionRequest::new(session.clone(), cwd.clone())
                            .mcp_servers(tools.servers.clone())
                            .meta(tools.meta.clone());
                        cx.send_request(resume).block_task().await?;
                    } else if index == 2 {
                        let fork = ForkSessionRequest::new(session, cwd.clone())
                            .mcp_servers(tools.servers.clone())
                            .meta(tools.meta.clone());
                        session = cx.send_request(fork).block_task().await?.session_id;
                    }
                    cx.send_request(SetSessionModeRequest::new(session.clone(), "default"))
                        .block_task()
                        .await?;
                    let turn = cx
                        .send_request(PromptRequest::new(
                            session.clone(),
                            vec![ContentBlock::Text(TextContent::new(prompt))],
                        ))
                        .block_task()
                        .await?;
                    println!("stop reason: {:?}", turn.stop_reason);
                }
                cx.send_request(UntypedMessage::new("quota/status", json!({}))?)
                    .block_task()
                    .await
            }),
    )?;

    let quota = serde_json::to_string_pretty(&quota)?;
    println!("quota/status: {quota}");
    fs::write(out.join("quota_status.json"), quota + "\n")?;
    Ok(())
}

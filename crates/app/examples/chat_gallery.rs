//! Shows made-up turns in a chat, to look at its parts without using quota:
//! `cargo run -p claude-ui --example chat_gallery -- [start|calls|work|waiting|empty] [light]`

use claude_ui::{adapters::acp::Event, session::Session, ui::chat::ChatView};
use domain::chat::{
    Message, OutputUpdate, PermissionOption, PlanStatus, PlanStep, ToolContent, ToolKind,
    ToolStatus, ToolUpdate, TurnEnd, Update,
};
use futures::channel::mpsc::unbounded;
use gpui::{AppContext as _, WindowOptions};
use gpui_component::{Root, Theme, ThemeMode};

fn message(id: &str, text: &str) -> Message {
    Message {
        id: Some(id.into()),
        text: text.into(),
        images: Vec::new(),
    }
}

fn tool(id: &str, title: &str, kind: ToolKind, status: ToolStatus) -> ToolUpdate {
    ToolUpdate {
        id: id.into(),
        title: Some(title.into()),
        kind: Some(kind),
        status: Some(status),
        ..ToolUpdate::default()
    }
}

fn plan() -> Update {
    let step = |text: &str, status| PlanStep {
        text: text.into(),
        status,
    };
    Update::Plan(vec![
        step("Find where the total is computed", PlanStatus::Done),
        step("Round to cents", PlanStatus::Running),
        step("Run the tests", PlanStatus::Pending),
    ])
}

/// A turn that still works, with one of each tool call.
fn work() -> Vec<Update> {
    let edit = ToolUpdate {
        locations: Some(vec!["/work/src/price.rs".into()]),
        content: Some(vec![ToolContent::Diff {
            path: "/work/src/price.rs".into(),
            old: Some("fn total(items: &[Item]) -> f64 {\n    items.iter().map(|it| it.price).sum()\n}\n".into()),
            new: "fn total(items: &[Item]) -> f64 {\n    let sum: f64 = items.iter().map(|it| it.price).sum();\n    (sum * 100.).round() / 100.\n}\n".into(),
        }]),
        ..tool("edit", "Edit src/price.rs", ToolKind::Edit, ToolStatus::Done)
    };
    let failed = ToolUpdate {
        output: Some(OutputUpdate::Append(
            "error: no such command: `tset`\n".into(),
        )),
        exit_code: Some(101),
        ..tool("bad", "cargo tset", ToolKind::Execute, ToolStatus::Failed)
    };
    let running = ToolUpdate {
        output: Some(OutputUpdate::Append(
            "   Compiling shop v0.1.0\n     Running unittests src/lib.rs\ntest totals ... ok\n"
                .into(),
        )),
        ..tool("run", "cargo test", ToolKind::Execute, ToolStatus::Running)
    };
    let agent = ToolUpdate {
        subagent: Some("Explore".into()),
        ..tool(
            "agent",
            "Look for other totals",
            ToolKind::Think,
            ToolStatus::Running,
        )
    };
    vec![
        Update::PromptSent("Prices show too many decimals. Can you fix it?".into()),
        Update::ThoughtChunk(message("t", "The total is a sum of floats.")),
        Update::AgentChunk(message("a", "I'll look at how the total is computed.")),
        Update::Tool(ToolUpdate {
            locations: Some(vec!["/work/src/price.rs".into()]),
            ..tool(
                "read",
                "Read src/price.rs",
                ToolKind::Read,
                ToolStatus::Done,
            )
        }),
        plan(),
        Update::Tool(edit),
        Update::Tool(failed),
        Update::Tool(agent),
        Update::Tool(running),
    ]
}

/// Calls that fold into one line, one of them still in the background, and a
/// script of several lines.
fn calls() -> Vec<Update> {
    let done = |id, title, kind| Update::Tool(tool(id, title, kind, ToolStatus::Done));
    vec![
        Update::PromptSent("Start the server and check that it answers".into()),
        done("r1", "Read package.json", ToolKind::Read),
        done("r2", "Read src/server.ts", ToolKind::Read),
        done("s", "grep PORT", ToolKind::Search),
        Update::Tool(ToolUpdate {
            background: true,
            output: Some(OutputUpdate::Append("Listening on :3000\n".into())),
            ..tool("dev", "npm run dev", ToolKind::Execute, ToolStatus::Done)
        }),
        Update::Tool(tool(
            "c1",
            "curl localhost:300",
            ToolKind::Execute,
            ToolStatus::Failed,
        )),
        Update::AgentChunk(message("a", "Wrong port. The server listens on 3000.")),
        Update::Tool(ToolUpdate {
            background: true,
            ..tool(
                "log",
                "tail -f server.log",
                ToolKind::Execute,
                ToolStatus::Done,
            )
        }),
        Update::Tool(tool(
            "c2",
            "for path in / /health /items; do\n  curl -s localhost:3000$path\n  echo\ndone",
            ToolKind::Execute,
            ToolStatus::Running,
        )),
    ]
}

/// A finished turn, then one that waits for a permission.
fn waiting() -> Vec<Update> {
    let option = |id: &str, name: &str, allows| PermissionOption {
        id: id.into(),
        name: name.into(),
        allows,
    };
    vec![
        Update::PromptSent("hi".into()),
        Update::Tool(tool("ls", "ls", ToolKind::Execute, ToolStatus::Done)),
        Update::AgentChunk(message(
            "a",
            "The total is now **rounded to cents**:\n\n```rust\n(sum * 100.).round() / 100.\n```\n\n- `total` rounds once, at the end\n- The tests pass",
        )),
        Update::TurnEnded(TurnEnd::Done),
        Update::PromptSent(
            "Great. Now push it, and tell me in a few words what changed so that I can write it in the release notes for the team.".into(),
        ),
        Update::ThoughtChunk(message("t2", "A push needs permission.")),
        Update::PermissionRequested {
            id: "p".into(),
            tool: tool(
                "push",
                "git push origin main",
                ToolKind::Execute,
                ToolStatus::Pending,
            ),
            options: vec![
                option("once", "Allow", true),
                option("always", "Always allow", true),
                option("no", "Reject", false),
            ],
        },
    ]
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let has = |name: &str| arguments.iter().any(|it| it == name);
    let mode = match has("light") {
        true => ThemeMode::Light,
        false => ThemeMode::Dark,
    };
    let updates = match () {
        _ if has("empty") => Vec::new(),
        _ if has("waiting") => waiting(),
        _ if has("calls") => calls(),
        // The first part of the work, which the rest scrolls away.
        _ if has("start") => work().into_iter().take(5).collect(),
        _ => work(),
    };

    gpui_platform::application()
        .with_assets(claude_ui::assets::Assets)
        .run(move |cx| {
            gpui_component::init(cx);
            Theme::change(mode, None, cx);
            claude_ui::assets::use_mono_font(cx);
            cx.on_window_closed(|cx, _| cx.quit()).detach();

            let (events, receiver) = unbounded();
            let (sender, commands) = unbounded();
            let session =
                cx.new(|cx| Session::new("/work".into(), Vec::new(), sender, receiver, cx));
            let opened = Event::Opened {
                session_id: "gallery".into(),
            };
            for event in std::iter::once(opened).chain(updates.into_iter().map(Event::Chat)) {
                events.unbounded_send(event).expect("the session is open");
            }
            let window = cx.open_window(WindowOptions::default(), |window, cx| {
                let chat = cx.new(|cx| ChatView::new(session, "claude".into(), window, cx));
                cx.new(|cx| Root::new(chat, window, cx))
            });
            cx.spawn(async move |_| {
                // The channels stay open, or the session counts as broken off.
                let _open = (events, commands);
                window.await.expect("open the window");
                std::future::pending::<()>().await;
            })
            .detach();
        });
}

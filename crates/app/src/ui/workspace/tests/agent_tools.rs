//! What Claude does with the app's tools.

use domain::{
    app_tool::{AppCall, AppResult},
    chat::{Answer, Entry, Message},
};
use serde_json::{Value, json};

use super::*;

impl Fixture<'_> {
    /// Plays a call of session `session`, without waiting for its answer.
    fn ask(&mut self, session: usize, id: &str, tool: &str, arguments: Value) {
        let call = AppCall::parse(tool, arguments).unwrap();
        let id = id.to_owned();
        self.send(session, Event::AppCall { id, call });
    }

    /// The answer to a call, if it is there. Drops the other commands.
    fn answer(&mut self, session: usize, call: &str) -> Option<AppResult> {
        while let Some(command) = self.command(session) {
            if let Command::AnswerApp { id, result } = command {
                assert_eq!(id, call);
                return Some(result);
            }
        }
        None
    }

    fn wait_answer(&mut self, session: usize, call: &str) -> AppResult {
        let mut result = None;
        self.wait_up_to(Duration::from_secs(30), call, |app| {
            result = app.answer(session, call);
            result.is_some()
        });
        result.unwrap()
    }

    /// Plays a call of session `session` and waits for its answer.
    pub(super) fn call(&mut self, session: usize, tool: &str, arguments: Value) -> AppResult {
        self.ask(session, tool, tool, arguments);
        self.wait_answer(session, tool)
    }

    pub(super) fn done(&mut self, session: usize, tool: &str, arguments: Value) -> String {
        let result = self.call(session, tool, arguments);
        assert!(!result.failed, "{tool}: {}", result.text);
        result.text
    }

    pub(super) fn read(&mut self, session: usize, tool: &str, arguments: Value) -> Value {
        serde_json::from_str(&self.done(session, tool, arguments)).unwrap()
    }

    pub(super) fn refused(&mut self, session: usize, tool: &str, arguments: Value) -> String {
        let result = self.call(session, tool, arguments);
        assert!(result.failed, "{tool}: {}", result.text);
        result.text
    }

    /// The ids of the terminals that a chat can use.
    fn terminals(&mut self, session: usize) -> Vec<u64> {
        let list = self.read(session, "list_terminals", json!({}));
        let list = list["terminals"].as_array().unwrap().iter();
        list.map(|it| it["terminal"].as_u64().unwrap()).collect()
    }

    pub(super) fn focused_input(&mut self) -> bool {
        self.cx.simulate_input("x");
        self.settle();
        self.update(|this, _, cx| {
            let chats = this.chats.iter();
            chats
                .map(|chat| chat.view.read(cx).draft(cx))
                .any(|draft| draft.ends_with('x'))
        })
    }
}

/// An app with a chat of project `app` that works, whose terminals run Bash.
pub(super) fn working(cx: &mut TestAppContext) -> Fixture<'_> {
    let mut app = Fixture::new(cx);
    app.add_project("app");
    app.update(|this, _, _| {
        this.state.settings.terminal.shell = Some("/bin/bash --norc".into());
    });
    app.click("new-session-app");
    app.start(0, "s1", "Fix the login");
    app
}

pub(super) fn bot(app: &mut Fixture, name: &str) -> String {
    let folder = app.folder.path().join(name);
    fs::create_dir_all(&folder).unwrap();
    let draft = domain::bot::BotDraft {
        name: name.into(),
        folder,
        role_prompt: "Review it".into(),
        model: Some("haiku".into()),
        ..Default::default()
    };
    app.update(|this, _, _| this.state.save_bot(None, draft).unwrap())
}

#[gpui::test]
fn a_chat_gets_the_tools_unless_they_are_off(cx: &mut TestAppContext) {
    let mut app = working(cx);
    assert!(app.claude.opened.borrow()[0].launch.app_tools);
    app.click("settings");
    app.click("settings-Claude Code");
    app.click("app-tools");
    assert!(!app.saved().settings.app_tools);
    app.click("left-Projects");
    app.click("new-session-app");
    assert!(!app.claude.opened.borrow()[1].launch.app_tools);
}

#[gpui::test]
fn claude_sees_the_app_but_no_private_terminal(cx: &mut TestAppContext) {
    let mut app = working(cx);
    let reviewer = bot(&mut app, "Reviewer");
    app.keys("ctrl-`");
    let context = app.read(0, "get_app_context", json!({}));
    let folder = app.folder.path().to_owned();
    assert_eq!(context["projects"][0]["name"], "app");
    assert_eq!(context["projects"][0]["folder"], json!(folder.join("app")));
    assert_eq!(context["bots"][0]["id"], json!(reviewer));
    assert_eq!(context["this_chat"]["chat"], "s1");
    assert_eq!(context["this_chat"]["title"], "Fix the login");
    assert_eq!(context["this_chat"]["state"], "working");
    let tabs = context["tabs"].as_array().unwrap();
    assert_eq!(tabs.len(), 1, "{context}");
    assert_eq!(tabs[0]["kind"], "chat");
    assert_eq!(context["active_tab"], json!({ "kind": "private terminal" }));

    // The chat of a bot has the tabs of its bot.
    app.click("left-Bots");
    app.click("bot-Reviewer");
    app.start(1, "b1", "Look");
    app.click("left-Projects");
    let context = app.read(1, "get_app_context", json!({}));
    assert_eq!(context["this_chat"]["belongs_to"], "Reviewer");
    assert_eq!(context["tabs"].as_array().unwrap().len(), 1);
    assert_eq!(context["tabs"][0]["chat"], "b1");
}

#[gpui::test]
fn claude_notifies_unless_the_user_does_not_want_it(cx: &mut TestAppContext) {
    let mut app = working(cx);
    let owner = Owner::Project(app.folder.path().join("app"));
    let message = || json!({ "message": "The build is done" });
    assert!(app.done(0, "notify_user", message()).contains("looking"));
    app.click("new-session-app");
    assert_eq!(app.done(0, "notify_user", message()), "Shown");
    let toast = app.toasts().remove(0);
    assert_eq!(
        (&*toast.title, &*toast.body),
        ("app · Fix the login", "The build is done")
    );
    let (clicks, clicked) = unbounded();
    app.update(|this, window, cx| this.follow_clicks(clicked, window, cx));
    clicks.unbounded_send(toast.target).unwrap();
    app.settle();
    assert_eq!(app.state().layout.active_tab, Some(0));

    app.click("tab-1");
    app.update(|this, _, cx| this.toggle_muted(&owner, cx));
    assert!(app.done(0, "notify_user", message()).contains("muted"));
    app.update(|this, _, cx| this.toggle_muted(&owner, cx));
    app.click("settings");
    app.click("notify-claude");
    assert!(app.done(0, "notify_user", message()).contains("off"));
    assert!(app.toasts().is_empty());
    app.refused(0, "notify_user", json!({ "message": " " }));
}

#[gpui::test]
fn claude_renames_its_chat_during_a_turn(cx: &mut TestAppContext) {
    let mut app = working(cx);
    app.refused(0, "rename_chat", json!({ "title": "  " }));
    app.ask(0, "r", "rename_chat", json!({ "title": "Login" }));
    assert_eq!(app.command(0), Some(Command::Rename("Login".into())));
    app.send(0, Event::Title("Login".into()));
    assert!(!app.wait_answer(0, "r").failed);
    let owner = Owner::Project(app.folder.path().join("app"));
    assert_eq!(app.title(&owner, "s1"), "Login");
    // Without an answer, the call ends on its timer.
    let failed = app.refused(0, "rename_chat", json!({ "title": "Other" }));
    assert!(failed.contains("not renamed"));
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn claude_runs_commands_in_terminals(cx: &mut TestAppContext) {
    let mut app = working(cx);
    app.click("tab-0");
    let answer = app.done(
        0,
        "run_in_terminal",
        json!({ "command": "echo one; pwd", "wait_seconds": 20 }),
    );
    let folder = app.folder.path().join("app");
    assert!(answer.starts_with("terminal: 1\nstate: idle"), "{answer}");
    assert!(
        answer.contains(&format!("\none\n{}\n", folder.display())),
        "{answer}"
    );
    // It opened behind the chat, which keeps the focus.
    let layout = app.state().layout;
    assert_eq!((layout.tabs.len(), layout.active_tab), (2, Some(0)));
    assert!(app.focused_input());
    assert!(app.shows("terminal-shared-1"));

    // A program that asks, and one that goes on.
    let answer = app.done(
        0,
        "run_in_terminal",
        json!({ "terminal": 1, "command": "read -p 'Proceed? ' it; echo got $it", "wait_seconds": 0 }),
    );
    assert!(answer.contains("state: running"), "{answer}");
    app.wait_for("the question", |app| {
        app.update(|this, _, cx| this.terminals[&1].view.read(cx).last_lines(1))
            .starts_with("Proceed?")
    });
    app.done(
        0,
        "write_terminal",
        json!({ "terminal": 1, "text": "y", "keys": ["enter"] }),
    );
    let answer = app.done(
        0,
        "read_terminal",
        json!({ "terminal": 1, "wait_seconds": 20 }),
    );
    assert!(
        answer.contains("\ngot y\n") && answer.contains("state: idle"),
        "{answer}"
    );

    app.done(
        0,
        "run_in_terminal",
        json!({ "terminal": 1, "command": "sleep 100", "wait_seconds": 1 }),
    );
    let busy = app.refused(
        0,
        "run_in_terminal",
        json!({ "terminal": 1, "command": "echo two" }),
    );
    assert!(busy.contains("busy"), "{busy}");
    app.done(
        0,
        "write_terminal",
        json!({ "terminal": 1, "keys": ["ctrl_c"] }),
    );
    let answer = app.done(
        0,
        "read_terminal",
        json!({ "terminal": 1, "wait_seconds": 20 }),
    );
    assert!(
        answer.contains("state: idle") && !answer.contains("two"),
        "{answer}"
    );

    assert!(
        app.refused(0, "read_terminal", json!({ "terminal": 9 }))
            .contains("no terminal 9")
    );
    let answer = app.done(
        0,
        "run_in_terminal",
        json!({ "terminal": 1, "command": "exit", "wait_seconds": 20 }),
    );
    assert!(answer.contains("state: ended"), "{answer}");
    app.done(0, "close_terminal", json!({ "terminal": 1 }));
    assert_eq!(app.state().layout.tabs.len(), 1);
    assert!(app.update(|this, _, _| this.terminals.is_empty()));
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn terminals_open_only_in_the_folders_of_the_project(cx: &mut TestAppContext) {
    let mut app = working(cx);
    let root = app.folder.path().to_owned();
    fs::create_dir_all(root.join("app/inner")).unwrap();
    fs::create_dir_all(root.join("other")).unwrap();
    std::os::unix::fs::symlink(root.join("other"), root.join("app/link")).unwrap();
    for folder in ["../other", "link", "/", "inner/../..", "missing"] {
        let arguments = json!({ "command": "pwd", "folder": folder });
        app.refused(0, "run_in_terminal", arguments);
    }
    assert!(app.update(|this, _, _| this.terminals.is_empty()));
    let arguments = json!({ "command": "pwd", "folder": "inner", "wait_seconds": 20 });
    let answer = app.done(0, "run_in_terminal", arguments);
    assert!(answer.contains("app/inner\n"), "{answer}");
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn claude_uses_the_terminals_that_the_user_shares(cx: &mut TestAppContext) {
    let mut app = working(cx);
    app.keys("ctrl-`");
    app.cx.simulate_input("echo mine");
    app.keys("enter");
    assert!(app.terminals(0).is_empty());
    assert!(!app.shows("terminal-shared-1"));
    app.refused(0, "read_terminal", json!({ "terminal": 1 }));

    let share = |app: &mut Fixture| {
        let label = app.cx.debug_bounds("terminal-label-1").unwrap().center();
        app.cx
            .simulate_mouse_down(label, MouseButton::Right, Modifiers::default());
        app.cx
            .simulate_mouse_up(label, MouseButton::Right, Modifiers::default());
        app.settle();
        app.pick_item(0);
    };
    share(&mut app);
    assert!(app.shows("terminal-shared-1"));
    assert_eq!(app.terminals(0), [1]);
    let text = app.done(
        0,
        "read_terminal",
        json!({ "terminal": 1, "wait_seconds": 20 }),
    );
    assert!(text.contains("\nmine\n"), "{text}");
    assert!(
        app.refused(0, "close_terminal", json!({ "terminal": 1 }))
            .contains("only the user")
    );

    // Another chat of the project reaches it too, but no other project does.
    app.click("new-session-app");
    app.start(1, "s2", "second");
    assert_eq!(app.terminals(1), [1]);
    app.add_project("web");
    app.click("new-session-web");
    app.start(2, "s3", "third");
    assert!(app.terminals(2).is_empty());

    app.click("session-s1");
    share(&mut app);
    assert!(!app.shows("terminal-shared-1"));
    assert!(app.terminals(0).is_empty());

    // A terminal that Claude opened can be taken back.
    app.done(
        0,
        "run_in_terminal",
        json!({ "command": "true", "wait_seconds": 0 }),
    );
    assert_eq!(app.terminals(0), [2]);
    assert!(app.terminals(1).is_empty());
    app.update(|this, _, cx| this.share_terminal(2, false, cx));
    assert!(app.terminals(0).is_empty());
    assert!(app.update(|this, _, _| this.terminals.contains_key(&2)));
}

#[cfg(target_os = "linux")]
#[gpui::test]
fn only_the_user_types_a_password(cx: &mut TestAppContext) {
    let mut app = working(cx);
    let command = "sh -c 'stty -echo; printf Password:; read it; stty echo; echo; echo in'";
    let answer = app.done(
        0,
        "run_in_terminal",
        json!({ "command": command, "wait_seconds": 30 }),
    );
    assert!(answer.contains("state: waiting_for_password"), "{answer}");
    app.wait_for("the mark", |app| app.shows("terminal-password-1"));
    let toasts = app.toasts();
    assert_eq!(toasts.len(), 1, "{toasts:?}");
    assert!(toasts[0].body.contains("password"));
    assert_eq!(toasts[0].target, Some(Target::Terminal(1)));

    for (tool, more) in [
        (
            "write_terminal",
            json!({ "text": "guess", "keys": ["enter"] }),
        ),
        ("run_in_terminal", json!({ "command": "guess" })),
    ] {
        let mut arguments = more;
        arguments["terminal"] = 1.into();
        assert!(app.refused(0, tool, arguments).contains("only the user"));
    }

    // The click leads to the terminal, where the user types it.
    let (clicks, clicked) = unbounded();
    app.update(|this, window, cx| this.follow_clicks(clicked, window, cx));
    clicks.unbounded_send(toasts[0].target.clone()).unwrap();
    app.settle();
    assert_eq!(app.state().layout.active_tab, Some(1));
    app.cx.simulate_input("hunter2");
    app.keys("enter");
    let answer = app.done(
        0,
        "read_terminal",
        json!({ "terminal": 1, "wait_seconds": 30 }),
    );
    assert!(
        answer.contains("state: idle") && answer.contains("\nin\n"),
        "{answer}"
    );
    assert!(!answer.contains("hunter2") && !answer.contains("guess"));
    assert!(app.toasts().is_empty());

    // Without notifications, the mark is still there.
    app.click("tab-0");
    app.update(|this, _, _| this.state.settings.notify_needs_you = false);
    let arguments = json!({ "terminal": 1, "command": command, "wait_seconds": 30 });
    let answer = app.done(0, "run_in_terminal", arguments);
    assert!(answer.contains("state: waiting_for_password"), "{answer}");
    app.wait_for("the mark", |app| app.shows("terminal-password-1"));
    assert!(app.toasts().is_empty());
}

fn said(id: &str, text: &str) -> Update {
    Update::AgentChunk(Message {
        id: Some(id.into()),
        text: text.into(),
        images: Vec::new(),
    })
}

#[gpui::test]
fn claude_opens_and_follows_chats(cx: &mut TestAppContext) {
    let mut app = working(cx);
    let reviewer = bot(&mut app, "Reviewer");
    app.ask(0, "o", "open_chat", json!({ "message": "Write tests" }));
    assert_eq!(app.opened(), 2);
    assert_eq!(app.answer(0, "o"), None);
    let message = "From the chat “Fix the login”:\n\nWrite tests";
    assert_eq!(app.command(1), Some(Command::Prompt(message.into())));
    app.start(1, "s2", message);
    let opened: Value = serde_json::from_str(&app.wait_answer(0, "o").text).unwrap();
    assert_eq!(
        (&opened["chat"], &opened["state"]),
        (&json!("s2"), &json!("working"))
    );
    let layout = app.state().layout;
    assert_eq!((layout.tabs.len(), layout.active_tab), (2, Some(0)));

    // Reading waits until the turn ends.
    app.ask(
        0,
        "w",
        "read_chat",
        json!({ "chat": "s2", "wait_seconds": 30 }),
    );
    app.chat(1, said("m", "Done with it"));
    assert_eq!(app.answer(0, "w"), None);
    app.chat(1, Update::TurnEnded(TurnEnd::Done));
    let chat: Value = serde_json::from_str(&app.wait_answer(0, "w").text).unwrap();
    assert_eq!(chat["state"], "done");
    assert_eq!(
        chat["messages"][0],
        json!({ "from": "user", "text": message })
    );
    assert_eq!(
        chat["messages"][1],
        json!({ "from": "claude", "text": "Done with it" })
    );
    let last = app.read(0, "read_chat", json!({ "chat": "s2", "messages": 1 }));
    assert_eq!(last["messages"].as_array().unwrap().len(), 1);

    // Or until it needs the user, whom Claude cannot stand in for.
    app.chat(1, Update::PromptSent("more".into()));
    app.chat(1, ask_permission());
    let chat = app.read(0, "read_chat", json!({ "chat": "s2", "wait_seconds": 30 }));
    assert_eq!(chat["state"], "needs_you");

    // A bot brings its role and model.
    app.ask(
        0,
        "b",
        "open_chat",
        json!({ "message": "Look", "bot": reviewer }),
    );
    let start = app.claude.opened.borrow()[2].start.clone();
    assert_eq!(
        start,
        Start::New {
            role: Some("Review it".into()),
            model: Some("haiku".into())
        }
    );
    app.send(2, Event::LoginRequired);
    let failed = app.wait_answer(0, "b");
    assert!(failed.failed && failed.text.contains("log in"));

    app.refused(
        0,
        "open_chat",
        json!({ "message": "x", "project": "/nowhere" }),
    );
    app.refused(0, "open_chat", json!({ "message": " " }));
    assert_eq!(app.opened(), 3);
}

#[gpui::test]
fn five_chats_of_claude_work_at_once(cx: &mut TestAppContext) {
    let mut app = working(cx);
    for index in 1..=5 {
        app.ask(0, "o", "open_chat", json!({ "message": "work" }));
        app.start(index, &format!("c{index}"), "work");
        assert!(!app.wait_answer(0, "o").failed);
    }
    let sixth = json!({ "message": "work" });
    assert!(app.refused(0, "open_chat", sixth.clone()).contains("Wait"));
    assert_eq!(app.opened(), 6);
    app.chat(3, Update::TurnEnded(TurnEnd::Done));
    app.ask(0, "o", "open_chat", sixth);
    assert_eq!(app.opened(), 7);
}

#[gpui::test]
fn claude_lists_and_reads_past_chats(cx: &mut TestAppContext) {
    let claude = FakeClaude {
        past: vec![past("old", "An old chat"), past("gone", "Archived")],
        ..Default::default()
    };
    let mut app = Fixture::with(folder(), claude, |_, _| {}, cx);
    let project = app.add_project("app");
    app.click("new-session-app");
    app.start(0, "s1", "first");
    let state = &mut app.workspace.clone();
    state.update(app.cx, |this, _| {
        this.state.projects[0].archived = vec!["gone".into()];
    });
    let list = app.read(0, "list_chats", json!({}));
    let chats = list["chats"].as_array().unwrap();
    let ids: Vec<_> = chats
        .iter()
        .map(|chat| chat["chat"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"s1") && ids.contains(&"old") && !ids.contains(&"gone"));
    let old = chats.iter().find(|chat| chat["chat"] == "old").unwrap();
    assert_eq!(
        (&old["title"], &old["state"]),
        (&json!("An old chat"), &json!("idle"))
    );
    assert_eq!(old["last_activity"], "2026-12-01T10:00:00Z");

    app.ask(0, "r", "read_chat", json!({ "chat": "old" }));
    let opened = &app.claude.opened.borrow()[1].start.clone();
    assert!(matches!(opened, Start::Resume { session_id, .. } if session_id == "old"));
    app.chat(1, Update::PromptSent("Hello".into()));
    app.chat(1, said("m", "Hi"));
    assert_eq!(app.answer(0, "r"), None);
    app.send(
        1,
        Event::Opened {
            session_id: "old".into(),
        },
    );
    let chat: Value = serde_json::from_str(&app.wait_answer(0, "r").text).unwrap();
    assert_eq!(chat["messages"][1]["text"], "Hi");
    let layout = app.state().layout;
    assert_eq!((layout.tabs.len(), layout.active_tab), (2, Some(0)));
    let owner = Owner::Project(project);
    let tab = Tab::Chat {
        owner,
        session_id: "old".into(),
    };
    assert_eq!(layout.tabs[1], tab);
    app.refused(0, "read_chat", json!({ "chat": "nothing" }));
}

#[gpui::test]
fn claude_writes_to_chats_and_stops_them(cx: &mut TestAppContext) {
    let mut app = working(cx);
    app.click("new-session-app");
    app.start(1, "s2", "second");
    app.chat(1, Update::TurnEnded(TurnEnd::Done));
    while app.command(1).is_some() {}

    let go = || json!({ "chat": "s2", "message": "Go on" });
    let text = "From the chat “Fix the login”:\n\nGo on";
    app.ask(0, "s", "send_to_chat", go());
    assert_eq!(app.command(1), Some(Command::Prompt(text.into())));
    assert_eq!(app.answer(0, "s"), None);
    app.chat(1, Update::PromptSent(text.into()));
    assert!(!app.wait_answer(0, "s").failed);

    // A chat that works puts it in its queue, which outlives a stop.
    assert!(app.done(0, "send_to_chat", go()).contains("queue"));
    assert_eq!(app.command(1), None);
    app.done(0, "stop_chat", json!({ "chat": "s2" }));
    assert_eq!(app.command(1), Some(Command::Cancel));
    let queued = |app: &mut Fixture| {
        app.update(|this, _, cx| {
            let chat = this.chat("s2").unwrap().session.read(cx).chat();
            chat.waiting()
                .iter()
                .map(|it| it.text.clone())
                .collect::<Vec<_>>()
        })
    };
    app.chat(1, Update::TurnEnded(TurnEnd::Cancelled));
    assert_eq!(queued(&mut app), [text]);

    app.refused(0, "stop_chat", json!({ "chat": "s2" }));
    for tool in ["send_to_chat", "read_chat", "stop_chat"] {
        let arguments = json!({ "chat": "s1", "message": "me" });
        let arguments = if tool == "send_to_chat" {
            arguments
        } else {
            json!({ "chat": "s1" })
        };
        assert!(app.refused(0, tool, arguments).contains("this chat itself"));
    }
}

#[gpui::test]
#[ignore = "runs real Claude turns"]
fn real_claude_uses_the_app(cx: &mut TestAppContext) {
    let mut app = Fixture::real(folder(), cx);
    // Whatever the user's own mode is, this one asks.
    let settings = r#"{"model":"haiku","permissions":{"defaultMode":"default"}}"#;
    let project = app.folder.path().join("app");
    fs::write(project.join(".claude/settings.json"), settings).unwrap();
    app.update(|this, _, _| {
        this.state.settings.terminal.shell = Some("/bin/bash --norc".into());
    });
    app.click("new-session-app");
    app.wait_open();
    app.cx.simulate_input(
        "Use the claude-ui tools for these three steps, one call each. \
         1. Run `echo from-$((40 + 2))` with run_in_terminal. \
         2. Open a chat with open_chat, with the message: Answer only with the word pong. \
         3. With draw_on_board, draw on flow.excalidraw two rectangles with the labels Web and \
         API, and an arrow from the first to the second. \
         Then answer with only what the terminal printed.",
    );
    app.keys("enter");
    // The user allows each step, and sees what it is about.
    let mut asked = Vec::new();
    let mut worked = false;
    app.wait_up_to(Duration::from_secs(90), "the end of the turn", |app| {
        let (state, waiting) = app.update(|this, _, cx| {
            let chat = this.chats[0].session.read(cx).chat();
            let mut entries = chat.entries().iter().enumerate();
            let waiting = entries.find_map(|(index, entry)| {
                let Entry::Permission(permission) = entry else {
                    return None;
                };
                if permission.answer != Answer::Waiting {
                    return None;
                }
                let title = chat.tool(&permission.tool_id)?.title.clone();
                let allow = permission.options.iter().position(|it| it.allows)?;
                Some((title, format!("answer-{index}-{allow}")))
            });
            (chat.state(), waiting)
        });
        assert_ne!(state, SessionState::Failed);
        if let Some((title, button)) = waiting
            && app.shows(&button)
        {
            asked.push(title);
            app.click(&button);
        }
        worked |= state == SessionState::Working;
        worked && state == SessionState::Done
    });
    let titles = app.update(|this, _, cx| {
        let entries = this.chats[0].session.read(cx).chat().entries().to_vec();
        let titles = entries.into_iter().filter_map(|entry| match entry {
            Entry::Tool(tool) => Some((tool.title, tool.status)),
            _ => None,
        });
        titles.collect::<Vec<_>>()
    });
    eprintln!("called: {titles:#?}\nasked: {asked:#?}");
    for title in [
        "Run in terminal: echo from-$((40 + 2))",
        "Open a chat: Answer only with the word pong",
        "Draw on flow.excalidraw",
    ] {
        assert!(asked.iter().any(|it| it.starts_with(title)), "{title}");
    }
    let answer = app.update(|this, _, cx| {
        let entries = this.chats[0].session.read(cx).chat().entries().to_vec();
        let mut texts = entries.into_iter().filter_map(|entry| match entry {
            Entry::Agent(message) => Some(message.text),
            _ => None,
        });
        texts.next_back().unwrap_or_default()
    });
    assert!(answer.contains("from-42"), "{answer}");

    // The tabs are there, behind the chat that still shows.
    let layout = app.state().layout;
    assert_eq!((layout.tabs.len(), layout.active_tab), (4, Some(0)));
    let path = app.folder.path().join("app/flow.excalidraw");
    let drawing = board::core::file::read(&fs::read_to_string(&path).unwrap()).unwrap();
    let elements = &drawing.scene.elements;
    let arrow = elements.iter().find_map(|element| match element {
        board::core::Element::Arrow(arrow) => Some(&arrow.linear),
        _ => None,
    });
    let arrow = arrow.expect("an arrow");
    for (end, label) in [(&arrow.start_binding, "Web"), (&arrow.end_binding, "API")] {
        let shape = &end.as_ref().expect("a joined end").element_id;
        let is_label = |element: &board::core::Element| {
            matches!(element, board::core::Element::Text(text)
                if text.container_id.as_ref() == Some(shape) && text.text == label)
        };
        assert!(elements.iter().any(is_label), "{label}");
    }

    app.wait_up_to(Duration::from_secs(120), "the other chat", |app| {
        let (_, state, text) = last_chat(app);
        state == SessionState::Done && text.to_lowercase().contains("pong")
    });
}

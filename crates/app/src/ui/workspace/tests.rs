use std::{
    cell::RefCell,
    fs,
    path::Path,
    process::Command as Process,
    time::{Duration, Instant},
};

use domain::{
    chat::{PermissionOption, SessionState, ToolUpdate, TurnEnd, Update},
    state::{AutoSave, LeftTab, RightTab, SettingsPage, Tab},
    usage::UsageLevel,
};
use futures::{
    FutureExt as _,
    channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
    future::BoxFuture,
};
use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext, point, size};
use gpui_component::{Root, Theme};

use super::*;
use crate::{
    adapters::{
        acp::{Command, Event, Failure, History, Start},
        notifier::{Target, Toast},
    },
    claude::{AcpClaude, Launch},
    session::Phase,
};

mod agent_tools;
mod boards;

const WIDTH: f32 = 1400.;

/// What the bars of icons leave to the panels.
const PANELS: f32 = WIDTH - rails::RAIL_WIDTH;

/// A session that a test plays the adapter of.
struct Opened {
    cwd: PathBuf,
    start: Start,
    events: UnboundedSender<Event>,
    commands: UnboundedReceiver<Command>,
    launch: Launch,
}

#[derive(Default)]
struct FakeClaude {
    opened: RefCell<Vec<Opened>>,
    past: Vec<PastSession>,
    /// The sessions that were renamed or deleted, with the new title.
    managed: RefCell<Vec<(String, Option<String>)>>,
    /// Why the next rename or deletion fails.
    refusal: RefCell<Option<Failure>>,
    /// For whom past sessions were listed.
    listed: RefCell<Vec<(Launch, Vec<PathBuf>)>>,
    /// Runs Claude Code instead.
    real: bool,
}

impl Claude for FakeClaude {
    fn open(&self, launch: &Launch, cwd: PathBuf, start: Start, cx: &mut App) -> Entity<Session> {
        if self.real {
            return AcpClaude.open(launch, cwd, start, cx);
        }
        let (events, receiver) = unbounded();
        let (sender, commands) = unbounded();
        events.unbounded_send(Event::Features(FEATURES)).unwrap();
        let session =
            cx.new(|cx| Session::new(cwd.clone(), launch.folders.clone(), sender, receiver, cx));
        self.opened.borrow_mut().push(Opened {
            launch: launch.clone(),
            cwd,
            start,
            events,
            commands,
        });
        session
    }

    fn past_sessions(
        &self,
        launch: &Launch,
        folders: Vec<PathBuf>,
    ) -> BoxFuture<'static, Result<History, Failure>> {
        if self.real {
            return AcpClaude.past_sessions(launch, folders);
        }
        self.listed
            .borrow_mut()
            .push((launch.clone(), folders.clone()));
        let past = self.past.clone();
        let sessions = folders.into_iter().map(|folder| (folder, past.clone()));
        let history = History {
            features: FEATURES,
            sessions: sessions.collect(),
        };
        async move { Ok(history) }.boxed()
    }

    fn reconnect(&self, launch: &Launch, session: &Entity<Session>, start: Start, cx: &mut App) {
        if self.real {
            return AcpClaude.reconnect(launch, session, start, cx);
        }
        let (events, receiver) = unbounded();
        let (sender, commands) = unbounded();
        events.unbounded_send(Event::Features(FEATURES)).unwrap();
        let cwd = session.read(cx).cwd().to_owned();
        session.update(cx, |session, cx| session.attach(sender, receiver, cx));
        self.opened.borrow_mut().push(Opened {
            launch: launch.clone(),
            cwd,
            start,
            events,
            commands,
        });
    }

    fn rename(
        &self,
        launch: &Launch,
        session_id: String,
        title: String,
    ) -> BoxFuture<'static, Result<(), Failure>> {
        if self.real {
            return AcpClaude.rename(launch, session_id, title);
        }
        self.manage(session_id, Some(title))
    }

    fn delete(
        &self,
        launch: &Launch,
        session_id: String,
    ) -> BoxFuture<'static, Result<(), Failure>> {
        if self.real {
            return AcpClaude.delete(launch, session_id);
        }
        self.manage(session_id, None)
    }
}

const FEATURES: Features = Features {
    images: true,
    rename: true,
    delete: true,
    fork: true,
    resume: true,
};

impl FakeClaude {
    fn manage(&self, id: String, title: Option<String>) -> BoxFuture<'static, Result<(), Failure>> {
        let refusal = self.refusal.take();
        if refusal.is_none() {
            self.managed.borrow_mut().push((id, title));
        }
        async move { refusal.map_or(Ok(()), Err) }.boxed()
    }
}

#[derive(Default)]
struct FakeNotifier(RefCell<Vec<Toast>>);

impl Notifier for FakeNotifier {
    fn show(&self, toast: Toast) {
        self.0.borrow_mut().push(toast);
    }
}

struct Fixture<'a> {
    workspace: Entity<Workspace>,
    claude: Rc<FakeClaude>,
    notifier: Rc<FakeNotifier>,
    folder: tempfile::TempDir,
    cx: &'a mut VisualTestContext,
}

fn folder() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

impl<'a> Fixture<'a> {
    fn new(cx: &'a mut TestAppContext) -> Self {
        Self::with(folder(), FakeClaude::default(), |_, _| {}, cx)
    }

    /// `folder` holds the state file, and what else the test needs.
    fn with(
        folder: tempfile::TempDir,
        claude: FakeClaude,
        change: impl FnOnce(&mut AppState, &Path),
        cx: &'a mut TestAppContext,
    ) -> Self {
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::assets::load_themes(cx);
            bind_keys(cx);
        });
        // Changes on disk are reported by another thread.
        cx.executor().allow_parking();
        let state_path = folder.path().join("state/state.json");
        let mut state = AppState::load(&state_path).unwrap();
        change(&mut state, folder.path());
        let (claude, notifier) = (Rc::new(claude), Rc::new(FakeNotifier::default()));
        let services = Services {
            claude: claude.clone(),
            notifier: notifier.clone(),
            state_path: Some(state_path),
            home: Some(folder.path().join("home")),
        };
        let mut workspace = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| Workspace::new(state, services, None, window, cx));
            workspace = Some(view.clone());
            Root::new(view, window, cx)
        });
        cx.update(|window, _| window.activate_window());
        cx.simulate_resize(size(px(WIDTH), px(800.)));
        let mut this = Self {
            workspace: workspace.unwrap(),
            claude,
            notifier,
            folder,
            cx,
        };
        this.settle();
        this
    }

    /// Draws until the panel sizes measured in one frame have reached the next.
    fn settle(&mut self) {
        for _ in 0..3 {
            self.cx.run_until_parked();
            self.cx.update(|window, cx| window.draw(cx).clear(cx));
        }
    }

    fn shows(&mut self, selector: &str) -> bool {
        self.cx.debug_bounds(leak(selector)).is_some()
    }

    /// Waits for something that starts with another thread or a timer.
    fn wait_for(&mut self, what: &str, done: impl FnMut(&mut Self) -> bool) {
        self.wait_up_to(Duration::from_secs(10), what, done);
    }

    fn wait_up_to(&mut self, limit: Duration, what: &str, mut done: impl FnMut(&mut Self) -> bool) {
        let start = Instant::now();
        while start.elapsed() < limit {
            self.settle();
            if done(self) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
            self.cx.executor().advance_clock(Duration::from_millis(50));
        }
        let state = self.update(|this, _, cx| {
            let chats = this.chats.iter().map(|chat| {
                let session = chat.session.read(cx);
                (
                    chat.id.clone(),
                    session.phase().clone(),
                    session.chat().state(),
                )
            });
            let chats: Vec<_> = chats.collect();
            format!(
                "{chats:?}\nnotices: {:?}\nusage: {:?}",
                this.notices, this.usage
            )
        });
        panic!("{what} did not happen\n{state}");
    }

    fn width(&mut self, selector: &'static str) -> Option<f32> {
        self.cx
            .debug_bounds(selector)
            .map(|bounds| f32::from(bounds.size.width))
    }

    fn click(&mut self, selector: &str) {
        let bounds = self.cx.debug_bounds(leak(selector));
        let center = bounds
            .unwrap_or_else(|| panic!("{selector} does not show"))
            .center();
        self.cx.simulate_click(center, Modifiers::default());
        self.settle();
    }

    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.settle();
    }

    /// Replaces the text of a form's field.
    fn fill(&mut self, field: &str, text: &str) {
        // The label is above the input.
        let bounds = self
            .cx
            .debug_bounds(leak(&format!("field-{field}")))
            .expect("a field");
        let input = point(bounds.left() + px(40.), bounds.bottom() - px(14.));
        self.cx.simulate_click(input, Modifiers::default());
        self.settle();
        self.keys(secondary!("a"));
        self.cx.simulate_input(text);
        self.settle();
    }

    fn update<R>(
        &mut self,
        update: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> R,
    ) -> R {
        let workspace = self.workspace.clone();
        let result = self
            .cx
            .update(|window, cx| workspace.update(cx, |this, cx| update(this, window, cx)));
        self.settle();
        result
    }

    fn state(&mut self) -> AppState {
        self.workspace
            .read_with(self.cx, |workspace, _| workspace.state.clone())
    }

    fn saved(&self) -> AppState {
        AppState::load(&self.folder.path().join("state/state.json")).unwrap()
    }

    /// Makes a folder in the fixture's folder, and a project of it.
    fn add_project(&mut self, name: &str) -> PathBuf {
        let path = self.folder.path().join(name);
        fs::create_dir_all(&path).unwrap();
        self.update(|this, window, cx| this.add_project(path.clone(), window, cx));
        path
    }

    /// Plays an event of the adapter that was started as number `session`.
    fn send(&mut self, session: usize, event: Event) {
        self.claude.opened.borrow()[session]
            .events
            .unbounded_send(event)
            .unwrap();
        self.settle();
    }

    fn chat(&mut self, session: usize, update: Update) {
        self.send(session, Event::Chat(update));
    }

    /// Opens session `id` and sends a first message.
    fn start(&mut self, session: usize, id: &str, message: &str) {
        self.send(
            session,
            Event::Opened {
                session_id: id.into(),
            },
        );
        self.chat(session, Update::PromptSent(message.into()));
    }

    fn opened(&self) -> usize {
        self.claude.opened.borrow().len()
    }

    fn command(&self, session: usize) -> Option<Command> {
        self.claude.opened.borrow_mut()[session]
            .commands
            .try_recv()
            .ok()
    }

    fn toasts(&self) -> Vec<Toast> {
        self.notifier.0.take()
    }
}

fn leak(text: &str) -> &'static str {
    text.to_owned().leak()
}

fn ask_permission() -> Update {
    Update::PermissionRequested {
        id: "p".into(),
        tool: ToolUpdate {
            id: "t".into(),
            title: Some("make".into()),
            ..Default::default()
        },
        options: vec![PermissionOption {
            id: "yes".into(),
            name: "Yes".into(),
            allows: true,
        }],
    }
}

#[cfg(target_os = "macos")]
#[gpui::test]
fn nothing_shows_below_the_window_buttons_of_macos(cx: &mut TestAppContext) {
    let root = folder();
    let path = root.path().join("a.txt");
    fs::write(&path, "a").unwrap();
    let open_file = |state: &mut AppState, root: &Path| {
        state.layout.open_tab(Tab::File {
            project: root.into(),
            path,
        });
    };
    let mut app = Fixture::with(root, FakeClaude::default(), open_file, cx);
    let bounds = |app: &mut Fixture, id: &str| app.cx.debug_bounds(leak(id)).unwrap();
    let strip = bounds(&mut app, "rail-title").bottom();
    assert!(strip >= px(30.));
    assert!(bounds(&mut app, "left-rail").top() >= strip);
    assert!(bounds(&mut app, "sidebar").top() >= strip);

    // Without the sidebar, the tabs start after them.
    app.keys(secondary!("b"));
    assert!(bounds(&mut app, "tab-0").left() >= px(80.));

    // Full screen hides them, so their room goes too.
    app.cx.update(|window, _| {
        window.toggle_fullscreen();
        window.refresh();
    });
    app.settle();
    assert_eq!(bounds(&mut app, "left-rail").top(), px(0.));
    assert!(bounds(&mut app, "tab-0").left() < px(80.));
}

#[gpui::test]
fn toggling_a_panel_gives_its_space_to_the_center(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    assert_eq!(app.width("sidebar"), Some(300.));
    assert_eq!(app.width("right-panel"), Some(380.));
    assert_eq!(app.width("center"), Some(PANELS - 300.));
    assert_eq!(app.width("status-bar"), Some(WIDTH));

    // Git and files float over the center, inside its right edge.
    let center = app.cx.debug_bounds("center").unwrap();
    let right = app.cx.debug_bounds("right-panel").unwrap();
    assert_eq!(right.right(), center.right());
    assert!(right.top() > center.top(), "below the tab bar");

    app.keys(secondary!("b"));
    assert_eq!(app.width("sidebar"), None);
    assert_eq!(app.width("center"), Some(PANELS));

    app.keys(secondary!("alt-b"));
    assert_eq!(app.width("right-panel"), None);
    assert_eq!(app.width("center"), Some(PANELS));

    app.keys(secondary!("b"));
    app.keys(secondary!("alt-b"));
    assert_eq!(app.width("sidebar"), Some(300.));
    assert_eq!(app.width("right-panel"), Some(380.));
}

#[gpui::test]
fn the_icons_at_the_edges_choose_and_hide_the_panels(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    assert!(app.shows("add-project") && !app.shows("add-bot"));
    app.click("left-Bots");
    assert!(app.shows("add-bot") && !app.shows("add-project"));
    app.click("left-Bots");
    assert!(!app.shows("sidebar"));
    app.click("left-Projects");
    assert!(app.shows("sidebar") && app.shows("add-project"));

    // The floating panel switches between its own tabs, and the button in
    // the tab bar hides it.
    app.click("right-Files");
    assert!(app.shows("right-panel"));
    app.click("toggle-right");
    assert!(!app.shows("right-panel"));
    app.click("toggle-right");
    assert!(app.shows("right-panel"));

    let layout = app.saved().layout;
    assert_eq!(
        (layout.left_tab, layout.right_tab),
        (LeftTab::Projects, RightTab::Files)
    );
}

#[gpui::test]
fn dragging_a_divider_resizes_and_records_the_width(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let none = Modifiers::default();
    app.cx.simulate_mouse_down(
        point(px(rails::RAIL_WIDTH + 300.), px(400.)),
        MouseButton::Left,
        none,
    );
    for x in [310., 350., 400.] {
        app.cx.simulate_mouse_move(
            point(px(rails::RAIL_WIDTH + x), px(400.)),
            MouseButton::Left,
            none,
        );
        app.settle();
    }
    app.cx.simulate_mouse_up(
        point(px(rails::RAIL_WIDTH + 400.), px(400.)),
        MouseButton::Left,
        none,
    );
    app.settle();

    assert_eq!(app.width("sidebar"), Some(400.));
    assert_eq!(app.width("center"), Some(PANELS - 400.));
    let layout = app.saved().layout;
    assert_eq!((layout.left_width, layout.right_width), (400., 380.));
}

#[gpui::test]
fn tabs_activate_reorder_close_and_survive_a_restart(cx: &mut TestAppContext) {
    let root = folder();
    let file = |name: &str| {
        let path = root.path().join(name);
        fs::write(&path, name).unwrap();
        Tab::File {
            project: root.path().into(),
            path,
        }
    };
    let (a, b) = (file("a.txt"), file("b.txt"));
    let chat = Tab::Chat {
        owner: Owner::Project(root.path().into()),
        session_id: "s1".into(),
    };
    let tabs = [a.clone(), b.clone(), chat.clone()];
    let open_tabs = |state: &mut AppState, _: &Path| {
        for tab in tabs {
            state.layout.open_tab(tab);
        }
    };
    let mut app = Fixture::with(root, FakeClaude::default(), open_tabs, cx);

    app.click("tab-0");
    assert_eq!(app.saved().layout.active_tab, Some(0));

    // Drag the first tab onto the last one.
    let none = Modifiers::default();
    let [from, to] = ["tab-0", "tab-2"].map(|tab| app.cx.debug_bounds(tab).unwrap().center());
    app.cx.simulate_mouse_down(from, MouseButton::Left, none);
    app.cx
        .simulate_mouse_move(from + point(px(10.), px(0.)), MouseButton::Left, none);
    app.settle();
    app.cx.simulate_mouse_move(to, MouseButton::Left, none);
    app.settle();
    app.cx.simulate_mouse_up(to, MouseButton::Left, none);
    app.settle();
    assert_eq!(app.saved().layout.tabs, [b, chat.clone(), a.clone()]);
    assert_eq!(app.saved().layout.active_tab, Some(2));

    // Closing an inactive tab does not activate it first.
    app.click("close-tab-0");
    let layout = app.saved().layout;
    assert_eq!((layout.tabs, layout.active_tab), (vec![chat, a], Some(1)));
    app.keys(secondary!("w"));
    app.keys(secondary!("w"));
    assert!(app.saved().layout.tabs.is_empty());
}

#[gpui::test]
fn every_project_runs_claude_in_the_default_account(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut app = Fixture::with(
        folder,
        FakeClaude::default(),
        |state, root| {
            for name in ["work", "home"] {
                fs::create_dir_all(root.join(name)).unwrap();
                state.add_project(&root.join(name));
            }
            let settings = &mut state.settings;
            let work = settings
                .save_account(None, "Work", root.join("cfg/work"))
                .unwrap();
            settings
                .save_account(None, "Home", root.join("cfg/home"))
                .unwrap();
            settings.set_default_account(Some(work));
        },
        cx,
    );
    let cfg = app.folder.path().join("cfg");
    let account = |launch: &Launch| launch.account.clone();
    // The default account lists the history of every project.
    let listed: Vec<_> = (app.claude.listed.borrow().iter())
        .map(|(launch, folders)| (account(launch), folders.len()))
        .collect();
    assert_eq!(listed, [(Some(cfg.join("work")), 2)]);

    app.click("new-session-work");
    app.click("new-session-home");
    let opened = app.claude.opened.borrow();
    assert_eq!(
        account(&opened[0].launch),
        Some(cfg.join("work")),
        "the default"
    );
    assert_eq!(account(&opened[1].launch), Some(cfg.join("work")));
}

#[gpui::test]
fn a_session_tab_shows_its_state(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    app.click("new-session-app");
    assert_eq!(app.claude.opened.borrow()[0].cwd, project);
    assert!(app.shows("idle-0") && !app.shows("working-0"));
    // A chat without a message would be lost, so a restart does not bring it back.
    let mut saved = app.saved().layout;
    saved.drop_lost_tabs(|_| true);
    assert!(saved.tabs.is_empty());

    app.start(0, "s1", "hi");
    assert!(app.shows("working-0") && app.shows("entry-0"));
    assert_eq!(app.saved().layout.tabs.len(), 1);

    let read = ToolUpdate {
        id: "t".into(),
        locations: Some(vec![project.join("a.rs")]),
        ..Default::default()
    };
    app.chat(0, Update::Tool(read));
    app.chat(0, ask_permission());
    assert!(app.shows("needs-you-0") && !app.shows("working-0"));
    app.chat(
        0,
        Update::PermissionAnswered {
            id: "p".into(),
            option: "yes".into(),
        },
    );
    assert!(!app.shows("needs-you-0") && app.shows("working-0"));

    let launch = ToolUpdate {
        id: "agent".into(),
        subagent: Some("Explore".into()),
        status: Some(domain::chat::ToolStatus::Running),
        ..Default::default()
    };
    app.chat(0, Update::Tool(launch));
    assert!(app.shows("subagents-1"));
    let done = Some(domain::chat::ToolStatus::Done);
    app.chat(
        0,
        Update::Tool(ToolUpdate {
            id: "agent".into(),
            status: done,
            ..Default::default()
        }),
    );
    assert!(!app.shows("subagents-1"));

    app.chat(0, Update::TurnEnded(TurnEnd::Done));
    assert!(!app.shows("working-0") && app.shows("done-0") && app.shows("done-s1"));

    // The work of the turn folds when it ends.
    assert!(!app.shows("file-1-0"));
    app.click("worked-0");
    app.click("file-1-0");
    let layout = app.state().layout;
    let file = Tab::File {
        project: project.clone(),
        path: project.join("a.rs"),
    };
    assert_eq!(
        (layout.tabs.last(), layout.active_tab),
        (Some(&file), Some(1))
    );

    // With the focus in the chat's input, the window's keys work before and after closing it.
    app.click("tab-0");
    app.keys(secondary!("w"));
    app.keys(secondary!("w"));
    assert!(app.state().layout.tabs.is_empty());
}

#[gpui::test]
fn the_chat_centers_in_the_space_left_of_the_right_panel(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    app.add_project("app");
    app.click("new-session-app");
    let middle = |app: &mut Fixture| {
        let input = app.cx.debug_bounds("input-bar").unwrap();
        input.left() + input.size.width / 2.
    };
    let center = app.cx.debug_bounds("center").unwrap();
    let right = app.cx.debug_bounds("right-panel").unwrap();
    assert_eq!(
        middle(&mut app),
        center.left() + (right.left() - center.left()) / 2.
    );

    app.keys(secondary!("alt-b"));
    assert_eq!(middle(&mut app), center.left() + center.size.width / 2.);
}

#[gpui::test]
fn broken_sessions_say_why_and_can_be_retried(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    app.add_project("app");
    app.click("new-session-app");
    let failure = Failure {
        command: "/bogus/adapter".into(),
        message: "No such file".into(),
        stderr: "boom".into(),
    };
    app.send(0, Event::Failed(failure));
    for part in [
        "problem",
        "failed-command",
        "failed-message",
        "failed-stderr",
    ] {
        assert!(app.shows(part), "{part}");
    }
    assert!(!app.shows("session-new-1"), "it is not listed as running");

    app.click("retry");
    assert_eq!(app.opened(), 2);
    assert_eq!(app.state().layout.tabs.len(), 1);
    assert!(!app.shows("problem") && app.shows("session-new-2"));

    app.send(1, Event::LoginRequired);
    assert!(app.shows("login-command"));
    // No message goes to a session that cannot take it.
    app.click("input-bar");
    app.cx.simulate_input("hi");
    app.keys("enter");
    assert_eq!(app.command(1), None);
}

#[gpui::test]
fn lists_sessions_and_reopens_past_ones(cx: &mut TestAppContext) {
    let past = |id: &str, title: &str, day: u32| PastSession {
        id: id.into(),
        title: Some(title.into()),
        updated_at: Some(format!("2026-12-{day:02}T10:00:00Z").parse().unwrap()),
    };
    let sessions = (1..=8)
        .map(|day| past(&format!("p{day}"), "Old", day))
        .collect();
    let claude = FakeClaude {
        past: sessions,
        ..Default::default()
    };
    let mut app = Fixture::with(folder(), claude, |_, _| {}, cx);
    let project = app.add_project("app");
    // The newest first, and not all of them.
    let top = |app: &mut Fixture, id: &str| app.cx.debug_bounds(leak(id)).unwrap().top();
    assert!(top(&mut app, "session-p8") < top(&mut app, "session-p7"));
    assert!(!app.shows("session-p1"));
    assert!(app.shows("idle-p8") && app.shows("idle-p7"));

    app.click("session-p7");
    let start = app.claude.opened.borrow()[0].start.clone();
    assert_eq!(
        start,
        Start::Resume {
            session_id: "p7".into(),
            role: None
        }
    );
    // Its history arrives before it is open, and is nothing new.
    app.chat(0, Update::UserChunk("before".into()));
    app.send(
        0,
        Event::Opened {
            session_id: "p7".into(),
        },
    );
    assert!(app.shows("entry-0"));
    assert!(app.toasts().is_empty());

    // A new session goes to the top, and an open one is only focused.
    app.click("new-session-app");
    app.start(1, "n1", "second");
    assert!(top(&mut app, "session-n1") < top(&mut app, "session-p8"));
    app.click("session-p7");
    assert_eq!((app.opened(), app.state().layout.active_tab), (2, Some(0)));
    let owner = Owner::Project(project);
    let titles =
        app.update(|this, _, cx| ["p7", "n1"].map(|id| this.session_title(&owner, id, cx)));
    assert_eq!(
        titles,
        ["Old", "second"],
        "a message is only a title for want of one"
    );
    app.send(1, Event::Title("Better".into()));
    let title = app.update(|this, _, cx| this.session_title(&owner, "n1", cx));
    assert_eq!(title, "Better");
}

#[gpui::test]
fn projects_are_added_once_removed_and_missed(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let one = app.add_project("one");
    let two = app.add_project("two");
    app.add_project("one");
    assert_eq!(app.saved().projects.len(), 2);
    assert_eq!(
        app.update(|this, _, _| this.active_folder()),
        Some(one.clone())
    );

    app.click("new-session-two");
    app.start(0, "s", "hi");
    assert_eq!(
        app.update(|this, _, _| this.active_folder()),
        Some(two.clone())
    );

    fs::remove_dir_all(&two).unwrap();
    app.update(|this, _, cx| this.window_activated(cx));
    assert!(app.shows("missing-two") && !app.shows("missing-one"));
    app.click("remove-missing-two");
    app.keys("enter");
    assert_eq!(app.saved().projects.len(), 1);
    assert!(app.state().layout.tabs.is_empty());
    assert_eq!(
        app.update(|this, _, _| this.chats.len()),
        0,
        "its session stops"
    );
    assert!(one.is_dir());
}

#[gpui::test]
fn the_right_panel_follows_the_focused_tab(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    for name in ["one", "two"] {
        let path = app.add_project(name);
        fs::write(path.join(format!("{name}.txt")), "text").unwrap();
        app.click(&format!("new-session-{name}"));
    }
    app.click("right-Files");
    app.wait_for("two.txt", |app| app.shows("tree-two.txt"));
    assert!(!app.shows("tree-one.txt"));
    // Each project has its own tabs: the other one's chat is not there.
    assert!(!app.shows("tab-1"));
    app.click("project-one");
    app.wait_for("one.txt", |app| app.shows("tree-one.txt"));
    assert!(!app.shows("tree-two.txt"));
    assert_eq!(app.state().layout.tabs.len(), 1);
    app.click("right-Git");
    assert!(app.shows("not-a-repository"));
}

#[gpui::test]
fn a_chat_of_another_project_shows_that_projects_tabs(cx: &mut TestAppContext) {
    let claude = FakeClaude {
        past: vec![past("p1", "One")],
        ..Default::default()
    };
    let mut app = Fixture::with(folder(), claude, |_, _| {}, cx);
    let one = app.add_project("one");
    app.click("session-p1");
    let other = app.add_project("other");
    app.click("new-session-other");
    let layout = &app.state().layout;
    assert_eq!(layout.project.as_ref(), Some(&other));
    assert_eq!(layout.tabs.len(), 1);

    // Opening a chat of the first project brings back its tabs. The fake lists
    // the past chats in every project, so the other one folds away first.
    app.click("project-other");
    app.click("session-p1");
    let layout = &app.state().layout;
    assert_eq!(layout.project.as_ref(), Some(&one));
    assert!(
        matches!(&layout.tabs[..], [state::Tab::Chat { session_id, .. }] if session_id == "p1")
    );
    assert_eq!(app.saved().layout.project, Some(one));
}

#[gpui::test]
fn a_new_bot_gets_a_name_and_a_picture_of_it(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    app.click("left-Bots");
    app.click("add-bot");
    // Enter in the role adds a line, so the folder comes last.
    app.fill("Role", "Help");
    let folder = app.folder.path().to_owned();
    app.fill("Folder", folder.to_str().unwrap());
    app.keys("enter");

    let name = app.saved().bots[0].name.clone();
    assert_eq!(name.split(' ').count(), 2, "{name}");
    assert!(app.shows("identicon"));
}

#[gpui::test]
fn a_new_bot_gets_a_folder_after_its_name(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let bots = app.folder.path().join("home/claude-ui/bots");
    app.click("left-Bots");
    app.click("add-bot");
    // Enter in the role adds a line, so the role comes first.
    app.fill("Role", "Help");
    app.fill("Name", "Release Notes");
    app.keys("enter");
    assert_eq!(app.saved().bots[0].folder, bots.join("release-notes"));
    assert!(bots.join("release-notes").is_dir(), "the folder is made");

    // A folder that the user picks stays, whatever the name.
    app.click("add-bot");
    let chosen = app.folder.path().to_owned();
    app.fill("Role", "Help");
    app.fill("Folder", chosen.to_str().unwrap());
    app.fill("Name", "Other");
    app.keys("enter");
    assert_eq!(app.saved().bots[1].folder, chosen);
}

#[gpui::test]
fn bots_are_created_edited_used_and_deleted(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    app.click("left-Bots");
    app.click("add-bot");
    app.fill("Name", "Notes");
    app.fill("Folder", "/no/such/folder");
    app.fill("Model", "haiku");
    app.keys("enter");
    assert!(app.shows("bot-form"), "a missing folder is refused");
    assert!(app.state().bots.is_empty());
    let bot_folder = app.folder.path().to_owned();
    app.fill("Folder", bot_folder.to_str().unwrap());
    app.fill("Role", "Write the notes");
    app.fill("Name", "Notes");
    app.keys("enter");
    assert!(!app.shows("bot-form"));
    let id = app.saved().bots[0].id.clone();

    app.click("bot-Notes");
    {
        let opened = app.claude.opened.borrow();
        assert_eq!(opened[0].cwd, bot_folder);
        let role = Some("Write the notes".into());
        assert_eq!(
            opened[0].start,
            Start::New {
                role,
                model: Some("haiku".into())
            }
        );
    }
    app.send(
        0,
        Event::Opened {
            session_id: "b1".into(),
        },
    );
    assert!(!app.shows("entry-0"), "the role is not a message");
    app.click("bot-Notes");
    assert_eq!(app.opened(), 1);
    app.chat(0, Update::PromptSent("go".into()));
    assert_eq!(app.saved().bots[0].primary_session.as_deref(), Some("b1"));
    app.chat(0, ask_permission());
    assert!(app.shows(&format!("needs-you-{id}")));

    // A new chat goes under the home chat, which the bot keeps opening.
    app.update(|this, window, cx| this.new_chat(Owner::Bot(id.clone()), window, cx));
    app.click("bot-Notes");
    assert_eq!((app.opened(), app.state().layout.active_tab), (2, Some(0)));
    app.start(1, "b2", "again");
    let bot = app.saved().bots[0].clone();
    assert_eq!(bot.primary_session.as_deref(), Some("b1"));
    assert_eq!(bot.older_sessions, ["b2"]);
    assert!(app.shows("session-b1") && app.shows("session-b2"));
    app.click("bot-fold-Notes");
    assert!(!app.shows("session-b2"), "a bot folds like a project");
    app.click("bot-fold-Notes");

    // An open chat shows the bot's new picture at once.
    app.update(|this, window, cx| this.edit_bot(Some(id.clone()), window, cx));
    app.fill("Avatar", "🦀");
    app.keys("enter");
    let shown = app.update(|this, _, cx| this.chats[0].view.read(cx).bot().cloned());
    assert_eq!(shown.unwrap().avatar.as_deref(), Some("🦀"));

    app.update(|this, window, cx| this.ask_remove_bot(&id, window, cx));
    assert_eq!(app.saved().bots.len(), 1, "it asks first");
    app.keys("enter");
    assert!(app.saved().bots.is_empty() && app.state().layout.tabs.is_empty());
    assert_eq!(app.update(|this, _, _| this.chats.len()), 0);
    assert!(
        app.claude.opened.borrow()[1].events.is_closed(),
        "its session stops"
    );
    assert!(bot_folder.is_dir());
}

#[gpui::test]
fn a_bot_resumes_its_chat_after_a_restart(cx: &mut TestAppContext) {
    let with_bot = |state: &mut AppState, folder: &Path| {
        let draft = domain::bot::BotDraft {
            name: "Notes".into(),
            folder: folder.into(),
            role_prompt: "Role".into(),
            ..Default::default()
        };
        let id = state.save_bot(None, draft).unwrap();
        state.bot_mut(&id).unwrap().add_session("b1".into());
    };
    let mut app = Fixture::with(folder(), FakeClaude::default(), with_bot, cx);
    app.click("left-Bots");
    app.click("bot-Notes");
    let start = app.claude.opened.borrow()[0].start.clone();
    assert_eq!(
        start,
        Start::Resume {
            session_id: "b1".into(),
            role: Some("Role".into())
        }
    );
}

#[gpui::test]
fn the_status_bar_switches_the_default_account_and_shows_each_limits(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut app = Fixture::with(
        folder,
        FakeClaude::default(),
        |state, root| {
            for name in ["work", "home"] {
                fs::create_dir_all(root.join(name)).unwrap();
                state.add_project(&root.join(name));
            }
            let settings = &mut state.settings;
            let work = (settings.save_account(None, "Work", root.join("cfg/work"))).unwrap();
            (settings.save_account(None, "Home", root.join("cfg/home"))).unwrap();
            settings.set_default_account(Some(work));
        },
        cx,
    );
    let window = |percent| UsageWindow {
        id: "five_hour".into(),
        label: "5-hour limit".into(),
        used_percent: Some(percent),
        resets_at: Some(chrono::Utc::now() + chrono::TimeDelta::hours(3)),
        level: UsageLevel::Normal,
    };
    app.click("new-session-work");
    app.start(0, "s0", "hi");
    app.chat(0, Update::TurnEnded(TurnEnd::Done));
    app.send(0, Event::Usage(vec![window(34.)]));
    assert!(app.shows("usage-five_hour"));

    app.click("accounts");
    assert!(app.shows("usage-account-1-five_hour") && !app.shows("usage-account-2-five_hour"));
    assert!(app.shows("no-usage-own"));
    // The chat moves to the new default, whose limits it does not know yet.
    app.click("account-choice-account-2");
    assert_eq!(
        app.saved().settings.default_account.as_deref(),
        Some("account-2")
    );
    assert_eq!(app.opened(), 2);
    assert!(app.shows("no-limits"));
    app.send(
        1,
        Event::Opened {
            session_id: "s0".into(),
        },
    );
    app.send(1, Event::Usage(vec![window(50.)]));
    assert!(app.shows("usage-five_hour"));
    app.click("refresh-usage");
    assert_eq!(app.command(1), Some(Command::RefreshUsage));

    app.click("accounts");
    app.click("manage-accounts");
    let layout = app.saved().layout;
    assert_eq!(
        (layout.left_tab, layout.settings_page),
        (LeftTab::Settings, SettingsPage::Accounts)
    );
}

#[gpui::test]
fn the_status_bar_shows_the_limits(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    assert!(app.shows("no-limits"));
    app.add_project("app");
    app.click("new-session-app");
    app.send(
        0,
        Event::Opened {
            session_id: "s".into(),
        },
    );
    let window = UsageWindow {
        id: "five_hour".into(),
        label: "5-hour limit".into(),
        used_percent: Some(34.),
        resets_at: Some(chrono::Utc::now() + chrono::TimeDelta::hours(3)),
        level: UsageLevel::Normal,
    };
    app.send(0, Event::Usage(vec![window]));
    assert!(app.shows("usage-five_hour") && !app.shows("no-limits"));
    let meter = app.cx.debug_bounds("usage-five_hour").unwrap().center();
    app.cx
        .simulate_mouse_move(meter, None, Modifiers::default());
    app.wait_for("the reset time", |app| app.shows("usage-tooltip"));
    app.click("refresh-usage");
    assert_eq!(app.command(0), Some(Command::RefreshUsage));
    app.send(0, Event::Usage(Vec::new()));
    assert!(app.shows("no-limits"));
}

#[gpui::test]
fn tells_what_happens_in_chats_that_are_not_watched(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    app.click("new-session-app");
    app.start(0, "s1", "first");
    app.click("new-session-app");
    app.start(1, "s2", "second");

    // The second chat is in front of the user.
    app.chat(1, Update::TurnEnded(TurnEnd::Done));
    assert!(app.toasts().is_empty());

    app.chat(0, ask_permission());
    let toast = app.toasts().remove(0);
    assert_eq!(
        (&*toast.title, &*toast.body),
        ("app", "first needs your input")
    );
    assert!(app.shows("need-you-1") && app.shows("project-needs-you-app"));
    assert!(app.shows("left-Projects-needs-you") && !app.shows("left-Bots-needs-you"));

    // A click on the notification opens the chat.
    let unseen = |app: &mut Fixture| app.update(|this, _, _| this.chat("s1").unwrap().unseen.get());
    assert!(unseen(&mut app).is_some());
    let (clicks, clicked) = unbounded();
    app.update(|this, window, cx| this.follow_clicks(clicked, window, cx));
    assert_eq!(toast.target, Some(Target::Session("s1".into())));
    clicks.unbounded_send(toast.target).unwrap();
    app.settle();
    assert_eq!(app.state().layout.active_tab, Some(0));
    assert_eq!(unseen(&mut app), None);
    app.chat(
        0,
        Update::PermissionAnswered {
            id: "p".into(),
            option: "yes".into(),
        },
    );
    assert!(!app.shows("need-you-1"));

    // A muted project only marks the session.
    app.click("tab-1");
    app.update(|this, _, cx| this.toggle_muted(&Owner::Project(project.clone()), cx));
    app.chat(0, Update::TurnEnded(TurnEnd::Done));
    assert!(app.toasts().is_empty());
    assert!(app.shows("unseen-s1"));
    app.click("session-s1");
    assert!(app.shows("done-s1"));

    // And a kind that is turned off says nothing.
    app.update(|this, _, cx| this.toggle_muted(&Owner::Project(project), cx));
    app.click("settings");
    app.click("notify-failed");
    assert!(!app.saved().settings.notify_failed);
    app.chat(1, Update::PromptSent("more".into()));
    app.chat(1, Update::TurnEnded(TurnEnd::Failed("x".into())));
    assert!(app.toasts().is_empty());
    assert_eq!(
        app.update(|this, _, cx| this.count(SessionState::Failed, cx)),
        1
    );
}

fn git(folder: &Path, arguments: &[&str]) {
    let output = Process::new("git")
        .arg("-C")
        .arg(folder)
        .args(arguments)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
}

fn repository(folder: &Path) {
    git(folder, &["init", "--quiet"]);
    git(folder, &["config", "user.name", "Test"]);
    git(folder, &["config", "user.email", "test@example.com"]);
    git(folder, &["config", "commit.gpgsign", "false"]);
    fs::write(folder.join("a.txt"), "1\n").unwrap();
    git(folder, &["add", "."]);
    git(folder, &["commit", "--quiet", "-m", "first"]);
}

#[gpui::test]
fn the_git_panel_stages_commits_and_discards(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let path = app.folder.path().join("repo");
    fs::create_dir(&path).unwrap();
    repository(&path);
    app.add_project("repo");
    app.wait_for("the status", |app| app.shows("Changes-0"));

    // A change on disk shows without a refresh.
    fs::write(path.join("a.txt"), "2\n").unwrap();
    app.wait_for("the change", |app| app.shows("Changes-1"));
    app.click("change-working-0");
    app.wait_for("the diff", |app| app.shows("diff"));

    app.click("move-working-0");
    app.wait_for("staging", |app| {
        app.shows("Staged-1") && app.shows("Changes-0")
    });
    app.click("commit-message");
    app.keys(secondary!("enter"));
    assert!(app.shows("Staged-1"), "a message is needed");
    app.cx.simulate_input("second");
    app.keys(secondary!("enter"));
    app.wait_for("the commit", |app| app.shows("Staged-0"));
    git(&path, &["rev-parse", "HEAD~1"]);

    // Git's own message shows, and nothing is lost.
    let hook = path.join(".git/hooks/pre-commit");
    fs::create_dir_all(hook.parent().unwrap()).unwrap();
    fs::write(&hook, "#!/bin/sh\necho no >&2\nexit 1\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        fs::set_permissions(&hook, fs::Permissions::from_mode(0o755)).unwrap();
        fs::write(path.join("a.txt"), "3\n").unwrap();
        app.wait_for("the change", |app| app.shows("Changes-1"));
        app.click("stage-all");
        app.wait_for("staging", |app| app.shows("Staged-1"));
        app.click("commit-message");
        app.cx.simulate_input("third");
        app.click("commit");
        app.wait_for("git's error", |app| {
            app.shows("notice") && app.shows("Staged-1")
        });
        app.click("unstage-all");
        app.wait_for("unstaging", |app| app.shows("Changes-1"));
        app.click("discard-0");
        assert_eq!(
            fs::read_to_string(path.join("a.txt")).unwrap(),
            "3\n",
            "it asks first"
        );
        app.keys("enter");
        app.wait_for("discarding", |app| app.shows("Changes-0"));
        assert_eq!(fs::read_to_string(path.join("a.txt")).unwrap(), "2\n");
    }
}

#[gpui::test]
fn the_git_panel_shows_the_state_of_each_folder(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    app.wait_for("no repository", |app| app.shows("not-a-repository"));
    assert!(!app.shows("git-folders"), "one folder needs no list");

    let (lib, docs) = (
        app.folder.path().join("lib"),
        app.folder.path().join("docs"),
    );
    for folder in [&lib, &docs] {
        fs::create_dir(folder).unwrap();
        repository(folder);
    }
    fs::write(docs.join("b.txt"), "new\n").unwrap();
    let owner = Owner::Project(project.clone());
    let folders = vec![lib.clone(), docs.clone()];
    app.update(|this, window, cx| this.add_folders(&owner, folders, window, cx));
    app.wait_for("each state", |app| {
        app.shows("git-count-lib-0") && app.shows("git-count-docs-1")
    });
    assert!(app.shows("git-folder-app"));
    assert!(app.shows("Changes-0"), "the first repository shows");

    // Another folder's changes are followed, shown and staged there.
    fs::write(lib.join("a.txt"), "2\n").unwrap();
    app.wait_for("the change", |app| app.shows("git-count-lib-1"));
    app.click("git-folder-docs");
    assert!(app.shows("Changes-1"));
    app.click("change-working-0");
    app.wait_for("the diff", |app| app.shows("diff"));
    let tab = Tab::Diff {
        project: project.clone(),
        repository: Some(docs.clone()),
        path: "b.txt".into(),
        staged: false,
    };
    let layout = app.state().layout;
    assert_eq!((layout.tabs, layout.project), (vec![tab], Some(project)));
    app.click("move-working-0");
    app.wait_for("staging", |app| app.shows("Staged-1"));
    assert!(app.shows("git-count-lib-1") && app.shows("git-count-docs-1"));

    app.update(|this, window, cx| this.remove_folder(&owner, &docs, window, cx));
    assert!(!app.shows("git-folder-docs") && app.shows("git-folder-lib"));
}

#[gpui::test]
fn the_tree_marks_what_changed(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    fs::create_dir(project.join("src")).unwrap();
    fs::write(project.join("src/new.txt"), "new\n").unwrap();
    repository(&project);
    let docs = app.folder.path().join("docs");
    fs::create_dir(&docs).unwrap();
    repository(&docs);
    let owner = Owner::Project(project.clone());
    let added = vec![docs.clone()];
    app.update(|this, window, cx| this.add_folders(&owner, added, window, cx));
    app.click("right-Files");
    app.wait_for("the tree", |app| app.shows("tree-a.txt"));

    fs::write(project.join("a.txt"), "2\n").unwrap();
    app.wait_for("the change", |app| app.shows("tree-change-a.txt-M"));
    assert!(app.shows("tree-dot-app") && !app.shows("tree-dot-docs"));
    fs::write(project.join("src/other.txt"), "new\n").unwrap();
    app.wait_for("the folder's dot", |app| app.shows("tree-dot-src"));
    app.click("tree-src");
    app.wait_for("the new file", |app| app.shows("tree-change-other.txt-U"));

    fs::write(docs.join("b.txt"), "new\n").unwrap();
    app.wait_for("the other folder's dot", |app| app.shows("tree-dot-docs"));

    // Back as it was, nothing is marked.
    fs::write(project.join("a.txt"), "1\n").unwrap();
    app.wait_for("no change", |app| !app.shows("tree-change-a.txt-M"));
    assert!(app.shows("tree-a.txt"));
}

#[gpui::test]
fn files_and_folders_of_the_tree_drop_on_the_chat(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    fs::create_dir(project.join("src")).unwrap();
    fs::write(project.join("notes.md"), "").unwrap();
    app.click("new-session-app");
    app.click("right-Files");
    app.wait_for("the tree", |app| {
        app.shows("tree-src") && app.shows("tree-notes.md")
    });
    for name in ["tree-src", "tree-notes.md", "tree-app"] {
        let from = app.cx.debug_bounds(leak(name)).unwrap().center();
        let to = app.cx.debug_bounds("center").unwrap().center();
        let to = point(to.x - px(200.), to.y);
        let none = Modifiers::default();
        app.cx.simulate_mouse_down(from, MouseButton::Left, none);
        for at in [point(from.x - px(20.), from.y), to] {
            app.cx.simulate_mouse_move(at, MouseButton::Left, none);
            app.settle();
        }
        app.cx.simulate_mouse_up(to, MouseButton::Left, none);
        app.settle();
        app.settle();
    }
    let text = app.update(|this, _, cx| this.chats[0].view.read(cx).draft(cx));
    let mut folder = project.display().to_string();
    if cfg!(windows) {
        folder = folder.replace('\\', "/");
    }
    let expected = format!("@src @notes.md @{folder} ");
    assert_eq!(text, expected);
    // Dragging neither opens the file nor folds the folder.
    assert_eq!(app.state().layout.tabs.len(), 1);
}

#[gpui::test]
fn the_tree_follows_the_disk_and_reveals_files(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let path = app.folder.path().join("app");
    fs::create_dir_all(path.join("src/deep")).unwrap();
    fs::write(path.join(".gitignore"), "*.log\n").unwrap();
    fs::write(path.join("x.log"), "").unwrap();
    fs::write(path.join("src/deep/notes.py"), "print()").unwrap();
    app.add_project("app");
    app.click("right-Files");
    app.wait_for("the tree", |app| app.shows("tree-src"));
    assert!(!app.shows("tree-x.log") && !app.shows("tree-deep"));
    app.click("show-ignored");
    app.wait_for("ignored files", |app| app.shows("tree-x.log"));

    app.click("tree-src");
    app.wait_for("the folder", |app| app.shows("tree-deep"));
    fs::write(path.join("src/new.txt"), "").unwrap();
    app.wait_for("the new file", |app| app.shows("tree-new.txt"));
    fs::remove_file(path.join("src/new.txt")).unwrap();
    app.wait_for("the deletion", |app| !app.shows("tree-new.txt"));
    app.click("tree-src");
    assert!(!app.shows("tree-deep"));

    // Quick open, and then back to the tree.
    app.keys(secondary!("p"));
    app.cx.simulate_input("notpy");
    app.settle();
    assert!(app.shows("match-0") && !app.shows("match-1"));
    app.keys("enter");
    assert!(!app.shows("quick-open"));
    let file = Tab::File {
        project: path.clone(),
        path: path.join("src/deep/notes.py"),
    };
    assert_eq!(app.state().layout.tabs, [file]);
    app.click("right-Git");
    app.keys(secondary!("shift-e"));
    app.wait_for("the file in the tree", |app| app.shows("tree-notes.py"));
    assert_eq!(app.state().layout.right_tab, RightTab::Files);

    app.keys(secondary!("p"));
    app.keys("escape");
    assert!(!app.shows("quick-open"));
}

#[gpui::test]
fn the_command_palette_runs_an_action_where_the_focus_was(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    app.add_project("app");
    app.keys(secondary!("shift-p"));
    assert!(app.shows("command-palette"));
    app.keys("escape");
    assert!(!app.shows("command-palette"));
    app.keys(secondary!("shift-p"));
    app.keys(secondary!("shift-p"));
    assert!(!app.shows("command-palette"), "the shortcut closes it too");
    app.keys(secondary!("shift-p"));
    app.update(|this, window, cx| window.focus(&this.focus, cx));
    assert!(
        !app.shows("command-palette"),
        "and so does losing the focus"
    );

    // The best match comes first, with its shortcut, and Enter runs it.
    app.keys(secondary!("shift-p"));
    app.cx.simulate_input("left panel");
    app.settle();
    assert!(app.shows("command-workspace: toggle left panel"));
    assert!(app.shows(&format!("shortcut-{}", secondary!("b"))));
    let row = |app: &mut Fixture, name: &str| {
        let bounds = app
            .cx
            .debug_bounds(leak(&format!("command-workspace: {name}")));
        bounds.map(|bounds| bounds.top())
    };
    let left = row(&mut app, "toggle left panel").unwrap();
    let right = row(&mut app, "toggle right panel");
    assert!(right.is_none_or(|right| left < right), "it is first");
    app.keys("enter");
    assert!(!app.shows("command-palette"));
    assert!(!app.state().layout.left_visible);

    // Run lately, it comes first with nothing typed.
    let recent = app.update(|this, _, _| this.recent_actions.clone());
    assert_eq!(recent, ["workspace::ToggleLeftPanel"]);

    // One picker at a time.
    app.keys(secondary!("shift-p"));
    app.keys(secondary!("p"));
    assert!(app.shows("quick-open") && !app.shows("command-palette"));
    app.keys(secondary!("shift-p"));
    assert!(app.shows("command-palette") && !app.shows("quick-open"));
}

#[gpui::test]
fn ctrl_tab_switches_to_the_tab_used_before(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    for name in ["a.rs", "b.rs", "c.rs"] {
        let path = project.join(name);
        fs::write(&path, "").unwrap();
        let project = project.clone();
        app.update(|this, window, cx| this.open_file(project, path, window, cx));
    }
    app.settle();
    let active = |app: &mut Fixture| {
        let layout = app.state().layout;
        let tab = layout
            .active_tab
            .and_then(|index| layout.tabs.get(index).cloned());
        match tab {
            Some(Tab::File { path, .. }) => path.file_name().unwrap().to_string_lossy().into(),
            _ => String::new(),
        }
    };
    let release = |app: &mut Fixture| {
        app.cx.simulate_modifiers_change(Modifiers::none());
        app.settle();
    };

    // Held, each Tab goes one further back; letting go switches.
    app.keys("ctrl-tab");
    assert!(app.shows("tab-switcher") && app.shows("switch-tab-a.rs"));
    app.keys("ctrl-tab");
    release(&mut app);
    assert!(!app.shows("tab-switcher"));
    assert_eq!(active(&mut app), "a.rs");

    // Once and let go: back and forth between the last two.
    app.keys("ctrl-tab");
    release(&mut app);
    assert_eq!(active(&mut app), "c.rs");
    app.keys("ctrl-shift-tab");
    release(&mut app);
    assert_eq!(active(&mut app), "b.rs", "back goes to the oldest");

    // Escape keeps the tab.
    app.keys("ctrl-tab");
    app.keys("ctrl-escape");
    release(&mut app);
    assert!(!app.shows("tab-switcher"));
    assert_eq!(active(&mut app), "b.rs");
}

#[gpui::test]
fn files_are_edited_saved_and_kept_from_conflicts(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    let path = project.join("a.rs");
    fs::write(&path, "fn a() {}\r\n").unwrap();
    let open = |app: &mut Fixture, path: &Path| {
        let (project, path) = (project.clone(), path.to_owned());
        app.update(|this, window, cx| this.open_file(project, path, window, cx));
    };
    open(&mut app, &path);
    app.wait_for("the editor", |app| app.shows("editor"));
    assert!(!app.shows("unsaved-0"));

    // Another program's change shows in a clean file.
    fs::write(&path, "fn b() {}\r\n").unwrap();
    let text = |app: &mut Fixture| {
        app.update(|this, _, cx| this.files.values().next().unwrap().view.read(cx).text(cx))
    };
    app.wait_for("the reload", |app| {
        text(app).as_deref() == Some("fn b() {}\r\n")
    });
    assert!(!app.shows("unsaved-0"));

    // The file has the focus since it opened.
    app.keys(secondary!("home"));
    app.cx.simulate_input("// ");
    app.settle();
    assert!(app.shows("unsaved-0"));
    app.keys(secondary!("s"));
    app.wait_for("the save", |app| !app.shows("unsaved-0"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "// fn b() {}\r\n");

    // With unsaved changes, it asks. Saving does not replace the other version.
    app.cx.simulate_input("mine ");
    app.settle();
    fs::write(&path, "theirs\n").unwrap();
    app.wait_for("the conflict", |app| app.shows("conflict"));
    app.keys(secondary!("s"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs\n");
    app.click("keep-mine");
    assert!(!app.shows("conflict") && app.shows("unsaved-0"));
    app.keys(secondary!("s"));
    app.wait_for("the save", |app| !app.shows("unsaved-0"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "// mine fn b() {}\r\n");

    app.cx.simulate_input("x");
    app.settle();
    fs::write(&path, "theirs again\n").unwrap();
    app.wait_for("the conflict", |app| app.shows("conflict"));
    app.click("reload");
    assert!(!app.shows("unsaved-0"));
    assert_eq!(text(&mut app).as_deref(), Some("theirs again\n"));

    // Closing asks to save.
    app.cx.simulate_input("y");
    app.settle();
    app.keys(secondary!("w"));
    assert!(app.shows("tab-0"));
    app.click("save-file");
    app.wait_for("closing", |app| !app.shows("tab-0"));
    assert!(fs::read_to_string(&path).unwrap().contains('y'));

    let binary = project.join("a.bin");
    fs::write(&binary, "a\0").unwrap();
    open(&mut app, &binary);
    app.wait_for("the notice", |app| app.shows("file-notice"));
}

#[gpui::test]
fn subagents_are_listed_created_and_deleted(cx: &mut TestAppContext) {
    let folder = folder();
    let user = folder.path().join("home/.claude/agents");
    fs::create_dir_all(&user).unwrap();
    let mut app = Fixture::with(folder, FakeClaude::default(), |_, _| {}, cx);
    let project = app.add_project("app");
    // The project's subagents are among its settings.
    app.click("settings");
    app.click("settings-Project");
    assert!(app.shows("project-agents"));
    app.click("new-agent-Project");
    app.fill("Name", "reviewer");
    app.fill("Description", "After edits");
    app.keys("enter");
    app.wait_for("the subagent", |app| app.shows("agent-Project-reviewer"));
    let file = project.join(".claude/agents/reviewer.md");
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .starts_with("---\nname: reviewer\n")
    );

    app.click("new-agent-Project");
    app.fill("Name", "reviewer");
    app.fill("Description", "Again");
    app.keys("enter");
    assert!(app.shows("agent-form"), "the name is taken");
    app.keys("escape");

    // One from outside, and a broken one opens as a file.
    fs::write(project.join(".claude/agents/broken.md"), "no").unwrap();
    app.wait_for("the new file", |app| app.shows("agent-Project-broken"));
    app.click("agent-Project-broken");
    assert!(
        matches!(&app.state().layout.tabs[..], [Tab::File { path, .. }] if path.ends_with("broken.md"))
    );

    fs::write(
        user.join("mine.md"),
        "---\nname: mine\ndescription: d\n---\n",
    )
    .unwrap();
    // The user's are a page of their own.
    app.click("settings");
    app.click("settings-Subagents");
    assert!(app.shows("user-agents") && !app.shows("agent-Project-broken"));
    app.wait_for("the user's subagent", |app| app.shows("agent-User-mine"));
}

/// The last chat that was started: its id, state and text.
fn last_chat(app: &mut Fixture) -> (String, SessionState, String) {
    app.update(|this, _, cx| {
        let chat = this.chats.last().expect("a chat");
        let session = chat.session.read(cx);
        assert!(Workspace::is_running(chat, cx), "{:?}", session.phase());
        let text = session
            .chat()
            .last_agent_text()
            .unwrap_or_default()
            .to_owned();
        (chat.id.clone(), session.chat().state(), text)
    })
}

/// Types `message` and waits for the turn to end. Returns the session's id.
fn real_turn(app: &mut Fixture, message: &str, mut watch: impl FnMut(&mut Fixture)) -> String {
    app.update(|this, window, cx| this.focus_active_tab(window, cx));
    app.cx.simulate_input(message);
    app.keys("enter");
    let mut working = false;
    app.wait_up_to(Duration::from_secs(180), "the end of the turn", |app| {
        watch(app);
        let (_, state, _) = last_chat(app);
        assert_ne!(state, SessionState::Failed);
        working |= state == SessionState::Working;
        working && state == SessionState::Done
    });
    last_chat(app).0
}

#[gpui::test]
#[ignore = "runs real Claude turns"]
fn works_with_real_claude(cx: &mut TestAppContext) {
    let real = || FakeClaude {
        real: true,
        ..Default::default()
    };
    let root = folder();
    let project = root.path().join("app");
    let bot_folder = root.path().join("bot");
    let settings = r#"{"model":"haiku","permissions":{"allow":["Write","Edit","Read","Agent"]}}"#;
    for folder in [&project, &bot_folder] {
        fs::create_dir_all(folder.join(".claude")).unwrap();
        fs::write(folder.join(".claude/settings.json"), settings).unwrap();
    }
    repository(&project);
    let state_path = root.path().join("state/state.json");
    let mut state = AppState::default();
    let draft = domain::bot::BotDraft {
        name: "Fruit".into(),
        folder: bot_folder,
        role_prompt: "End every answer with the word BANANA.".into(),
        model: Some("haiku".into()),
        avatar: None,
    };
    state.save_bot(None, draft).unwrap();
    state.save(&state_path).unwrap();

    let mut app = Fixture::with(root, real(), |_, _| {}, cx);
    app.add_project("app");
    app.click("new-session-app");
    let limit = Duration::from_secs(60);
    app.wait_up_to(limit, "opening", |app| app.opened_all());

    // Claude edits a file that is open with unsaved changes.
    let file = project.join("a.txt");
    app.update(|this, window, cx| this.open_file(project.clone(), file.clone(), window, cx));
    app.wait_for("the editor", |app| app.shows("editor"));
    app.cx.simulate_input("mine");
    app.click("tab-0");
    let mut seen = (None, None);
    let session = real_turn(
        &mut app,
        "Use the Write tool to replace the content of a.txt with the word changed. \
         Write no more than one word as your answer.",
        |app| {
            let written = fs::read_to_string(&file).unwrap() != "1\n";
            if written && seen.0.is_none() {
                seen.0 = Some(Instant::now());
            }
            if app.shows("Changes-1") && seen.1.is_none() {
                seen.1 = Some(Instant::now());
            }
        },
    );
    // The adapter can have none before the first turn.
    app.wait_up_to(limit, "the limits", |app| app.shows("usage-five_hour"));
    app.wait_for("the change in Git", |app| app.shows("Changes-1"));
    let delay = seen.1.unwrap_or_else(Instant::now) - seen.0.expect("the file was written");
    eprintln!("the Git panel showed the edit after {delay:?}");
    assert!(delay < Duration::from_secs(2));
    app.click("tab-1");
    app.wait_for("the conflict", |app| app.shows("conflict"));
    app.click("reload");

    // A subagent shows as running, and then as done.
    app.click("tab-0");
    let mut counted = false;
    real_turn(
        &mut app,
        "Use the Agent tool once, in the foreground, with subagent_type general-purpose, to read \
         a.txt with the Read tool and report its content. Then answer with one word.",
        |app| counted |= app.shows("subagents-1"),
    );
    assert!(counted && !app.shows("subagents-1"));
    let shown = app.update(|this, _, cx| {
        let chat = this.chats[0].session.read(cx).chat();
        let agent = chat.entries().iter().find_map(|entry| match entry {
            domain::chat::Entry::Tool(tool) if tool.subagent.is_some() => Some(tool),
            _ => None,
        });
        let agent = agent.expect("a subagent");
        let children = chat
            .children(&agent.id)
            .map(|tool| tool.title.clone())
            .collect::<Vec<_>>();
        (agent.subagent.clone(), agent.status, children)
    });
    eprintln!("{shown:?}");
    assert!(shown.1 == domain::chat::ToolStatus::Done && !shown.2.is_empty());

    // The bot has its role, which is not a message.
    app.click("left-Bots");
    app.click("bot-Fruit");
    real_turn(&mut app, "Say hello.", |_| {});
    assert!(
        last_chat(&mut app).2.contains("BANANA"),
        "{:?}",
        last_chat(&mut app)
    );
    let messages = app.update(|this, _, cx| {
        let chat = this.chats.last().unwrap().session.read(cx).chat();
        chat.entries()
            .iter()
            .filter(|it| matches!(it, domain::chat::Entry::User(_)))
            .count()
    });
    assert_eq!(messages, 1);

    // After a restart, the session is listed with its title, and opens with its history.
    app.click("tab-0");
    let Fixture {
        folder: root,
        workspace,
        cx,
        ..
    } = app;
    let state = AppState::load(&state_path).unwrap();
    workspace.update(cx, |this, _| this.chats.clear());
    drop(workspace);
    let mut layout = state.clone();
    layout.layout.retain_all_tabs(|_| false);
    layout.save(&state_path).unwrap();
    let mut app = Fixture::with(root, real(), |_, _| {}, &mut cx.cx);
    let row = format!("session-{session}");
    app.click("left-Projects");
    app.wait_up_to(limit, "the past session", |app| app.shows(&row));
    let owner = Owner::Project(project);
    let title = app.update(|this, _, cx| this.session_title(&owner, &session, cx));
    eprintln!("title: {title}");
    app.click(&row);
    app.wait_up_to(limit, "the history", |app| app.shows("entry-0"));
    app.wait_up_to(limit, "opening", |app| app.opened_all());
    let entries = app.update(|this, _, cx| this.chats[0].session.read(cx).chat().entries().len());
    assert!(entries > 4, "{entries}");
    assert!(app.toasts().is_empty());
    // It goes on from there.
    real_turn(
        &mut app,
        "Which word did you write to a.txt? Answer with that word only.",
        |_| {},
    );
    assert!(last_chat(&mut app).2.to_lowercase().contains("changed"));
}

#[gpui::test]
fn a_working_session_outlives_its_tab(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    app.add_project("app");
    app.click("new-session-app");
    app.start(0, "s1", "hi");
    app.click("close-tab-0");
    assert!(app.state().layout.tabs.is_empty());
    assert!(app.shows("session-s1") && app.shows("working-s1"));
    app.chat(0, Update::TurnEnded(TurnEnd::Done));
    app.click("session-s1");
    assert_eq!(app.opened(), 1, "the same session");
    assert!(app.shows("entry-0"));
}

#[gpui::test]
fn a_click_in_the_tree_opens_the_file_and_search_leaves_it_alone(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let path = app.folder.path().join("app");
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("main.rs"), "fn one() {}\nfn two() {}\n").unwrap();
    fs::write(path.join("data.zzz"), "plain\n").unwrap();
    app.add_project("app");
    app.click("right-Files");
    for (index, name) in ["main.rs", "data.zzz"].into_iter().enumerate() {
        let row = format!("tree-{name}");
        app.wait_for("the tree", |app| app.shows(&row));
        app.click(&row);
        app.click(&row);
        app.wait_for("the editor", |app| app.shows("editor"));
        assert_eq!(app.state().layout.tabs.len(), index + 1);
    }
    app.click("tab-0");
    app.keys(secondary!("f"));
    app.cx.simulate_input("two");
    app.settle();
    app.keys("enter");
    app.keys("escape");
    // The query went to the search box, and the file has the focus again.
    assert!(!app.shows("unsaved-0"));
    app.cx.simulate_input("// ");
    app.settle();
    let text = app.update(|this, _, cx| this.active_file().unwrap().read(cx).text(cx));
    assert_eq!(text.as_deref(), Some("// fn one() {}\nfn two() {}\n"));

    app.keys(secondary!("w"));
    app.keys("escape");
    assert!(app.shows("unsaved-0"), "cancelling keeps the file open");
    app.keys(secondary!("w"));
    app.click("discard-file");
    assert_eq!(app.state().layout.tabs.len(), 1);
    assert!(
        fs::read_to_string(path.join("main.rs"))
            .unwrap()
            .contains("two")
    );
}

#[gpui::test]
fn deletes_a_subagent_and_an_untracked_file(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let path = app.folder.path().join("repo");
    fs::create_dir_all(path.join(".claude/agents")).unwrap();
    let agent = path.join(".claude/agents/mine.md");
    fs::write(&agent, "---\nname: mine\ndescription: d\n---\n").unwrap();
    repository(&path);
    fs::write(path.join("new.txt"), "n\n").unwrap();
    app.add_project("repo");
    app.wait_for("the change", |app| app.shows("Changes-1"));
    app.click("discard-0");
    app.keys("enter");
    app.wait_for("discarding", |app| app.shows("Changes-0"));
    assert!(!path.join("new.txt").exists());

    app.click("settings");
    app.click("settings-Project");
    app.wait_for("the subagent", |app| app.shows("agent-Project-mine"));
    app.click("delete-agent-Project-mine");
    assert!(agent.exists(), "it asks first");
    app.keys("enter");
    app.wait_for("the deletion", |app| !app.shows("agent-Project-mine"));
    assert!(!agent.exists());
}

fn past(id: &str, title: &str) -> PastSession {
    PastSession {
        id: id.into(),
        title: Some(title.into()),
        updated_at: Some("2026-12-01T10:00:00Z".parse().unwrap()),
    }
}

impl Fixture<'_> {
    /// Opens the menu of a session and picks the item at `position`.
    fn session_menu(&mut self, id: &str, position: usize) {
        self.click(&format!("session-menu-{id}"));
        self.pick_item(position);
    }

    /// Picks an item of the open menu.
    fn pick_item(&mut self, position: usize) {
        // The item below the pointer would be selected.
        let away = point(px(WIDTH / 2.), px(700.));
        self.cx
            .simulate_mouse_move(away, None, Modifiers::default());
        self.settle();
        for _ in 0..=position {
            self.keys("down");
        }
        self.keys("enter");
    }

    fn title(&mut self, owner: &Owner, id: &str) -> String {
        self.update(|this, _, cx| this.session_title(owner, id, cx))
    }

    fn refuse(&self) {
        *self.claude.refusal.borrow_mut() = Some(Failure {
            command: "adapter".into(),
            message: "disk full".into(),
            stderr: String::new(),
        });
    }
}

const RENAME: usize = 0;
const FORK: usize = 1;
const DELETE: usize = 2;
const ARCHIVE: usize = 3;

#[gpui::test]
fn renames_past_and_open_sessions(cx: &mut TestAppContext) {
    let claude = FakeClaude {
        past: vec![past("p1", "Old")],
        ..Default::default()
    };
    let mut app = Fixture::with(folder(), claude, |_, _| {}, cx);
    let owner = Owner::Project(app.add_project("app"));

    app.session_menu("p1", RENAME);
    app.fill("Title", " ");
    app.keys("enter");
    assert!(app.shows("rename-form"), "a title is needed");
    app.fill("Title", "Newer");
    app.keys("enter");
    assert!(!app.shows("rename-form"));
    assert_eq!(app.title(&owner, "p1"), "Newer");
    let managed = app.claude.managed.take();
    assert_eq!(managed, [("p1".into(), Some("Newer".into()))]);

    app.refuse();
    app.session_menu("p1", RENAME);
    app.fill("Title", "Never");
    app.keys("enter");
    assert_eq!(app.title(&owner, "p1"), "Newer");
    // The problem shows as a toast, not in the status bar.
    let notice = app.cx.debug_bounds("notice").unwrap();
    let bar = app.cx.debug_bounds("status-bar").unwrap();
    assert!(notice.bottom() < bar.top());

    // An open session renames itself, and keeps its title once closed.
    app.click("session-p1");
    app.send(
        0,
        Event::Opened {
            session_id: "p1".into(),
        },
    );
    app.session_menu("p1", RENAME);
    app.fill("Title", "Open");
    app.keys("enter");
    assert_eq!(app.command(0), Some(Command::Rename("Open".into())));
    app.send(0, Event::Title("Open".into()));
    assert_eq!(app.title(&owner, "p1"), "Open");
    app.click("close-tab-0");
    assert_eq!(app.title(&owner, "p1"), "Open");
    assert!(app.claude.managed.borrow().is_empty());
}

#[gpui::test]
fn a_new_session_stays_listed_after_its_tab_closes(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    app.add_project("app");
    app.click("new-session-app");
    app.start(0, "s1", "hi");
    app.chat(0, Update::TurnEnded(TurnEnd::Done));
    app.click("close-tab-0");
    assert!(app.shows("session-s1"));
}

#[gpui::test]
fn deletes_sessions_after_asking(cx: &mut TestAppContext) {
    let claude = FakeClaude {
        past: vec![past("p1", "One")],
        ..Default::default()
    };
    let mut app = Fixture::with(folder(), claude, |_, _| {}, cx);
    app.add_project("app");
    app.session_menu("p1", DELETE);
    assert!(app.claude.managed.borrow().is_empty(), "it asks first");
    app.refuse();
    app.keys("enter");
    assert!(app.shows("session-p1") && app.shows("notice"));

    // A running session stops, and its tab closes.
    app.click("new-session-app");
    app.start(0, "s1", "hi");
    // The keys skip the fork, which is disabled.
    app.session_menu("s1", DELETE - 1);
    app.keys("enter");
    assert_eq!(app.claude.managed.take(), [("s1".into(), None)]);
    assert!(!app.shows("session-s1") && app.state().layout.tabs.is_empty());
    assert!(app.claude.opened.borrow()[0].events.is_closed());

    app.session_menu("p1", DELETE);
    app.keys("enter");
    assert!(!app.shows("session-p1"));
}

#[gpui::test]
fn archives_and_unarchives_project_sessions(cx: &mut TestAppContext) {
    let claude = FakeClaude {
        past: vec![past("p1", "One"), past("p2", "Two")],
        ..Default::default()
    };
    let mut app = Fixture::with(folder(), claude, |_, _| {}, cx);
    app.add_project("app");
    app.click("session-p1");
    assert_eq!(app.state().layout.tabs.len(), 1);

    // Archiving hides the chat, closes its tab and is stored.
    app.session_menu("p1", ARCHIVE);
    assert!(!app.shows("session-p1") && app.shows("session-p2"));
    assert!(app.state().layout.tabs.is_empty());
    assert_eq!(app.saved().projects[0].archived, ["p1"]);
    assert!(app.claude.managed.borrow().is_empty(), "the history stays");

    app.click("archived-app");
    assert!(app.shows("session-p1"));
    app.session_menu("p1", ARCHIVE);
    assert!(app.saved().projects[0].archived.is_empty());
    assert!(app.shows("session-p1") && !app.shows("archived-app"));
}

#[gpui::test]
fn forks_a_session_into_a_tab_of_its_own(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    app.add_project("app");
    app.click("new-session-app");
    app.start(0, "s1", "hi");
    app.session_menu("s1", FORK);
    assert_eq!(app.opened(), 1, "a working session cannot be forked");
    app.keys("escape");
    app.chat(0, Update::TurnEnded(TurnEnd::Done));

    app.session_menu("s1", FORK);
    let start = app.claude.opened.borrow()[1].start.clone();
    let (session_id, role) = ("s1".into(), None);
    assert_eq!(start, Start::Fork { session_id, role });
    // Its chat arrives, and it is stored without another message.
    app.chat(1, Update::UserChunk("hi".into()));
    app.send(
        1,
        Event::Opened {
            session_id: "f1".into(),
        },
    );
    assert!(app.shows("session-f1") && app.shows("session-s1") && app.shows("entry-0"));
    let tabs = app.saved().layout.tabs;
    assert!(matches!(&tabs[1], Tab::Chat { session_id, .. } if session_id == "f1"));
    assert!(app.toasts().is_empty());
}

#[gpui::test]
fn accounts_are_added_in_the_settings_and_chosen_per_bot(cx: &mut TestAppContext) {
    let with_bot = |state: &mut AppState, folder: &Path| {
        let draft = domain::bot::BotDraft {
            name: "Notes".into(),
            folder: folder.into(),
            role_prompt: "Role".into(),
            ..Default::default()
        };
        state.save_bot(None, draft).unwrap();
    };
    let with_skill = |state: &mut AppState, folder: &Path| {
        let skill = folder.join("home/.claude/skills/mine");
        fs::create_dir_all(&skill).unwrap();
        fs::write(skill.join("SKILL.md"), "mine").unwrap();
        fs::write(folder.join("home/.claude/.credentials.json"), "personal").unwrap();
        with_bot(state, folder);
    };
    let mut app = Fixture::with(folder(), FakeClaude::default(), with_skill, cx);
    // A folder that another app made, such as Orca.
    let orca = app.folder.path().join("orca/home");
    fs::create_dir_all(&orca).unwrap();
    fs::write(orca.join(".credentials.json"), "work").unwrap();
    app.click("settings");
    app.click("settings-Accounts");
    app.click("add-account");
    assert!(app.shows("account-error"), "it needs a name");
    // Work gets a folder of the app's; Home is the other app's.
    for (name, folder) in [("Work", ""), ("Home", orca.to_str().unwrap())] {
        app.fill("Name", name);
        app.fill("Folder", folder);
        app.click("add-account");
    }
    assert!(app.shows("account-Work") && app.shows("account-Home"));
    let work = app.folder.path().join("state/accounts/account-1");
    assert_eq!(app.saved().settings.accounts[0].folder, work);
    // Only the login differs: the skills are those of ~/.claude.
    for folder in [&work, &orca] {
        let skill = fs::read_to_string(folder.join("skills/mine/SKILL.md")).unwrap();
        assert_eq!(skill, "mine");
    }
    assert!(
        !work.join(".credentials.json").exists(),
        "it logs in on its own"
    );
    assert_eq!(
        fs::read_to_string(orca.join(".credentials.json")).unwrap(),
        "work"
    );
    app.click("default-account-Work");
    let settings = app.saved().settings;
    assert_eq!(settings.accounts.len(), 2);
    assert_eq!(settings.default_account.as_deref(), Some("account-1"));

    // Sessions use the default account; removing it takes them back to
    // Claude Code's own.
    app.click("left-Bots");
    app.click("bot-menu-Notes");
    app.pick_item(0);
    let opened = app.claude.opened.borrow();
    assert_eq!(opened[0].launch.account, Some(work.clone()));
    drop(opened);
    app.click("settings");
    app.click("settings-Accounts");
    app.click("remove-account-1");
    let saved = app.saved();
    assert_eq!(saved.settings.default_account, None);
    assert!(saved.account().is_none());
}

#[gpui::test]
fn the_other_folders_of_a_project_go_to_its_new_sessions(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    let docs = app.folder.path().join("docs");
    fs::create_dir_all(&docs).unwrap();
    let owner = Owner::Project(project.clone());
    app.update(|this, window, cx| {
        this.add_folders(&owner, vec![docs.clone(), project.clone()], window, cx)
    });
    let expected = std::slice::from_ref(&docs);
    assert_eq!(app.saved().projects[0].folders, expected, "not its own");

    app.click("new-session-app");
    assert_eq!(app.claude.opened.borrow()[0].launch.folders, expected);
    let folders = app.update(|this, _, cx| this.chats[0].session.read(cx).folders().to_vec());
    assert_eq!(folders, expected, "for the files after @");

    // Files shows it below the project's own files; both fold.
    fs::write(docs.join("guide.md"), "").unwrap();
    fs::write(project.join("main.rs"), "").unwrap();
    app.click("right-Files");
    app.click("tree-docs");
    app.wait_for("guide.md", |app| app.shows("tree-guide.md"));
    app.wait_for("main.rs", |app| app.shows("tree-main.rs"));
    app.click("tree-app");
    assert!(!app.shows("tree-main.rs") && app.shows("tree-guide.md"));
    assert!(!app.shows("bot-folder"), "only for bots");

    app.update(|this, window, cx| this.remove_folder(&owner, &docs, window, cx));
    assert!(app.saved().projects[0].folders.is_empty());
    assert!(!app.shows("tree-docs") && !app.shows("tree-guide.md"));
}

#[gpui::test]
fn manages_the_home_chat_of_a_bot(cx: &mut TestAppContext) {
    let with_bot = |state: &mut AppState, folder: &Path| {
        let draft = domain::bot::BotDraft {
            name: "Notes".into(),
            folder: folder.into(),
            role_prompt: "Role".into(),
            ..Default::default()
        };
        let id = state.save_bot(None, draft).unwrap();
        state.bot_mut(&id).unwrap().add_session("b1".into());
    };
    let claude = FakeClaude {
        past: vec![past("b1", "Chat")],
        ..Default::default()
    };
    let mut app = Fixture::with(folder(), claude, with_bot, cx);
    app.click("left-Bots");
    assert!(app.shows("home-b1"), "the home chat has its own row");
    app.session_menu("b1", FORK);
    let start = app.claude.opened.borrow()[0].start.clone();
    let (session_id, role) = ("b1".into(), Some("Role".into()));
    assert_eq!(start, Start::Fork { session_id, role });
    app.send(
        0,
        Event::Opened {
            session_id: "b2".into(),
        },
    );
    let bot = app.saved().bots[0].clone();
    assert_eq!(bot.primary_session.as_deref(), Some("b1"));
    assert_eq!(bot.older_sessions, ["b2"]);

    app.session_menu("b1", DELETE);
    app.keys("enter");
    assert_eq!(app.saved().bots[0].primary_session, None);
    app.click("bot-Notes");
    let start = app.claude.opened.borrow()[1].start.clone();
    assert!(matches!(start, Start::New { .. }), "{start:?}");

    app.click("right-Files");
    assert!(app.shows("bot-folder"), "its own folder is marked");
}

#[gpui::test]
fn a_chat_moves_to_its_new_account_without_starting_again(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let home = folder.path().join("cfg/home");
    let mut app = Fixture::with(
        folder,
        FakeClaude::default(),
        |state, root| {
            fs::create_dir_all(root.join("app")).unwrap();
            state.add_project(&root.join("app"));
            (state
                .settings
                .save_account(None, "Home", root.join("cfg/home")))
            .unwrap();
        },
        cx,
    );
    app.click("new-session-app");
    app.start(0, "s1", "hi");
    // A running turn ends before the chat moves to the new default.
    app.click("accounts");
    app.click("account-choice-account-1");
    assert_eq!(app.opened(), 1);

    app.chat(0, Update::TurnEnded(TurnEnd::Done));
    assert_eq!(app.opened(), 2);
    let opened = app.claude.opened.borrow();
    assert_eq!(opened[1].launch.account, Some(home));
    let (session_id, role) = ("s1".into(), None);
    assert_eq!(opened[1].start, Start::Reconnect { session_id, role });
    drop(opened);
    app.send(
        1,
        Event::Opened {
            session_id: "s1".into(),
        },
    );
    app.cx.simulate_input("again");
    app.keys("enter");
    assert_eq!(app.command(1), Some(Command::Prompt("again".into())));
}

#[gpui::test]
fn reconnects_with_the_chat_in_place(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    app.add_project("app");
    app.click("new-session-app");
    app.start(0, "s1", "hi");
    app.chat(0, Update::AgentChunk("hello".into()));
    let failure = Failure {
        command: "adapter".into(),
        message: "died".into(),
        stderr: String::new(),
    };
    app.send(0, Event::Failed(failure.clone()));
    let entries = |app: &mut Fixture| {
        app.update(|this, _, cx| this.chats[0].session.read(cx).chat().entries().len())
    };
    let before = entries(&mut app);

    app.click("retry");
    let start = app.claude.opened.borrow()[1].start.clone();
    let (session_id, role) = ("s1".into(), None);
    assert_eq!(start, Start::Reconnect { session_id, role });
    app.send(
        1,
        Event::Opened {
            session_id: "s1".into(),
        },
    );
    assert!(!app.shows("problem"));
    assert_eq!(entries(&mut app), before);
    app.cx.simulate_input("again");
    app.keys("enter");
    assert_eq!(app.command(1), Some(Command::Prompt("again".into())));

    // If the session is gone, the chat stays with the reason.
    app.send(1, Event::Failed(failure));
    assert!(app.shows("problem") && app.shows("entry-0"));
}

impl<'a> Fixture<'a> {
    /// A project that uses a small model, with real Claude Code.
    fn real(root: tempfile::TempDir, cx: &'a mut TestAppContext) -> Self {
        let claude = FakeClaude {
            real: true,
            ..Default::default()
        };
        let project = root.path().join("app");
        fs::create_dir_all(project.join(".claude")).unwrap();
        fs::write(
            project.join(".claude/settings.json"),
            r#"{"model":"haiku"}"#,
        )
        .unwrap();
        let mut app = Self::with(root, claude, |_, _| {}, cx);
        app.add_project("app");
        app
    }

    /// Ends the app as a restart does. The next one starts without tabs.
    fn quit(self) -> (tempfile::TempDir, &'a mut VisualTestContext) {
        let Self {
            folder,
            workspace,
            cx,
            ..
        } = self;
        workspace.update(cx, |this, _| this.chats.clear());
        drop(workspace);
        let path = folder.path().join("state/state.json");
        let mut state = AppState::load(&path).unwrap();
        state.layout.retain_all_tabs(|_| false);
        state.save(&path).unwrap();
        (folder, cx)
    }

    fn wait_open(&mut self) {
        self.wait_up_to(MINUTE, "opening", |app| app.opened_all());
    }

    /// No session is still starting.
    fn opened_all(&mut self) -> bool {
        self.update(|this, _, cx| {
            let opening = |chat: &OpenChat| *chat.session.read(cx).phase() == Phase::Opening;
            !this.chats.iter().any(opening)
        })
    }

    fn entries(&mut self) -> usize {
        self.update(|this, _, cx| {
            let chat = this.chats.last().expect("a chat");
            chat.session.read(cx).chat().entries().len()
        })
    }
}

const MINUTE: Duration = Duration::from_secs(60);

#[gpui::test]
#[ignore = "runs real Claude turns, and needs ImageMagick"]
fn real_claude_sees_images(cx: &mut TestAppContext) {
    let mut app = Fixture::real(folder(), cx);
    app.click("new-session-app");
    app.wait_open();
    let image = |name: &str, arguments: &[&str]| {
        let path = app.folder.path().join(name);
        let made = Process::new("magick").args(arguments).arg(&path).status();
        assert!(made.unwrap().success());
        path
    };
    let red = image("red.png", &["-size", "200x200", "xc:red"]);
    // Noise does not compress.
    let noise = [
        "-size",
        "1270x1270",
        "xc:#807f81",
        "+noise",
        "Random",
        "-type",
        "TrueColor",
        "-depth",
        "8",
    ];
    let large = image("large.png", &noise);
    let size = fs::metadata(&large).unwrap().len();
    eprintln!("the large image has {size} bytes");
    assert!((4_500_000..5 * 1024 * 1024).contains(&size));

    for (path, question, expected) in [
        (red, "Which color is this? Answer with one word.", "red"),
        (large, "Is this a photo of a cat? Answer yes or no.", "no"),
    ] {
        app.update(|this, window, cx| {
            let view = this.chats[0].view.clone();
            view.update(cx, |view, cx| view.attach(vec![path], window, cx));
        });
        app.wait_for("the image", |app| app.shows("image-0"));
        real_turn(&mut app, question, |_| {});
        let answer = last_chat(&mut app).2.to_lowercase();
        assert!(answer.contains(expected), "{answer}");
    }
    let context = app.update(|this, _, cx| this.chats[0].session.read(cx).context());
    eprintln!("{context:?}");
    assert!(context.is_some());
}

#[gpui::test]
#[ignore = "runs real Claude turns"]
fn real_claude_asks_a_question(cx: &mut TestAppContext) {
    let mut app = Fixture::real(folder(), cx);
    app.click("new-session-app");
    app.wait_open();
    let mut answered = false;
    real_turn(
        &mut app,
        "Use the AskUserQuestion tool to ask me which color I prefer, with the options Red and \
         Blue. Then answer with only the color that I chose.",
        |app| {
            if !answered && app.shows("pick-question_0-Blue") {
                let (_, state, _) = last_chat(app);
                assert_eq!(state, SessionState::NeedsYou);
                app.click("pick-question_0-Blue");
                app.click("send-form-1");
                answered = true;
            }
        },
    );
    assert!(answered);
    let answer = last_chat(&mut app).2;
    assert!(answer.to_lowercase().contains("blue"), "{answer}");
}

#[gpui::test]
#[ignore = "runs real Claude turns"]
fn real_sessions_are_managed(cx: &mut TestAppContext) {
    let mut app = Fixture::real(folder(), cx);
    let owner = Owner::Project(app.folder.path().join("app"));
    app.click("new-session-app");
    app.wait_open();
    let original = real_turn(&mut app, "Remember the word zebra. Answer only ok.", |_| {});
    let word = "Which word did I ask you to remember? Answer with that word only.";
    let remembers = |app: &mut Fixture| {
        let answer = last_chat(app).2.to_lowercase();
        assert!(answer.contains("zebra"), "{answer}");
    };

    // Only this session runs an adapter.
    let children = Process::new("pgrep")
        .args(["-P", &std::process::id().to_string()])
        .output();
    let children = String::from_utf8(children.unwrap().stdout).unwrap();
    let adapters: Vec<_> = children
        .lines()
        .filter(|pid| {
            let command = fs::read_to_string(format!("/proc/{pid}/cmdline"));
            command.is_ok_and(|command| command.contains("claude-agent-acp"))
        })
        .collect();
    assert_eq!(adapters.len(), 1, "{children}");
    assert!(
        Process::new("kill")
            .arg(adapters[0])
            .status()
            .unwrap()
            .success()
    );
    app.wait_for("the failure", |app| app.shows("problem"));
    let before = app.entries();
    app.click("retry");
    app.wait_open();
    assert_eq!(app.entries(), before, "nothing is loaded again");
    real_turn(&mut app, word, |_| {});
    remembers(&mut app);

    // Rename it once it does not run any more.
    app.click("close-tab-0");
    let idle = format!("busy-{original}");
    app.session_menu(&original, RENAME);
    app.fill("Title", "Animals");
    app.keys("enter");
    app.wait_up_to(MINUTE, "renaming", |app| !app.shows(&idle));
    let (root, cx) = app.quit();
    let mut app = Fixture::real(root, &mut cx.cx);
    let row = format!("session-{original}");
    app.wait_up_to(MINUTE, "the list", |app| app.shows(&row));
    assert_eq!(app.title(&owner, &original), "Animals");

    // The fork knows the past, and the original does not know the fork.
    app.session_menu(&original, FORK);
    app.wait_up_to(MINUTE, "the fork", |app| app.shows("entry-0"));
    app.wait_open();
    let copied = app.entries();
    let fork = real_turn(&mut app, word, |_| {});
    assert_ne!(fork, original);
    remembers(&mut app);
    app.click(&row);
    app.wait_up_to(MINUTE, "the original", |app| app.shows("entry-0"));
    app.wait_open();
    assert_eq!(app.entries(), copied);

    // Deleting it while it is open removes its history, and only that.
    app.session_menu(&original, DELETE);
    app.keys("enter");
    app.wait_up_to(MINUTE, "the deletion", |app| !app.shows(&row));
    assert!(!app.shows("notice"));
    let (root, cx) = app.quit();
    let mut app = Fixture::real(root, &mut cx.cx);
    let fork = format!("session-{fork}");
    app.wait_up_to(MINUTE, "the list", |app| app.shows(&fork));
    assert!(!app.shows(&row));
}

#[gpui::test]
fn each_section_shows_what_it_had_open(cx: &mut TestAppContext) {
    let with_bot = |state: &mut AppState, folder: &Path| {
        let draft = domain::bot::BotDraft {
            name: "Notes".into(),
            folder: folder.into(),
            ..Default::default()
        };
        state.save_bot(None, draft).unwrap();
    };
    let mut app = Fixture::with(folder(), FakeClaude::default(), with_bot, cx);
    let project = app.add_project("app");
    app.click("new-session-app");
    app.start(0, "s1", "project");
    app.click("new-session-app");
    app.start(1, "s2", "project");
    let shown = |app: &mut Fixture| {
        let layout = app.state().layout;
        (layout.tabs.len(), layout.active_tab)
    };
    let folder = |app: &mut Fixture| app.update(|this, _, _| this.active_folder());

    // Nothing is open in Bots yet, and the project's sessions go on.
    app.click("left-Bots");
    assert_eq!((shown(&mut app), folder(&mut app)), ((0, None), None));
    assert_eq!(app.update(|this, _, _| this.chats.len()), 2);

    app.click("bot-Notes");
    app.start(2, "b1", "bot");
    let bot_folder = app.folder.path().to_owned();
    app.click("left-Projects");
    assert_eq!(shown(&mut app), (2, Some(1)));
    assert_eq!(folder(&mut app), Some(project));
    app.click("tab-0");
    app.click("left-Bots");
    assert_eq!(shown(&mut app), (1, Some(0)));
    assert_eq!(folder(&mut app), Some(bot_folder.clone()));

    // The bot stays selected without its tab.
    app.chat(2, Update::TurnEnded(TurnEnd::Done));
    app.click("close-tab-0");
    app.click("left-Projects");
    assert_eq!(shown(&mut app), (2, Some(0)));
    app.click("left-Bots");
    assert_eq!(
        (shown(&mut app), folder(&mut app)),
        ((0, None), Some(bot_folder))
    );

    // A chat of the other section brings it along, and the state is saved.
    app.toasts();
    app.chat(0, ask_permission());
    let target = app.toasts().remove(0).target.unwrap();
    app.update(|this, window, cx| this.open_target(target, window, cx));
    assert!(app.shows("add-project"));
    assert_eq!(shown(&mut app), (2, Some(0)));
    assert_eq!(app.saved().layout, app.state().layout);
}

#[gpui::test]
fn the_appearance_changes_at_once_and_is_kept(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    app.click("settings");
    app.click("settings-Appearance");
    app.click("theme-Light");
    let mode = |app: &mut Fixture| app.cx.update(|_, cx| Theme::global(cx).mode);
    assert!(!mode(&mut app).is_dark(), "it applies at once");
    assert_eq!(app.saved().settings.appearance.theme, ThemeChoice::Light);

    // The size of the code: the list, then the size two below the current.
    app.click("mono-font-size");
    app.keys("up");
    app.keys("up");
    app.keys("enter");
    assert_eq!(app.saved().settings.appearance.mono_font_size, 11.);
    let size = app.cx.update(|_, cx| Theme::global(cx).mono_font_size);
    assert_eq!(size, px(11.));

    app.click("theme-Dark");
    assert!(mode(&mut app).is_dark());

    // A theme for the dark: the list, then the first after the default.
    app.click("dark-theme");
    app.keys("down");
    app.keys("enter");
    let saved = app.saved().settings.appearance.dark_theme;
    assert_eq!(saved.as_deref(), Some("Adventure"));
    let name = app
        .cx
        .update(|_, cx| Theme::global(cx).theme_name().clone());
    assert_eq!(name, "Adventure");
}

#[gpui::test]
fn the_settings_take_the_place_of_the_tabs(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    fs::write(project.join("a.txt"), "text").unwrap();
    app.click("new-session-app");
    app.start(0, "s1", "hi");
    app.click("settings");
    assert!(app.shows("settings-view") && app.shows("notify-done"));
    assert!(!app.shows("tab-0") && !app.shows("add-project"));
    app.click("notify-done");
    assert!(!app.saved().settings.notify_done, "it applies at once");

    app.click("settings-Claude Code");
    app.fill("Adapter", "/no/such/adapter");
    let path = app.saved().settings.adapter_path;
    assert_eq!(path.as_deref(), Some(Path::new("/no/such/adapter")));
    assert!(app.shows("adapter-missing"));
    app.fill("Adapter", "claude-agent-acp");
    assert!(!app.shows("adapter-missing"));

    // The hidden chat is not watched, and its tab cannot be closed by mistake.
    app.keys(secondary!("w"));
    app.chat(0, ask_permission());
    assert_eq!(app.toasts().len(), 1);
    assert!(app.shows("left-Projects-needs-you"));
    app.click("left-Projects");
    assert!(app.shows("tab-0") && !app.shows("settings-view"));

    // The page is still there, and nothing of a project shows next to it.
    let right = app.width("right-panel");
    assert!(right.is_some());
    app.click("settings");
    assert!(app.shows("field-Adapter"));
    assert!(!app.shows("right-panel") && !app.shows("toggle-right"));
    app.keys(secondary!("alt-b"));

    // A file opens in the section from before, with the panel as it was.
    app.keys(secondary!("p"));
    app.cx.simulate_input("a.txt");
    app.settle();
    app.keys("enter");
    assert!(app.shows("tab-1") && app.shows("add-project"));
    assert_eq!(app.width("right-panel"), right);
}

#[gpui::test]
fn opens_a_terminal_in_the_project_and_types_into_it(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    app.click("new-session-app");
    app.keys("ctrl-`");
    let (folder, id) = match app.state().layout.tabs.last().cloned() {
        Some(Tab::Terminal { folder, id }) => (folder, id),
        tab => panic!("{tab:?}"),
    };
    assert_eq!(folder, project);
    let terminal = app.update(|this, _, _| this.terminals[&id].view.clone());
    let screen = |app: &mut Fixture| terminal.read_with(app.cx, |terminal, _| terminal.screen());

    // Tab goes to the shell, which completes the command; the focus stays.
    app.cx.simulate_input("ech");
    app.keys("tab");
    app.cx.simulate_input(" hi");
    app.keys("enter");
    app.wait_up_to(Duration::from_secs(30), "the output", |app| {
        screen(app).iter().any(|line| line == "hi")
    });
    let focused = app.update(|this, window, cx| {
        let terminal = &this.terminals[&id].view;
        gpui::Focusable::focus_handle(terminal.read(cx), cx).is_focused(window)
    });
    assert!(focused);

    // A double click selects a word, and Ctrl+C copies it instead of
    // interrupting the shell.
    let line = screen(&mut app)
        .iter()
        .position(|line| line == "hi")
        .unwrap();
    let position = terminal.read_with(app.cx, |terminal, _| terminal.position(line, 0));
    for click_count in [1, 2] {
        app.cx.simulate_event(gpui::MouseDownEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::default(),
            click_count,
            first_mouse: false,
        });
        app.cx.simulate_event(gpui::MouseUpEvent {
            button: MouseButton::Left,
            position,
            modifiers: Modifiers::default(),
            click_count,
        });
    }
    app.settle();
    app.keys("ctrl-c");
    let copied = app.cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("hi"));

    // Ctrl+W deletes a word in the shell; the tab closes with its button, and
    // dropping the terminal ends the shell.
    app.keys("ctrl-w");
    assert_eq!(app.state().layout.tabs.len(), 2);
    let weak = terminal.downgrade();
    drop(terminal);
    app.click("close-tab-1");
    assert!(
        app.state()
            .layout
            .tabs
            .iter()
            .all(|tab| !matches!(tab, Tab::Terminal { .. }))
    );
    assert!(weak.upgrade().is_none());

    // When the shell ends, the tab stays and says so.
    app.keys("ctrl-`");
    app.cx.simulate_input("exit");
    app.keys("enter");
    app.wait_up_to(Duration::from_secs(30), "the end of the shell", |app| {
        app.shows("terminal-ended")
    });

    // A terminal does not come back after a restart.
    app.keys("ctrl-`");
    let mut saved = app.saved().layout;
    saved.drop_lost_tabs(|_| true);
    assert!(
        saved
            .tabs
            .iter()
            .all(|tab| !matches!(tab, Tab::Terminal { .. }))
    );
}

#[gpui::test]
fn the_terminal_settings_save_the_shell(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    app.click("settings");
    app.click("settings-Terminal");
    assert!(app.shows("terminal-shell") && app.shows("terminal-font-size"));
    app.fill("Shell", "pwsh -NoLogo");
    let shell = app.saved().settings.terminal.shell;
    assert_eq!(shell.as_deref(), Some("pwsh -NoLogo"));
}

#[gpui::test]
fn no_terminal_opens_without_a_project(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    app.keys("ctrl-`");
    assert!(app.state().layout.tabs.is_empty());
}

#[gpui::test]
fn files_save_on_their_own_in_the_chosen_auto_save_mode(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    let path = project.join("a.rs");
    fs::write(&path, "a\n").unwrap();
    let choose = |app: &mut Fixture, mode: &str| {
        app.click("settings");
        app.click("settings-Editor");
        app.click(&format!("auto-save-{mode}"));
        let (project, path) = (project.clone(), path.clone());
        app.update(|this, window, cx| this.open_file(project, path, window, cx));
        app.wait_for("the editor", |app| app.shows("editor"));
        app.update(|this, window, cx| this.focus_active_tab(window, cx));
        app.cx.simulate_input("x");
        app.settle();
        assert!(app.shows("unsaved-0"), "{mode}");
    };
    let saved = || fs::read_to_string(&path).unwrap();

    // Off: nothing saves on its own.
    choose(&mut app, "Off");
    app.cx.executor().advance_clock(Duration::from_secs(5));
    app.settle();
    assert_eq!(saved(), "a\n");
    assert_eq!(app.saved().settings.auto_save, AutoSave::Off);

    choose(&mut app, "After delay");
    assert_eq!(app.saved().settings.auto_save, AutoSave::AfterDelay);
    app.wait_for("the save after a delay", |app| !app.shows("unsaved-0"));
    assert_eq!(saved(), "xxa\n");

    choose(&mut app, "On focus change");
    app.cx.executor().advance_clock(Duration::from_secs(5));
    app.settle();
    assert!(app.shows("unsaved-0"));
    app.update(|this, window, cx| window.focus(&this.focus.clone(), cx));
    app.wait_for("the save on blur", |app| !app.shows("unsaved-0"));
    assert_eq!(saved(), "xxxa\n");

    choose(&mut app, "On window change");
    app.update(|this, window, cx| window.focus(&this.focus.clone(), cx));
    app.settle();
    assert!(app.shows("unsaved-0"));
    app.cx.deactivate_window();
    app.wait_for("the save on leaving the window", |app| {
        !app.shows("unsaved-0")
    });
    assert_eq!(saved(), "xxxxa\n");
}

#[gpui::test]
fn the_menu_of_the_tree_removes_only_added_folders(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    let docs = app.folder.path().join("docs");
    fs::create_dir(&docs).unwrap();
    app.click("right-Files");
    app.wait_for("the tree", |app| app.shows("tree-app"));
    assert!(!app.shows("other-folder"), "not the project's own");
    let owner = Owner::Project(project);
    let added = vec![docs.clone()];
    app.update(|this, window, cx| this.add_folders(&owner, added, window, cx));
    assert!(app.shows("other-folder"));

    // The third item: a menu of two wraps to its first, which opens a terminal.
    let mut pick_third = |name: &str| {
        let center = app.cx.debug_bounds(leak(name)).unwrap().center();
        let none = Modifiers::default();
        app.cx.simulate_mouse_down(center, MouseButton::Right, none);
        app.cx.simulate_mouse_up(center, MouseButton::Right, none);
        app.settle();
        for _ in 0..3 {
            app.keys("down");
        }
        app.keys("enter");
        app.saved().projects[0].folders.clone()
    };
    assert_eq!(pick_third("tree-app"), std::slice::from_ref(&docs));
    assert!(pick_third("tree-docs").is_empty());
    let tabs = app.state().layout.tabs;
    assert!(matches!(tabs[..], [Tab::Terminal { .. }]), "{tabs:?}");
    assert!(!app.shows("tree-docs") && !app.shows("other-folder"));
    assert!(docs.is_dir(), "it stays on disk");
}

#[gpui::test]
fn a_folder_in_the_tree_opens_in_a_terminal(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let path = app.folder.path().join("app");
    fs::create_dir_all(path.join("src")).unwrap();
    let project = app.add_project("app");
    app.click("right-Files");
    app.wait_for("the tree", |app| app.shows("tree-src"));
    let center = app.cx.debug_bounds("tree-src").unwrap().center();
    app.cx
        .simulate_mouse_down(center, MouseButton::Right, Modifiers::default());
    app.cx
        .simulate_mouse_up(center, MouseButton::Right, Modifiers::default());
    app.settle();
    // The first item, for a folder.
    app.keys("down");
    app.keys("enter");
    let id = match app.state().layout.tabs.last().cloned() {
        Some(Tab::Terminal { folder, id }) => {
            assert_eq!(folder, project, "the tab goes with the project");
            id
        }
        tab => panic!("{tab:?}"),
    };
    let terminal = app.update(|this, _, _| this.terminals[&id].view.clone());
    let label = terminal.read_with(app.cx, |terminal, _| terminal.label());
    assert!(label.ends_with("src"), "{label}");
}

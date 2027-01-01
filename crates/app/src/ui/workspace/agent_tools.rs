//! Carries out what Claude asks of the app; see [`domain::app_tool`].

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use board::core::{
    file::{self, Drawing},
    scene::Scene,
};
use domain::{
    app_tool::{AppCall, AppResult, Key, MAX_WAIT, Wait},
    chat::{Entry, SessionState},
    state::{LeftTab, Owner, Space, Tab},
    terminal::{Access, TerminalState},
};
use gpui::{
    AnyElement, App, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, Task, Window, div,
};
use gpui_component::menu::{ContextMenuExt as _, PopupMenuItem};
use serde_json::{Value, json};

use super::{OpenChat, Workspace};
use crate::{
    adapters::notifier::{Target, Toast},
    session::{Phase, Session},
    sketch::{self, Sketch},
    ui::board_tab::{BoardTab, is_board},
};

/// How often a call that waits looks again.
const LOOK: Duration = Duration::from_millis(100);

/// How long a new shell gets to show its prompt before a command is typed.
const SHELL_START: Duration = Duration::from_secs(5);

/// How long the adapter gets to take a message or a title.
const ACCEPT: Duration = Duration::from_secs(5);

/// How long a chat gets to open. With what follows, a call stays below
/// [`MAX_WAIT`].
const OPEN: Duration = Duration::from_secs(40);

/// How many chats that Claude opened can work at once.
const MAX_WORKING: usize = 5;

/// How much of one message Claude reads, in characters.
const MESSAGE_CHARS: usize = 20_000;

/// The error is a reason for Claude.
type Outcome = Result<AppResult, String>;

/// The chat whose Claude calls.
struct Caller {
    id: String,
    owner: Owner,
    session: Entity<Session>,
}

impl Caller {
    fn space(&self) -> Space {
        self.owner.space()
    }
}

fn state_name(state: SessionState) -> &'static str {
    match state {
        SessionState::Idle => "idle",
        SessionState::Working => "working",
        SessionState::NeedsYou => "needs_you",
        SessionState::Done => "done",
        SessionState::Failed => "failed",
    }
}

/// `path` without links and `..`, whose last parts may not exist yet.
fn resolve(path: &Path) -> Option<PathBuf> {
    if let Ok(path) = path.canonicalize() {
        return Some(path);
    }
    // A link that leads nowhere could be made to lead anywhere.
    if path.is_symlink() {
        return None;
    }
    Some(resolve(path.parent()?)?.join(path.file_name()?))
}

impl Workspace {
    /// Carries out a call of `session`, and answers it once it is done.
    pub(super) fn app_call(
        &mut self,
        session: &Entity<Session>,
        id: String,
        call: AppCall,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(chat) = self.chats.iter().find(|chat| chat.session == *session) else {
            return;
        };
        let caller = Caller {
            id: chat.id.clone(),
            owner: chat.owner.clone(),
            session: session.clone(),
        };
        let done = self.carry_out(&caller, call, window, cx);
        let session = session.downgrade();
        cx.spawn(async move |_, cx| {
            let result = done.await.unwrap_or_else(AppResult::failed);
            // The chat is gone if this fails.
            let _ = session.update(cx, |session, _| session.answer_app(id, result));
        })
        .detach();
        cx.notify();
    }

    fn carry_out(
        &mut self,
        caller: &Caller,
        call: AppCall,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Outcome> {
        let done = match call {
            AppCall::GetAppContext {} => Ok(AppResult::json(&self.app_context(caller, cx))),
            AppCall::NotifyUser { message } => self.notify_user(caller, &message, window, cx),
            AppCall::RenameChat { title } => return self.rename_own_chat(caller, title, cx),
            AppCall::ListTerminals {} => Ok(AppResult::json(&self.list_terminals(caller, cx))),
            AppCall::ReadTerminal {
                terminal,
                lines,
                wait_seconds,
            } => return self.read_terminal(caller, terminal, lines.0, wait_seconds.0, cx),
            AppCall::RunInTerminal {
                command,
                terminal,
                folder,
                wait_seconds,
            } => {
                return self.run_in_terminal(
                    caller,
                    command,
                    terminal,
                    folder,
                    wait_seconds,
                    window,
                    cx,
                );
            }
            AppCall::WriteTerminal {
                terminal,
                text,
                keys,
            } => self.write_terminal(caller, terminal, &text, &keys, cx),
            AppCall::CloseTerminal { terminal } => {
                self.close_terminal(caller, terminal, window, cx)
            }
            AppCall::ListChats {} => Ok(AppResult::json(&self.list_chats(caller, cx))),
            AppCall::ReadChat {
                chat,
                messages,
                wait_seconds,
            } => return self.read_chat(caller, chat, messages, wait_seconds.0, window, cx),
            AppCall::OpenChat {
                message,
                project,
                bot,
            } => {
                let owner = self.owner_for(caller, project, bot);
                match owner
                    .and_then(|owner| self.open_agent_chat(caller, owner, &message, window, cx))
                {
                    Ok(done) => return done,
                    Err(reason) => Err(reason),
                }
            }
            AppCall::SendToChat { chat, message } => {
                return self.send_to_chat(caller, chat, message, window, cx);
            }
            AppCall::StopChat { chat } => self.stop_chat(caller, &chat, cx),
            AppCall::ReadBoard { path } => return self.read_board(caller, &path, cx),
            AppCall::DrawOnBoard {
                path,
                elements,
                remove,
                mermaid,
            } => {
                let draw = |scene: &Scene| Sketch::new(scene, elements, remove, mermaid.as_deref());
                self.draw_on_board(caller, &path, draw, window, cx)
            }
        };
        Task::ready(done)
    }

    /// Looks with `look` until it has an outcome. It must have one when told
    /// that the time is over.
    fn wait_for(
        &self,
        limit: Duration,
        cx: &Context<Self>,
        mut look: impl FnMut(&mut Self, bool, &mut Context<Self>) -> Option<Outcome> + 'static,
    ) -> Task<Outcome> {
        cx.spawn(async move |this, cx| {
            let start = cx.background_executor().now();
            loop {
                let over = cx.background_executor().now() - start >= limit;
                match this.update(cx, |this, cx| look(this, over, cx)) {
                    Ok(None) => {}
                    Ok(Some(outcome)) => return outcome,
                    Err(_) => return Err("The app is closing".into()),
                }
                cx.background_executor().timer(LOOK).await;
            }
        })
    }

    // The app itself

    fn app_context(&self, caller: &Caller, cx: &App) -> Value {
        let projects = self.state.projects.iter().map(|project| {
            json!({ "name": project.name(), "folder": project.path, "other_folders": project.folders })
        });
        let bots = (self.state.bots.iter())
            .map(|bot| json!({ "id": bot.id, "name": bot.name, "folder": bot.folder }));
        let layout = &self.state.layout;
        let space = caller.space();
        let tabs = if layout.space().as_ref() == Some(&space) {
            &layout.tabs[..]
        } else {
            (layout.hidden.iter())
                .find(|hidden| hidden.space == space)
                .map_or(&[][..], |hidden| &hidden.tabs)
        };
        let tabs: Vec<_> = (tabs.iter())
            .filter_map(|tab| self.tab_for(caller, tab, cx))
            .collect();
        let active = if layout.left_tab == LeftTab::Settings {
            json!({ "kind": "settings" })
        } else {
            match self.active_tab() {
                Some(tab) => (self.tab_for(caller, tab, cx))
                    .unwrap_or_else(|| json!({ "kind": "private terminal" })),
                None => Value::Null,
            }
        };
        json!({
            "projects": projects.collect::<Vec<_>>(),
            "bots": bots.collect::<Vec<_>>(),
            "this_chat": self.describe_chat(&caller.owner, &caller.id, cx),
            "tabs": tabs,
            "active_tab": active,
        })
    }

    /// `None` for a terminal that the caller cannot use.
    fn tab_for(&self, caller: &Caller, tab: &Tab, cx: &App) -> Option<Value> {
        Some(match tab {
            Tab::Chat { owner, session_id } => {
                let mut chat = self.describe_chat(owner, session_id, cx);
                chat["kind"] = "chat".into();
                chat
            }
            Tab::File { path, .. } if is_board(path) => json!({ "kind": "board", "path": path }),
            Tab::File { path, .. } => json!({ "kind": "file", "path": path }),
            Tab::Diff {
                project,
                repository,
                path,
                staged,
            } => {
                let folder = repository.as_ref().unwrap_or(project);
                json!({ "kind": "diff", "path": folder.join(path), "staged": staged })
            }
            Tab::Terminal { id, .. } => {
                self.terminal_for(caller, *id).ok()?;
                json!({ "kind": "terminal", "terminal": id })
            }
        })
    }

    fn notify_user(&self, caller: &Caller, message: &str, window: &Window, cx: &App) -> Outcome {
        let message = message.trim();
        if message.is_empty() {
            return Err("The message is empty".into());
        }
        let hidden = if !self.state.settings.notify_claude {
            Some("the user turned these notifications off")
        } else if self.is_muted(&caller.owner) {
            Some("the user muted this project or bot")
        } else if self.is_watched(&caller.id, window) {
            Some("the user is looking at this chat")
        } else {
            None
        };
        if let Some(reason) = hidden {
            return Ok(AppResult::done(format!("Not shown: {reason}")));
        }
        let title = self.session_title(&caller.owner, &caller.id, cx);
        self.services.notifier.show(Toast {
            title: format!("{} · {title}", self.owner_name(&caller.owner)),
            body: message.to_owned(),
            target: Some(Target::Session(caller.id.clone())),
        });
        Ok(AppResult::done("Shown"))
    }

    fn rename_own_chat(
        &self,
        caller: &Caller,
        title: String,
        cx: &mut Context<Self>,
    ) -> Task<Outcome> {
        let title = title.trim().to_owned();
        let session = caller.session.clone();
        if title.is_empty() {
            return Task::ready(Err("The title is empty".into()));
        }
        if !session.read(cx).features().rename {
            return Task::ready(Err("Claude Code cannot rename chats here".into()));
        }
        session.read(cx).rename(title.clone());
        self.wait_for(ACCEPT, cx, move |_, over, cx| {
            if session.read(cx).title() == Some(&title) {
                Some(Ok(AppResult::done("Renamed")))
            } else {
                over.then(|| Err("The chat was not renamed".into()))
            }
        })
    }

    // Terminals

    fn terminal_for(&self, caller: &Caller, id: u64) -> Result<&super::OpenTerminal, String> {
        (self.terminals.get(&id))
            .filter(|terminal| terminal.access.is_open_to(&caller.space(), &caller.id))
            .ok_or_else(|| format!("There is no terminal {id} that this chat can use"))
    }

    fn list_terminals(&self, caller: &Caller, cx: &App) -> Value {
        let mut ids: Vec<_> = self.terminals.keys().copied().collect();
        ids.sort_unstable();
        let terminals = ids.into_iter().filter_map(|id| {
            let terminal = self.terminal_for(caller, id).ok()?;
            let view = terminal.view.read(cx);
            Some(json!({
                "terminal": id,
                "name": view.label().to_string(),
                "state": view.state(cx).name(),
                "opened_by_this_chat": terminal.access.opened_by.as_deref() == Some(&caller.id),
            }))
        });
        json!({ "terminals": terminals.collect::<Vec<_>>() })
    }

    fn describe_terminal(&self, id: u64, lines: usize, cx: &App) -> AppResult {
        let Some(terminal) = self.terminals.get(&id) else {
            return AppResult::failed("The terminal was closed");
        };
        let view = terminal.view.read(cx);
        let state = view.state(cx);
        let hint = match state {
            TerminalState::WaitingForPassword => {
                "\nOnly the user can type the password, in the terminal. They were told. \
                 Wait with read_terminal."
            }
            TerminalState::Running => "\nIt still runs. Go on waiting with read_terminal.",
            TerminalState::Idle | TerminalState::Ended => "",
        };
        AppResult::done(format!(
            "terminal: {id}\nstate: {}{hint}\n\n{}",
            state.name(),
            view.last_lines(lines)
        ))
    }

    /// Waits until the terminal no longer runs a command.
    fn read_terminal(
        &self,
        caller: &Caller,
        id: u64,
        lines: usize,
        wait: Duration,
        cx: &mut Context<Self>,
    ) -> Task<Outcome> {
        let (space, chat) = (caller.space(), caller.id.clone());
        self.wait_for(wait, cx, move |this, over, cx| {
            // The user can close it or take it back meanwhile.
            let terminal = (this.terminals.get(&id))
                .filter(|terminal| terminal.access.is_open_to(&space, &chat));
            let Some(terminal) = terminal else {
                let reason = format!("There is no terminal {id} that this chat can use");
                return Some(Err(reason));
            };
            let runs = terminal.view.read(cx).state(cx) == TerminalState::Running;
            (!runs || over).then(|| Ok(this.describe_terminal(id, lines, cx)))
        })
    }

    #[expect(clippy::too_many_arguments, reason = "they are those of the call")]
    fn run_in_terminal(
        &mut self,
        caller: &Caller,
        command: String,
        terminal: Option<u64>,
        folder: Option<PathBuf>,
        wait: Wait,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Outcome> {
        const LINES: usize = 100;
        let wait = wait.0.min(MAX_WAIT - SHELL_START);
        if command.trim().is_empty() {
            return Task::ready(Err("The command is empty".into()));
        }
        if let Some(id) = terminal {
            let ready = self.terminal_for(caller, id).and_then(|terminal| {
                match terminal.view.read(cx).state(cx) {
                    TerminalState::Ended => Err("The shell of this terminal ended".into()),
                    TerminalState::WaitingForPassword => Err(PASSWORD.into()),
                    // A shell that has just answered counts as running for a moment.
                    TerminalState::Running if terminal.view.read(cx).is_busy() => Err(
                        "The terminal is busy: wait with read_terminal, answer its program with \
                         write_terminal, or leave out the terminal to open another"
                            .to_owned(),
                    ),
                    TerminalState::Running | TerminalState::Idle => Ok(terminal.view.clone()),
                }
            });
            return match ready {
                Ok(view) => {
                    view.update(cx, |view, cx| view.run(&command, cx));
                    self.read_terminal(caller, id, LINES, wait, cx)
                }
                Err(reason) => Task::ready(Err(reason)),
            };
        }
        let id = match self.open_agent_terminal(caller, folder, window, cx) {
            Ok(id) => id,
            Err(reason) => return Task::ready(Err(reason)),
        };
        let prompt = self.wait_for(SHELL_START, cx, move |this, over, cx| {
            let Some(terminal) = this.terminals.get(&id) else {
                return Some(Err("The terminal was closed".into()));
            };
            match terminal.view.read(cx).state(cx) {
                TerminalState::Running if !over => None,
                TerminalState::Ended => Some(Err(terminal.view.read(cx).last_lines(LINES))),
                _ => {
                    let view = terminal.view.clone();
                    view.update(cx, |view, cx| view.run(&command, cx));
                    Some(Ok(AppResult::default()))
                }
            }
        });
        let caller = Caller {
            id: caller.id.clone(),
            owner: caller.owner.clone(),
            session: caller.session.clone(),
        };
        cx.spawn(async move |this, cx| {
            prompt.await?;
            let read = this.update(cx, |this, cx| {
                this.read_terminal(&caller, id, LINES, wait, cx)
            });
            match read {
                Ok(read) => read.await,
                Err(_) => Err("The app is closing".into()),
            }
        })
    }

    /// Opens a terminal for the caller, behind the tab that shows.
    fn open_agent_terminal(
        &mut self,
        caller: &Caller,
        folder: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<u64, String> {
        let main = self.folder(&caller.owner).ok_or("The project is gone")?;
        let cwd = match folder {
            Some(folder) => self.reach(caller, &folder)?,
            None => main.clone(),
        };
        if !cwd.is_dir() {
            return Err(format!("There is no folder {}", cwd.display()));
        }
        let access = Access {
            space: caller.space(),
            opened_by: Some(caller.id.clone()),
            shared: false,
        };
        let id = self.start_terminal(&cwd, access, window, cx);
        let tab = Tab::Terminal { folder: main, id };
        self.state.layout.open_behind(caller.space(), tab);
        self.save(cx);
        Ok(id)
    }

    /// `path` as Claude gave it, if it is in the folders of its project or bot.
    fn reach(&self, caller: &Caller, path: &Path) -> Result<PathBuf, String> {
        let main = self.folder(&caller.owner).ok_or("The project is gone")?;
        let folders = std::iter::once(&main).chain(self.state.folders(&caller.owner));
        let full = resolve(&main.join(path));
        let full = full.filter(|full| {
            let mut roots = folders.filter_map(|folder| folder.canonicalize().ok());
            roots.any(|root| full.starts_with(root))
        });
        full.ok_or_else(|| {
            format!(
                "{} is not in the folders of this project or bot",
                path.display()
            )
        })
    }

    fn write_terminal(
        &self,
        caller: &Caller,
        id: u64,
        text: &str,
        keys: &[Key],
        cx: &mut Context<Self>,
    ) -> Outcome {
        let view = self.terminal_for(caller, id)?.view.clone();
        match view.read(cx).state(cx) {
            TerminalState::WaitingForPassword => return Err(PASSWORD.into()),
            TerminalState::Ended => return Err("The shell of this terminal ended".into()),
            TerminalState::Idle | TerminalState::Running => {}
        }
        if text.is_empty() && keys.is_empty() {
            return Err("There is nothing to type".into());
        }
        view.update(cx, |view, cx| {
            view.type_text(text, cx);
            for key in keys {
                view.press(*key, cx);
            }
        });
        Ok(AppResult::done(
            "Typed. See what it did with read_terminal.",
        ))
    }

    fn close_terminal(
        &mut self,
        caller: &Caller,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Outcome {
        let terminal = self.terminal_for(caller, id)?;
        if terminal.access.opened_by.as_deref() != Some(&caller.id) {
            return Err(
                "This chat did not open the terminal, so only the user can close it".into(),
            );
        }
        let is_it = |tab: &Tab| matches!(tab, Tab::Terminal { id: open, .. } if *open == id);
        let active = self.active_tab().is_some_and(is_it);
        self.state.layout.retain_all_tabs(|tab| !is_it(tab));
        if active {
            self.tab_changed(window, cx);
        } else {
            // The focus stays where the user has it.
            self.terminals.remove(&id);
        }
        self.save(cx);
        Ok(AppResult::done("Closed"))
    }

    /// Calls the user when a terminal that Claude uses asks for a password.
    pub(super) fn terminal_changed(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.notify();
        let Some(terminal) = self.terminals.get(&id) else {
            return;
        };
        let shows =
            matches!(self.active_tab(), Some(Tab::Terminal { id: open, .. }) if *open == id);
        let owner = match &terminal.access.space {
            Space::Project(path) => Owner::Project(path.clone()),
            Space::Bot(id) => Owner::Bot(id.clone()),
            Space::Bots => return,
        };
        if !terminal.access.is_given()
            || !terminal.view.read(cx).asks_for_password()
            || !self.state.settings.notify_needs_you
            || self.is_muted(&owner)
            || (shows && window.is_window_active())
        {
            return;
        }
        self.services.notifier.show(Toast {
            title: self.owner_name(&owner).to_string(),
            body: format!("{} needs your password", terminal.view.read(cx).label()),
            target: Some(Target::Terminal(id)),
        });
    }

    /// Shows the terminal `id`, with the focus.
    pub(super) fn open_terminal_tab(
        &mut self,
        id: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(space) = self.terminals.get(&id).map(|it| it.access.space.clone()) else {
            return;
        };
        let is_it = |tab: &&Tab| matches!(tab, Tab::Terminal { id: open, .. } if *open == id);
        let Some(tab) = self.state.layout.all_tabs().find(is_it).cloned() else {
            return;
        };
        let section = match &space {
            Space::Project(_) => LeftTab::Projects,
            Space::Bot(_) | Space::Bots => LeftTab::Bots,
        };
        self.show_section(section, window, cx);
        self.state.layout.show_space(space);
        self.open_tab(tab, window, cx);
    }

    /// The label of a terminal's tab, with the menu to share it.
    pub(super) fn render_terminal_label(
        &self,
        id: u64,
        label: SharedString,
        cx: &Context<Self>,
    ) -> AnyElement {
        let given = (self.terminals.get(&id)).is_some_and(|it| it.access.is_given());
        let this = cx.weak_entity();
        div()
            .debug_selector(move || format!("terminal-label-{id}"))
            .child(label)
            .context_menu(move |menu, _, _| {
                let this = this.clone();
                let label = if given {
                    "Stop sharing with Claude"
                } else {
                    "Share with Claude"
                };
                menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                    // The window is closing if this fails.
                    let _ = this.update(cx, |this, cx| this.share_terminal(id, !given, cx));
                }))
            })
            .into_any_element()
    }

    pub(super) fn share_terminal(&mut self, id: u64, shared: bool, cx: &mut Context<Self>) {
        if let Some(terminal) = self.terminals.get_mut(&id) {
            terminal.access.share(shared);
            cx.notify();
        }
    }

    // Other chats

    fn describe_chat(&self, owner: &Owner, id: &str, cx: &App) -> Value {
        let open = self.chat_of(id, cx);
        let state = open.map_or(SessionState::Idle, |chat| {
            chat.session.read(cx).chat().state()
        });
        // Until its first message, a chat has no id that stays.
        let known = open.and_then(|chat| chat.session.read(cx).id());
        json!({
            "chat": known.unwrap_or(id),
            "title": self.session_title(owner, open.map_or(id, |chat| &chat.id), cx),
            "belongs_to": self.owner_name(owner).to_string(),
            "state": state_name(state),
        })
    }

    /// The open chat with this id, also before its first message.
    fn chat_of(&self, id: &str, cx: &App) -> Option<&OpenChat> {
        let mut chats = self.chats.iter();
        chats.find(|chat| chat.id == id || chat.session.read(cx).id() == Some(id))
    }

    fn list_chats(&self, caller: &Caller, cx: &App) -> Value {
        let mut chats = Vec::new();
        for owner in self.known_owners() {
            for row in self.session_rows(&owner, cx) {
                let archived =
                    matches!(&owner, Owner::Project(path) if self.is_archived(path, &row.id));
                if archived {
                    continue;
                }
                let mut chat = self.describe_chat(&owner, &row.id, cx);
                chat["last_activity"] = json!(row.last_activity);
                chat["is_this_chat"] = (row.id == caller.id).into();
                chats.push(chat);
            }
        }
        json!({ "chats": chats })
    }

    /// The session of another chat, which opens behind if it does not run.
    fn other_chat(
        &mut self,
        caller: &Caller,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Entity<Session>, String> {
        if id == caller.id || caller.session.read(cx).id() == Some(id) {
            return Err("That is this chat itself".into());
        }
        if let Some(chat) = self.chat_of(id, cx) {
            return Ok(chat.session.clone());
        }
        let owner = (self.known_owners().into_iter())
            .find(|owner| self.session_rows(owner, cx).iter().any(|row| row.id == id))
            .ok_or_else(|| format!("There is no chat {id}"))?;
        let tab = Tab::Chat {
            owner: owner.clone(),
            session_id: id.to_owned(),
        };
        self.state.layout.open_behind(owner.space(), tab);
        self.resume(owner, id.to_owned(), window, cx);
        self.save(cx);
        let chat = self.chat_of(id, cx).ok_or("The chat did not open")?;
        Ok(chat.session.clone())
    }

    fn read_chat(
        &mut self,
        caller: &Caller,
        id: String,
        messages: usize,
        wait: Duration,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Outcome> {
        let session = match self.other_chat(caller, &id, window, cx) {
            Ok(session) => session,
            Err(reason) => return Task::ready(Err(reason)),
        };
        // A chat that has just been opened first loads.
        let opening = *session.read(cx).phase() == Phase::Opening;
        let limit = if opening { OPEN } else { wait };
        self.wait_for(limit, cx, move |this, over, cx| {
            let chat = session.read(cx);
            let waits = match chat.phase() {
                Phase::Opening => true,
                Phase::Open => chat.chat().state() == SessionState::Working && !wait.is_zero(),
                Phase::LoginRequired | Phase::Failed(_) => false,
            };
            if waits && !over {
                return None;
            }
            if let Some(problem) = problem(chat) {
                return Some(Err(problem));
            }
            let said = chat.chat().entries().iter().filter_map(|entry| {
                let (from, message) = match entry {
                    Entry::User(message) => ("user", message),
                    Entry::Agent(message) => ("claude", message),
                    _ => return None,
                };
                let text = &message.text;
                let text = match text.char_indices().nth(MESSAGE_CHARS) {
                    Some((end, _)) => format!("{}… (cut)", &text[..end]),
                    None => text.clone(),
                };
                Some(json!({ "from": from, "text": text }))
            });
            let mut said: Vec<_> = said.collect();
            let said = said.split_off(said.len().saturating_sub(messages));
            let owner = &this.chat_of(&id, cx)?.owner;
            let mut answer = this.describe_chat(owner, &id, cx);
            answer["messages"] = said.into();
            Some(Ok(AppResult::json(&answer)))
        })
    }

    fn owner_for(
        &self,
        caller: &Caller,
        project: Option<PathBuf>,
        bot: Option<String>,
    ) -> Result<Owner, String> {
        let owner = match (project, bot) {
            (None, None) => return Ok(caller.owner.clone()),
            (Some(path), None) => Owner::Project(path),
            (None, Some(id)) => Owner::Bot(id),
            (Some(_), Some(_)) => return Err("Give a project or a bot, not both".into()),
        };
        if self.known_owners().contains(&owner) {
            Ok(owner)
        } else {
            Err("The app has no such project or bot. See them with get_app_context.".into())
        }
    }

    fn open_agent_chat(
        &mut self,
        caller: &Caller,
        owner: Owner,
        message: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Task<Outcome>, String> {
        let message = self.with_origin(caller, message, cx)?;
        let working = self.chats.iter().filter(|chat| {
            let session = chat.session.read(cx);
            chat.opened_by_agent && (session.is_running() || *session.phase() == Phase::Opening)
        });
        if working.count() >= MAX_WORKING {
            return Err(format!(
                "{MAX_WORKING} chats that Claude opened are working. Wait for one to end."
            ));
        }
        let session = self.start_session(&owner, cx)?;
        let tab = self.follow_new(owner.clone(), session.clone(), window, cx);
        if let Some(chat) = self.chats.iter_mut().find(|chat| chat.session == session) {
            chat.opened_by_agent = true;
        }
        self.state.layout.open_behind(owner.space(), tab);
        self.save(cx);
        session.update(cx, |session, cx| session.prompt(message, cx));
        Ok(self.wait_until_taken(session, OPEN, cx))
    }

    /// Waits until a chat works on the message it got.
    fn wait_until_taken(
        &self,
        session: Entity<Session>,
        limit: Duration,
        cx: &Context<Self>,
    ) -> Task<Outcome> {
        self.wait_for(limit, cx, move |_, over, cx| {
            let chat = session.read(cx);
            if let Some(problem) = problem(chat) {
                return Some(Err(problem));
            }
            // A short turn can be over by now.
            let taken = chat.chat().state() != SessionState::Idle;
            match chat.id() {
                Some(id) if taken || over => Some(Ok(AppResult::json(&json!({
                    "chat": id,
                    "state": state_name(chat.chat().state()),
                    "next": "Follow it with read_chat.",
                })))),
                None if over => Some(Err(
                    "The chat is still opening. Find it later with list_chats.".into(),
                )),
                _ => None,
            }
        })
    }

    /// `message` with a line that says which chat it comes from.
    fn with_origin(&self, caller: &Caller, message: &str, cx: &App) -> Result<String, String> {
        let message = message.trim();
        if message.is_empty() {
            return Err("The message is empty".into());
        }
        let title = self.session_title(&caller.owner, &caller.id, cx);
        Ok(format!("From the chat “{title}”:\n\n{message}"))
    }

    fn send_to_chat(
        &mut self,
        caller: &Caller,
        id: String,
        message: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<Outcome> {
        let sent = self.with_origin(caller, &message, cx).and_then(|message| {
            let session = self.other_chat(caller, &id, window, cx)?;
            match problem(session.read(cx)) {
                Some(problem) => Err(problem),
                None => Ok((session, message)),
            }
        });
        let (session, message) = match sent {
            Ok(sent) => sent,
            Err(reason) => return Task::ready(Err(reason)),
        };
        if *session.read(cx).phase() == Phase::Opening {
            // Its history comes first, and would end the turn.
            let opened = self.wait_for(OPEN, cx, {
                let session = session.clone();
                move |_, over, cx| match session.read(cx).phase() {
                    Phase::Opening if over => Some(Err("The chat did not open in time".into())),
                    Phase::Opening => None,
                    _ => Some(problem(session.read(cx)).map_or(Ok(AppResult::default()), Err)),
                }
            });
            return cx.spawn(async move |this, cx| {
                opened.await?;
                match this.update(cx, |this, cx| this.deliver(session, message, cx)) {
                    Ok(delivered) => delivered.await,
                    Err(_) => Err("The app is closing".into()),
                }
            });
        }
        self.deliver(session, message, cx)
    }

    fn deliver(
        &self,
        session: Entity<Session>,
        message: String,
        cx: &mut Context<Self>,
    ) -> Task<Outcome> {
        let waiting = session.read(cx).chat().waiting().len();
        session.update(cx, |session, cx| session.prompt(message, cx));
        if session.read(cx).chat().waiting().len() > waiting {
            let queued = "The chat is working, so the message waits in its queue";
            return Task::ready(Ok(AppResult::done(queued)));
        }
        // The chat may still be done with its last turn.
        let before = session.read(cx).chat().entries().len();
        self.wait_for(ACCEPT, cx, move |_, over, cx| {
            let chat = session.read(cx);
            if let Some(problem) = problem(chat) {
                return Some(Err(problem));
            }
            if chat.chat().entries().len() > before {
                return Some(Ok(AppResult::done(
                    "Sent. The chat works on it; follow it with read_chat.",
                )));
            }
            over.then(|| Err("The chat did not take the message".into()))
        })
    }

    fn stop_chat(&self, caller: &Caller, id: &str, cx: &App) -> Outcome {
        if id == caller.id {
            return Err("That is this chat itself".into());
        }
        let chat = self
            .chat_of(id, cx)
            .filter(|chat| chat.session.read(cx).is_running())
            .ok_or("There is no such chat at work")?;
        chat.session.read(cx).stop();
        Ok(AppResult::done("Stopping"))
    }

    // Boards

    /// The board at `path` as its tab names it, if the caller can use it.
    fn board_path(&self, caller: &Caller, path: &Path) -> Result<PathBuf, String> {
        let full = self.reach(caller, path)?;
        if !is_board(&full) {
            return Err("A board is a file that ends in .excalidraw".into());
        }
        let is_it = |open: &PathBuf| open.canonicalize().is_ok_and(|open| open == full);
        let open = self.state.layout.all_tabs().find_map(|tab| match tab {
            Tab::File { path, .. } if is_it(path) => Some(path.clone()),
            _ => None,
        });
        // Else as the file tree would name it.
        let named = || {
            let main = self.folder(&caller.owner)?;
            let inside = full.strip_prefix(main.canonicalize().ok()?).ok()?;
            Some(main.join(inside))
        };
        Ok(open.or_else(named).unwrap_or(full))
    }

    fn read_board(&self, caller: &Caller, path: &Path, cx: &Context<Self>) -> Task<Outcome> {
        let path = match self.board_path(caller, path) {
            Ok(path) => path,
            Err(reason) => return Task::ready(Err(reason)),
        };
        // An open board may have what its file does not have yet.
        let open = self.boards.get(&path);
        let open = open.and_then(|board| board.view.read(cx).drawing(cx));
        cx.background_spawn(async move {
            let drawing = match open {
                Some(drawing) => drawing,
                None => read_drawing(&path)?,
            };
            let mut result = AppResult::json(&sketch::describe(&drawing));
            result.picture = sketch::picture(&drawing)
                .transpose()
                .map_err(|error| format!("The board could not be drawn: {error}"))?;
            Ok(result)
        })
    }

    fn draw_on_board(
        &mut self,
        caller: &Caller,
        path: &Path,
        draw: impl FnOnce(&Scene) -> Result<Sketch, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Outcome {
        let path = self.board_path(caller, path)?;
        let text = self.files.get(&path);
        if text.is_some_and(|file| file.view.read(cx).is_unsaved()) {
            return Err("The user is editing this file as text".into());
        }
        let open = self.boards.get(&path).map(|board| board.view.clone());
        let is_open = open.is_some();
        let board = open.unwrap_or_else(|| cx.new(|cx| BoardTab::new(path.clone(), true, cx)));
        let sketch = match board.read(cx).drawing(cx) {
            Some(drawing) => draw(&drawing.scene)?,
            None => {
                let problem = board.read(cx).problem().unwrap_or_default();
                return Err(problem.to_string());
            }
        };
        let drawn = board.update(cx, |board, cx| board.draw(&sketch, cx));
        if !is_open {
            // A file that showed as text is a board from now on.
            self.files.remove(&path);
            self.add_board(path.clone(), board, window, cx);
        }
        let is_it = |tab: &Tab| matches!(tab, Tab::File { path: open, .. } if *open == path);
        if !self.state.layout.all_tabs().any(is_it) {
            let project = self.folder(&caller.owner).ok_or("The project is gone")?;
            let tab = Tab::File {
                project,
                path: path.clone(),
            };
            self.state.layout.open_behind(caller.space(), tab);
            self.save(cx);
        }
        drawn?;
        Ok(AppResult::json(
            &json!({ "path": path, "drawn": sketch.ids() }),
        ))
    }
}

fn read_drawing(path: &Path) -> Result<Drawing, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("Cannot read {}: {error}", path.display()))?;
    file::read(&text).map_err(|error| format!("{} is not a drawing: {error}", path.display()))
}

const PASSWORD: &str = "The terminal asks for a password, which only the user can type there. They \
    were told. Wait with read_terminal.";

/// Why a chat cannot be used.
fn problem(session: &Session) -> Option<String> {
    match session.phase() {
        Phase::Opening | Phase::Open => None,
        Phase::LoginRequired => {
            Some("The chat needs the user to log in to Claude Code; its tab shows how".into())
        }
        Phase::Failed(failure) => Some(format!("The chat failed: {}", failure.message)),
    }
}

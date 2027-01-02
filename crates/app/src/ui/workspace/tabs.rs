//! The center tabs, and the sessions, files and diffs in them.

use std::path::{Path, PathBuf};

use domain::{
    attention::Unseen,
    chat::SessionState,
    options::OptionKind,
    state::{self, Layout, LeftTab, Owner, Section},
    terminal::Access,
};
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, Context, Entity,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, WindowControlArea, div, ease_out_quint,
    prelude::FluentBuilder as _, px,
};
use gpui_component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _, TitleBar, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    tab::{Tab, TabBar},
    v_flex,
};

use super::{
    OpenBoard, OpenChat, OpenFile, OpenTerminal, ToggleCommandPalette, Workspace,
    sidebar::state_icon,
};
use crate::{
    adapters::acp::Start,
    session::{Phase, Session, SessionEvent},
    ui::{
        board_tab::{self, BoardTab, BoardTabEvent, is_board},
        chat::{ChatEvent, ChatView},
        command_palette::{CommandPalette, CommandPaletteEvent},
        dialogs::confirm,
        diff_tab::DiffTab,
        file_tab::{FileEvent, FileTab},
        quick_open::{QuickOpen, QuickOpenEvent},
        terminal_tab::TerminalTab,
        traffic_lights_width,
    },
};

/// A center tab being dragged to another position.
#[derive(Clone)]
struct DraggedTab {
    index: usize,
    label: SharedString,
}

impl Render for DraggedTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .text_sm()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .border_1()
            .border_color(cx.theme().border)
            .child(self.label.clone())
    }
}

/// How long the content of a tab takes to come in.
const TAB_MOTION: std::time::Duration = std::time::Duration::from_millis(180);

/// Longer chat titles are cut short in their tab.
const MAX_LABEL: usize = 28;

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// The color of the row of tabs: darker than the title bar, as many themes give
/// `tab_bar` the body's color, which would hide the active tab's shape.
pub(super) fn tab_bar_color(cx: &App) -> gpui::Hsla {
    let mut color = cx.theme().title_bar;
    color.l = (color.l - 0.035).max(0.);
    color
}

/// Empty space of the title bar, which moves the window.
fn drag_area(id: &'static str) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .h_full()
        .window_control_area(WindowControlArea::Drag)
        // macOS ignores the area, but a title bar moves the window itself.
        .when(cfg!(target_os = "macos"), |area| {
            area.child(
                TitleBar::new()
                    .pl_0()
                    .bg(gpui::transparent_black())
                    .border_0(),
            )
        })
}

/// The room above a panel at the left edge for the window buttons of macOS,
/// which also moves the window. Nothing where they do not show.
pub(super) fn title_strip(
    id: &'static str,
    color: gpui::Hsla,
    window: &Window,
) -> Option<impl IntoElement> {
    (traffic_lights_width(window) > px(0.)).then(|| {
        div()
            .id(id)
            .debug_selector(move || id.into())
            .flex_none()
            .w_full()
            .child(TitleBar::new().pl_0().bg(color).border_0())
    })
}

impl Workspace {
    /// The tab that shows, so none while the settings are in its place.
    pub(super) fn active_tab(&self) -> Option<&state::Tab> {
        let layout = &self.state.layout;
        if layout.left_tab == LeftTab::Settings {
            return None;
        }
        layout.active_tab.and_then(|index| layout.tabs.get(index))
    }

    pub(super) fn chat(&self, id: &str) -> Option<&OpenChat> {
        self.chats.iter().find(|chat| chat.id == id)
    }

    pub(super) fn active_file(&self) -> Option<Entity<FileTab>> {
        let Some(state::Tab::File { path, .. }) = self.active_tab() else {
            return None;
        };
        self.files.get(path).map(|file| file.view.clone())
    }

    pub(super) fn active_board(&self) -> Option<Entity<BoardTab>> {
        let Some(state::Tab::File { path, .. }) = self.active_tab() else {
            return None;
        };
        self.boards.get(path).map(|board| board.view.clone())
    }

    fn bot_owner(&self, owner: &Owner) -> Option<state::Bot> {
        match owner {
            Owner::Project(_) => None,
            Owner::Bot(id) => self.state.bot(id).cloned(),
        }
    }

    /// Shows a bot's avatar in its open chats as it is now.
    pub(super) fn update_chat_avatars(&self, owner: &Owner, cx: &mut Context<Self>) {
        for chat in self.chats.iter().filter(|chat| chat.owner == *owner) {
            let bot = self.bot_owner(owner);
            chat.view.update(cx, |view, cx| view.set_bot(bot, cx));
        }
    }

    /// What a bot's sessions get in addition to Claude Code's own prompt.
    pub(super) fn role(&self, owner: &Owner) -> Option<String> {
        match owner {
            Owner::Project(_) => None,
            Owner::Bot(id) => self.state.bot(id).and_then(|bot| role(&bot.role_prompt)),
        }
    }

    /// Opens a new chat of a project or bot in a tab.
    pub fn new_chat(&mut self, owner: Owner, window: &mut Window, cx: &mut Context<Self>) {
        match self.start_session(&owner, cx) {
            Ok(session) => self.add_session(owner, session, window, cx),
            Err(problem) => self.notice(problem, cx),
        }
    }

    /// Starts a session of a project or bot, without a tab yet.
    pub(super) fn start_session(
        &mut self,
        owner: &Owner,
        cx: &mut Context<Self>,
    ) -> Result<Entity<Session>, String> {
        let folder = self.folder(owner).ok_or("It is no longer in the app")?;
        if !folder.is_dir() {
            self.check_folders();
            return Err(format!("The folder {} does not exist", folder.display()));
        }
        let model = match owner {
            Owner::Project(_) => None,
            Owner::Bot(id) => self.state.bot(id).and_then(|bot| bot.model.clone()),
        };
        let start = Start::New {
            role: self.role(owner),
            model,
        };
        let claude = self.services.claude.clone();
        Ok(claude.open(&self.launch(owner), folder, start, cx))
    }

    /// Opens a shell in a tab, in the folder of the project or bot that the
    /// active tab or the sidebar shows.
    pub(super) fn new_terminal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.active_folder().filter(|folder| folder.is_dir()) else {
            return self.notice(
                "Open a project or bot to start a terminal in its folder",
                cx,
            );
        };
        self.open_terminal(folder.clone(), &folder, window, cx);
    }

    /// Opens a shell in `cwd`, in a tab that goes with the project or bot of
    /// `folder`.
    pub(super) fn open_terminal(
        &mut self,
        folder: PathBuf,
        cwd: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = |id| state::Tab::Terminal {
            folder: folder.clone(),
            id,
        };
        let layout = &self.state.layout;
        let bot = (layout.section == Section::Bots)
            .then_some(layout.bot.as_ref())
            .flatten();
        let access = Access {
            space: tab(0).space(bot),
            opened_by: None,
            shared: false,
        };
        let id = self.start_terminal(cwd, access, window, cx);
        self.open_tab(tab(id), window, cx);
    }

    /// Starts a shell in `cwd`, without a tab yet. Returns its id.
    pub(super) fn start_terminal(
        &mut self,
        cwd: &Path,
        access: Access,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.terminals_started += 1;
        let id = self.terminals_started;
        let settings = &self.state.settings.terminal;
        let (shell, font_size) = (settings.shell.clone(), settings.font_size);
        let terminal = cx.new(|cx| TerminalTab::new(shell.as_deref(), cwd, font_size, cx));
        let subscription = cx.subscribe_in(&terminal, window, move |this, _, _, window, cx| {
            this.terminal_changed(id, window, cx);
        });
        self.terminals.insert(
            id,
            OpenTerminal {
                view: terminal,
                access,
                _subscription: subscription,
            },
        );
        id
    }

    /// Shows a new session in a tab.
    pub fn add_session(
        &mut self,
        owner: Owner,
        session: Entity<Session>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let tab = self.follow_new(owner, session, window, cx);
        self.open_tab(tab, window, cx);
    }

    /// Keeps a new session, and returns the tab that shows it.
    pub(super) fn follow_new(
        &mut self,
        owner: Owner,
        session: Entity<Session>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> state::Tab {
        self.started += 1;
        let id = Layout::unstarted_id(self.started);
        self.follow(id.clone(), owner.clone(), session, window, cx);
        state::Tab::Chat {
            owner,
            session_id: id,
        }
    }

    fn follow(
        &mut self,
        id: String,
        owner: Owner,
        session: Entity<Session>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let launch = self.launch(&owner);
        let login = self.services.claude.login_command(&launch);
        let bot = self.bot_owner(&owner);
        let view = cx.new(|cx| {
            let mut view = ChatView::new(session.clone(), login.into(), window, cx);
            view.set_bot(bot, cx);
            view
        });
        let subscriptions = [
            cx.subscribe_in(&session, window, |this, session, event, window, cx| {
                this.session_event(session, event, window, cx);
            }),
            cx.subscribe_in(&view, window, |this, view, event, window, cx| match event {
                ChatEvent::OpenFile(path) => {
                    let project = view.read(cx).session().read(cx).cwd().to_owned();
                    this.open_file(project, path.clone(), window, cx);
                }
                ChatEvent::Retry => this.retry(view, window, cx),
            }),
        ];
        self.chats.push(OpenChat {
            id,
            owner,
            session,
            view,
            unseen: Unseen::default(),
            forked: false,
            opened_by_agent: false,
            account: launch.account,
            _subscriptions: subscriptions,
        });
    }

    fn session_event(
        &mut self,
        session: &Entity<Session>,
        event: &SessionEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SessionEvent::StateChanged => {
                self.chat_started(session, cx);
                self.state_changed(session, window, cx);
                // A chat that waited for its turn to end moves to its new account.
                self.switch_accounts(cx);
                // A watcher does not see every change, such as one above the project.
                let folder = session.read(cx).cwd();
                if let Some(panels) = self.project_panels.get(folder) {
                    panels.git.update(cx, |git, cx| git.refresh_soon(cx));
                }
            }
            SessionEvent::AppCall { id, call } => {
                return self.app_call(session, id.clone(), call.clone(), window, cx);
            }
            SessionEvent::Usage(windows) => {
                if let Some(chat) = self.chats.iter().find(|chat| chat.session == *session) {
                    self.usage.insert(chat.account.clone(), windows.clone());
                }
            }
            SessionEvent::Notice(message) => self.notices.push(message.clone().into()),
            SessionEvent::Opened { .. } => {
                self.features = session.read(cx).features();
                let mut chats = self.chats.iter();
                if chats.any(|chat| chat.session == *session && chat.forked) {
                    self.chat_started(session, cx);
                }
            }
            SessionEvent::TitleChanged => self.remember(session, cx),
            SessionEvent::Broken => {}
            SessionEvent::Changed(_) => return,
        }
        let models = session
            .read(cx)
            .options()
            .iter()
            .find(|option| option.kind == OptionKind::Model);
        if let Some(models) = models {
            self.models = Some(models.clone());
        }
        cx.notify();
    }

    /// With its first message, a chat gets a place in Claude Code's history.
    fn chat_started(&mut self, session: &Entity<Session>, cx: &mut Context<Self>) {
        let Some(chat) = self.chats.iter_mut().find(|chat| chat.session == *session) else {
            return;
        };
        let Some(id) = session
            .read(cx)
            .id()
            .filter(|_| Layout::is_unstarted(&chat.id))
        else {
            return;
        };
        self.state.layout.chat_started(&chat.id, id);
        chat.id = id.to_owned();
        if let Owner::Bot(bot) = &chat.owner
            && let Some(bot) = self.state.bot_mut(bot)
        {
            bot.add_session(id.to_owned());
        }
        self.save(cx);
    }

    /// Moves the open chats whose account changed to it. A chat goes on with the
    /// same session, which the accounts share; a running turn ends first.
    pub(super) fn switch_accounts(&mut self, cx: &mut Context<Self>) {
        for index in 0..self.chats.len() {
            let chat = &self.chats[index];
            let launch = self.launch(&chat.owner);
            let session = chat.session.read(cx);
            let idle = !matches!(
                session.chat().state(),
                SessionState::Working | SessionState::NeedsYou
            );
            if launch.account == chat.account
                || !idle
                || *session.phase() != Phase::Open
                || !session.features().resume
                || Layout::is_unstarted(&chat.id)
            {
                continue;
            }
            let start = Start::Reconnect {
                session_id: chat.id.clone(),
                role: self.role(&chat.owner),
            };
            let (claude, session) = (self.services.claude.clone(), chat.session.clone());
            self.chats[index].account.clone_from(&launch.account);
            claude.reconnect(&launch, &session, start, cx);
        }
    }

    /// Starts the adapter again after it failed or asked for a login.
    fn retry(&mut self, view: &Entity<ChatView>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.chats.iter().position(|chat| chat.view == *view) else {
            return;
        };
        let chat = &self.chats[index];
        let session = chat.session.read(cx);
        // The chat on screen only needs another connection.
        if session.id().is_some() && session.features().resume && !Layout::is_unstarted(&chat.id) {
            let start = Start::Reconnect {
                session_id: chat.id.clone(),
                role: self.role(&chat.owner),
            };
            let (claude, session) = (self.services.claude.clone(), chat.session.clone());
            let launch = self.launch(&chat.owner);
            self.chats[index].account.clone_from(&launch.account);
            return claude.reconnect(&launch, &session, start, cx);
        }
        let chat = self.chats.remove(index);
        if Layout::is_unstarted(&chat.id) {
            let tab = state::Tab::Chat {
                owner: chat.owner.clone(),
                session_id: chat.id,
            };
            if let Some(index) = self.state.layout.tabs.iter().position(|open| *open == tab) {
                self.state.layout.close_tab(index);
            }
            self.new_chat(chat.owner, window, cx);
        } else {
            self.tab_changed(window, cx);
        }
    }

    /// Opens the chat of a past or running session.
    pub(super) fn open_chat(
        &mut self,
        owner: Owner,
        session_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_tab(state::Tab::Chat { owner, session_id }, window, cx);
    }

    /// Opens the bot's home chat, or starts it.
    pub(super) fn open_bot(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let owner = Owner::Bot(id.to_owned());
        let unstarted = self
            .chats
            .iter()
            .rev()
            .find(|chat| chat.owner == owner && Layout::is_unstarted(&chat.id))
            .map(|chat| chat.id.clone());
        let primary = self
            .state
            .bot(id)
            .and_then(|bot| bot.primary_session.clone());
        match primary.or(unstarted) {
            Some(session) => self.open_chat(owner, session, window, cx),
            None => self.new_chat(owner, window, cx),
        }
    }

    pub(super) fn open_file(
        &mut self,
        project: PathBuf,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // One file has one tab, also when two projects contain it.
        let open = self
            .state
            .layout
            .tabs
            .iter()
            .find(|tab| matches!(tab, state::Tab::File { path: open, .. } if *open == path));
        let tab = open.cloned().unwrap_or(state::Tab::File { project, path });
        self.open_tab(tab, window, cx);
    }

    pub(super) fn open_tab(
        &mut self,
        tab: state::Tab,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // A chat shows in its own section, with the sidebar that lists it.
        match tab.section() {
            Some(Section::Bots) => self.show_section(LeftTab::Bots, window, cx),
            Some(Section::Projects) => self.show_section(LeftTab::Projects, window, cx),
            None => self.leave_settings(),
        }
        self.state.layout.open_tab(tab);
        self.tab_changed(window, cx);
        self.save(cx);
    }

    /// A file opens in the section that was there before.
    fn leave_settings(&mut self) {
        let layout = &mut self.state.layout;
        if layout.left_tab == LeftTab::Settings {
            layout.left_tab = match layout.section {
                Section::Bots => LeftTab::Bots,
                Section::Projects => LeftTab::Projects,
            };
        }
    }

    pub(super) fn activate_tab(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.layout.activate_tab(index);
        self.tab_changed(window, cx);
        self.save(cx);
    }

    /// Makes what the active tab shows, drops what no tab shows any more, and
    /// puts the focus in the active tab.
    pub(super) fn tab_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_closed(cx);
        match self.active_tab().cloned() {
            Some(state::Tab::Chat { owner, session_id }) => {
                if self.chat(&session_id).is_none() {
                    self.resume(owner, session_id, window, cx);
                }
            }
            Some(state::Tab::File { path, .. })
                if is_board(&path)
                    && !self.files.contains_key(&path)
                    && !self.boards.contains_key(&path) =>
            {
                let view = cx.new(|cx| BoardTab::new(path.clone(), false, cx));
                self.add_board(path, view, window, cx);
            }
            Some(state::Tab::File { path, .. })
                if !self.files.contains_key(&path) && !self.boards.contains_key(&path) =>
            {
                self.edit_file(path, window, cx);
            }
            Some(state::Tab::Diff {
                project,
                repository,
                path,
                staged,
            }) => {
                let folder = repository.unwrap_or(project);
                let key = (folder.clone(), path.clone(), staged);
                self.diffs
                    .entry(key)
                    .or_insert_with(|| cx.new(|cx| DiffTab::new(folder, path, staged, cx)));
            }
            Some(state::Tab::File { .. } | state::Tab::Terminal { .. }) | None => {}
        }
        if let Some(tab) = self.active_tab().cloned() {
            self.recent_tabs.retain(|it| *it != tab);
            self.recent_tabs.insert(0, tab);
        }
        self.mark_active_seen(cx);
        self.update_active_project(window, cx);
        self.focus_active_tab(window, cx);
        cx.notify();
    }

    /// Opens the file in the text editor.
    fn edit_file(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let auto_save = self.state.settings.auto_save;
        let view = cx.new(|cx| FileTab::new(path.clone(), auto_save, window, cx));
        let subscription = cx.subscribe_in(&view, window, |this, file, event, window, cx| {
            let is_active = this.active_file().as_ref() == Some(file);
            if matches!(event, FileEvent::Ready) && is_active {
                this.focus_active_tab(window, cx);
            }
            cx.notify();
        });
        self.files.insert(
            path,
            OpenFile {
                view,
                _subscription: subscription,
            },
        );
    }

    pub(super) fn add_board(
        &mut self,
        path: PathBuf,
        view: Entity<BoardTab>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subscription = cx.subscribe_in(&view, window, |this, board, event, window, cx| {
            match event {
                BoardTabEvent::Ready if this.active_board().as_ref() == Some(board) => {
                    this.focus_active_tab(window, cx);
                }
                BoardTabEvent::OpenAsText => {
                    let path = board.read(cx).path().to_owned();
                    this.boards.remove(&path);
                    this.edit_file(path, window, cx);
                }
                BoardTabEvent::Ready | BoardTabEvent::SaveChanged => {}
            }
            cx.notify();
        });
        self.boards.insert(
            path,
            OpenBoard {
                view,
                _subscription: subscription,
            },
        );
    }

    /// Makes an empty board in the folder that shows, and opens it.
    pub(super) fn new_board(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(folder) = self.active_folder().filter(|folder| folder.is_dir()) else {
            return self.notice("Open a project or bot to make a board in its folder", cx);
        };
        let extension = board_tab::EXTENSION;
        for number in 1.. {
            let path = match number {
                1 => folder.join(format!("board.{extension}")),
                number => folder.join(format!("board-{number}.{extension}")),
            };
            // Only a name that is still free.
            match std::fs::File::create_new(&path) {
                Ok(_) => return self.open_file(folder, path, window, cx),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(error) => {
                    return self.notice(format!("Cannot make a board: {error}"), cx);
                }
            }
        }
    }

    /// Saves every board, and counts those that could not be.
    pub(super) fn unsaved_boards(&self, cx: &mut Context<Self>) -> usize {
        let mut unsaved = 0;
        for board in self.boards.values() {
            if !board.view.update(cx, |board, cx| board.save(cx)) {
                unsaved += 1;
            }
        }
        unsaved
    }

    fn drop_closed(&mut self, cx: &Context<Self>) {
        // A session that stops stays in the list.
        for session in self
            .chats
            .iter()
            .map(|chat| chat.session.clone())
            .collect::<Vec<_>>()
        {
            self.remember(&session, cx);
        }
        // The other section keeps what its tabs show.
        let tabs: Vec<_> = self.state.layout.all_tabs().collect();
        let is_open = |path: &PathBuf| {
            tabs.iter()
                .any(|tab| matches!(tab, state::Tab::File { path: open, .. } if open == path))
        };
        self.files.retain(|path, _| is_open(path));
        self.boards.retain(|path, _| is_open(path));
        self.diffs.retain(|(folder, path, staged), _| {
            tabs.iter().any(|tab| {
                matches!(tab, state::Tab::Diff { project, repository, path: open, staged: of }
                    if repository.as_ref().unwrap_or(project) == folder
                        && open == path
                        && of == staged)
            })
        });
        // Dropping a terminal ends its shell.
        self.terminals.retain(|id, _| {
            tabs.iter()
                .any(|tab| matches!(tab, state::Tab::Terminal { id: open, .. } if open == id))
        });
        // Dropping a session stops its adapter. One that still works goes on
        // without a tab, and the others can be resumed.
        self.chats.retain(|chat| {
            let shown = tabs.iter().any(
                |tab| matches!(tab, state::Tab::Chat { session_id, .. } if *session_id == chat.id),
            );
            let state = chat.session.read(cx).chat().state();
            shown || matches!(state, SessionState::Working | SessionState::NeedsYou)
        });
    }

    pub(super) fn resume(
        &mut self,
        owner: Owner,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.folder(&owner) else {
            return;
        };
        let start = Start::Resume {
            session_id: id.clone(),
            role: self.role(&owner),
        };
        let session = self
            .services
            .claude
            .open(&self.launch(&owner), folder, start, cx);
        self.follow(id, owner, session, window, cx);
    }

    /// So that keys never go to a closed tab.
    pub(super) fn focus_active_tab(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(state::Tab::Chat { session_id, .. }) = self.active_tab()
            && let Some(chat) = self.chat(session_id)
        {
            return chat
                .view
                .clone()
                .update(cx, |view, cx| view.focus_input(window, cx));
        }
        if let Some(state::Tab::Terminal { id, .. }) = self.active_tab()
            && let Some(terminal) = self.terminals.get(id)
        {
            let terminal = terminal.view.clone();
            return terminal.update(cx, |terminal, cx| terminal.focus(window, cx));
        }
        let focused = match (self.active_file(), self.active_board()) {
            (Some(file), _) => file.update(cx, |file, cx| file.focus(window, cx)),
            (None, Some(board)) => board.update(cx, |board, cx| board.focus(window, cx)),
            (None, None) => false,
        };
        if !focused {
            window.focus(&self.focus, cx);
        }
    }

    /// Closes a tab, after asking about unsaved changes.
    pub(super) fn ask_close_tab(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(tab) = self.state.layout.tabs.get(index).cloned() else {
            return;
        };
        if let state::Tab::File { path, .. } = &tab
            && let Some(board) = self.boards.get(path).map(|board| board.view.clone())
            && !board.update(cx, |board, cx| board.save(cx))
        {
            let title = format!("Close {} without saving?", file_name(path));
            let description = "The board could not be saved, and its last changes will be lost.";
            let this = cx.entity();
            return confirm(
                title,
                description,
                "Close",
                window,
                cx,
                move |window, cx| {
                    this.update(cx, |this, cx| this.close_tab(&tab, window, cx));
                },
            );
        }
        let file = match &tab {
            state::Tab::File { path, .. } => self.files.get(path).map(|file| file.view.clone()),
            state::Tab::Chat { .. } | state::Tab::Diff { .. } | state::Tab::Terminal { .. } => None,
        };
        // A file that another space also has open loses nothing.
        let elsewhere = self
            .state
            .layout
            .all_tabs()
            .filter(|open| **open == tab)
            .count()
            > 1;
        let Some(file) = file.filter(|file| file.read(cx).is_unsaved() && !elsewhere) else {
            return self.close_tab(&tab, window, cx);
        };
        let this = cx.entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let name = file_name(file.read(cx).path());
            let button = |id: &'static str, label| Button::new(id).label(label);
            let close = {
                let (this, tab) = (this.clone(), tab.clone());
                move |window: &mut Window, cx: &mut App| {
                    window.close_dialog(cx);
                    this.update(cx, |this, cx| this.close_tab(&tab, window, cx));
                }
            };
            let (save, saving) = (file.clone(), this.clone());
            let saved_tab = tab.clone();
            dialog.title(format!("Save the changes to {name}?")).footer(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        button("cancel", "Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        div().debug_selector(|| "discard-file".into()).child(
                            button("discard", "Don't save")
                                .on_click(move |_, window, cx| close(window, cx)),
                        ),
                    )
                    .child(
                        div().debug_selector(|| "save-file".into()).child(
                            button("save", "Save")
                                .primary()
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    let tab = saved_tab.clone();
                                    saving.update(cx, |_, cx| {
                                        // A file that cannot be saved stays open.
                                        cx.subscribe_in(
                                            &save,
                                            window,
                                            move |this, _, event, window, cx| {
                                                if matches!(event, FileEvent::Saved) {
                                                    this.close_tab(&tab, window, cx);
                                                }
                                            },
                                        )
                                        .detach();
                                    });
                                    save.update(cx, |file, cx| file.save(window, cx));
                                }),
                        ),
                    ),
            )
        });
    }

    fn close_tab(&mut self, tab: &state::Tab, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.state.layout.tabs.iter().position(|open| open == tab) else {
            return;
        };
        self.state.layout.close_tab(index);
        self.tab_changed(window, cx);
        self.save(cx);
    }

    pub(super) fn unsaved_files(&self, cx: &App) -> usize {
        self.files
            .values()
            .filter(|file| file.view.read(cx).is_unsaved())
            .count()
    }

    fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        self.state.layout.move_tab(from, to);
        self.save(cx);
    }

    pub(super) fn toggle_quick_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.quick_open.take().is_some() {
            return self.focus_active_tab(window, cx);
        }
        // One picker at a time.
        self.command_palette = None;
        let Some(folder) = self.active_folder() else {
            return self.notice("Open a project to find its files", cx);
        };
        let view = cx.new(|cx| QuickOpen::new(folder.clone(), window, cx));
        let subscription = cx.subscribe_in(&view, window, move |this, _, event, window, cx| {
            this.quick_open = None;
            match event {
                QuickOpenEvent::Open(path) => {
                    this.open_file(folder.clone(), path.clone(), window, cx);
                }
                QuickOpenEvent::Close => this.focus_active_tab(window, cx),
            }
            cx.notify();
        });
        self.quick_open = Some((view, subscription));
        cx.notify();
    }

    /// Lists the actions available where the focus is, to run one there.
    pub(super) fn toggle_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((view, _)) = self.command_palette.take() {
            let target = view.read(cx).target().clone();
            window.focus(&target, cx);
            cx.notify();
            return;
        }
        self.quick_open = None;
        let target = window.focused(cx).unwrap_or_else(|| self.focus.clone());
        let actions: Vec<_> = (window.available_actions(cx).into_iter())
            .filter(|action| !action.partial_eq(&ToggleCommandPalette))
            .collect();
        let recent = self.recent_actions.clone();
        let view = cx.new(|cx| CommandPalette::new(actions, recent, target.clone(), window, cx));
        let subscription = cx.subscribe_in(&view, window, move |this, _, event, window, cx| {
            this.command_palette = None;
            // First back where it was, so the action runs there.
            window.focus(&target, cx);
            if let CommandPaletteEvent::Run(action) = event {
                let name = action.name();
                this.recent_actions.retain(|it| *it != name);
                this.recent_actions.insert(0, name);
                window.dispatch_action(action.boxed_clone(), cx);
            }
            cx.notify();
        });
        self.command_palette = Some((view, subscription));
        cx.notify();
    }

    pub(super) fn tab_label(&self, tab: &state::Tab, cx: &App) -> SharedString {
        match tab {
            state::Tab::Chat { owner, session_id } => {
                let title = match owner {
                    Owner::Bot(_) => self.owner_name(owner).to_string(),
                    Owner::Project(_) => self.session_title(owner, session_id, cx),
                };
                match title.char_indices().nth(MAX_LABEL) {
                    Some((end, _)) => format!("{}…", &title[..end]).into(),
                    None => title.into(),
                }
            }
            state::Tab::File { path, .. } => file_name(path).into(),
            state::Tab::Diff { path, staged, .. } => {
                let kind = if *staged { "staged" } else { "changes" };
                format!("{} ({kind})", file_name(path)).into()
            }
            state::Tab::Terminal { id, folder } => match self.terminals.get(id) {
                Some(terminal) => terminal.view.read(cx).label(),
                None => format!("Terminal · {}", file_name(folder)).into(),
            },
        }
    }

    pub(super) fn render_tab_sign(
        &self,
        tab: &state::Tab,
        cx: &App,
    ) -> Option<(&'static str, AnyElement)> {
        match tab {
            state::Tab::Chat { session_id, .. } => {
                // A restored tab has no session until it is opened.
                let Some(chat) = self.chat(session_id) else {
                    return Some(state_icon(SessionState::Idle, Unseen::default(), cx));
                };
                let session = chat.session.read(cx).chat();
                let (name, icon) = state_icon(session.state(), chat.unseen, cx);
                let subagents = session.running_subagents();
                let sign = h_flex().gap_1().child(icon).when(subagents > 0, |sign| {
                    sign.child(
                        div()
                            .debug_selector(move || format!("subagents-{subagents}"))
                            .text_xs()
                            .child(subagents.to_string()),
                    )
                });
                Some((name, sign.into_any_element()))
            }
            state::Tab::File { path, .. } => {
                let unsaved = match (self.files.get(path), self.boards.get(path)) {
                    (Some(file), _) => file.view.read(cx).is_unsaved(),
                    (None, board) => board?.view.read(cx).is_unsaved(),
                };
                let dot = div().size_2().rounded_full().bg(cx.theme().foreground);
                unsaved.then(|| ("unsaved", dot.into_any_element()))
            }
            state::Tab::Diff { .. } => None,
            state::Tab::Terminal { id, .. } => {
                let icon = Icon::new(gpui_kit_assets::IconName::SquareTerminal).xsmall();
                // Colored while Claude can use it.
                let given = (self.terminals.get(id)).filter(|it| it.access.is_given());
                let (name, icon) = match given {
                    None => ("terminal", icon),
                    Some(terminal) if terminal.view.read(cx).asks_for_password() => (
                        "terminal-password",
                        Icon::new(gpui_kit_assets::IconName::KeyRound)
                            .xsmall()
                            .text_color(cx.theme().warning),
                    ),
                    Some(_) => ("terminal-shared", icon.text_color(cx.theme().primary)),
                };
                Some((name, icon.into_any_element()))
            }
        }
    }

    fn render_tab(&self, index: usize, tab: &state::Tab, cx: &Context<Self>) -> Tab {
        let label = self.tab_label(tab, cx);
        Tab::new()
            .when_some(self.render_tab_sign(tab, cx), |tab, (name, icon)| {
                tab.prefix(
                    div()
                        .pl_2()
                        .debug_selector(move || format!("{name}-{index}"))
                        .child(icon),
                )
            })
            .map(|it| match tab {
                state::Tab::Terminal { id, .. } => it
                    .aria_label(label.clone())
                    .child(self.render_terminal_label(*id, label.clone(), cx)),
                _ => it.label(label.clone()),
            })
            .debug_selector(move || format!("tab-{index}"))
            .suffix(
                div()
                    .pr_1()
                    .debug_selector(move || format!("close-tab-{index}"))
                    .child(
                        Button::new(("close-tab", index))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tooltip("Close tab")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                // Otherwise the click also activates the tab.
                                cx.stop_propagation();
                                this.ask_close_tab(index, window, cx);
                            })),
                    ),
            )
            .on_drag(DraggedTab { index, label }, |tab, _, _, cx| {
                cx.stop_propagation();
                cx.new(|_| tab.clone())
            })
            .drag_over::<DraggedTab>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(move |this, tab: &DraggedTab, _, cx| {
                this.move_tab(tab.index, index, cx);
            }))
    }

    fn render_tab_content(&self, cx: &Context<Self>) -> AnyElement {
        let view = match self.active_tab() {
            Some(state::Tab::Chat { session_id, .. }) => self
                .chat(session_id)
                .map(|chat| chat.view.clone().into_any_element()),
            Some(state::Tab::File { path, .. }) => {
                let file = self.files.get(path);
                let board = self.boards.get(path);
                file.map(|file| file.view.clone().into_any_element())
                    .or_else(|| board.map(|board| board.view.clone().into_any_element()))
            }
            Some(state::Tab::Diff {
                project,
                repository,
                path,
                staged,
            }) => self
                .diffs
                .get(&(
                    repository.as_ref().unwrap_or(project).clone(),
                    path.clone(),
                    *staged,
                ))
                .map(|diff| diff.clone().into_any_element()),
            Some(state::Tab::Terminal { id, .. }) => self
                .terminals
                .get(id)
                .map(|terminal| terminal.view.clone().into_any_element()),
            None => None,
        };
        // The content of another tab fades and rises into place; tests measure
        // it in place at once.
        let view = view.map(|view| {
            if cfg!(test) {
                return view;
            }
            let key = format!("{:?}", self.active_tab());
            div()
                .size_full()
                .child(view)
                .with_animation(
                    SharedString::from(key),
                    Animation::new(TAB_MOTION).with_easing(ease_out_quint()),
                    |content, delta| content.opacity(0.4 + 0.6 * delta).mt(px(6. * (1. - delta))),
                )
                .into_any_element()
        });
        view.unwrap_or_else(|| {
            let state = &self.state;
            let text = match state.layout.section {
                Section::Bots if state.bots.is_empty() => "Add a bot to get started",
                Section::Bots => "Open a bot to chat with it",
                Section::Projects if state.projects.is_empty() => "Add a project to get started",
                Section::Projects => "Open a session, or start a new one",
            };
            v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .text_color(cx.theme().muted_foreground)
                .child(text)
                .into_any_element()
        })
    }

    /// `lights` is the width that the window buttons of macOS take from the
    /// start of the tabs, if positive.
    pub(super) fn render_center(&self, lights: Pixels, cx: &Context<Self>) -> impl IntoElement {
        let layout = &self.state.layout;
        let center = v_flex().debug_selector(|| "center".into()).size_full();
        // The window's buttons end the row of tabs, as the app draws its own
        // title bar, and the empty space after the tabs moves the window.
        let window_buttons = || {
            TitleBar::new()
                .pl_0()
                .bg(tab_bar_color(cx))
                .border_color(cx.theme().border)
                .text_color(cx.theme().muted_foreground)
        };
        if layout.left_tab == LeftTab::Settings {
            let bar = h_flex()
                .child(drag_area("drag-settings"))
                .child(window_buttons());
            return center.child(bar).child(self.settings.clone());
        }
        center
            .child(
                // The active tab rises from the bar and flows into the body
                // below it, as in a browser, so it sits on the bar's bottom
                // edge although the window's buttons make the bar taller.
                TabBar::new("center-tabs")
                    .folder()
                    .bg(tab_bar_color(cx))
                    .items_end()
                    .w_full()
                    .when(lights > px(0.), |bar| {
                        bar.prefix(div().flex_none().h_full().w(lights))
                    })
                    .last_empty_space(drag_area("drag-window"))
                    .children(
                        layout
                            .tabs
                            .iter()
                            .enumerate()
                            .map(|(ix, tab)| self.render_tab(ix, tab, cx)),
                    )
                    .when_some(layout.active_tab, |bar, index| bar.selected_index(index))
                    .suffix(
                        h_flex()
                            .h_full()
                            .child(
                                div().debug_selector(|| "new-terminal".into()).px_1().child(
                                    Button::new("new-terminal")
                                        .ghost()
                                        .xsmall()
                                        .icon(Icon::new(gpui_kit_assets::IconName::SquareTerminal))
                                        .tooltip("New terminal (Ctrl+`)")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.new_terminal(window, cx);
                                        })),
                                ),
                            )
                            .child(
                                div().debug_selector(|| "toggle-right".into()).px_1().child(
                                    Button::new("toggle-right")
                                        .ghost()
                                        .xsmall()
                                        .icon(Icon::new(gpui_kit_assets::IconName::PanelRight))
                                        .selected(layout.right_visible)
                                        .tooltip("Git and files")
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.toggle_right(cx)),
                                        ),
                                ),
                            )
                            .child(window_buttons()),
                    )
                    .on_click(cx.listener(|this, index: &usize, window, cx| {
                        this.activate_tab(*index, window, cx);
                    })),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_tab_content(cx))
                    // Git and files float at the right edge, and the tab keeps
                    // to the space left of them, so a chat centers in it. They
                    // slide in and out from that edge.
                    .when(self.right_open > 0. && self.has_right_side(), |content| {
                        let width = layout.right_width;
                        content.pr(px(width * self.right_open)).child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .right(px(-width * (1. - self.right_open)))
                                .w(px(width))
                                .opacity(self.right_open)
                                .occlude()
                                .child(self.render_right_panel(cx)),
                        )
                    }),
            )
    }

    /// Whether a session can take messages.
    pub(super) fn is_running(chat: &OpenChat, cx: &App) -> bool {
        matches!(chat.session.read(cx).phase(), Phase::Opening | Phase::Open)
    }
}

/// An empty prompt would replace nothing, so it is not sent.
fn role(prompt: &str) -> Option<String> {
    Some(prompt.trim().to_owned()).filter(|prompt| !prompt.is_empty())
}

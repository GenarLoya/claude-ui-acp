//! The main window: left sidebar, center tabs, right panel and status bar.

mod agent_tools;
mod attention;
mod dialogs;
mod motion;
mod panels;
mod rails;
mod sessions;
mod sidebar;
mod status_bar;
mod tab_switcher;
mod tabs;

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    rc::Rc,
};

use domain::{
    attention::Unseen,
    options::SessionOption,
    state::{self, AppState, LeftTab, Owner, Section, ThemeChoice},
    terminal::Access,
    usage::UsageWindow,
};
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement,
    KeyBinding, ParentElement as _, Pixels, Render, SharedString, Styled as _, Subscription, Task,
    Window, actions, deferred, div, px,
};
use gpui_component::{
    ActiveTheme as _, WindowExt as _, h_flex,
    notification::{Notification, NotificationType},
    resizable::{ResizableState, h_resizable, resizable_panel},
    v_flex,
};

use super::{
    agents_panel::AgentsPanel,
    board_tab::BoardTab,
    chat::ChatView,
    command_palette::CommandPalette,
    diff_tab::DiffTab,
    file_tab::FileTab,
    quick_open::QuickOpen,
    settings_view::{SettingsChanged, SettingsView},
    terminal_tab::TerminalTab,
    traffic_lights_width,
};
use crate::{
    adapters::{
        acp::{Features, PastSession},
        notifier::Notifier,
        profile,
    },
    claude::{Claude, Launch},
    session::Session,
};
use panels::{ProjectPanels, ProjectWatch};

actions!(
    workspace,
    [
        ToggleLeftPanel,
        ToggleRightPanel,
        CloseTab,
        Save,
        OpenQuickly,
        RevealInTree,
        ToggleCommandPalette,
        SwitchTab,
        SwitchTabBack,
        NewTerminal,
        NewBoard
    ]
);

/// A keystroke with the platform's main modifier: Cmd on macOS, else Ctrl.
macro_rules! secondary {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

#[cfg(test)]
mod tests;

const KEY_CONTEXT: &str = "Workspace";

/// Position of the sidebar in the resizable group.
const LEFT: usize = 0;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new(secondary!("b"), ToggleLeftPanel, Some(KEY_CONTEXT)),
        KeyBinding::new(secondary!("alt-b"), ToggleRightPanel, Some(KEY_CONTEXT)),
        KeyBinding::new(secondary!("w"), CloseTab, Some(KEY_CONTEXT)),
        KeyBinding::new(secondary!("s"), Save, Some(KEY_CONTEXT)),
        KeyBinding::new(secondary!("p"), OpenQuickly, Some(KEY_CONTEXT)),
        KeyBinding::new(secondary!("shift-e"), RevealInTree, Some(KEY_CONTEXT)),
        KeyBinding::new(
            secondary!("shift-p"),
            ToggleCommandPalette,
            Some(KEY_CONTEXT),
        ),
        // Ctrl also on macOS, as in other editors.
        KeyBinding::new("ctrl-tab", SwitchTab, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-shift-tab", SwitchTabBack, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-`", NewTerminal, Some(KEY_CONTEXT)),
    ]);
    crate::ui::terminal_tab::bind_keys(cx);
}

/// The tabs that go with a sidebar.
fn section(tab: LeftTab) -> Option<Section> {
    match tab {
        LeftTab::Bots => Some(Section::Bots),
        LeftTab::Projects => Some(Section::Projects),
        LeftTab::Settings => None,
    }
}

/// What the window needs from outside.
pub struct Services {
    pub claude: Rc<dyn Claude>,
    pub notifier: Rc<dyn Notifier>,
    /// Where the state is saved. `None` keeps it in memory only.
    pub state_path: Option<PathBuf>,
    /// Holds the user's own `.claude` folder.
    pub home: Option<PathBuf>,
}

/// A session that runs in this window, with or without a tab.
struct OpenChat {
    /// The `session_id` of its tab.
    id: String,
    owner: Owner,
    session: Entity<Session>,
    view: Entity<ChatView>,
    unseen: Unseen,
    /// A copy of another session, which is stored from the start.
    forked: bool,
    /// Claude opened it from another chat.
    opened_by_agent: bool,
    /// The folder of the Claude account it runs in. `None` is Claude Code's own.
    account: Option<PathBuf>,
    _subscriptions: [Subscription; 2],
}

struct OpenTerminal {
    view: Entity<TerminalTab>,
    access: Access,
    _subscription: Subscription,
}

struct OpenFile {
    view: Entity<FileTab>,
    _subscription: Subscription,
}

struct OpenBoard {
    view: Entity<BoardTab>,
    _subscription: Subscription,
}

pub struct Workspace {
    state: AppState,
    services: Services,
    chats: Vec<OpenChat>,
    /// How many chats were started in this run.
    started: usize,
    files: HashMap<PathBuf, OpenFile>,
    /// The files that show as boards, which are not in `files`.
    boards: HashMap<PathBuf, OpenBoard>,
    /// By project, path and whether it shows the staged changes.
    diffs: HashMap<(PathBuf, PathBuf, bool), Entity<DiffTab>>,
    /// By the id in their tab.
    terminals: HashMap<u64, OpenTerminal>,
    /// How many terminals were opened in this run.
    terminals_started: u64,
    /// Claude Code's own history of each project and bot folder.
    past: HashMap<PathBuf, Vec<PastSession>>,
    /// What the agent supports, as far as it has told.
    features: Features,
    /// The sessions that are being renamed or deleted.
    busy: HashSet<String>,
    /// The limits of each Claude account, by its folder. `None` is Claude Code's own.
    usage: HashMap<Option<PathBuf>, Vec<UsageWindow>>,
    /// The models that the last opened session offers.
    models: Option<SessionOption>,
    settings: Entity<SettingsView>,
    /// The projects whose sessions are hidden.
    collapsed: HashSet<Owner>,
    /// The projects and bots that show every session.
    unfolded: HashSet<Owner>,
    /// The projects that also list their archived sessions.
    archived_shown: HashSet<PathBuf>,
    missing_folders: HashSet<PathBuf>,
    project_panels: HashMap<PathBuf, ProjectPanels>,
    /// The subagents of the project that shows, a page of the settings.
    agents: Entity<AgentsPanel>,
    watch: Option<ProjectWatch>,
    quick_open: Option<(Entity<QuickOpen>, Subscription)>,
    command_palette: Option<(Entity<CommandPalette>, Subscription)>,
    /// The actions run from the command palette, the most recent first.
    recent_actions: Vec<&'static str>,
    /// The tabs activated in this run, the most recent first.
    recent_tabs: Vec<state::Tab>,
    tab_switcher: Option<tab_switcher::TabSwitcher>,
    /// The side panels' way between shown and hidden.
    left_slide: motion::Slide,
    right_slide: motion::Slide,
    /// How open the right panel is in this frame, from 0 to 1.
    right_open: f32,
    /// Wakes up each minute.
    clock: Task<()>,
    /// Problems to show as toasts on the next render.
    notices: Vec<SharedString>,
    panels: Entity<ResizableState>,
    focus: FocusHandle,
    _subscriptions: [Subscription; 5],
}

impl Workspace {
    pub fn new(
        mut state: AppState,
        services: Services,
        notice: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        state.layout.sort_tabs();
        state.layout.drop_lost_tabs(|path| path.is_file());
        if let Some(section) = section(state.layout.left_tab) {
            state.layout.show(section);
        }
        let focus = cx.focus_handle();
        // Key bindings only reach the workspace while focus is inside it.
        window.focus(&focus, cx);
        let user_agents = cx.new(|cx| AgentsPanel::new(services.home.as_deref(), cx));
        let agents = cx.new(|cx| AgentsPanel::new(None, cx));
        let (settings, page) = (state.settings.clone(), state.layout.settings_page);
        let pages = [user_agents.clone(), agents.clone()];
        let accounts_root = (services.state_path.as_ref())
            .and_then(|path| path.parent())
            .map(|folder| folder.join("accounts"));
        let settings =
            cx.new(|cx| SettingsView::new(settings, page, pages, accounts_root, window, cx));
        let subscriptions = [
            cx.subscribe(&settings, |this, _, SettingsChanged(settings), cx| {
                let accounts = |settings: &domain::state::Settings| {
                    (settings.accounts.clone(), settings.default_account.clone())
                };
                let before = accounts(&this.state.settings);
                this.state.set_settings(settings.clone());
                for file in this.files.values() {
                    let auto_save = settings.auto_save;
                    file.view
                        .update(cx, |file, _| file.set_auto_save(auto_save));
                }
                // Projects and bots of a changed account list its history.
                if accounts(&this.state.settings) != before {
                    this.prepare_accounts(cx);
                    this.read_past_sessions(this.known_owners(), cx);
                    this.switch_accounts(cx);
                }
                this.save(cx);
            }),
            Self::follow_agents(&user_agents, window, cx),
            Self::follow_agents(&agents, window, cx),
            // A theme that follows the system changes with it.
            cx.observe_window_appearance(window, |this, _, cx| {
                let appearance = &this.state.settings.appearance;
                if appearance.theme == ThemeChoice::System {
                    crate::appearance::apply(appearance, cx);
                }
            }),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.window_activated(cx);
                }
            }),
        ];
        let (left_shown, right_shown) = (state.layout.left_visible, state.layout.right_visible);
        let mut this = Self {
            state,
            services,
            chats: Vec::new(),
            started: 0,
            files: HashMap::new(),
            boards: HashMap::new(),
            diffs: HashMap::new(),
            terminals: HashMap::new(),
            terminals_started: 0,
            past: HashMap::new(),
            features: Features::default(),
            busy: HashSet::new(),
            usage: HashMap::new(),
            models: None,
            settings,
            collapsed: HashSet::new(),
            unfolded: HashSet::new(),
            archived_shown: HashSet::new(),
            missing_folders: HashSet::new(),
            project_panels: HashMap::new(),
            agents,
            watch: None,
            quick_open: None,
            command_palette: None,
            recent_actions: Vec::new(),
            recent_tabs: Vec::new(),
            tab_switcher: None,
            left_slide: motion::Slide::new(left_shown),
            right_slide: motion::Slide::new(right_shown),
            right_open: 1.,
            clock: Task::ready(()),
            notices: notice.into_iter().collect(),
            panels: cx.new(|_| ResizableState::default()),
            focus,
            _subscriptions: subscriptions,
        };
        this.check_folders();
        this.prepare_accounts(cx);
        this.read_past_sessions(this.known_owners(), cx);
        this.tab_changed(window, cx);
        this.start_clock(window, cx);
        // The window closes only once the user agrees to lose unsaved files.
        let workspace = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            workspace
                .update(cx, |this, cx| this.may_close_window(window, cx))
                .unwrap_or(true)
        });
        this
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = &self.services.state_path
            && let Err(error) = self.state.save(path)
        {
            self.notices.push(error.to_string().into());
        }
        cx.notify();
    }

    fn notice(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.notices.push(message.into());
        cx.notify();
    }

    /// Shows the waiting problems as error toasts that stay until closed.
    /// The same problem again replaces its toast.
    fn show_notices(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        struct Notice;
        for message in self.notices.drain(..) {
            let toast = Notification::new()
                .with_type(NotificationType::Error)
                .id1::<Notice>(message.clone())
                .autohide(false)
                .content(move |_, _, _| {
                    div()
                        .debug_selector(|| "notice".into())
                        .text_sm()
                        .child(message.clone())
                        .into_any_element()
                });
            // The toasts live in the root, which may not be updated while it renders.
            window.defer(cx, move |window, cx| window.push_notification(toast, cx));
        }
    }

    /// Links what `~/.claude` has into the folder of each account, also what
    /// it got since the last time, so only the login differs.
    fn prepare_accounts(&mut self, cx: &mut Context<Self>) {
        let Some(home) = &self.services.home else {
            return;
        };
        let shared = profile::shared(home);
        let failed: Vec<_> = (self.state.settings.accounts.iter())
            .filter_map(|account| {
                let error = profile::prepare(&account.folder, &shared).err()?;
                Some(format!(
                    "Cannot set up the account {}: {error}",
                    account.name
                ))
            })
            .collect();
        for message in failed {
            self.notice(message, cx);
        }
    }

    /// How to run Claude Code for `owner`, with its account.
    fn launch(&self, owner: &Owner) -> Launch {
        Launch {
            adapter: self.state.settings.adapter_path.clone(),
            account: self.state.account().map(|account| account.folder.clone()),
            folders: self.state.folders(owner).to_vec(),
            app_tools: self.state.settings.app_tools,
        }
    }

    /// The folder in which `owner`'s sessions run.
    fn folder(&self, owner: &Owner) -> Option<PathBuf> {
        match owner {
            Owner::Project(path) => Some(path.clone()),
            Owner::Bot(id) => self.state.bot(id).map(|bot| bot.folder.clone()),
        }
    }

    fn owner_name(&self, owner: &Owner) -> SharedString {
        match owner {
            Owner::Project(path) => state::Project {
                path: path.clone(),
                muted: false,
                archived: Vec::new(),
                folders: Vec::new(),
            }
            .name()
            .into(),
            Owner::Bot(id) => self
                .state
                .bot(id)
                .map(|bot| bot.name.clone())
                .unwrap_or_default()
                .into(),
        }
    }

    fn known_owners(&self) -> Vec<Owner> {
        let projects =
            (self.state.projects.iter()).map(|project| Owner::Project(project.path.clone()));
        let bots = self.state.bots.iter().map(|bot| Owner::Bot(bot.id.clone()));
        projects.chain(bots).collect()
    }

    fn check_folders(&mut self) {
        self.missing_folders = self
            .known_owners()
            .iter()
            .filter_map(|owner| self.folder(owner))
            .filter(|folder| !folder.is_dir())
            .collect();
    }

    fn window_activated(&mut self, cx: &mut Context<Self>) {
        self.check_folders();
        self.mark_active_seen(cx);
        // A watcher sees no commit made in a repository above the project.
        if let Some(panels) = self
            .active_folder()
            .and_then(|it| self.project_panels.get(&it))
        {
            panels.git.update(cx, |git, cx| git.refresh(cx));
        }
        cx.notify();
    }

    fn toggle_left(&mut self, cx: &mut Context<Self>) {
        self.state.layout.left_visible = !self.state.layout.left_visible;
        self.save(cx);
    }

    /// The settings belong to no project, so nothing shows on their right.
    fn has_right_side(&self) -> bool {
        self.state.layout.left_tab != LeftTab::Settings
    }

    fn toggle_right(&mut self, cx: &mut Context<Self>) {
        if !self.has_right_side() {
            return;
        }
        self.state.layout.right_visible = !self.state.layout.right_visible;
        self.save(cx);
    }

    fn panels_resized(&mut self, cx: &mut Context<Self>) {
        let sizes = self.panels.read(cx).sizes().clone();
        let layout = &mut self.state.layout;
        // A hidden panel keeps the width it had.
        if let Some(width) = sizes.get(LEFT).filter(|_| layout.left_visible) {
            layout.left_width = f32::from(*width);
        }
        self.save(cx);
    }
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.show_notices(window, cx);
        let (left_open, left_moves) = self.left_slide.open(self.state.layout.left_visible);
        let right_shown = self.state.layout.right_visible && self.has_right_side();
        let (right_open, right_moves) = self.right_slide.open(right_shown);
        self.right_open = right_open;
        if left_moves || right_moves {
            window.request_animation_frame();
        }
        // While it moves, the sidebar keeps its width and shows less of it.
        let left_slot = left_moves.then(|| {
            let width = self.state.layout.left_width;
            div()
                .h_full()
                .flex_shrink_0()
                .overflow_hidden()
                .w(px(width * left_open))
                .opacity(left_open)
                .child(
                    div()
                        .h_full()
                        .w(px(width))
                        .child(self.render_sidebar(window, cx)),
                )
        });
        let layout = &self.state.layout;
        // What the rail and the sidebar leave of the window buttons of macOS.
        let lights =
            traffic_lights_width(window) - px(rails::RAIL_WIDTH + layout.left_width * left_open);
        let panels = h_resizable("workspace-panels")
            .with_state(&self.panels)
            .child(
                resizable_panel()
                    .visible(layout.left_visible && !left_moves)
                    .size(px(layout.left_width))
                    .size_range(px(200.)..px(600.))
                    .fixed()
                    .child(self.render_sidebar(window, cx)),
            )
            .child(
                resizable_panel()
                    .size_range(px(320.)..Pixels::MAX)
                    .child(self.render_center(lights, cx)),
            )
            .on_resize(
                cx.listener(|this, _: &Entity<ResizableState>, _, cx| this.panels_resized(cx)),
            );

        v_flex()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &ToggleLeftPanel, _, cx| this.toggle_left(cx)))
            .on_action(cx.listener(|this, _: &ToggleRightPanel, _, cx| this.toggle_right(cx)))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| {
                // Nothing closes while the settings hide the tabs.
                if let Some(index) = this.state.layout.active_tab
                    && this.active_tab().is_some()
                {
                    this.ask_close_tab(index, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Save, window, cx| {
                if let Some(file) = this.active_file() {
                    file.update(cx, |file, cx| file.save(window, cx));
                } else if let Some(board) = this.active_board() {
                    board.update(cx, |board, cx| board.save(cx));
                }
            }))
            .on_action(cx.listener(|this, _: &OpenQuickly, window, cx| {
                this.toggle_quick_open(window, cx);
            }))
            .on_action(cx.listener(|this, _: &RevealInTree, _, cx| this.reveal_active_file(cx)))
            .on_action(cx.listener(|this, _: &ToggleCommandPalette, window, cx| {
                this.toggle_command_palette(window, cx);
            }))
            .on_action(cx.listener(|this, _: &SwitchTab, _, cx| this.switch_tab(false, cx)))
            .on_action(cx.listener(|this, _: &SwitchTabBack, _, cx| this.switch_tab(true, cx)))
            .on_action(cx.listener(|this, _: &NewTerminal, window, cx| {
                this.new_terminal(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NewBoard, window, cx| this.new_board(window, cx)))
            .on_modifiers_changed(cx.listener(Self::tab_switcher_modifiers))
            .capture_key_down(cx.listener(|this, event, _, cx| this.tab_switcher_key(event, cx)))
            .relative()
            .size_full()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_left_rail(window, cx))
                    .children(left_slot)
                    .child(div().flex_1().min_w_0().h_full().child(panels)),
            )
            .child(self.render_status_bar(cx))
            .children(self.quick_open.as_ref().map(|(view, _)| {
                deferred(
                    h_flex()
                        .absolute()
                        .top(px(60.))
                        .w_full()
                        .justify_center()
                        .child(view.clone()),
                )
            }))
            .children(crate::ui::image_viewer::render_shown_image(cx))
            .children(self.render_tab_switcher(cx).map(|switcher| {
                deferred(
                    h_flex()
                        .absolute()
                        .top(px(60.))
                        .w_full()
                        .justify_center()
                        .child(switcher),
                )
            }))
            .children(self.command_palette.as_ref().map(|(view, _)| {
                deferred(
                    h_flex()
                        .absolute()
                        .top(px(60.))
                        .w_full()
                        .justify_center()
                        .child(view.clone()),
                )
            }))
    }
}

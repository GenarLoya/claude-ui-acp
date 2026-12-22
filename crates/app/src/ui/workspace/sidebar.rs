//! The left sidebar: bots, or projects with their sessions.

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
};

use chrono::{DateTime, Utc};
use domain::{
    attention::Unseen,
    chat::SessionState,
    identicon::Identicon,
    state::{self, Bot, Layout, LeftTab, Owner, Project, Section, SettingsPage},
};
use gpui::{
    AnyElement, App, Context, Div, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Pixels, SharedString, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _, px, rgb,
};
use gpui_component::{
    ActiveTheme as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem},
    spinner::Spinner,
    v_flex,
};

use super::Workspace;
use crate::claude::Launch;
use crate::ui::settings_view::title;

const PAGES: [SettingsPage; 5] = [
    SettingsPage::Appearance,
    SettingsPage::Notifications,
    SettingsPage::ClaudeCode,
    SettingsPage::Accounts,
    SettingsPage::Subagents,
];

/// A longer list of sessions is cut short until the user asks for all.
const MAX_SESSIONS: usize = 6;

pub(super) struct SessionRow {
    pub(super) id: String,
    title: String,
    last_activity: Option<DateTime<Utc>>,
    state: SessionState,
    unseen: Unseen,
    /// A bot's home chat.
    home: bool,
}

/// The sign of a session's state.
/// The line that joins a row to the tree: ├, or └ for the last row. `trunk`
/// is how far from the left the tree's vertical line runs.
fn branch(trunk: Pixels, last: bool, color: Hsla) -> Div {
    let line = || div().absolute().left(trunk).bg(color);
    let down = line().top_0().w(px(1.));
    let down = if last { down.h_1_2() } else { down.bottom_0() };
    div()
        .relative()
        .flex_none()
        .self_stretch()
        .w(trunk + px(10.))
        .child(down)
        .child(line().top_1_2().w(px(8.)).h(px(1.)))
}

pub(super) fn state_icon(
    state: SessionState,
    unseen: Unseen,
    cx: &App,
) -> (&'static str, AnyElement) {
    let icon = |name: IconName, color| {
        Icon::new(name)
            .xsmall()
            .text_color(color)
            .into_any_element()
    };
    let theme = cx.theme();
    match state {
        SessionState::Idle => {
            let chat = Icon::new(gpui_kit_assets::IconName::MessageSquare);
            let chat = chat.xsmall().text_color(theme.muted_foreground);
            ("idle", chat.into_any_element())
        }
        SessionState::Working => ("working", Spinner::new().xsmall().into_any_element()),
        SessionState::NeedsYou => ("needs-you", icon(IconName::CircleAlert, theme.warning)),
        SessionState::Done if unseen.get().is_some() => {
            ("unseen", icon(IconName::CircleCheck, theme.success))
        }
        SessionState::Done => ("done", icon(IconName::Check, theme.muted_foreground)),
        SessionState::Failed => ("failed", icon(IconName::CircleX, theme.danger)),
    }
}

fn ago(then: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let minutes = (now - then).num_minutes().max(0);
    match minutes {
        0 => "now".into(),
        1..60 => format!("{minutes}m"),
        60..1440 => format!("{}h", minutes / 60),
        _ => format!("{}d", minutes / 1440),
    }
}

fn color(text: &str) -> Option<Hsla> {
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6)?;
    Some(rgb(u32::from_str_radix(digits, 16).ok()?).into())
}

impl Workspace {
    /// Asks Claude Code for the history of the folders of `owners`, in the
    /// account of each.
    pub(super) fn read_past_sessions(&self, owners: Vec<Owner>, cx: &mut Context<Self>) {
        let mut by_launch: HashMap<Launch, Vec<PathBuf>> = HashMap::new();
        for owner in &owners {
            if let Some(folder) = self.folder(owner).filter(|folder| folder.is_dir()) {
                // The history depends only on how Claude Code runs.
                let launch = Launch {
                    folders: Vec::new(),
                    ..self.launch(owner)
                };
                let folders = by_launch.entry(launch).or_default();
                if !folders.contains(&folder) {
                    folders.push(folder);
                }
            }
        }
        for (launch, folders) in by_launch {
            self.read_past_sessions_of(&launch, folders, cx);
        }
    }

    fn read_past_sessions_of(
        &self,
        launch: &Launch,
        folders: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let sessions = self.services.claude.past_sessions(launch, folders);
        let sessions = cx.background_executor().spawn(sessions);
        cx.spawn(async move |this, cx| {
            let sessions = sessions.await;
            // The window is closing if this fails.
            let _ = this.update(cx, |this, cx| match sessions {
                Ok(history) => {
                    this.features = history.features;
                    this.past.extend(history.sessions);
                    cx.notify();
                }
                Err(failure) => {
                    eprintln!("cannot list past sessions: {failure}");
                    this.notice(
                        format!("Past sessions do not show: {}", failure.message),
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    /// The running and past sessions of a project or bot, newest first.
    pub(super) fn session_rows(&self, owner: &Owner, cx: &App) -> Vec<SessionRow> {
        let of_bots: HashSet<&String> = self
            .state
            .bots
            .iter()
            .flat_map(|bot| bot.primary_session.iter().chain(&bot.older_sessions))
            .collect();
        let belongs = |id: &String| match owner {
            Owner::Project(_) => !of_bots.contains(id),
            Owner::Bot(bot) => self.state.bot(bot).is_some_and(|bot| {
                bot.primary_session.as_ref() == Some(id) || bot.older_sessions.contains(id)
            }),
        };
        let past = self.folder(owner).and_then(|folder| self.past.get(&folder));
        let mut rows: Vec<_> = past
            .into_iter()
            .flatten()
            .filter(|session| belongs(&session.id))
            .map(|session| SessionRow {
                id: session.id.clone(),
                title: session
                    .title
                    .clone()
                    .unwrap_or_else(|| "Untitled session".into()),
                last_activity: session.updated_at,
                state: SessionState::Idle,
                unseen: Unseen::default(),
                home: false,
            })
            .collect();
        // A session that does not run any more is not in the list as running.
        let running = self.chats.iter().filter(|chat| {
            chat.owner == *owner && (Self::is_running(chat, cx) || !Layout::is_unstarted(&chat.id))
        });
        for chat in running {
            let session = chat.session.read(cx);
            let known = rows.iter().position(|row| row.id == chat.id);
            let known = known.map(|index| rows.remove(index));
            let past = past.and_then(|past| past.iter().find(|it| it.id == chat.id));
            let title = session
                .title()
                .or_else(|| past?.title.as_deref())
                .or_else(|| session.first_message())
                .unwrap_or("New session")
                .to_owned();
            rows.push(SessionRow {
                id: chat.id.clone(),
                title,
                last_activity: session
                    .last_activity()
                    .or(known.and_then(|row| row.last_activity)),
                state: session.chat().state(),
                unseen: chat.unseen,
                home: false,
            });
        }
        // A new session without a time goes first.
        rows.sort_by_key(|row| {
            std::cmp::Reverse(row.last_activity.unwrap_or(DateTime::<Utc>::MAX_UTC))
        });
        rows
    }

    pub(super) fn session_title(&self, owner: &Owner, id: &str, cx: &App) -> String {
        self.session_rows(owner, cx)
            .into_iter()
            .find(|row| row.id == id)
            .map_or_else(|| "New session".into(), |row| row.title)
    }

    fn is_active(&self, id: &str) -> bool {
        matches!(
            self.active_tab(),
            Some(state::Tab::Chat { session_id, .. }) if session_id == id
        )
    }

    fn section(
        &self,
        title: &'static str,
        icon: gpui_kit_assets::IconName,
        cx: &Context<Self>,
    ) -> Div {
        h_flex()
            .gap_2()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(Icon::new(icon).xsmall())
            .child(div().flex_1().child(title))
    }

    fn row(&self, active: bool, cx: &Context<Self>) -> Div {
        h_flex()
            .gap_2()
            .px_2()
            .py_1()
            .min_w_0()
            .text_sm()
            .rounded(cx.theme().radius)
            .cursor_pointer()
            .when(active, |row| row.bg(cx.theme().sidebar_accent))
            .hover(|row| row.bg(cx.theme().sidebar_accent))
    }

    fn render_sessions(
        &self,
        owner: &Owner,
        rows: Vec<SessionRow>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let now = Utc::now();
        let unfolded = self.unfolded.contains(owner);
        let hidden = if unfolded {
            0
        } else {
            rows.len().saturating_sub(MAX_SESSIONS)
        };
        let shown = rows.len() - hidden;
        let folder_owner = owner.clone();
        // The tree hangs from the middle of the chevron, or of the avatar.
        let trunk = match owner {
            Owner::Project(_) => px(14.),
            Owner::Bot(_) => px(22.),
        };
        let branch = |last: bool| branch(trunk, last, cx.theme().border);
        // Apart from the bot or project above, whose row also highlights.
        v_flex()
            .mt_0p5()
            .children(
                rows.into_iter()
                    .take(shown)
                    .enumerate()
                    .map(|(index, row)| {
                        let (owner, id) = (owner.clone(), row.id.clone());
                        let selector = format!("session-{}", row.id);
                        let (name, icon) = match self.busy.contains(&row.id) {
                            true => ("busy", Spinner::new().xsmall().into_any_element()),
                            false => match state_icon(row.state, row.unseen, cx) {
                                ("idle" | "done", _) if row.home => {
                                    let home = Icon::new(gpui_kit_assets::IconName::House);
                                    let home =
                                        home.xsmall().text_color(cx.theme().muted_foreground);
                                    ("home", home.into_any_element())
                                }
                                sign => sign,
                            },
                        };
                        let menu = self.session_items(&owner, &row.id, cx);
                        let dropdown = menu.clone();
                        let menu_id = SharedString::from(format!("session-menu-{}", row.id));
                        let menu_selector = menu_id.to_string();
                        let sign_selector = format!("{name}-{}", row.id);
                        let sign = div()
                            .flex_none()
                            .debug_selector(move || sign_selector)
                            .child(icon);
                        let row_item = self
                            .row(self.is_active(&row.id), cx)
                            .flex_1()
                            .id(SharedString::from(selector.clone()))
                            .debug_selector(move || selector)
                            .child(sign)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .when(row.unseen.get().is_some(), |title| {
                                        title.font_weight(gpui::FontWeight::SEMIBOLD)
                                    })
                                    .child(row.title),
                            )
                            .children(
                                row.last_activity
                                    .map(|time| self.render_time(time, now, cx)),
                            )
                            // Its actions wait for the first message.
                            .child(
                                div()
                                    .debug_selector(move || menu_selector)
                                    // Otherwise the click also opens the session.
                                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .child(
                                        Button::new(menu_id)
                                            .ghost()
                                            .xsmall()
                                            .icon(IconName::Ellipsis)
                                            .dropdown_menu(move |it, _, _| dropdown(it)),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_chat(owner.clone(), id.clone(), window, cx);
                            }))
                            .context_menu(move |it, _, _| menu(it));
                        h_flex()
                            .gap_1()
                            .child(branch(hidden == 0 && index + 1 == shown))
                            // Apart from the next row, while the tree line
                            // runs on through the gap.
                            .child(div().flex_1().min_w_0().py(px(1.)).child(row_item))
                    }),
            )
            .when(hidden > 0, |list| {
                list.child(
                    h_flex().gap_1().child(branch(true)).child(
                        Button::new(SharedString::from(format!("more-{owner:?}")))
                            .link()
                            .xsmall()
                            .label(format!("Show {hidden} more"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.unfolded.insert(folder_owner.clone());
                                cx.notify();
                            })),
                    ),
                )
            })
    }

    fn render_time(
        &self,
        time: DateTime<Utc>,
        now: DateTime<Utc>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex_none()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(ago(time, now))
    }

    /// An item that toggles notifications, for the menus of projects and bots.
    fn mute_item(
        &self,
        owner: Owner,
        muted: bool,
        cx: &Context<Self>,
    ) -> impl Fn(PopupMenu) -> PopupMenu + Clone + use<> {
        let this = cx.weak_entity();
        move |menu| {
            let (this, owner) = (this.clone(), owner.clone());
            menu.item(
                PopupMenuItem::new("Mute notifications")
                    .checked(muted)
                    .on_click(move |_, _, cx| {
                        // The window is closing if this fails.
                        let _ = this.update(cx, |this, cx| this.toggle_muted(&owner, cx));
                    }),
            )
        }
    }

    /// The other folders of a project or bot, for its menu: one to add, and
    /// each to remove.
    fn folder_items(
        &self,
        owner: Owner,
        cx: &Context<Self>,
    ) -> impl Fn(PopupMenu) -> PopupMenu + Clone + use<> {
        let this = cx.weak_entity();
        let folders = self.state.folders(&owner).to_vec();
        move |menu| {
            let (adder, owner_to_add) = (this.clone(), owner.clone());
            let menu = menu.separator().label("Other folders");
            let menu = folders.iter().fold(menu, |menu, folder| {
                let (this, owner, folder) = (this.clone(), owner.clone(), folder.clone());
                let label = format!("Remove {}", folder.display());
                menu.item(PopupMenuItem::new(label).on_click(move |_, _, cx| {
                    // The window is closing if this fails.
                    let _ = this.update(cx, |this, cx| this.remove_folder(&owner, &folder, cx));
                }))
            });
            menu.item(
                PopupMenuItem::new("Add folder…").on_click(move |_, window, cx| {
                    let owner = owner_to_add.clone();
                    // The window is closing if this fails.
                    let _ = adder.update(cx, |this, cx| this.pick_folders(owner, window, cx));
                }),
            )
        }
    }

    /// The accounts to choose from, for the menus of projects and bots. None
    /// shows until the user adds an account.
    fn account_items(
        &self,
        owner: Owner,
        cx: &Context<Self>,
    ) -> impl Fn(PopupMenu) -> PopupMenu + Clone + use<> {
        let this = cx.weak_entity();
        let chosen = self.state.chosen_account(&owner).map(str::to_owned);
        let default = (self.state.settings.default_account.as_deref())
            .and_then(|id| self.state.settings.account(id))
            .map_or("Claude Code's own".to_owned(), |account| {
                account.name.clone()
            });
        let choices: Vec<(Option<String>, String)> =
            std::iter::once((None, format!("Default ({default})")))
                .chain(
                    (self.state.settings.accounts.iter())
                        .map(|account| (Some(account.id.clone()), account.name.clone())),
                )
                .collect();
        let has_accounts = choices.len() > 1;
        move |menu| {
            if !has_accounts {
                return menu;
            }
            let menu = menu.separator().label("Account");
            choices
                .iter()
                .fold(menu, |menu, (id, label)| {
                    let (this, owner, id) = (this.clone(), owner.clone(), id.clone());
                    menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(id == chosen)
                            .on_click(move |_, _, cx| {
                                // The window is closing if this fails.
                                let _ = this.update(cx, |this, cx| {
                                    this.choose_account(&owner, id.clone(), cx);
                                });
                            }),
                    )
                })
                .separator()
        }
    }

    /// Makes `owner` use `account`. Its open sessions keep theirs.
    pub(super) fn choose_account(
        &mut self,
        owner: &Owner,
        account: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.state.set_account(owner, account);
        self.read_past_sessions(vec![owner.clone()], cx);
        self.switch_accounts(cx);
        self.save(cx);
        cx.notify();
    }

    fn render_project(&self, project: &Project, cx: &Context<Self>) -> impl IntoElement {
        let owner = Owner::Project(project.path.clone());
        let name = project.name();
        let (archived, rows): (Vec<_>, Vec<_>) = self
            .session_rows(&owner, cx)
            .into_iter()
            .partition(|row| project.is_archived(&row.id));
        let needs_you = rows.iter().any(|row| row.state == SessionState::NeedsYou);
        let missing = self.missing_folders.contains(&project.path);
        let show_archived = self.archived_shown.contains(&project.path);
        let (archived_count, archived_path) = (archived.len(), project.path.clone());
        let open = !self.collapsed.contains(&owner);
        let selected = self.active_folder().as_ref() == Some(&project.path);
        let muted_color = cx.theme().muted_foreground;
        let mute = {
            let (folders, accounts, mute) = (
                self.folder_items(owner.clone(), cx),
                self.account_items(owner.clone(), cx),
                self.mute_item(owner.clone(), project.muted, cx),
            );
            move |menu| mute(accounts(folders(menu)))
        };
        let (this, menu_project) = (cx.weak_entity(), project.clone());
        let (clicked, started, removed) = (owner.clone(), owner.clone(), project.clone());
        let path = project.path.clone();
        let [
            project_id,
            sign_id,
            new_id,
            warning_id,
            remove_id,
            archived_id,
        ] = [
            "project",
            "project-needs-you",
            "new-session",
            "missing",
            "remove-missing",
            "archived",
        ]
        .map(|part| format!("{part}-{name}"));
        let chevron = if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        v_flex()
            .child(
                self.row(false, cx)
                    .id(SharedString::from(format!("project-{}", path.display())))
                    .debug_selector(move || project_id)
                    .child(Icon::new(chevron).xsmall().text_color(muted_color))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(selected, |name| {
                                name.font_weight(gpui::FontWeight::SEMIBOLD)
                            })
                            .child(name),
                    )
                    .when(needs_you, |row| {
                        row.child(
                            div().debug_selector(move || sign_id).child(
                                Icon::new(IconName::CircleAlert)
                                    .xsmall()
                                    .text_color(cx.theme().warning),
                            ),
                        )
                    })
                    .when(!missing, |row| {
                        row.child(
                            div().debug_selector(move || new_id).child(
                                Button::new(SharedString::from(format!("new-{}", path.display())))
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Plus)
                                    .tooltip("New session")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        cx.stop_propagation();
                                        this.new_chat(started.clone(), window, cx);
                                    })),
                            ),
                        )
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if !this.collapsed.remove(&clicked) {
                            this.collapsed.insert(clicked.clone());
                        }
                        if let Owner::Project(path) = &clicked {
                            this.show_project(path.clone(), window, cx);
                        }
                        cx.notify();
                    }))
                    .context_menu(move |menu, _, _| {
                        let (this, project) = (this.clone(), menu_project.clone());
                        mute(menu).item(PopupMenuItem::new("Remove project…").on_click(
                            move |_, window, cx| {
                                // The window is closing if this fails.
                                let _ = this.update(cx, |this, cx| {
                                    this.ask_remove_project(&project, window, cx);
                                });
                            },
                        ))
                    }),
            )
            .when(missing, |item| {
                item.child(
                    h_flex()
                        .debug_selector(move || warning_id)
                        .pl_6()
                        .gap_2()
                        .text_xs()
                        .text_color(cx.theme().warning)
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .child("The folder does not exist"),
                        )
                        .child(
                            div().flex_none().debug_selector(move || remove_id).child(
                                Button::new(SharedString::from(format!(
                                    "remove-{}",
                                    removed.path.display()
                                )))
                                .link()
                                .xsmall()
                                .label("Remove")
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.ask_remove_project(&removed, window, cx);
                                    },
                                )),
                            ),
                        ),
                )
            })
            .when(open, |item| {
                item.child(self.render_sessions(&owner, rows, cx))
            })
            .when(open && archived_count > 0, |item| {
                let label = if show_archived {
                    "Hide archived chats".into()
                } else {
                    format!("Archived chats ({archived_count})")
                };
                item.child(
                    h_flex().pl_4().child(
                        div().debug_selector(move || archived_id).child(
                            Button::new(SharedString::from(format!(
                                "archived-{}",
                                project.path.display()
                            )))
                            .link()
                            .xsmall()
                            .label(label)
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if !this.archived_shown.remove(&archived_path) {
                                        this.archived_shown.insert(archived_path.clone());
                                    }
                                    cx.notify();
                                },
                            )),
                        ),
                    ),
                )
            })
            .when(open && show_archived, |item| {
                item.child(self.render_sessions(&owner, archived, cx))
            })
    }

    fn render_avatar(&self, bot: &Bot, cx: &Context<Self>) -> AnyElement {
        let avatar = bot.avatar.as_deref().unwrap_or_default().trim();
        let color = color(avatar);
        if avatar.is_empty() {
            return render_identicon(&Identicon::of(&bot.name), cx).into_any_element();
        }
        let text: String = match color {
            None => avatar.chars().take(2).collect(),
            Some(_) => bot.name.chars().take(1).collect::<String>().to_uppercase(),
        };
        h_flex()
            .flex_none()
            .size(px(28.))
            .justify_center()
            .rounded_full()
            .bg(color.unwrap_or(cx.theme().muted))
            .when(color.is_some(), |avatar| avatar.text_color(gpui::white()))
            .child(text)
            .into_any_element()
    }

    fn render_bot(&self, bot: &Bot, cx: &Context<Self>) -> impl IntoElement {
        let owner = Owner::Bot(bot.id.clone());
        let chat = self.chats.iter().rev().find(|chat| chat.owner == owner);
        let rows = self.session_rows(&owner, cx);
        let now = Utc::now();
        let last_activity = rows.first().and_then(|row| row.last_activity);
        let summary = chat
            .and_then(|chat| {
                chat.session
                    .read(cx)
                    .chat()
                    .last_agent_text()?
                    .lines()
                    .next()
            })
            .unwrap_or_else(|| bot.role_excerpt())
            .to_owned();
        // A bot has its avatar, so only a state worth telling adds a sign.
        let sign = chat.and_then(|chat| {
            let state = chat.session.read(cx).chat().state();
            (state != SessionState::Idle).then(|| state_icon(state, chat.unseen, cx))
        });
        // Also while a file of the bot shows, or nothing.
        let layout = &self.state.layout;
        let active = layout.section == Section::Bots && layout.bot.as_ref() == Some(&bot.id);
        let (id, name) = (bot.id.clone(), bot.name.clone());
        // The home chat goes first, then the others, newest first.
        let (mut home, others): (Vec<_>, Vec<_>) = rows
            .into_iter()
            .partition(|row| bot.primary_session.as_ref() == Some(&row.id));
        for row in &mut home {
            row.title = "Home Chat".into();
            row.home = true;
        }
        let open = !self.collapsed.contains(&owner);
        let mute = {
            let (folders, accounts, mute) = (
                self.folder_items(owner.clone(), cx),
                self.account_items(owner.clone(), cx),
                self.mute_item(owner.clone(), bot.muted, cx),
            );
            move |menu| mute(accounts(folders(menu)))
        };
        let this = cx.weak_entity();
        let menu_id = bot.id.clone();
        let menu = move |menu: PopupMenu| {
            type Action = fn(&mut Workspace, &str, &mut gpui::Window, &mut Context<Workspace>);
            let item = |label: &'static str, action: Action| {
                let (this, id) = (this.clone(), menu_id.clone());
                PopupMenuItem::new(label).on_click(move |_, window, cx| {
                    // The window is closing if this fails.
                    let _ = this.update(cx, |this, cx| action(this, &id, window, cx));
                })
            };
            let menu = menu
                .item(item("New chat", |this, id, window, cx| {
                    this.new_chat(Owner::Bot(id.to_owned()), window, cx);
                }))
                .item(item("Edit bot…", |this, id, window, cx| {
                    this.edit_bot(Some(id.to_owned()), window, cx);
                }));
            mute(menu).item(item("Delete bot…", |this, id, window, cx| {
                this.ask_remove_bot(id, window, cx)
            }))
        };
        let dropdown = menu.clone();
        let bot_selector = format!("bot-{name}");
        let menu_selector = format!("bot-menu-{name}");
        let (fold_selector, folded) = (format!("bot-fold-{name}"), owner.clone());
        v_flex()
            .child(
                self.row(active, cx)
                    .id(SharedString::from(format!("bot-{id}")))
                    .debug_selector(move || bot_selector)
                    .child(self.render_avatar(bot, cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                h_flex()
                                    .gap_2()
                                    .child(div().flex_1().min_w_0().truncate().child(name))
                                    .children(sign.map(|(sign, icon)| {
                                        let selector = format!("{sign}-{id}");
                                        div().debug_selector(move || selector).child(icon)
                                    }))
                                    .children(
                                        last_activity.map(|time| self.render_time(time, now, cx)),
                                    ),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(summary),
                            ),
                    )
                    .child(
                        div()
                            .debug_selector(move || fold_selector)
                            // Otherwise the click also opens the bot.
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation()
                            })
                            .child(
                                Button::new(SharedString::from(format!("bot-fold-{}", bot.id)))
                                    .ghost()
                                    .xsmall()
                                    .icon(match open {
                                        true => IconName::ChevronDown,
                                        false => IconName::ChevronRight,
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        if !this.collapsed.remove(&folded) {
                                            this.collapsed.insert(folded.clone());
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .debug_selector(move || menu_selector)
                            // Otherwise the click also opens the bot.
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation()
                            })
                            .child(
                                Button::new(SharedString::from(format!("bot-menu-{}", bot.id)))
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Ellipsis)
                                    .dropdown_menu(move |it, _, _| dropdown(it)),
                            ),
                    )
                    .on_click(cx.listener({
                        let id = bot.id.clone();
                        move |this, _, window, cx| this.open_bot(&id, window, cx)
                    }))
                    .context_menu(move |it, _, _| menu(it)),
            )
            .when(open, |item| {
                item.child(self.render_sessions(
                    &owner,
                    home.into_iter().chain(others).collect(),
                    cx,
                ))
            })
    }

    fn render_settings_page(&self, page: SettingsPage, cx: &Context<Self>) -> impl IntoElement {
        let name = title(page);
        // The project's page is named after the project.
        let label = match (page, &self.state.layout.project) {
            (SettingsPage::Project, Some(path)) => self.owner_name(&Owner::Project(path.clone())),
            _ => name.into(),
        };
        self.row(self.state.layout.settings_page == page, cx)
            .id(name)
            .debug_selector(move || format!("settings-{name}"))
            .child(label)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.state.layout.settings_page = page;
                this.settings
                    .update(cx, |settings, cx| settings.show(page, cx));
                this.save(cx);
            }))
    }

    pub(super) fn render_sidebar(&self, cx: &Context<Self>) -> impl IntoElement {
        let add = |id: &'static str, tooltip: &'static str| {
            Button::new(id)
                .ghost()
                .xsmall()
                .icon(IconName::Plus)
                .tooltip(tooltip)
        };
        let shown = |id: &'static str, button: Button| {
            div().debug_selector(move || id.into()).child(button)
        };
        let empty = |text: &'static str| {
            div()
                .px_2()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(text)
        };
        let needs_you = self.count(SessionState::NeedsYou, cx);
        let state = &self.state;
        let section = match state.layout.left_tab {
            LeftTab::Bots => v_flex()
                .gap_1()
                .child(
                    self.section("Bots", gpui_kit_assets::IconName::Bot, cx)
                        .child(shown(
                            "add-bot",
                            add("add-bot", "New bot").on_click(
                                cx.listener(|this, _, window, cx| this.edit_bot(None, window, cx)),
                            ),
                        )),
                )
                .when(state.bots.is_empty(), |list| {
                    list.child(empty("No bots yet"))
                })
                .children(state.bots.iter().map(|bot| self.render_bot(bot, cx))),
            LeftTab::Projects => v_flex()
                .gap_1()
                .child(
                    self.section("Projects", gpui_kit_assets::IconName::FolderBookmark, cx)
                        .when(needs_you > 0, |header| {
                            header.child(
                                div()
                                    .debug_selector(move || format!("need-you-{needs_you}"))
                                    .px_2()
                                    .rounded_full()
                                    .bg(cx.theme().warning)
                                    .text_color(cx.theme().background)
                                    .child(needs_you.to_string()),
                            )
                        })
                        .child(shown(
                            "add-project",
                            add("add-project", "Add project").on_click(
                                cx.listener(|this, _, window, cx| this.pick_project(window, cx)),
                            ),
                        )),
                )
                .when(state.projects.is_empty(), |list| {
                    list.child(empty("No projects yet"))
                })
                .children(
                    state
                        .projects
                        .iter()
                        .map(|project| self.render_project(project, cx)),
                ),
            LeftTab::Settings => v_flex()
                .gap_1()
                .child(self.section("Settings", gpui_kit_assets::IconName::Settings, cx))
                .children(PAGES.map(|page| self.render_settings_page(page, cx)))
                .when(self.state.layout.project.is_some(), |list| {
                    list.child(self.section(
                        "Project",
                        gpui_kit_assets::IconName::FolderBookmark,
                        cx,
                    ))
                    .child(self.render_settings_page(SettingsPage::Project, cx))
                }),
        };
        v_flex()
            .id("sidebar")
            .debug_selector(|| "sidebar".into())
            .size_full()
            .overflow_y_scroll()
            .p_3()
            .bg(cx.theme().sidebar)
            .child(section)
    }
}

/// Draws `picture` as GitHub does: filled cells on a light square.
fn render_identicon(picture: &Identicon, cx: &App) -> impl IntoElement {
    let fill = gpui::hsla(picture.hue / 360., 0.55, 0.5, 1.);
    v_flex()
        .debug_selector(|| "identicon".into())
        .flex_none()
        .size(px(28.))
        .p(px(4.))
        .rounded(cx.theme().radius)
        .bg(gpui::hsla(0., 0., 0.94, 1.))
        .children(picture.cells.iter().map(|row| {
            h_flex().children(
                row.iter()
                    .map(|filled| div().size(px(4.)).when(*filled, |cell| cell.bg(fill))),
            )
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_times_and_schedules_in_few_words() {
        let time = |text: &str| text.parse::<DateTime<Utc>>().unwrap();
        let now = time("2026-12-19T12:00:00Z");
        for (then, text) in [
            ("2026-12-19T12:00:30Z", "now"),
            ("2026-12-19T11:01:00Z", "59m"),
            ("2026-12-18T12:01:00Z", "23h"),
            ("2026-12-10T12:00:00Z", "9d"),
        ] {
            assert_eq!(ago(time(then), now), text);
        }
    }

    #[test]
    fn an_avatar_is_a_color_or_text() {
        assert_eq!(color("#ff0000"), Some(rgb(0xff0000).into()));
        assert_eq!(
            [color("🦀"), color("#zz0000"), color("#fff")],
            [None, None, None]
        );
    }
}

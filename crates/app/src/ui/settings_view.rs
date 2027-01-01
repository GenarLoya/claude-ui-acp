//! The pages of the Settings section. Each change applies at once.

use std::path::{Path, PathBuf};

use domain::state::{Appearance, AutoSave, Settings, SettingsPage, ThemeChoice};
use gpui::{
    AnyElement, AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::{
    ActiveTheme as _, Selectable as _, Sizable as _, ThemeMode,
    button::{Button, ButtonVariants as _},
    h_flex,
    input::{Input, InputEvent, InputState},
    searchable_list::SearchableVec,
    select::{Select, SelectEvent, SelectState},
    switch::Switch,
    v_flex,
};

use super::{agents_panel::AgentsPanel, dialogs::field};
use crate::appearance;

/// The first choice of a theme or font, which leaves it to the app.
const DEFAULT_FONT: &str = "Default";

type Choices = SelectState<SearchableVec<SharedString>>;

/// The settings have these values now.
pub struct SettingsChanged(pub Settings);

pub struct SettingsView {
    settings: Settings,
    page: SettingsPage,
    adapter: Entity<InputState>,
    /// The account that the user adds.
    account_name: Entity<InputState>,
    account_folder: Entity<InputState>,
    account_error: Option<SharedString>,
    /// Where the folders of the accounts go that the app makes.
    accounts_root: Option<PathBuf>,
    /// The subagents of the user, and of the project that shows.
    user_agents: Entity<AgentsPanel>,
    project_agents: Entity<AgentsPanel>,
    /// The fonts and sizes of the interface and of code.
    font: Entity<Choices>,
    font_size: Entity<Choices>,
    mono_font: Entity<Choices>,
    mono_font_size: Entity<Choices>,
    /// The shell and font size of new terminals.
    shell: Entity<InputState>,
    terminal_font_size: Entity<Choices>,
    /// The themes that show in light and in dark.
    light_theme: Entity<Choices>,
    dark_theme: Entity<Choices>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<SettingsChanged> for SettingsView {}

impl SettingsView {
    pub fn new(
        settings: Settings,
        page: SettingsPage,
        [user_agents, project_agents]: [Entity<AgentsPanel>; 2],
        accounts_root: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let path = settings.adapter_path.as_ref();
        let path = path.map(|path| path.display().to_string());
        let adapter = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(path.unwrap_or_default())
                .placeholder("claude-agent-acp from PATH, or else npx")
        });
        let subscription = cx.subscribe(&adapter, |this, adapter, event, cx| {
            if matches!(event, InputEvent::Change) {
                let path = adapter.read(cx).value().trim().to_owned();
                let path = Some(path).filter(|path| !path.is_empty());
                this.settings.adapter_path = path.map(Into::into);
                this.changed(cx);
            }
        });
        let mut fonts = cx.text_system().all_font_names();
        fonts.sort_unstable();
        fonts.dedup();
        let fonts = || {
            let fonts = fonts.iter().map(|font| SharedString::from(font.clone()));
            std::iter::once(DEFAULT_FONT.into())
                .chain(fonts)
                .collect::<Vec<_>>()
        };
        let sizes = |range: std::ops::RangeInclusive<u8>| {
            range
                .map(|size| SharedString::from(size.to_string()))
                .collect::<Vec<_>>()
        };
        let current = &settings.appearance;
        let themes = |mode, cx: &Context<Self>| {
            std::iter::once(DEFAULT_FONT.into())
                .chain(appearance::themes(mode, cx))
                .collect::<Vec<_>>()
        };
        let light_theme = choices(
            themes(ThemeMode::Light, cx),
            current.light_theme.as_deref().unwrap_or(DEFAULT_FONT),
            window,
            cx,
        );
        let dark_theme = choices(
            themes(ThemeMode::Dark, cx),
            current.dark_theme.as_deref().unwrap_or(DEFAULT_FONT),
            window,
            cx,
        );
        let font = choices(
            fonts(),
            current.font.as_deref().unwrap_or(DEFAULT_FONT),
            window,
            cx,
        );
        let mono_font = choices(
            fonts(),
            current.mono_font.as_deref().unwrap_or(DEFAULT_FONT),
            window,
            cx,
        );
        let font_size = choices(sizes(10..=24), &current.font_size.to_string(), window, cx);
        let mono_font_size = choices(
            sizes(10..=24),
            &current.mono_font_size.to_string(),
            window,
            cx,
        );
        let light_choice = |appearance: &mut Appearance, value: &str| {
            appearance.light_theme = Some(value.to_owned()).filter(|theme| theme != DEFAULT_FONT);
        };
        let dark_choice = |appearance: &mut Appearance, value: &str| {
            appearance.dark_theme = Some(value.to_owned()).filter(|theme| theme != DEFAULT_FONT);
        };
        let font_choice = |appearance: &mut Appearance, value: &str| {
            appearance.font = Some(value.to_owned()).filter(|font| font != DEFAULT_FONT);
        };
        let mono_choice = |appearance: &mut Appearance, value: &str| {
            appearance.mono_font = Some(value.to_owned()).filter(|font| font != DEFAULT_FONT);
        };
        let size_choice = |appearance: &mut Appearance, value: &str| {
            appearance.font_size = value.parse().unwrap_or(appearance.font_size);
        };
        let mono_size_choice = |appearance: &mut Appearance, value: &str| {
            appearance.mono_font_size = value.parse().unwrap_or(appearance.mono_font_size);
        };
        let _subscriptions = vec![
            subscription,
            follow(&light_theme, light_choice, cx),
            follow(&dark_theme, dark_choice, cx),
            follow(&font, font_choice, cx),
            follow(&mono_font, mono_choice, cx),
            follow(&font_size, size_choice, cx),
            follow(&mono_font_size, mono_size_choice, cx),
        ];
        let shell = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(settings.terminal.shell.clone().unwrap_or_default())
                .placeholder(if cfg!(windows) {
                    "PowerShell"
                } else {
                    "Your login shell"
                })
        });
        let terminal_font_size = choices(
            sizes(10..=24),
            &settings.terminal.font_size.to_string(),
            window,
            cx,
        );
        let mut _subscriptions = _subscriptions;
        _subscriptions.push(cx.subscribe(&shell, |this, shell, event, cx| {
            if matches!(event, InputEvent::Change) {
                let shell = shell.read(cx).value().trim().to_owned();
                this.settings.terminal.shell = Some(shell).filter(|shell| !shell.is_empty());
                this.changed(cx);
            }
        }));
        _subscriptions.push(cx.subscribe(
            &terminal_font_size,
            |this, _, SelectEvent::Confirm(value), cx| {
                if let Some(size) = value.as_ref().and_then(|value| value.parse().ok()) {
                    this.settings.terminal.font_size = size;
                    this.changed(cx);
                }
            },
        ));
        let account_name = cx.new(|cx| InputState::new(window, cx).placeholder("Work"));
        let account_folder = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Empty for a new one, or a folder that Orca made")
        });
        Self {
            settings,
            page,
            adapter,
            account_name,
            account_folder,
            account_error: None,
            accounts_root,
            user_agents,
            project_agents,
            font,
            font_size,
            mono_font,
            mono_font_size,
            shell,
            terminal_font_size,
            light_theme,
            dark_theme,
            _subscriptions,
        }
    }

    fn add_account(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.account_name.read(cx).value().to_string();
        let folder = self.account_folder.read(cx).value().trim().to_owned();
        let folder = match (folder.is_empty(), &self.accounts_root) {
            (true, Some(root)) => root.join(self.settings.next_account_id()),
            _ => PathBuf::from(folder),
        };
        match self.settings.save_account(None, &name, folder) {
            Ok(_) => {
                self.account_error = None;
                for input in [&self.account_name, &self.account_folder] {
                    input.update(cx, |input, cx| input.set_value("", window, cx));
                }
                self.changed(cx);
            }
            Err(error) => {
                self.account_error = Some(error.to_string().into());
                cx.notify();
            }
        }
    }

    fn render_accounts(&self, cx: &Context<Self>) -> AnyElement {
        let settings = &self.settings;
        let choice = |id: Option<String>, label: SharedString| {
            let selected = settings.default_account == id;
            let selector = format!("default-account-{label}");
            div().debug_selector(move || selector).child(
                Button::new(SharedString::from(format!("default-account-{label}")))
                    .label(label)
                    .small()
                    .map(|button| match selected {
                        true => button.selected(true),
                        false => button.ghost(),
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.set_default_account(id.clone(), cx);
                    })),
            )
        };
        let defaults = std::iter::once(choice(None, "Claude Code's own".into())).chain(
            (settings.accounts.iter())
                .map(|account| choice(Some(account.id.clone()), account.name.clone().into())),
        );
        let rows = settings.accounts.iter().map(|account| {
            let id = account.id.clone();
            h_flex()
                .debug_selector({
                    let name = account.name.clone();
                    move || format!("account-{name}")
                })
                .gap_2()
                .child(
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .child(account.name.clone())
                        .child(
                            div()
                                .text_xs()
                                .truncate()
                                .text_color(cx.theme().muted_foreground)
                                .child(account.folder.display().to_string()),
                        ),
                )
                .child({
                    let selector = format!("remove-{id}");
                    div().debug_selector(move || selector).child(
                        Button::new(SharedString::from(format!("remove-{id}")))
                            .label("Remove")
                            .small()
                            .ghost()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.settings.remove_account(&id);
                                this.changed(cx);
                            })),
                    )
                })
        });
        let muted = |text: &'static str| {
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(text)
        };
        v_flex()
            .gap_4()
            .child(field(
                "Default account",
                h_flex().flex_wrap().gap_1().children(defaults),
                cx,
            ))
            .child(muted(
                "Projects and bots use the default account unless they choose another in \
                 their menu. Open sessions keep the account that they started with.",
            ))
            .child(v_flex().gap_2().children(rows))
            .child(
                v_flex()
                    .gap_2()
                    .child(field("Name", Input::new(&self.account_name), cx))
                    .child(field("Folder", Input::new(&self.account_folder), cx))
                    .children(self.account_error.clone().map(|error| {
                        div()
                            .debug_selector(|| "account-error".into())
                            .text_xs()
                            .text_color(cx.theme().danger)
                            .child(error)
                    }))
                    .child(
                        div().debug_selector(|| "add-account".into()).child(
                            Button::new("add-account")
                                .label("Add account")
                                .small()
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.add_account(window, cx);
                                })),
                        ),
                    ),
            )
            .child(muted(
                "An account only changes the login: skills, agents, commands, plugins, \
                 settings and history stay those of ~/.claude. A new account asks to log in \
                 in the chat.",
            ))
            .into_any_element()
    }

    fn change_appearance(&mut self, edit: impl FnOnce(&mut Appearance), cx: &mut Context<Self>) {
        edit(&mut self.settings.appearance);
        appearance::apply(&self.settings.appearance, cx);
        self.changed(cx);
    }

    fn render_appearance(&self, cx: &Context<Self>) -> AnyElement {
        let current = self.settings.appearance.theme;
        let themes = [
            (ThemeChoice::System, "System"),
            (ThemeChoice::Light, "Light"),
            (ThemeChoice::Dark, "Dark"),
        ]
        .map(|(theme, label)| {
            let id = format!("theme-{label}");
            let selector = id.clone();
            div().debug_selector(move || selector).child(
                Button::new(SharedString::from(id))
                    .label(label)
                    .small()
                    .map(|button| match theme == current {
                        true => button.selected(true),
                        false => button.ghost(),
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.change_appearance(|appearance| appearance.theme = theme, cx);
                    })),
            )
        });
        let font = |id: &'static str, font: &Entity<Choices>, size: &Entity<Choices>| {
            h_flex()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .debug_selector(move || id.into())
                        .child(Select::new(font).id(id)),
                )
                .child(
                    div()
                        .w(px(88.))
                        .debug_selector(move || format!("{id}-size"))
                        .child(Select::new(size).id(format!("{id}-size"))),
                )
        };
        let theme = |id: &'static str, list: &Entity<Choices>| {
            div()
                .debug_selector(move || id.into())
                .child(Select::new(list).id(id))
        };
        v_flex()
            .gap_4()
            .child(field("Theme", h_flex().gap_1().children(themes), cx))
            .child(field(
                "Light theme",
                theme("light-theme", &self.light_theme),
                cx,
            ))
            .child(field(
                "Dark theme",
                theme("dark-theme", &self.dark_theme),
                cx,
            ))
            .child(field("Font", font("font", &self.font, &self.font_size), cx))
            .child(field(
                "Code font",
                font("mono-font", &self.mono_font, &self.mono_font_size),
                cx,
            ))
            .into_any_element()
    }

    pub fn show(&mut self, page: SettingsPage, cx: &mut Context<Self>) {
        self.page = page;
        cx.notify();
    }

    /// Runs the projects and bots without an account of their own in `id`.
    pub fn set_default_account(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.settings.set_default_account(id);
        self.changed(cx);
    }

    fn changed(&self, cx: &mut Context<Self>) {
        cx.emit(SettingsChanged(self.settings.clone()));
        cx.notify();
    }

    fn render_notifications(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let switches = NOTIFICATIONS.map(|(id, label, choice)| {
            let checked = *choice(&mut self.settings);
            div().debug_selector(move || id.into()).child(
                Switch::new(id)
                    .checked(checked)
                    .label(label)
                    .on_click(cx.listener(move |this, checked: &bool, _, cx| {
                        *choice(&mut this.settings) = *checked;
                        this.changed(cx);
                    })),
            )
        });
        v_flex()
            .gap_4()
            .child(field(
                "Notify me when",
                v_flex().gap_2().children(switches),
                cx,
            ))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Mute a single project or bot from its menu in the sidebar."),
            )
            .into_any_element()
    }

    fn render_claude_code(&self, cx: &Context<Self>) -> AnyElement {
        let path = self.settings.adapter_path.as_deref();
        let missing = path.filter(|path| !is_command(path));
        v_flex()
            .gap_1()
            .child(field("Adapter", Input::new(&self.adapter), cx))
            .children(missing.map(|_| {
                div()
                    .debug_selector(|| "adapter-missing".into())
                    .text_xs()
                    .text_color(cx.theme().warning)
                    .child("There is no file at this path")
            }))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        "The program that connects the app with Claude Code. Open sessions \
                         keep the one that they started with.",
                    ),
            )
            .child(
                div().debug_selector(|| "app-tools".into()).pt_4().child(
                    Switch::new("app-tools")
                        .checked(self.settings.app_tools)
                        .label("Let Claude use the app")
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.settings.app_tools = *checked;
                            this.changed(cx);
                        })),
                ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(
                        "Claude can open terminals, chats and boards here. Its commands in a \
                         terminal have all your rights, and the mode of the chat decides if they \
                         ask first. sudo asks you for the password, but remembers it for some \
                         minutes in the same terminal. New chats follow a change.",
                    ),
            )
            .into_any_element()
    }

    fn render_editor(&self, cx: &Context<Self>) -> AnyElement {
        let current = self.settings.auto_save;
        let modes = [
            (AutoSave::Off, "Off", "Files save only with Ctrl+S."),
            (
                AutoSave::AfterDelay,
                "After delay",
                "A file saves a second after the last change.",
            ),
            (
                AutoSave::OnFocusChange,
                "On focus change",
                "A file saves when its editor loses the focus.",
            ),
            (
                AutoSave::OnWindowChange,
                "On window change",
                "Files save when the window loses the focus.",
            ),
        ];
        let note = modes
            .iter()
            .find(|(mode, ..)| *mode == current)
            .map_or("", |(.., note)| note);
        let buttons = modes.map(|(mode, label, _)| {
            let id = format!("auto-save-{label}");
            let selector = id.clone();
            div().debug_selector(move || selector).child(
                Button::new(SharedString::from(id))
                    .label(label)
                    .small()
                    .map(|button| match mode == current {
                        true => button.selected(true),
                        false => button.ghost(),
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.auto_save = mode;
                        this.changed(cx);
                        cx.notify();
                    })),
            )
        });
        v_flex()
            .gap_2()
            .child(div().text_sm().child("Auto save"))
            .child(h_flex().gap_1().children(buttons))
            .child(
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(note),
            )
            .into_any_element()
    }

    fn render_terminal(&self, cx: &Context<Self>) -> AnyElement {
        let note = |text: &'static str| {
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(text)
        };
        v_flex()
            .gap_3()
            .child(
                v_flex()
                    .gap_1()
                    .child(
                        div()
                            .debug_selector(|| "terminal-shell".into())
                            .child(field("Shell", Input::new(&self.shell), cx)),
                    )
                    .child(note(
                        "The program and its arguments, like `pwsh -NoLogo`. Empty is the \
                         platform's shell.",
                    )),
            )
            .child(
                div()
                    .debug_selector(|| "terminal-font-size".into())
                    .child(field(
                        "Font size",
                        Select::new(&self.terminal_font_size).id("terminal-font-size"),
                        cx,
                    )),
            )
            .child(note("Changes apply to the terminals that open after them."))
            .into_any_element()
    }
}

/// A list to pick one of `items` from, with `selected` picked.
fn choices(
    items: Vec<SharedString>,
    selected: &str,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Entity<Choices> {
    let selected = SharedString::from(selected.to_owned());
    cx.new(|cx| {
        let searchable = items.len() > 20;
        let mut state =
            SelectState::new(SearchableVec::new(items), None, window, cx).searchable(searchable);
        state.set_selected_value(&selected, window, cx);
        state
    })
}

/// Applies what the user picks in `list` to the appearance.
fn follow(
    list: &Entity<Choices>,
    choice: fn(&mut Appearance, &str),
    cx: &mut Context<SettingsView>,
) -> Subscription {
    cx.subscribe(list, move |this, _, SelectEvent::Confirm(value), cx| {
        if let Some(value) = value {
            this.change_appearance(|appearance| choice(appearance, value), cx);
        }
    })
}

/// A bare name is looked up in PATH when it runs.
fn is_command(path: &Path) -> bool {
    path.is_file() || path.components().count() == 1
}

/// The title of a page, in the sidebar and above the page.
pub fn title(page: SettingsPage) -> &'static str {
    match page {
        SettingsPage::Appearance => "Appearance",
        SettingsPage::Notifications => "Notifications",
        SettingsPage::ClaudeCode => "Claude Code",
        SettingsPage::Accounts => "Accounts",
        SettingsPage::Subagents => "Subagents",
        SettingsPage::Project => "Project",
        SettingsPage::Terminal => "Terminal",
        SettingsPage::Editor => "Editor",
    }
}

type Choice = fn(&mut Settings) -> &mut bool;

const NOTIFICATIONS: [(&str, &str, Choice); 4] = [
    ("notify-needs-you", "A session needs you", |settings| {
        &mut settings.notify_needs_you
    }),
    ("notify-done", "A session is done", |settings| {
        &mut settings.notify_done
    }),
    ("notify-failed", "A session failed", |settings| {
        &mut settings.notify_failed
    }),
    ("notify-claude", "Claude sends one itself", |settings| {
        &mut settings.notify_claude
    }),
];

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = match self.page {
            SettingsPage::Appearance => self.render_appearance(cx),
            SettingsPage::Notifications => self.render_notifications(cx),
            SettingsPage::ClaudeCode => self.render_claude_code(cx),
            SettingsPage::Accounts => self.render_accounts(cx),
            SettingsPage::Terminal => self.render_terminal(cx),
            SettingsPage::Editor => self.render_editor(cx),
            SettingsPage::Subagents => div()
                .debug_selector(|| "user-agents".into())
                .child(self.user_agents.clone())
                .into_any_element(),
            SettingsPage::Project => div()
                .debug_selector(|| "project-agents".into())
                .child(self.project_agents.clone())
                .into_any_element(),
        };
        div()
            .id("settings-view")
            .debug_selector(|| "settings-view".into())
            .size_full()
            .overflow_y_scroll()
            .p_6()
            .child(
                v_flex()
                    .max_w(px(640.))
                    .gap_4()
                    .child(div().text_lg().child(title(self.page)))
                    .child(page),
            )
    }
}

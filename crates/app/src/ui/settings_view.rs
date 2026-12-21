//! The pages of the Settings section. Each change applies at once.

use std::path::Path;

use domain::state::{Appearance, Settings, SettingsPage, ThemeChoice};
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
    /// The subagents of the user, and of the project that shows.
    user_agents: Entity<AgentsPanel>,
    project_agents: Entity<AgentsPanel>,
    /// The fonts and sizes of the interface and of code.
    font: Entity<Choices>,
    font_size: Entity<Choices>,
    mono_font: Entity<Choices>,
    mono_font_size: Entity<Choices>,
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
        Self {
            settings,
            page,
            adapter,
            user_agents,
            project_agents,
            font,
            font_size,
            mono_font,
            mono_font_size,
            light_theme,
            dark_theme,
            _subscriptions,
        }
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
        SettingsPage::Subagents => "Subagents",
        SettingsPage::Project => "Project",
    }
}

type Choice = fn(&mut Settings) -> &mut bool;

const NOTIFICATIONS: [(&str, &str, Choice); 3] = [
    ("notify-needs-you", "A session needs you", |settings| {
        &mut settings.notify_needs_you
    }),
    ("notify-done", "A session is done", |settings| {
        &mut settings.notify_done
    }),
    ("notify-failed", "A session failed", |settings| {
        &mut settings.notify_failed
    }),
];

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let page = match self.page {
            SettingsPage::Appearance => self.render_appearance(cx),
            SettingsPage::Notifications => self.render_notifications(cx),
            SettingsPage::ClaudeCode => self.render_claude_code(cx),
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

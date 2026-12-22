//! The status bar: the default account, its usage limits and the running sessions.

use std::{collections::HashSet, path::PathBuf};

use chrono::{Local, Utc};
use domain::{
    chat::SessionState,
    state::{LeftTab, SettingsPage},
    usage::{UsageLevel, UsageWindow, countdown},
};
use gpui::{
    Anchor, AnyElement, App, Context, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px, relative,
};
use gpui_component::{
    ActiveTheme as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    popover::Popover,
    status_bar::StatusBar,
    tooltip::Tooltip,
    v_flex,
};

use super::Workspace;
use crate::session::Phase;

const METER_WIDTH: f32 = 36.;
/// The account of Claude Code itself, which runs whatever has no other.
const OWN_ACCOUNT: &str = "Claude Code's own";

impl Workspace {
    fn refresh_usage(&mut self, cx: &mut Context<Self>) {
        // The limits belong to the account, so one session of each account reads them.
        let mut read = HashSet::new();
        for chat in &self.chats {
            let session = chat.session.read(cx);
            if *session.phase() == Phase::Open && read.insert(chat.account.clone()) {
                session.refresh_usage();
            }
        }
        if read.is_empty() {
            self.notice("Open a session to read the usage limits", cx);
        }
    }

    /// The folder of the account that runs the projects and bots without one of their own.
    fn default_folder(&self) -> Option<PathBuf> {
        let settings = &self.state.settings;
        (settings.default_account.as_deref())
            .and_then(|id| settings.account(id))
            .map(|account| account.folder.clone())
    }

    /// Makes `id` the default account.
    fn choose_default_account(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.settings
            .update(cx, |settings, cx| settings.set_default_account(id, cx));
    }

    fn manage_accounts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let page = SettingsPage::Accounts;
        self.state.layout.settings_page = page;
        self.state.layout.left_visible = true;
        self.settings
            .update(cx, |settings, cx| settings.show(page, cx));
        self.show_section(LeftTab::Settings, window, cx);
        self.save(cx);
    }

    /// The default account, which opens the accounts and their limits.
    fn render_accounts(&self, cx: &Context<Self>) -> impl IntoElement {
        let settings = &self.state.settings;
        let accounts: Vec<(Option<String>, SharedString, Option<Vec<UsageWindow>>)> =
            std::iter::once((None, OWN_ACCOUNT.into(), self.usage.get(&None).cloned()))
                .chain(settings.accounts.iter().map(|account| {
                    let usage = self.usage.get(&Some(account.folder.clone())).cloned();
                    (Some(account.id.clone()), account.name.clone().into(), usage)
                }))
                .collect();
        let chosen = settings.default_account.clone();
        let name = (accounts.iter())
            .find(|(id, ..)| *id == chosen)
            .map_or(OWN_ACCOUNT.into(), |(_, name, _)| name.clone());
        let this = cx.weak_entity();
        div().debug_selector(|| "accounts".into()).child(
            Popover::new("accounts")
                .anchor(Anchor::BottomLeft)
                .trigger(
                    Button::new("accounts-button")
                        .ghost()
                        .xsmall()
                        .label(name)
                        .icon(IconName::ChevronUp),
                )
                .content(move |_, _, cx| {
                    let popover = cx.entity();
                    let rows = accounts.iter().map(|(id, name, usage)| {
                        let key = id.as_deref().unwrap_or("own");
                        let (this, popover, id) = (this.clone(), popover.clone(), id.clone());
                        h_flex()
                            .id(SharedString::from(format!("account-choice-{key}")))
                            .debug_selector({
                                let key = key.to_owned();
                                move || format!("account-choice-{key}")
                            })
                            .gap_3()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .hover(|row| row.bg(cx.theme().secondary_hover))
                            .child(div().w_4().children(
                                (id == chosen).then(|| Icon::new(IconName::Check).xsmall()),
                            ))
                            .child(div().flex_1().truncate().child(name.clone()))
                            .child(match usage.as_deref() {
                                Some([_, ..]) => v_flex()
                                    .gap_1()
                                    .children(usage.iter().flatten().map(|window| {
                                        render_window(window, &format!("{key}-"), cx)
                                    }))
                                    .into_any_element(),
                                _ => div()
                                    .debug_selector({
                                        let key = key.to_owned();
                                        move || format!("no-usage-{key}")
                                    })
                                    .text_color(cx.theme().muted_foreground)
                                    .child("Usage unavailable")
                                    .into_any_element(),
                            })
                            .on_click(move |_, window, cx| {
                                popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                                this.update(cx, |this, cx| {
                                    this.choose_default_account(id.clone(), cx);
                                })
                                .ok();
                            })
                    });
                    let manage = {
                        let (this, popover) = (this.clone(), popover.clone());
                        h_flex()
                            .id("manage-accounts")
                            .debug_selector(|| "manage-accounts".into())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .hover(|row| row.bg(cx.theme().secondary_hover))
                            .child("Manage Accounts…")
                            .on_click(move |_, window, cx| {
                                popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                                this.update(cx, |this, cx| this.manage_accounts(window, cx))
                                    .ok();
                            })
                    };
                    v_flex()
                        .w(px(360.))
                        .gap_1()
                        .text_sm()
                        .child(
                            div()
                                .px_2()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child("Accounts"),
                        )
                        .children(rows)
                        .child(div().h(px(1.)).my_1().bg(cx.theme().border))
                        .child(manage)
                }),
        )
    }

    fn render_usage(&self, cx: &Context<Self>) -> AnyElement {
        let usage = self.usage.get(&self.default_folder());
        let Some(usage) = usage.filter(|usage| !usage.is_empty()) else {
            return div()
                .id("no-limits")
                .debug_selector(|| "no-limits".into())
                .child("Limits unavailable")
                .tooltip(|window, cx| {
                    Tooltip::new(
                        "Usage limits come from a claude.ai subscription login, \
                         and are read when a session opens",
                    )
                    .build(window, cx)
                })
                .into_any_element();
        };
        h_flex()
            .gap_4()
            .children(usage.iter().map(|window| render_window(window, "", cx)))
            .into_any_element()
    }
    pub(super) fn render_status_bar(&self, cx: &Context<Self>) -> impl IntoElement {
        let working = self.count(SessionState::Working, cx);
        let needs_you = self.count(SessionState::NeedsYou, cx);
        let button = |id: &'static str, icon, tooltip: &'static str| {
            Button::new(id).ghost().xsmall().icon(icon).tooltip(tooltip)
        };
        div().debug_selector(|| "status-bar".into()).child(
            StatusBar::new()
                .left(self.render_accounts(cx))
                .left(self.render_usage(cx))
                .left(
                    div().debug_selector(|| "refresh-usage".into()).child(
                        button(
                            "refresh-usage",
                            IconName::RefreshCw,
                            "Read the usage limits again",
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.refresh_usage(cx))),
                    ),
                )
                .when(working > 0, |bar| bar.right(format!("{working} working")))
                .when(needs_you > 0, |bar| {
                    let text = if needs_you == 1 {
                        "needs you"
                    } else {
                        "need you"
                    };
                    bar.right(
                        div()
                            .text_color(cx.theme().warning)
                            .child(format!("{needs_you} {text}")),
                    )
                }),
        )
    }
}

/// The meter of a limit window. `prefix` tells apart the meters of each account.
fn render_window(window: &UsageWindow, prefix: &str, cx: &App) -> impl IntoElement + use<> {
    let window = window.at(Utc::now());
    let color = match window.level {
        UsageLevel::Normal => cx.theme().primary,
        UsageLevel::Warning => cx.theme().warning,
        UsageLevel::Exhausted => cx.theme().danger,
    };
    let tooltip: SharedString = match window.resets_at {
        Some(reset) => {
            let reset = reset.with_timezone(&Local).format("%A %-d %B, %H:%M");
            format!("{} · resets on {reset}", window.label).into()
        }
        None => format!("{} · unknown until the next read", window.label).into(),
    };
    let percent = window.used_percent;
    let filled = percent.map_or(0., |percent| (percent as f32 / 100.).clamp(0., 1.));
    let selector = format!("usage-{prefix}{}", window.id);
    h_flex()
        .id(SharedString::from(selector.clone()))
        .debug_selector(move || selector)
        .gap_2()
        .tooltip(move |window, cx| {
            let text = tooltip.clone();
            Tooltip::element(move |_, _| {
                div()
                    .debug_selector(|| "usage-tooltip".into())
                    .child(text.clone())
            })
            .build(window, cx)
        })
        .child(window.short_label().to_owned())
        .child(
            div()
                .w(px(METER_WIDTH))
                .h(px(4.))
                .rounded_full()
                .bg(cx.theme().muted)
                .child(div().h_full().w(relative(filled)).rounded_full().bg(color)),
        )
        .child(percent.map_or("?".into(), |percent| format!("{percent:.0}%")))
        .children(window.resets_at.map(|reset| {
            div()
                .text_color(cx.theme().muted_foreground)
                .child(countdown(reset, Utc::now()))
        }))
}

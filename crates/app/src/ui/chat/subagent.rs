//! A subagent: its card in the chat, and the panel with what it did and said.
//! The panel also shows a command in the background, and the calls of a
//! subagent fold as those of the chat do.

use std::{
    ops::Range,
    time::{Duration, Instant},
};

use domain::chat::{Entry, ToolCall, ToolKind, ToolStatus};
use gpui::{
    Animation, AnimationExt as _, AnyElement, Context, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _, px, relative,
};
use gpui_component::{
    ActiveTheme as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};

use super::{
    ChatView, THREAD_WIDTH, duration, first_line, one_line, pulse, running_icon, status_icon,
    surface, tool_icon,
};

/// The calls of a subagent that come one after another.
enum Part {
    Tools(Vec<usize>),
    Text(usize),
}

/// The part of the chat that the subagent's drawer covers.
const DRAWER_HEIGHT: f32 = 0.8;
const DRAWER_MILLIS: u64 = 250;

impl ChatView {
    /// Shows what the subagent or the command launched by the call `id` does, or
    /// closes it.
    pub(super) fn show_subagent(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.subagent = id;
        self.prompt_open = false;
        // A row makes its output and its bodies only while they show.
        let entries = self.session.read(cx).chat().entries();
        let shown = (entries.iter()).position(
            |entry| matches!(entry, Entry::Tool(it) if Some(&it.id) == self.subagent.as_ref()),
        );
        if let Some(index) = shown {
            self.sync(index..index + 1, cx);
        }
        cx.notify();
    }

    /// The call as it shows: one whose subagent or command runs in the background
    /// runs until that ends, although the call is done.
    pub(super) fn shown_subagent(&self, index: usize, tool: &ToolCall, cx: &gpui::App) -> ToolCall {
        let mut tool = tool.clone();
        if tool.runs_in_background() || self.session.read(cx).chat().subagent_runs(index) {
            tool.status = ToolStatus::Running;
        }
        tool
    }

    /// "Working · 1m 22s", "Done · 4m 2s" or "Failed".
    fn subagent_state(&self, index: usize, tool: &ToolCall) -> String {
        let state = match tool.status {
            ToolStatus::Pending | ToolStatus::Running if tool.subagent.is_none() => "Running",
            ToolStatus::Pending | ToolStatus::Running => "Working",
            ToolStatus::Done => "Done",
            ToolStatus::Failed => "Failed",
            ToolStatus::Cancelled => "Stopped",
        };
        let row = &self.rows[index];
        let time = match (row.took, row.started) {
            (Some(took), _) => Some(took),
            (None, Some(started)) if !tool.status.is_finished() => Some(started.elapsed()),
            _ => None,
        };
        match time {
            Some(time) => format!("{state} · {}", duration(time)),
            None => state.to_owned(),
        }
    }

    /// The card of a call that launched a subagent. It opens the subagent's panel.
    pub(super) fn render_subagent_card(
        &self,
        index: usize,
        tool: &ToolCall,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let chat = self.session.read(cx).chat();
        let entries = chat.entries();
        let calls: Vec<&ToolCall> = (chat.subagent_entries(&tool.id))
            .filter_map(|index| match &entries[index] {
                Entry::Tool(call) => Some(call),
                _ => None,
            })
            .collect();
        let doing = match (tool.status.is_finished(), calls.last()) {
            (false, Some(call)) => one_line(&call.title),
            (false, None) => "Starting…".into(),
            (true, _) => self.subagent_state(index, tool),
        };
        let mut facts: Vec<String> = tool.subagent.clone().into_iter().collect();
        if !tool.status.is_finished() {
            facts.push(self.subagent_state(index, tool));
        }
        if !calls.is_empty() {
            facts.push(format!(
                "{} {}",
                calls.len(),
                plural(calls.len(), "call", "calls")
            ));
        }
        let title = div()
            .debug_selector(move || format!("title-{index}"))
            .min_w_0()
            .truncate()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .child(one_line(&tool.title));
        let muted = cx.theme().muted_foreground;
        let id = tool.id.clone();
        surface::card(cx)
            .id(("subagent", index))
            .debug_selector(move || format!("subagent-{index}"))
            .px_3()
            .py_2()
            .gap_1()
            .text_sm()
            .cursor_pointer()
            .hover(|card| card.bg(cx.theme().accent.opacity(0.6)))
            .child(
                h_flex()
                    .items_start()
                    .gap_2()
                    .min_w_0()
                    .child(first_line(
                        Icon::new(gpui_kit_assets::IconName::Bot)
                            .xsmall()
                            .text_color(muted),
                    ))
                    .child(match tool.status.is_finished() {
                        true => title.into_any_element(),
                        false => pulse(("pulse", index), title).into_any_element(),
                    })
                    .child(first_line(
                        Icon::new(gpui_kit_assets::IconName::ArrowUpRight)
                            .xsmall()
                            .text_color(muted),
                    ))
                    .child(div().flex_1())
                    .children(self.rows[index].started_at.map(|time| {
                        div()
                            .flex_none()
                            .text_xs()
                            .text_color(muted)
                            .child(time.format("%-I:%M %p").to_string())
                    }))
                    .child(first_line(surface::status_badge(tool.status, cx))),
            )
            .child(
                v_flex()
                    // Under the title, past the icon.
                    .pl(px(22.))
                    .gap_1()
                    .child(
                        div()
                            .font_family(cx.theme().mono_font_family.clone())
                            .truncate()
                            .child(doing),
                    )
                    .child(div().text_xs().text_color(muted).child(facts.join(" · "))),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.show_subagent(Some(id.clone()), cx);
            }))
    }

    /// "N running" over the input, which lists the running subagents and the
    /// commands in the background to open one.
    pub(super) fn render_running(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let chat = self.session.read(cx).chat();
        let running: Vec<(String, SharedString, &str)> = (chat.entries().iter())
            .enumerate()
            .filter_map(|(index, entry)| match entry {
                Entry::Tool(tool) if chat.subagent_runs(index) => {
                    Some((tool.id.clone(), one_line(&tool.title).into(), "subagent"))
                }
                Entry::Tool(tool) if tool.runs_in_background() => {
                    Some((tool.id.clone(), one_line(&tool.title).into(), "command"))
                }
                _ => None,
            })
            .collect();
        if running.is_empty() {
            return None;
        }
        let open = self.running_open;
        let muted = cx.theme().muted_foreground;
        let list = open.then(|| {
            v_flex()
                .debug_selector(|| "running-list".into())
                .p_1()
                .min_w(px(240.))
                .max_w(px(THREAD_WIDTH))
                .text_sm()
                .border_1()
                .border_color(cx.theme().border)
                .rounded(cx.theme().radius)
                .bg(cx.theme().popover)
                .shadow_md()
                .children(
                    running
                        .iter()
                        .enumerate()
                        .map(|(position, (id, title, kind))| {
                            let (id, kind) = (id.clone(), *kind);
                            let icon = match kind {
                                "command" => gpui_kit_assets::IconName::SquareTerminal,
                                _ => gpui_kit_assets::IconName::Bot,
                            };
                            h_flex()
                                .id(("running-subagent", position))
                                .debug_selector(move || format!("running-{kind}-{position}"))
                                .gap_2()
                                .px_2()
                                .py_1()
                                .rounded(cx.theme().radius)
                                .cursor_pointer()
                                .hover(|row| row.bg(cx.theme().secondary_hover))
                                .child(Icon::new(icon).xsmall().text_color(muted))
                                .child(div().min_w_0().truncate().child(title.clone()))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.running_open = false;
                                    this.show_subagent(Some(id.clone()), cx);
                                }))
                        }),
                )
        });
        let count = running.len();
        Some(
            v_flex()
                .items_center()
                .gap_1()
                .pb_2()
                .children(list)
                .child(
                    h_flex()
                        .id("running")
                        .debug_selector(|| "running-badge".into())
                        .gap_2()
                        .px_3()
                        .py_1()
                        .text_sm()
                        .border_1()
                        .border_color(cx.theme().border)
                        .rounded_full()
                        .bg(cx.theme().secondary)
                        .cursor_pointer()
                        .hover(|badge| badge.bg(cx.theme().secondary_hover))
                        .child(running_icon(cx))
                        .child(format!("{count} running"))
                        .child(
                            Icon::new(match open {
                                true => IconName::ChevronDown,
                                false => IconName::ChevronUp,
                            })
                            .xsmall()
                            .text_color(muted),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.running_open = !this.running_open;
                            cx.notify();
                        })),
                )
                .into_any_element(),
        )
    }

    /// The sheet under the chat with what the subagent did and said, or with what
    /// the command prints.
    pub(super) fn render_subagent_panel(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let id = self.subagent.as_deref()?;
        let chat = self.session.read(cx).chat();
        let index = (chat.entries().iter())
            .position(|entry| matches!(entry, Entry::Tool(tool) if tool.id == id))?;
        let Entry::Tool(tool) = &chat.entries()[index] else {
            return None;
        };
        let tool = &self.shown_subagent(index, tool, cx);
        let muted = cx.theme().muted_foreground;
        let header = h_flex()
            .flex_none()
            .px_3()
            .py_2()
            .gap_2()
            .items_start()
            .border_b_1()
            .border_color(cx.theme().border)
            .child(first_line(status_icon(tool.status, cx)))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_2()
                            .min_w_0()
                            .text_sm()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(one_line(&tool.title)),
                            )
                            .children(tool.subagent.clone().map(|kind| {
                                div()
                                    .flex_none()
                                    .px_1()
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .rounded(cx.theme().radius)
                                    .text_xs()
                                    .text_color(muted)
                                    .child(kind)
                            })),
                    )
                    .child(
                        div()
                            .debug_selector(|| "subagent-state".into())
                            .text_xs()
                            .text_color(muted)
                            .child(self.subagent_state(index, tool)),
                    ),
            )
            .child(
                div().debug_selector(|| "close-subagent".into()).child(
                    Button::new("close-subagent")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(cx.listener(|this, _, _, cx| this.show_subagent(None, cx))),
                ),
            );
        let prompt = tool.prompt.clone().map(|prompt| {
            let open = self.prompt_open;
            v_flex()
                .debug_selector(|| "subagent-prompt".into())
                .p_3()
                .gap_1()
                .text_sm()
                .border_1()
                .border_color(cx.theme().border)
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .child(div().text_xs().text_color(muted).child("Prompt"))
                .child(div().when(!open, |text| text.line_clamp(3)).child(prompt))
                .child(
                    h_flex().justify_end().child(
                        div().debug_selector(|| "show-prompt".into()).child(
                            Button::new("show-prompt")
                                .ghost()
                                .xsmall()
                                .label(if open {
                                    "Show less"
                                } else {
                                    "Show full message"
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.prompt_open = !open;
                                    cx.notify();
                                })),
                        ),
                    ),
                )
        });
        let command = tool.subagent.is_none().then(|| {
            let row = &self.rows[index];
            v_flex()
                .gap_3()
                .text_sm()
                // The header cuts a long command short.
                .child(
                    surface::inset(cx)
                        .font_family(cx.theme().mono_font_family.clone())
                        .child(tool.title.clone()),
                )
                .child(match row.output.is_empty() {
                    true => div()
                        .debug_selector(|| "no-output".into())
                        .text_color(muted)
                        .child("No output")
                        .into_any_element(),
                    false => self.render_output(index, tool, row, cx).into_any_element(),
                })
        });
        let parts = parts(chat.subagent_entries(id), chat.entries());
        let said = parts.iter().any(|part| matches!(part, Part::Text(_)));
        let thread =
            v_flex()
                .w_full()
                .max_w(px(THREAD_WIDTH))
                .mx_auto()
                .p_3()
                .gap_3()
                .children(prompt)
                .children(command)
                .children(parts.into_iter().map(|part| {
                    match part {
                        Part::Tools(calls) => self.render_calls(calls, cx),
                        Part::Text(index) => div()
                            .debug_selector(move || format!("subagent-text-{index}"))
                            .children(
                                self.rows[index]
                                    .text
                                    .as_ref()
                                    .map(|text| self.render_text(text, cx)),
                            )
                            .into_any_element(),
                    }
                }))
                // Without its own words, the subagent's report is the result of the call.
                .when(!said && tool.status.is_finished(), |thread| {
                    thread.children(self.rows[index].bodies.iter().enumerate().map(
                        |(part, body)| self.render_body(index, part, body, cx).into_any_element(),
                    ))
                })
                .when(!tool.status.is_finished(), |thread| {
                    thread.child(
                        h_flex()
                            .debug_selector(|| "subagent-working".into())
                            .gap_2()
                            .text_sm()
                            .text_color(muted)
                            .child(running_icon(cx))
                            .child(match tool.subagent.is_some() {
                                true => "Working…",
                                false => "Running…",
                            }),
                    )
                });
        let drawer = v_flex()
            .id("subagent-panel")
            .debug_selector(|| "subagent-panel".into())
            .absolute()
            .left_0()
            .right_0()
            .h(relative(DRAWER_HEIGHT))
            .bg(cx.theme().background)
            .border_t_1()
            .border_color(cx.theme().border)
            .rounded_t(cx.theme().radius_lg)
            .shadow_lg()
            // Clicks inside do not reach the dimmed chat, which closes it.
            .occlude()
            .child(
                div()
                    .flex_none()
                    .mx_auto()
                    .mt_2()
                    .w(px(48.))
                    .h(px(4.))
                    .rounded_full()
                    .bg(cx.theme().muted),
            )
            .child(header)
            .child(
                div()
                    .id("subagent-thread")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(thread),
            )
            .bottom_0();
        // It rises from under the bottom edge. Tests draw frames that keep no
        // animation, so there it is in place at once.
        let drawer = match cfg!(test) {
            true => drawer.into_any_element(),
            false => drawer
                .with_animation(
                    SharedString::from(format!("drawer-{id}")),
                    Animation::new(Duration::from_millis(DRAWER_MILLIS))
                        .with_easing(gpui::ease_out_quint()),
                    |drawer, delta| drawer.bottom(relative(-DRAWER_HEIGHT * (1. - delta))),
                )
                .into_any_element(),
        };
        Some(
            div()
                .id("subagent-overlay")
                .debug_selector(|| "subagent-overlay".into())
                .absolute()
                .inset_0()
                .child(
                    div()
                        .id("subagent-dim")
                        .absolute()
                        .inset_0()
                        .occlude()
                        .bg(gpui::black())
                        .on_click(cx.listener(|this, _, _, cx| this.show_subagent(None, cx)))
                        .with_animation(
                            SharedString::from(format!("dim-{id}")),
                            Animation::new(Duration::from_millis(DRAWER_MILLIS)),
                            |dim, delta| dim.opacity(0.5 * delta),
                        ),
                )
                .child(drawer)
                .into_any_element(),
        )
    }

    /// The line that stands for a group of calls in the chat, which shows and
    /// folds them.
    pub(super) fn render_group(
        &self,
        group: Range<usize>,
        open: bool,
        cx: &Context<Self>,
    ) -> AnyElement {
        let entries = self.session.read(cx).chat().entries();
        let tools: Vec<&ToolCall> = (entries[group.clone()].iter())
            .filter_map(|entry| match entry {
                Entry::Tool(tool) if tool.parent.is_none() => Some(tool),
                _ => None,
            })
            .collect();
        let theme = cx.theme();
        let first = group.start;
        let failed = (tools.iter())
            .filter(|tool| tool.status == ToolStatus::Failed)
            .count();
        let background = (tools.iter())
            .filter(|tool| tool.runs_in_background())
            .count();
        let icon = match open {
            true => IconName::ChevronDown,
            false => IconName::ChevronRight,
        };
        surface::card(cx)
            .id(("group", first))
            .debug_selector(move || format!("group-{first}"))
            .px_3()
            .py_2()
            .text_sm()
            .cursor_pointer()
            .hover(|line| line.bg(theme.accent.opacity(0.6)))
            .child(
                h_flex()
                    .gap_2()
                    .text_color(theme.muted_foreground)
                    .child(Icon::new(gpui_kit_assets::IconName::Wrench).xsmall())
                    .child(div().flex_1().min_w_0().truncate().child(summary(&tools)))
                    .when(background > 0, |line| {
                        let label = format!("{background} in background");
                        line.child(surface::badge(label, theme.info, true, cx))
                    })
                    .when(failed > 0, |line| {
                        let label = format!("{failed} failed");
                        line.child(surface::badge(label, theme.danger, false, cx))
                    })
                    .child(Icon::new(icon).xsmall()),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.open_calls.remove(&first) {
                    this.open_calls.insert(first);
                }
                this.sync(group.clone(), cx);
            }))
            .into_any_element()
    }

    /// One line for calls that come one after another, which opens to list them.
    fn render_calls(&self, calls: Vec<usize>, cx: &Context<Self>) -> AnyElement {
        let chat = self.session.read(cx).chat();
        let tools: Vec<&ToolCall> = (calls.iter())
            .filter_map(|index| match &chat.entries()[*index] {
                Entry::Tool(tool) => Some(tool),
                _ => None,
            })
            .collect();
        let first = calls[0];
        let open = self.open_calls.contains(&first);
        let failed = tools
            .iter()
            .filter(|tool| tool.status == ToolStatus::Failed)
            .count();
        let running = tools.iter().any(|tool| !tool.status.is_finished());
        let mut summary = summary(&tools);
        if failed > 0 {
            summary += &format!(" · {failed} failed");
        }
        let muted = cx.theme().muted_foreground;
        let icon = match running {
            true => running_icon(cx),
            false => Icon::new(gpui_kit_assets::IconName::Wrench)
                .xsmall()
                .text_color(muted)
                .into_any_element(),
        };
        v_flex()
            .gap_1()
            .text_sm()
            .child(
                h_flex()
                    .id(("calls", first))
                    .debug_selector(move || format!("calls-{first}"))
                    .gap_2()
                    .text_color(muted)
                    .cursor_pointer()
                    .child(icon)
                    .child(summary)
                    .child(
                        Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .xsmall(),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !this.open_calls.remove(&first) {
                            this.open_calls.insert(first);
                        }
                        cx.notify();
                    })),
            )
            .when(open, |list| {
                list.child(
                    v_flex()
                        .gap_1()
                        .pl_3()
                        .border_l_2()
                        .border_color(cx.theme().border)
                        .children(tools.into_iter().zip(calls).map(|(tool, index)| {
                            let launch = tool.subagent.is_some().then(|| tool.id.clone());
                            h_flex()
                                .id(("call", index))
                                .debug_selector(move || format!("call-{index}"))
                                .gap_2()
                                .min_w_0()
                                .child(tool_icon(tool, cx))
                                .child(div().min_w_0().truncate().child(one_line(&tool.title)))
                                // A subagent's own subagent opens in its place.
                                .when_some(launch, |line, id| {
                                    line.cursor_pointer().on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.show_subagent(Some(id.clone()), cx);
                                        },
                                    ))
                                })
                        })),
                )
            })
            .into_any_element()
    }
}

impl super::Row {
    /// Times the subagent that the call launches, while the app sees it run.
    pub(super) fn time(&mut self, tool: &ToolCall) {
        if tool.subagent.is_none() {
            return;
        }
        match (tool.status.is_finished(), self.started) {
            (false, None) => {
                self.started = Some(Instant::now());
                self.started_at = Some(chrono::Local::now());
            }
            (true, Some(started)) if self.took.is_none() => self.took = Some(started.elapsed()),
            _ => {}
        }
    }
}

/// Splits the entries of a subagent into its words and the calls between them.
fn parts(indexes: impl Iterator<Item = usize>, entries: &[Entry]) -> Vec<Part> {
    let mut parts = Vec::new();
    for index in indexes {
        match (&entries[index], parts.last_mut()) {
            (Entry::Tool(_), Some(Part::Tools(calls))) => calls.push(index),
            (Entry::Tool(_), _) => parts.push(Part::Tools(vec![index])),
            _ => parts.push(Part::Text(index)),
        }
    }
    parts
}

/// "Read 2 files, ran 6 commands and used 1 tool".
fn summary(tools: &[&ToolCall]) -> String {
    let count = |kinds: &[ToolKind]| {
        (tools.iter())
            .filter(|tool| tool.subagent.is_none() && kinds.contains(&tool.kind))
            .count()
    };
    let subagents = tools.iter().filter(|tool| tool.subagent.is_some()).count();
    let edits = count(&[ToolKind::Edit, ToolKind::Delete, ToolKind::Move]);
    let others = count(&[ToolKind::Think, ToolKind::Fetch, ToolKind::Other]);
    let phrases: Vec<String> = [
        (count(&[ToolKind::Read]), "read", "file", "files"),
        (count(&[ToolKind::Search]), "ran", "search", "searches"),
        (edits, "edited", "file", "files"),
        (count(&[ToolKind::Execute]), "ran", "command", "commands"),
        (others, "used", "tool", "tools"),
        (subagents, "launched", "subagent", "subagents"),
    ]
    .into_iter()
    .filter(|(count, ..)| *count > 0)
    .map(|(count, verb, one, many)| format!("{verb} {count} {}", plural(count, one, many)))
    .collect();
    let text = match phrases.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    };
    let mut letters = text.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

fn plural<'a>(count: usize, one: &'a str, many: &'a str) -> &'a str {
    if count == 1 { one } else { many }
}

#[cfg(test)]
mod tests {
    use domain::chat::{ToolCall, ToolKind, ToolStatus};

    use super::summary;

    #[test]
    fn sums_up_the_calls() {
        let call = |kind| ToolCall {
            id: String::new(),
            title: String::new(),
            kind,
            status: ToolStatus::Done,
            content: Vec::new(),
            output: None,
            locations: Vec::new(),
            subagent: None,
            prompt: None,
            background: false,
            exited: false,
            parent: None,
        };
        let calls = [
            call(ToolKind::Read),
            call(ToolKind::Execute),
            call(ToolKind::Execute),
            call(ToolKind::Other),
        ];
        let calls: Vec<_> = calls.iter().collect();
        assert_eq!(
            summary(&calls),
            "Read 1 file, ran 2 commands and used 1 tool"
        );
        assert_eq!(summary(&calls[1..2]), "Ran 1 command");
    }
}

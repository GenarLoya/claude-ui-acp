//! The chat of one session.

mod parts;
mod subagent;
mod surface;

use std::{
    collections::HashSet,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use domain::{
    chat::{
        Answer, Chat, Entry, Permission, PlanStatus, PlanStep, ToolCall, ToolContent, ToolKind,
        ToolStatus,
    },
    form::FormAnswer,
    state::Bot,
};
use gpui::{
    Animation, AnimationExt as _, AnyElement, App, AppContext as _, ClipboardItem, Context, Entity,
    EventEmitter, ExternalPaths, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled as _,
    StyledImage as _, Subscription, UniformListScrollHandle, Window, bounce, div, ease_in_out, img,
    prelude::FluentBuilder as _, px,
};
use gpui_component::{
    ActiveTheme as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    clipboard::Clipboard,
    diff::{Diff, DiffFile, DiffHunkSeparator, DiffState},
    h_flex,
    message_scroller::{MessageScroller, MessageScrollerState},
    skeleton::Skeleton,
    text::{TextView, TextViewState},
    v_flex,
};
use similar::TextDiff;

use super::{
    avatar::{bot_avatar, claude_avatar, user_avatar},
    file_tree::DraggedPath,
    image_viewer::open_image,
    input_bar::{InputBar, picture},
    question::Question,
};
use crate::{
    adapters::acp::Failure,
    session::{Phase, Session, SessionEvent},
};

/// The height after which a tool call's output or diff scrolls.
const MAX_BODY_HEIGHT: f32 = 400.;

/// A slower diff is cut short, and shows more lines as changed than needed.
const DIFF_TIMEOUT: Duration = Duration::from_millis(100);

pub enum ChatEvent {
    OpenFile(PathBuf),
    /// Open the session again, after it failed or needed a login.
    Retry,
}

/// What the view keeps for one chat entry.
#[derive(Default)]
struct Row {
    /// Whether the user opened or closed it. `None` is the default for its entry.
    open: Option<bool>,
    /// The Markdown of a message, a thought or a summary.
    text: Option<Entity<TextViewState>>,
    /// The pictures of a user message.
    images: Vec<Arc<gpui::Image>>,
    /// The inputs of a form that waits.
    question: Option<Entity<Question>>,
    /// What a command printed, by line, while it is shown open.
    output: Rc<Vec<SharedString>>,
    output_scroll: UniformListScrollHandle,
    /// The tool content that `bodies` was made from.
    content: Vec<ToolContent>,
    /// Made when the tool call is first shown open.
    bodies: Vec<Body>,
    /// When the app saw the call's subagent start, and how long it took.
    started: Option<Instant>,
    started_at: Option<chrono::DateTime<chrono::Local>>,
    took: Option<Duration>,
}

enum Body {
    Text(Entity<TextViewState>),
    Diff {
        path: PathBuf,
        state: Entity<DiffState>,
        lines: usize,
        hunks: usize,
        added: usize,
        removed: usize,
    },
}

/// The widest that the messages and the input get.
const THREAD_WIDTH: f32 = 820.;

/// The widest part of the thread that a message of the user takes.
const BUBBLE_WIDTH: f32 = 0.82;

const AVATAR_SIZE: f32 = 28.;
/// The room for the avatars at each side of the messages.
const GUTTER: f32 = AVATAR_SIZE + 12.;

pub struct ChatView {
    session: Entity<Session>,
    /// Who answers; `None` is Claude itself.
    bot: Option<Bot>,
    /// One for each chat entry.
    rows: Vec<Row>,
    scroller: Entity<MessageScrollerState>,
    input: Entity<InputBar>,
    /// What to run in a terminal to log in.
    login_command: SharedString,
    /// The call whose subagent or command shows in the panel.
    subagent: Option<String>,
    /// Whether the panel shows all of the subagent's prompt.
    prompt_open: bool,
    /// Whether the list of running subagents and commands shows.
    running_open: bool,
    /// The first calls of the groups of calls that the user opened.
    open_calls: HashSet<usize>,
    /// The message just copied, marked for a moment.
    copied: Option<usize>,
    /// Redraws "Working for" each second while the agent works.
    ticking: Option<gpui::Task<()>>,
    _subscription: Subscription,
}

impl EventEmitter<ChatEvent> for ChatView {}

impl ChatView {
    pub fn new(
        session: Entity<Session>,
        login_command: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let subscription = cx.subscribe(&session, |this, _, event, cx| match event {
            SessionEvent::Changed(range) => this.sync(range.clone(), cx),
            SessionEvent::StateChanged | SessionEvent::Opened { .. } | SessionEvent::Broken => {
                cx.notify()
            }
            SessionEvent::TitleChanged
            | SessionEvent::Usage(_)
            | SessionEvent::Notice(_)
            | SessionEvent::AppCall { .. } => {}
        });
        let mut this = Self {
            scroller: cx.new(|cx| MessageScrollerState::new(0, cx)),
            rows: Vec::new(),
            input: cx.new(|cx| InputBar::new(session.clone(), window, cx)),
            login_command,
            bot: None,
            subagent: None,
            prompt_open: false,
            running_open: false,
            open_calls: HashSet::new(),
            copied: None,
            ticking: None,
            _subscription: subscription,
            session,
        };
        let entries = this.session.read(cx).chat().entries().len();
        this.sync(0..entries, cx);
        this
    }

    #[cfg(test)]
    pub fn bot(&self) -> Option<&Bot> {
        self.bot.as_ref()
    }

    /// Shows `bot` as who answers.
    pub fn set_bot(&mut self, bot: Option<Bot>, cx: &mut Context<Self>) {
        self.bot = bot;
        cx.notify();
    }

    pub fn session(&self) -> &Entity<Session> {
        &self.session
    }

    /// Attaches the images among `paths` to the message, and mentions the other files.
    pub fn attach(&self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.add_files(paths, window, cx));
    }

    #[cfg(test)]
    pub fn draft(&self, cx: &gpui::App) -> String {
        self.input.read(cx).draft(cx)
    }

    /// Puts the cursor in the message input.
    pub fn focus_input(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    fn sync(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        let known = self.rows.len();
        self.rows.resize_with(known.max(range.end), Row::default);
        for index in range.clone() {
            self.sync_row(index, cx);
        }
        // A subagent's calls show in the card of the call that launched it.
        let chat = self.session.read(cx).chat();
        // A call that is done can join the ones before it in a group.
        let start = chat.calls_start(range.start);
        let parents: Vec<_> = range
            .clone()
            .flat_map(|index| ancestors(chat, index))
            .filter(|it| *it < known)
            .collect();
        let added = self.rows.len() - known;
        self.scroller.update(cx, |scroller, cx| {
            for parent in parents {
                scroller.remeasure_items(parent..parent + 1, cx);
            }
            if start < known {
                scroller.remeasure_items(start..range.end.min(known), cx);
            }
            if added > 0 {
                scroller.append(added, cx);
            }
        });
        cx.notify();
    }

    fn sync_row(&mut self, index: usize, cx: &mut Context<Self>) {
        let session = self.session.clone();
        // A cheap handle would need the chat to be shared, so clone the one entry.
        let Some(entry) = session.read(cx).chat().entries().get(index).cloned() else {
            return;
        };
        let in_panel =
            matches!(&entry, Entry::Tool(tool) if self.subagent.as_ref() == Some(&tool.id));
        let row = &mut self.rows[index];
        match entry {
            Entry::Agent(message) | Entry::Thought(message) | Entry::Subagent { message, .. } => {
                match &row.text {
                    Some(text) => text.update(cx, |text, cx| text.set_text(&message.text, cx)),
                    None => row.text = Some(markdown(&message.text, cx)),
                }
            }
            Entry::Tool(tool) if in_panel || row.is_open(&tool) => {
                if row.content != tool.content {
                    row.bodies = tool.content.iter().map(|it| body(it, cx)).collect();
                    row.content = tool.content;
                }
                let output = tool.output.as_ref().map_or("", |output| output.text());
                let lines: Vec<_> = output.lines().map(|line| line.to_owned().into()).collect();
                if lines.len() > row.output.len() {
                    row.output_scroll.scroll_to_bottom();
                }
                row.output = Rc::new(lines);
            }
            Entry::User(message) => {
                if row.images.len() != message.images.len() {
                    row.images = message.images.iter().map(picture).collect();
                }
                // Selectable as the answers, but as typed.
                if row.text.is_none() {
                    row.text = Some(markdown(&literal(&message.text), cx));
                }
            }
            Entry::Compaction(compaction) if !compaction.summary.is_empty() => match &row.text {
                Some(text) => text.update(cx, |text, cx| text.set_text(&compaction.summary, cx)),
                None => row.text = Some(markdown(&compaction.summary, cx)),
            },
            Entry::Form(form) if form.answer != FormAnswer::Waiting => row.question = None,
            _ => {}
        }
    }

    fn toggle(&mut self, index: usize, open: bool, cx: &mut Context<Self>) {
        self.rows[index].open = Some(open);
        self.sync(index..index + 1, cx);
    }

    /// Shows or folds the work of the turn that the user message at `user` started.
    fn toggle_work(&mut self, user: usize, open: bool, cx: &mut Context<Self>) {
        let Some(work) = self.session.read(cx).chat().work(user) else {
            return;
        };
        self.rows[user].open = Some(open);
        self.sync(user..work.end, cx);
    }

    /// Whether the entry at `index` is work that its finished turn folds away.
    fn is_folded(&self, index: usize, cx: &App) -> bool {
        let chat = self.session.read(cx).chat();
        chat.turn_of(index).is_some_and(|user| {
            let open = self.rows.get(user).and_then(|row| row.open);
            open != Some(true) && chat.work(user).is_some_and(|work| work.contains(&index))
        })
    }

    /// "Working for 12s" under the last message while the agent itself works,
    /// not while only its subagents do.
    fn render_working(&mut self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let Some(time) = self.session.read(cx).working_for() else {
            self.ticking = None;
            return None;
        };
        if self.ticking.is_none() {
            self.ticking = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            }));
        }
        let label = match time {
            Some(time) => format!("Working for {}", duration(time)),
            None => "Working".into(),
        };
        Some(
            div()
                .w_full()
                .max_w(px(THREAD_WIDTH + 2. * (GUTTER + 12.)))
                .mx_auto()
                .px(px(GUTTER + 12.))
                .pb_2()
                .child(
                    h_flex()
                        .debug_selector(|| "working-for".into())
                        .justify_end()
                        .gap_2()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(pulse("working-for", div().child(label))),
                ),
        )
    }

    /// "Worked for 4m 29s", which shows and folds the work of a finished turn.
    fn render_worked(&self, user: usize, open: bool, cx: &Context<Self>) -> impl IntoElement {
        let session = self.session.read(cx);
        let label = match session.worked(user) {
            Some(time) => format!("Worked for {}", duration(time)),
            None => "Worked".into(),
        };
        let icon = if open {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        h_flex()
            .id(("worked", user))
            .debug_selector(move || format!("worked-{user}"))
            // At the side of who answers.
            .self_end()
            .mt_3()
            .gap_1()
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .cursor_pointer()
            .hover(|this| this.text_color(cx.theme().foreground))
            .child(label)
            .child(Icon::new(icon).xsmall())
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_work(user, !open, cx)))
    }

    /// Copy and Reply below a message of the user, or an answer, at the right.
    fn render_message_actions(
        &self,
        index: usize,
        text: &str,
        mine: bool,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let (copied, quoted) = (text.to_owned(), text.to_owned());
        let done = self.copied == Some(index);
        let last = index + 1 == self.session.read(cx).chat().entries().len();
        h_flex()
            .mt_1()
            // Quiet until the pointer is on the message, but for the last one.
            .when(!last && !done, |row| {
                row.opacity(0.)
                    .group_hover(message_group(index), |row| row.opacity(1.))
            })
            .gap_0p5()
            .when(!mine, |row| row.justify_end())
            .text_color(cx.theme().muted_foreground)
            .child(
                div()
                    .debug_selector(move || format!("copy-message-{index}"))
                    .child(
                        Button::new(("copy-message", index))
                            .ghost()
                            .xsmall()
                            .icon(if done {
                                IconName::Check
                            } else {
                                IconName::Copy
                            })
                            .tooltip(if done { "Copied" } else { "Copy" })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                                this.mark_copied(index, cx);
                            })),
                    ),
            )
            .child(
                div()
                    .debug_selector(move || format!("reply-{index}"))
                    .child(
                        Button::new(("reply", index))
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(gpui_kit_assets::IconName::Reply))
                            .tooltip("Reply")
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.input
                                    .update(cx, |input, cx| input.reply_to(&quoted, window, cx));
                            })),
                    ),
            )
    }

    fn mark_copied(&mut self, index: usize, cx: &mut Context<Self>) {
        self.copied = Some(index);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            this.update(cx, |this, cx| {
                if this.copied == Some(index) {
                    this.copied = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn open_link(&self, url: &str, cx: &mut Context<Self>) {
        match link_target(url, self.session.read(cx).cwd()) {
            LinkTarget::Web => cx.open_url(url),
            LinkTarget::File(path) if path.is_file() => cx.emit(ChatEvent::OpenFile(path)),
            LinkTarget::File(_) => {}
        }
    }

    fn render_text(&self, text: &Entity<TextViewState>, cx: &Context<Self>) -> TextView {
        let this = cx.weak_entity();
        TextView::new(text)
            .selectable(true)
            .code_block_actions(|block, _, _| {
                // The text view gives each code block its own id scope.
                div().debug_selector(|| "copy-code".into()).child(
                    Clipboard::new("copy")
                        .value(block.code())
                        .tooltip("Copy code"),
                )
            })
            .on_link_click(move |url, _, _, cx| {
                // The view is gone only when its window is closing.
                let _ = this.update(cx, |this, cx| this.open_link(url, cx));
            })
    }

    fn render_file_link(&self, id: String, path: &Path, cx: &Context<Self>) -> impl IntoElement {
        let label = path
            .strip_prefix(self.session.read(cx).cwd())
            .unwrap_or(path);
        let path = path.to_owned();
        let selector = id.clone();
        div().debug_selector(move || selector).child(
            Button::new(SharedString::from(id))
                .link()
                .xsmall()
                .label(label.display().to_string())
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(ChatEvent::OpenFile(path.clone()));
                })),
        )
    }

    /// A line that opens and closes what is below it.
    fn render_header(
        &self,
        index: usize,
        open: Option<bool>,
        content: impl IntoElement,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        h_flex()
            .id(("header", index))
            .debug_selector(move || format!("header-{index}"))
            .items_start()
            .gap_2()
            .min_w_0()
            .text_sm()
            .when_some(open, |header, open| {
                let icon = if open {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                };
                header
                    .cursor_pointer()
                    .child(first_line(
                        Icon::new(icon)
                            .xsmall()
                            .text_color(cx.theme().muted_foreground),
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle(index, !open, cx)))
            })
            .child(content)
    }

    /// Makes the inputs of a form the first time it shows.
    fn prepare_row(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.session.clone();
        let Some(Entry::Form(form)) = session.read(cx).chat().entries().get(index) else {
            return;
        };
        let form = form.clone();
        if let Some(row) = self.rows.get_mut(index)
            && form.answer == FormAnswer::Waiting
            && row.question.is_none()
        {
            row.question = Some(cx.new(|cx| Question::new(session, form, window, cx)));
        }
    }

    /// Whether the message of Claude at `index` is the first of its turn that
    /// shows, which has the avatar.
    fn starts_answer(&self, index: usize, cx: &App) -> bool {
        let chat = self.session.read(cx).chat();
        let start = chat.turn_of(index).map_or(0, |user| {
            let open = self.rows.get(user).and_then(|row| row.open) == Some(true);
            let folded = chat.work(user).filter(|_| !open);
            folded.map_or(user + 1, |work| work.end)
        });
        let before = chat.entries().get(start..index).unwrap_or_default();
        !before.iter().any(|entry| matches!(entry, Entry::Agent(_)))
    }

    /// Who wrote the message at `index`, beside its first line: the user at the
    /// left, and who answers at the right.
    fn render_avatar(
        &self,
        index: usize,
        entry: &Entry,
        cx: &App,
    ) -> Option<impl IntoElement + use<>> {
        let size = px(AVATAR_SIZE);
        let (mine, avatar) = match entry {
            Entry::User(_) => (true, user_avatar(size, cx)),
            Entry::Agent(_) if self.starts_answer(index, cx) => {
                let avatar = match &self.bot {
                    Some(bot) => bot_avatar(bot, size, cx),
                    None => claude_avatar(size, cx),
                };
                (false, avatar)
            }
            _ => return None,
        };
        let side = if mine { "user" } else { "agent" };
        Some(
            div()
                .debug_selector(move || format!("avatar-{side}-{index}"))
                .absolute()
                .map(|avatar| match mine {
                    // The user's text has a card around it.
                    true => avatar.top(px(6.)).left(px(-GUTTER)),
                    false => avatar.top(px(-2.)).right(px(-GUTTER)),
                })
                .child(avatar),
        )
    }

    fn render_row(&mut self, index: usize, cx: &mut Context<Self>) -> AnyElement {
        let (Some(entry), Some(row)) = (
            self.session.read(cx).chat().entries().get(index),
            self.rows.get(index),
        ) else {
            return div().into_any_element();
        };
        // What a subagent does and says shows in its panel.
        if matches!(entry, Entry::Tool(tool) if tool.parent.is_some())
            && self.session.read(cx).chat().parent(index).is_some()
            || matches!(entry, Entry::Subagent { .. })
            || self.is_folded(index, cx)
        {
            return div().into_any_element();
        }
        let group = self.session.read(cx).chat().call_group(index);
        let group_open = (group.as_ref()).is_none_or(|it| self.open_calls.contains(&it.start));
        let group_line = (group.as_ref())
            .filter(|group| group.start == index)
            .map(|group| self.render_group(group.clone(), group_open, cx));
        let starts_group = group_line.is_some();
        if !group_open && !starts_group {
            return div().into_any_element();
        }
        let work = self.session.read(cx).chat().work(index);
        let muted = cx.theme().muted_foreground;
        let avatar = self.render_avatar(index, entry, cx);
        let content = match entry {
            _ if !group_open => div().into_any_element(),
            Entry::User(message) => v_flex()
                .child(self.render_user(index, row, cx))
                .child(self.render_message_actions(index, &message.text, true, cx))
                .when(work.is_some(), |turn| {
                    turn.child(self.render_worked(index, row.open == Some(true), cx))
                })
                .into_any_element(),
            Entry::Agent(message) => {
                let ends_answer = self.session.read(cx).chat().ends_answer(index);
                // Only as wide as its text, at the right.
                let text = row.text.as_ref().map(|text| {
                    div()
                        .debug_selector(move || format!("answer-{index}"))
                        .min_w_0()
                        .max_w_full()
                        .child(self.render_text(text, cx))
                });
                v_flex()
                    .child(h_flex().w_full().justify_end().children(text))
                    .when(ends_answer, |answer| {
                        answer.child(self.render_message_actions(index, &message.text, false, cx))
                    })
                    .into_any_element()
            }
            Entry::Thought(message) => {
                let open = row.open.unwrap_or(false);
                let has_text = !message.text.trim().is_empty();
                let chat = self.session.read(cx).chat();
                let live = chat.is_busy() && index + 1 == chat.entries().len();
                let title = div().text_color(muted);
                let title = match live {
                    true => pulse(("thinking", index), title.child("Thinking…")).into_any_element(),
                    false => title.child("Thoughts").into_any_element(),
                };
                v_flex()
                    .gap_2()
                    .child(self.render_header(index, has_text.then_some(open), title, cx))
                    .children(row.text.as_ref().filter(|_| open && has_text).map(|text| {
                        div()
                            .debug_selector(move || format!("body-{index}"))
                            .ml_1()
                            .pl_4()
                            .border_l_1()
                            .border_color(cx.theme().border)
                            .text_sm()
                            .text_color(muted)
                            .child(self.render_text(text, cx))
                    }))
                    .into_any_element()
            }
            Entry::Tool(tool) if tool.subagent.is_some() => {
                let tool = self.shown_subagent(index, tool, cx);
                self.rows[index].time(&tool);
                self.render_subagent_card(index, &tool, cx)
                    .into_any_element()
            }
            Entry::Tool(tool) => self.render_tool(index, tool, row, cx).into_any_element(),
            Entry::Subagent { .. } => div().into_any_element(),
            Entry::Plan(steps) => render_plan(steps, cx).into_any_element(),
            Entry::Permission(permission) => match permission_result(permission, cx) {
                Some((result, color)) => h_flex()
                    .child(surface::badge(result, color, false, cx))
                    .into_any_element(),
                None => self
                    .render_permission(index, permission, cx)
                    .into_any_element(),
            },
            Entry::Form(form) => match &row.question {
                Some(question) => question.clone().into_any_element(),
                None => parts::render_answers(index, form, cx).into_any_element(),
            },
            Entry::Compaction(compaction) => self
                .render_compaction(index, compaction, row, cx)
                .into_any_element(),
            Entry::Cancelled => div()
                .text_sm()
                .text_color(muted)
                .child("Stopped")
                .into_any_element(),
            Entry::Error(reason) => div()
                .text_sm()
                .text_color(cx.theme().danger)
                .child(reason.clone())
                .into_any_element(),
        };
        div()
            .w_full()
            .max_w(px(THREAD_WIDTH + 2. * GUTTER))
            .mx_auto()
            .px(px(GUTTER))
            .pb_3()
            .child(
                div()
                    .debug_selector(move || format!("entry-{index}"))
                    .group(message_group(index))
                    .relative()
                    .w_full()
                    .children(group_line)
                    .child(match group.is_some() && group_open {
                        // Under the line of its group.
                        true => div()
                            .pl_4()
                            .when(starts_group, |calls| calls.pt_3())
                            .child(content)
                            .into_any_element(),
                        false => content,
                    })
                    .children(avatar),
            )
            .into_any_element()
    }

    fn render_user(&self, index: usize, row: &Row, cx: &Context<Self>) -> impl IntoElement {
        let images = row.images.len();
        let bubble = v_flex()
            .debug_selector(move || format!("bubble-{index}"))
            .min_w_0()
            .max_w(gpui::relative(BUBBLE_WIDTH))
            .gap_2()
            .px_4()
            .py_2()
            .rounded(cx.theme().radius_lg)
            .bg(cx.theme().secondary)
            // Thumbnails above the text; a click shows the whole image.
            .when(images > 0, |card| {
                card.child(
                    h_flex()
                        .debug_selector(move || format!("images-{index}-{images}"))
                        .flex_wrap()
                        .gap_2()
                        .children(row.images.iter().enumerate().map(|(at, image)| {
                            let image = image.clone();
                            div()
                                .id(SharedString::from(format!("image-{index}-{at}")))
                                .debug_selector(move || format!("open-image-{index}-{at}"))
                                .size(px(80.))
                                .flex_none()
                                .overflow_hidden()
                                .rounded(cx.theme().radius)
                                .border_1()
                                .border_color(cx.theme().border)
                                .cursor_pointer()
                                .hover(|it| it.border_color(cx.theme().ring))
                                .child(
                                    img(image.clone())
                                        .size_full()
                                        .object_fit(gpui::ObjectFit::Cover),
                                )
                                .on_click(move |_, window, cx| {
                                    let title = format!("Image #{}", at + 1);
                                    open_image(image.clone(), title, window, cx)
                                })
                        })),
                )
            })
            .children(row.text.as_ref().map(|text| self.render_text(text, cx)));
        // Only as wide as its text, at the left.
        h_flex().w_full().child(bubble)
    }

    fn render_tool(
        &self,
        index: usize,
        tool: &ToolCall,
        row: &Row,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let open = row.is_open(tool);
        let exit_code = tool.output.as_ref().and_then(|output| output.exit_code);
        let exit_code = exit_code.filter(|code| *code != 0);
        let has_output = tool.output.as_ref().is_some_and(|it| !it.text().is_empty());
        let several_lines = tool.title.contains('\n');
        let opens = !tool.content.is_empty() || has_output || several_lines;
        // A card that opens by itself, as while it runs, keeps its title short.
        let whole_title = row.open == Some(true);
        let muted = cx.theme().muted_foreground;
        let badge = match exit_code {
            Some(code) => div()
                .debug_selector(move || format!("exit-code-{index}-{code}"))
                .child(surface::badge(
                    format!("Exit code {code}"),
                    cx.theme().danger,
                    false,
                    cx,
                ))
                .into_any_element(),
            None if self.waits_for_permission(tool, cx) => {
                surface::badge("Needs approval", cx.theme().warning, false, cx)
            }
            None if tool.runs_in_background() => {
                surface::badge("In background", cx.theme().info, true, cx)
            }
            None => surface::status_badge(tool.status, cx),
        };
        let title = div()
            .debug_selector(move || format!("title-{index}"))
            .min_w_0()
            .map(|title| match whole_title {
                true => title.child(tool.title.clone()),
                false => title.truncate().child(one_line(&tool.title)),
            });
        let (added, removed) = row.changes();
        let header = h_flex()
            .id(("header", index))
            .debug_selector(move || format!("header-{index}"))
            .items_start()
            .gap_2()
            .px_3()
            .py_2()
            .text_sm()
            .child(first_line(kind_icon(tool, cx)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(match tool.status.is_finished() {
                        true => title.into_any_element(),
                        false => pulse(("pulse", index), title).into_any_element(),
                    }),
            )
            // An open diff shows its own.
            .when(!open && added + removed > 0, |header| {
                header.child(first_line(surface::diff_stats(added, removed, cx)))
            })
            .child(first_line(badge))
            .when(opens, |header| {
                let icon = match open {
                    true => IconName::ChevronDown,
                    false => IconName::ChevronRight,
                };
                header
                    .cursor_pointer()
                    .hover(|header| header.bg(cx.theme().accent.opacity(0.6)))
                    .child(first_line(Icon::new(icon).xsmall().text_color(muted)))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle(index, !open, cx)))
            });
        // An open diff names its own file.
        let files: Vec<_> = (tool.locations.iter().enumerate())
            .filter(|(_, path)| {
                !row.bodies.iter().any(|body| {
                    open && matches!(body, Body::Diff { path: shown, .. } if shown == *path)
                })
            })
            .map(|(file, path)| self.render_file_link(format!("file-{index}-{file}"), path, cx))
            .collect();
        surface::card(cx)
            .child(header)
            .when(!files.is_empty(), |card| {
                // Under the title, past the icon.
                card.child(
                    h_flex()
                        .flex_wrap()
                        .gap_x_2()
                        .pl(px(34.))
                        .pr_3()
                        .pb_2()
                        .children(files),
                )
            })
            .when(open && (has_output || !row.bodies.is_empty()), |card| {
                card.child(
                    v_flex()
                        .gap_2()
                        .p_3()
                        .border_t_1()
                        .border_color(surface::hairline(cx))
                        .when(has_output, |body| {
                            body.child(self.render_output(index, tool, row, cx))
                        })
                        .when(!row.bodies.is_empty(), |body| {
                            body.child(
                                v_flex()
                                    .debug_selector(move || format!("body-{index}"))
                                    .gap_2()
                                    .children(row.bodies.iter().enumerate().map(|(part, body)| {
                                        self.render_body(index, part, body, cx)
                                    })),
                            )
                        }),
                )
            })
    }

    fn waits_for_permission(&self, tool: &ToolCall, cx: &App) -> bool {
        let entries = self.session.read(cx).chat().entries();
        !tool.status.is_finished()
            && entries.iter().any(|entry| {
                matches!(entry, Entry::Permission(it)
                    if it.tool_id == tool.id && it.answer == Answer::Waiting)
            })
    }

    fn render_permission(
        &self,
        index: usize,
        permission: &Permission,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        // The card of the tool call cuts a long command short.
        let request = self.session.read(cx).chat().tool(&permission.tool_id);
        let first_allow = permission.options.iter().position(|option| option.allows);
        surface::card(cx)
            .debug_selector(move || format!("permission-{index}"))
            .p_4()
            .gap_3()
            .text_sm()
            .border_color(cx.theme().warning)
            .child(surface::title("Claude asks for your permission"))
            .children(request.map(|tool| {
                surface::inset(cx)
                    .id(("permission-request", index))
                    .max_h(px(MAX_BODY_HEIGHT))
                    .overflow_y_scroll()
                    .font_family(cx.theme().mono_font_family.clone())
                    .child(tool.title.clone())
            }))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .children(
                        permission
                            .options
                            .iter()
                            .enumerate()
                            .map(|(number, option)| {
                                let id = SharedString::from(format!("answer-{index}-{number}"));
                                let selector = id.to_string();
                                let (permission, choice) =
                                    (permission.id.clone(), option.id.clone());
                                div().debug_selector(move || selector).child(
                                    Button::new(id)
                                        .small()
                                        // One choice stands out: the first that allows.
                                        .map(|button| match option.allows {
                                            true if first_allow == Some(number) => button.primary(),
                                            true => button.ghost(),
                                            false => button.outline(),
                                        })
                                        .label(option.name.clone())
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.session
                                                .read(cx)
                                                .answer(permission.clone(), choice.clone());
                                        })),
                                )
                            }),
                    ),
            )
    }

    fn render_body(
        &self,
        index: usize,
        part: usize,
        body: &Body,
        cx: &Context<Self>,
    ) -> AnyElement {
        match body {
            Body::Text(text) => div()
                .id(SharedString::from(format!("output-{index}-{part}")))
                .max_h(px(MAX_BODY_HEIGHT))
                .overflow_y_scroll()
                .text_sm()
                .child(self.render_text(text, cx))
                .into_any_element(),
            Body::Diff {
                path,
                state,
                lines,
                hunks,
                added,
                removed,
            } => {
                // The diff fills its parent, so its height comes from its lines.
                let line_height = f32::from(cx.theme().mono_font_size) * 1.6;
                let separators = *hunks as f32 * 4.;
                let height = *lines as f32 * line_height + separators;
                surface::card(cx)
                    .rounded(cx.theme().radius)
                    .child(
                        h_flex()
                            .gap_2()
                            .px_3()
                            .py_1()
                            .bg(cx.theme().muted.opacity(0.35))
                            .child(
                                Icon::new(IconName::File)
                                    .xsmall()
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(self.render_file_link(
                                format!("diff-file-{index}-{part}"),
                                path,
                                cx,
                            ))
                            .child(div().flex_1())
                            .child(surface::diff_stats(*added, *removed, cx)),
                    )
                    .child(
                        div().h(px(height.min(MAX_BODY_HEIGHT))).child(
                            Diff::new(state)
                                .header_visible(false)
                                // The card has the border.
                                .border_0()
                                // An edit has only the replaced text, not where it is.
                                .line_number(false)
                                .hunk_separator(DiffHunkSeparator::Simple),
                        ),
                    )
                    .into_any_element()
            }
        }
    }

    /// Stands in for the messages while the session opens and has none yet.
    fn render_skeleton(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let session = self.session.read(cx);
        if *session.phase() != Phase::Opening || !session.chat().entries().is_empty() {
            return None;
        }
        let line = |width: f32| Skeleton::new().w(gpui::relative(width));
        let reply = || {
            v_flex()
                .gap_2()
                .child(line(1.))
                .child(line(0.9))
                .child(line(0.6))
        };
        Some(
            v_flex()
                .debug_selector(|| "chat-skeleton".into())
                .size_full()
                .max_w(px(THREAD_WIDTH + 2. * (GUTTER + 12.)))
                .mx_auto()
                .px(px(GUTTER + 12.))
                .py_4()
                .gap_6()
                // A message of the user at the left, then the replies.
                .child(
                    h_flex().child(
                        Skeleton::new()
                            .w(px(240.))
                            .h(px(36.))
                            .rounded(cx.theme().radius_lg),
                    ),
                )
                .child(reply())
                .child(reply()),
        )
    }

    /// Whether the session is open and nobody wrote yet.
    fn is_new(&self, cx: &App) -> bool {
        let session = self.session.read(cx);
        *session.phase() == Phase::Open && session.chat().entries().is_empty()
    }

    /// Who answers, in place of the messages that a new chat does not have.
    fn render_welcome(&self, cx: &Context<Self>) -> impl IntoElement {
        let size = px(48.);
        let (avatar, title) = match &self.bot {
            Some(bot) => (bot_avatar(bot, size, cx), bot.name.clone()),
            None => (claude_avatar(size, cx), "How can I help?".into()),
        };
        let cwd = self.session.read(cx).cwd();
        let folder = cwd.file_name().unwrap_or(cwd.as_os_str()).display();
        v_flex()
            .debug_selector(|| "chat-welcome".into())
            .size_full()
            .items_center()
            .justify_center()
            .gap_3()
            .p_6()
            .child(avatar)
            .child(surface::title(title).text_lg())
            .child(
                div()
                    .text_sm()
                    .text_center()
                    .text_color(cx.theme().muted_foreground)
                    .child(format!("Ask about {folder}, or describe a change")),
            )
    }

    /// Why the session cannot go on.
    fn render_problem(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let code = |id: &'static str, text: SharedString| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .max_h(px(200.))
                .overflow_y_scroll()
                .px_2()
                .py_1()
                .rounded(cx.theme().radius)
                .bg(cx.theme().secondary)
                .text_xs()
                .font_family(cx.theme().mono_font_family.clone())
                .child(text)
        };
        let problem = v_flex()
            .debug_selector(|| "problem".into())
            .m_3()
            .p_3()
            .gap_2()
            .text_sm()
            .border_1()
            .rounded(cx.theme().radius);
        let problem = match self.session.read(cx).phase() {
            Phase::Opening | Phase::Open => return None,
            Phase::LoginRequired => {
                let command = self.login_command.clone();
                problem
                    .border_color(cx.theme().warning)
                    .child("Claude Code needs a login. Run this in a terminal, then try again:")
                    .child(code("login-command", command.clone()))
                    .child(h_flex().child(
                        Button::new("copy-login").small().label("Copy").on_click(
                            move |_, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    command.to_string(),
                                ));
                            },
                        ),
                    ))
            }
            Phase::Failed(Failure {
                command,
                message,
                stderr,
            }) => problem
                .border_color(cx.theme().danger)
                .child("Claude Code stopped working. The app ran:")
                .child(code("failed-command", command.clone().into()))
                .child(code("failed-message", message.clone().into()))
                .when(!stderr.is_empty(), |problem| {
                    problem.child(code("failed-stderr", stderr.clone().into()))
                }),
        };
        Some(
            problem.child(
                h_flex().child(
                    div().debug_selector(|| "retry".into()).child(
                        Button::new("retry")
                            .primary()
                            .small()
                            .label("Try again")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Retry))),
                    ),
                ),
            ),
        )
    }
}

impl Render for ChatView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let render_row = cx.processor(|this, index, window, cx| {
            this.prepare_row(index, window, cx);
            this.render_row(index, cx)
        });
        v_flex()
            .relative()
            .size_full()
            .drag_over::<ExternalPaths>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.attach(paths.paths().to_vec(), window, cx);
            }))
            .drag_over::<DraggedPath>(|style, _, _, cx| style.bg(cx.theme().drop_target))
            .on_drop(cx.listener(|this, dragged: &DraggedPath, window, cx| {
                this.attach(vec![dragged.path.clone()], window, cx);
            }))
            .child(div().flex_1().min_h_0().map(|area| {
                match self.render_skeleton(cx) {
                    Some(skeleton) => area.child(skeleton),
                    None if self.is_new(cx) => area.child(self.render_welcome(cx)),
                    // A hidden row must not leave a gap.
                    None => area.child(
                        MessageScroller::new("chat", self.scroller.clone(), render_row)
                            .with_row_style(StyleRefinement::default().pb_0()),
                    ),
                }
            }))
            .children(self.render_problem(cx))
            .children(self.render_notices(cx))
            .children(self.render_working(cx))
            .children(self.render_running(cx))
            .child(
                // The input keeps its margin, which matches the padding of the rows.
                div()
                    .w_full()
                    .max_w(px(THREAD_WIDTH + 24. + 2. * GUTTER))
                    .mx_auto()
                    .px(px(GUTTER))
                    .child(self.input.clone()),
            )
            // The subagent's drawer rises over the chat.
            .children(self.render_subagent_panel(cx))
    }
}

impl Row {
    /// How many lines the diffs add and remove.
    fn changes(&self) -> (usize, usize) {
        (self.bodies.iter()).fold((0, 0), |(plus, minus), body| match body {
            Body::Diff { added, removed, .. } => (plus + added, minus + removed),
            Body::Text(_) => (plus, minus),
        })
    }

    /// An edit shows its diff unless the user closes it.
    fn is_open(&self, tool: &ToolCall) -> bool {
        self.open.unwrap_or_else(|| {
            if tool.subagent.is_some() {
                // Its panel shows its report.
                return true;
            }
            // What a command prints shows while it runs.
            let runs = tool.output.is_some() && !tool.status.is_finished();
            let is_diff = |content: &ToolContent| matches!(content, ToolContent::Diff { .. });
            runs || tool.content.iter().any(is_diff)
        })
    }
}

/// The calls that launched the subagent of the call at `index`, and theirs.
fn ancestors(chat: &Chat, index: usize) -> impl Iterator<Item = usize> {
    // Each call comes after the one that launched it.
    std::iter::successors(chat.parent(index), |parent| {
        chat.parent(*parent).filter(|next| next < parent)
    })
}

/// `text` as Markdown that shows it as typed: no marks, and its line breaks.
fn literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\n' => out.push_str("  \n"),
            c if c.is_ascii_punctuation() => {
                out.push('\\');
                out.push(c);
            }
            c => out.push(c),
        }
    }
    out
}

fn markdown(text: &str, cx: &mut App) -> Entity<TextViewState> {
    cx.new(|cx| TextViewState::markdown(text, cx))
}

fn body(content: &ToolContent, cx: &mut App) -> Body {
    match content {
        ToolContent::Text(text) => Body::Text(markdown(text, cx)),
        ToolContent::Diff { path, old, new } => {
            let patch = patch(path, old.as_deref(), new);
            let hunks = patch.lines().filter(|line| line.starts_with("@@")).count();
            let lines = patch.lines().skip(2).count() - hunks;
            match DiffFile::parse(&patch) {
                Ok(files) if lines > 0 => Body::Diff {
                    added: files.iter().map(|file| file.additions()).sum(),
                    removed: files.iter().map(|file| file.deletions()).sum(),
                    path: path.clone(),
                    state: cx.new(|cx| DiffState::new(files, cx)),
                    lines,
                    hunks,
                },
                Ok(_) => Body::Text(markdown("No changes", cx)),
                Err(error) => Body::Text(markdown(
                    &format!("Cannot show the diff: {}", error.message()),
                    cx,
                )),
            }
        }
    }
}

/// The hover group of the entry at `index`, which shows its actions.
fn message_group(index: usize) -> SharedString {
    format!("message-{index}").into()
}

/// A unified diff. Its file name has only the extension of `path`, which selects
/// the syntax colors: a full path could need quoting.
fn patch(path: &Path, old: Option<&str>, new: &str) -> String {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| extension.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or("txt");
    let before = if old.is_some() {
        format!("a/file.{extension}")
    } else {
        "/dev/null".into()
    };
    TextDiff::configure()
        .timeout(DIFF_TIMEOUT)
        .diff_lines(old.unwrap_or_default(), new)
        .unified_diff()
        .missing_newline_hint(false)
        .header(&before, &format!("b/file.{extension}"))
        .to_string()
}

/// A text of several lines, such as a script, in one.
pub(super) fn one_line(text: &str) -> String {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.collect::<Vec<_>>().join(" ")
}

/// Centers `icon` on the first line of the small text beside it, so it stays
/// at the top when that text wraps.
fn first_line(icon: impl IntoElement) -> impl IntoElement {
    // The height of a line of `text_sm`, at GPUI's default line height.
    const LINE: f32 = 0.875 * 1.618;
    h_flex()
        .debug_selector(|| "first-line".into())
        .flex_none()
        .h(gpui::rems(LINE))
        .child(icon)
}

/// "4m 29s", "12s" or "1h 3m".
fn duration(time: Duration) -> String {
    let seconds = time.as_secs();
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, s) => format!("{s}s"),
        (0, m, s) => format!("{m}m {s}s"),
        (h, m, _) => format!("{h}h {m}m"),
    }
}

/// A grid of squares that twinkle while a tool runs.
fn running_icon(cx: &App) -> AnyElement {
    // Each square starts its pulse at another time, so the grid twinkles.
    const PHASES: [f32; 9] = [0., 0.55, 0.25, 0.7, 0.1, 0.85, 0.4, 0.15, 0.6];
    let color = cx.theme().primary;
    let cell = |index: usize| {
        div()
            .size(px(3.))
            .rounded(px(0.5))
            .bg(color)
            .with_animation(
                ("running-cell", index),
                Animation::new(Duration::from_millis(1400)).repeat(),
                move |cell, delta| {
                    let phase = (delta + PHASES[index]) % 1.;
                    let wave = 1. - (2. * phase - 1.).abs();
                    cell.opacity(0.2 + 0.8 * wave)
                },
            )
    };
    v_flex()
        .debug_selector(|| "running".into())
        .flex_none()
        .size(px(11.))
        .gap(px(1.))
        .children((0..3).map(|row| {
            h_flex()
                .gap(px(1.))
                .children((0..3).map(|col| cell(row * 3 + col)))
        }))
        .into_any_element()
}

/// Text that fades in and out while what it names runs. It keeps its own
/// layout, so a truncated line stays truncated.
fn pulse(id: impl Into<gpui::ElementId>, text: gpui::Div) -> impl IntoElement {
    text.with_animation(
        id,
        Animation::new(Duration::from_millis(1600))
            .repeat()
            .with_easing(bounce(ease_in_out)),
        |text, delta| text.opacity(1. - 0.75 * delta),
    )
}

/// What a tool call does once it is done: a book reads, a pencil writes, a
/// terminal runs a command and a wrench is any other tool. Until then, its
/// status.
fn tool_icon(tool: &ToolCall, cx: &App) -> AnyElement {
    if tool.status != ToolStatus::Done || tool.subagent.is_some() {
        return status_icon(tool.status, cx);
    }
    kind_icon(tool, cx)
}

/// What a tool call does.
fn kind_icon(tool: &ToolCall, cx: &App) -> AnyElement {
    use gpui_kit_assets::IconName as Kit;
    let name = match tool.kind {
        ToolKind::Read | ToolKind::Search => Kit::Book,
        ToolKind::Edit | ToolKind::Delete | ToolKind::Move => Kit::Pencil,
        ToolKind::Execute => Kit::SquareTerminal,
        ToolKind::Think | ToolKind::Fetch | ToolKind::Other => Kit::Wrench,
    };
    let selector = format!("kind-{:?}", tool.kind);
    div()
        .debug_selector(move || selector)
        .child(
            Icon::new(name)
                .xsmall()
                .text_color(cx.theme().muted_foreground),
        )
        .into_any_element()
}

fn status_icon(status: ToolStatus, cx: &App) -> AnyElement {
    let icon = |name, color| {
        Icon::new(name)
            .xsmall()
            .text_color(color)
            .into_any_element()
    };
    match status {
        ToolStatus::Pending | ToolStatus::Running => running_icon(cx),
        ToolStatus::Done => icon(IconName::Check, cx.theme().success),
        ToolStatus::Failed => icon(IconName::CircleX, cx.theme().danger),
        ToolStatus::Cancelled => icon(IconName::Minus, cx.theme().muted_foreground),
    }
}

fn render_plan(steps: &[PlanStep], cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let (muted, total) = (theme.muted_foreground, steps.len());
    let done = (steps.iter())
        .filter(|step| step.status == PlanStatus::Done)
        .count();
    surface::card(cx)
        .p_3()
        .gap_2()
        .text_sm()
        .child(
            h_flex()
                .justify_between()
                .text_xs()
                .text_color(muted)
                .child(surface::title("Plan"))
                .child(
                    div()
                        .font_family(theme.mono_font_family.clone())
                        .child(format!("{done}/{total}")),
                ),
        )
        .child(surface::progress(done as f32 / total.max(1) as f32, cx))
        .children(steps.iter().map(|step| {
            let icon = match step.status {
                PlanStatus::Pending => div()
                    .size(px(11.))
                    .rounded_full()
                    .border_1()
                    .border_color(muted)
                    .into_any_element(),
                PlanStatus::Running => running_icon(cx),
                PlanStatus::Done => Icon::new(IconName::CircleCheck)
                    .xsmall()
                    .text_color(theme.success)
                    .into_any_element(),
            };
            h_flex()
                .items_start()
                .gap_2()
                .when(step.status != PlanStatus::Running, |step| {
                    step.text_color(muted)
                })
                // One width for each icon, so the texts line up.
                .child(first_line(h_flex().w(px(14.)).justify_center().child(icon)))
                .child(
                    div()
                        .min_w_0()
                        .when(step.status == PlanStatus::Done, |text| text.line_through())
                        .child(step.text.clone()),
                )
        }))
}

/// `None` while the request waits for an answer.
fn permission_result(permission: &Permission, cx: &App) -> Option<(String, Hsla)> {
    let muted = cx.theme().muted_foreground;
    Some(match &permission.answer {
        Answer::Waiting => return None,
        Answer::Chosen(id) => {
            let option = permission.options.iter().find(|option| option.id == *id);
            let color = match option {
                Some(option) if option.allows => cx.theme().success,
                _ => muted,
            };
            let name = option.map_or(id, |option| &option.name);
            (format!("You answered: {name}"), color)
        }
        Answer::Cancelled => ("Permission request cancelled".into(), muted),
    })
}

#[derive(Debug, PartialEq)]
enum LinkTarget {
    Web,
    File(PathBuf),
}

/// Anything but a web or mail address is a file, such as `src/a.rs#L10` or `src/a.rs:10:2`.
fn link_target(url: &str, cwd: &Path) -> LinkTarget {
    if ["http://", "https://", "mailto:"]
        .iter()
        .any(|scheme| url.starts_with(scheme))
    {
        return LinkTarget::Web;
    }
    let path = url.strip_prefix("file://").unwrap_or(url);
    let mut path = path.split_once('#').map_or(path, |(path, _)| path);
    while let Some((file, line)) = path.rsplit_once(':')
        && !line.is_empty()
        && line.chars().all(|c| c.is_ascii_digit())
    {
        path = file;
    }
    LinkTarget::File(cwd.join(path.replace("%20", " ")))
}

#[cfg(test)]
mod tests {
    use domain::chat::{Message, PermissionOption, ToolUpdate, TurnEnd, Update};
    use domain::{
        chat::{CompactionStatus, OutputUpdate},
        form::{Field, Form, FormChoice, Kind, Value},
    };
    use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
    use gpui::{ListOffset, Modifiers, TestAppContext, VisualTestContext, size};

    use super::*;
    use crate::adapters::acp::{AgentNotice, Command, Event, Severity};

    #[test]
    fn links_lead_to_the_web_or_to_a_file() {
        let target = |url| link_target(url, Path::new("/work"));
        let file = |path: &str| LinkTarget::File(path.into());
        assert_eq!(target("https://a.dev/x:1"), LinkTarget::Web);
        assert_eq!(target("src/a.rs"), file("/work/src/a.rs"));
        assert_eq!(target("src/a.rs#L10"), file("/work/src/a.rs"));
        assert_eq!(target("/other/a%20b.rs:10:2"), file("/other/a b.rs"));
        assert_eq!(target("file:///work/a.rs"), file("/work/a.rs"));
        // Never handed to the system.
        assert_eq!(target("vscode://run"), file("/work/vscode://run"));
    }

    #[test]
    fn patches_parse_whatever_the_path_and_text() {
        for (path, old, new, changes) in [
            ("/w/a b\"c.rs", Some("one"), "two", (1, 1)),
            ("/w/no-extension", None, "a\nb\n", (2, 0)),
            ("/w/x.ta\tb", Some("--- a\n+++ b\n"), "", (0, 2)),
        ] {
            let files = DiffFile::parse(&patch(Path::new(path), old, new)).unwrap();
            let [file] = &files[..] else { panic!("{path}") };
            assert_eq!((file.additions(), file.deletions()), changes, "{path}");
        }
    }

    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let center = cx.debug_bounds(selector).expect(selector).center();
        cx.simulate_click(center, Modifiers::default());
        settle(cx);
    }

    struct Opened {
        files: Vec<PathBuf>,
        commands: UnboundedReceiver<Command>,
        _subscription: Option<Subscription>,
    }

    fn open(
        cx: &mut TestAppContext,
    ) -> (
        UnboundedSender<Event>,
        Entity<ChatView>,
        Entity<Opened>,
        &mut VisualTestContext,
    ) {
        cx.update(gpui_component::init);
        let (events, receiver) = unbounded();
        let (sender, commands) = unbounded();
        let session = cx.new(|cx| Session::new("/work".into(), Vec::new(), sender, receiver, cx));
        let (view, cx) =
            cx.add_window_view(|window, cx| ChatView::new(session, "login".into(), window, cx));
        let opened = cx.new(|_| Opened {
            files: Vec::new(),
            commands,
            _subscription: None,
        });
        opened.update(cx, |opened, cx| {
            opened._subscription = Some(cx.subscribe(&view, |this: &mut Opened, _, event, _| {
                if let ChatEvent::OpenFile(path) = event {
                    this.files.push(path.clone());
                }
            }));
        });
        cx.simulate_resize(size(px(900.), px(700.)));
        settle(cx);
        (events, view, opened, cx)
    }

    fn chunk(text: &str) -> Message {
        Message {
            id: Some("m".into()),
            text: text.into(),
            images: Vec::new(),
        }
    }

    #[gpui::test]
    fn shows_a_skeleton_until_the_session_opens(cx: &mut TestAppContext) {
        let (events, _, _, cx) = open(cx);
        assert!(cx.debug_bounds("chat-skeleton").is_some());

        events
            .unbounded_send(Event::Opened {
                session_id: "s".into(),
            })
            .unwrap();
        settle(cx);
        assert!(cx.debug_bounds("chat-skeleton").is_none());
    }

    #[gpui::test]
    fn copies_a_code_block(cx: &mut TestAppContext) {
        let (events, _, _, cx) = open(cx);
        let text = "Run:\n\n```sh\ncargo test\n```\n";
        let update = Update::AgentChunk(Message::from(text));
        events.unbounded_send(Event::Chat(update)).unwrap();
        settle(cx);

        click(cx, "copy-code");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref().map(str::trim_end), Some("cargo test"));
    }

    #[test]
    fn a_message_shows_as_typed() {
        assert_eq!(literal("*a*\n# b"), "\\*a\\*  \n\\# b");
    }

    #[gpui::test]
    fn copies_and_replies_to_a_question_and_its_answer(cx: &mut TestAppContext) {
        let (events, view, _, cx) = open(cx);
        let send = |update, cx: &mut VisualTestContext| {
            events.unbounded_send(Event::Chat(update)).unwrap();
            settle(cx);
        };
        send(Update::PromptSent("why?".into()), cx);
        send(Update::AgentChunk(chunk("Because.\n\nThat's all.")), cx);
        assert!(cx.debug_bounds("copy-message-0").is_some());
        assert!(cx.debug_bounds("reply-1").is_none(), "not while it answers");
        send(Update::TurnEnded(TurnEnd::Done), cx);

        click(cx, "copy-message-1");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("Because.\n\nThat's all."));
        let marked = view.read_with(cx, |view, _| view.copied);
        assert_eq!(marked, Some(1), "marked as copied");

        click(cx, "reply-1");
        let text = view.read_with(cx, |view, cx| {
            view.input.read(cx).text.read(cx).value().to_string()
        });
        assert_eq!(text, "> Because.\n>\n> That's all.\n\n");
    }

    #[gpui::test]
    fn the_input_is_as_wide_as_the_messages(cx: &mut TestAppContext) {
        let (events, _, _, cx) = open(cx);
        for width in [1400., 500.] {
            cx.simulate_resize(size(px(width), px(800.)));
            let prompt = Update::PromptSent("hi".into());
            events.unbounded_send(Event::Chat(prompt)).unwrap();
            settle(cx);
            let entry = cx.debug_bounds("entry-0").unwrap();
            let input = cx.debug_bounds("input-bar").unwrap();
            assert_eq!(
                (input.left(), input.right()),
                (entry.left(), entry.right()),
                "{width}"
            );
        }
    }

    #[gpui::test]
    fn a_message_of_the_user_is_as_wide_as_its_text(cx: &mut TestAppContext) {
        let (events, _, _, cx) = open(cx);
        for (text, selector) in [("hi", "bubble-0"), (&*"long ".repeat(200), "bubble-1")] {
            let prompt = Update::PromptSent(text.into());
            events.unbounded_send(Event::Chat(prompt)).unwrap();
            settle(cx);
            let thread = cx.debug_bounds("input-bar").unwrap();
            let bubble = cx.debug_bounds(selector).unwrap();
            assert_eq!(bubble.left(), thread.left(), "at the left");
            let part = bubble.size.width / thread.size.width;
            match text {
                "hi" => assert!(part < 0.2, "{part}"),
                _ => assert!(part > 0.7 && part <= BUBBLE_WIDTH + 0.01, "{part}"),
            }
        }
    }

    #[gpui::test]
    fn a_new_chat_welcomes_until_the_first_message(cx: &mut TestAppContext) {
        let (events, _, _, cx) = open(cx);
        assert!(
            cx.debug_bounds("chat-welcome").is_none(),
            "not while it opens"
        );
        let session_id = "s".into();
        events.unbounded_send(Event::Opened { session_id }).unwrap();
        settle(cx);
        assert!(cx.debug_bounds("chat-welcome").is_some());
        let prompt = Update::PromptSent("hi".into());
        events.unbounded_send(Event::Chat(prompt)).unwrap();
        settle(cx);
        assert!(cx.debug_bounds("chat-welcome").is_none());
    }

    #[gpui::test]
    fn avatars_show_who_writes_beside_the_messages(cx: &mut TestAppContext) {
        let (events, _, _, cx) = open(cx);
        let send = |update, cx: &mut VisualTestContext| {
            events.unbounded_send(Event::Chat(update)).unwrap();
            settle(cx);
        };
        let agent = |id: &str, text: &str| {
            Update::AgentChunk(Message {
                id: Some(id.into()),
                ..chunk(text)
            })
        };
        send(Update::PromptSent("hi".into()), cx);
        send(agent("a", "Let me look."), cx);
        send(
            Update::Tool(ToolUpdate {
                id: "t".into(),
                title: Some("ls".into()),
                status: Some(ToolStatus::Done),
                ..ToolUpdate::default()
            }),
            cx,
        );
        send(agent("b", "Done."), cx);
        let bounds = |cx: &mut VisualTestContext, name| cx.debug_bounds(name);
        let (user, message) = (bounds(cx, "avatar-user-0"), bounds(cx, "entry-0"));
        assert!(user.unwrap().right() < message.unwrap().left());
        let (claude, answer) = (bounds(cx, "avatar-agent-1"), bounds(cx, "entry-1"));
        assert!(claude.unwrap().left() > answer.unwrap().right());
        assert!(user.unwrap().left() >= px(0.) && claude.unwrap().right() <= px(900.));
        // A short answer is at the right too.
        let text = bounds(cx, "answer-1").unwrap();
        assert_eq!(text.right(), answer.unwrap().right());
        assert!(text.left() > answer.unwrap().center().x, "{text:?}");
        assert!(bounds(cx, "avatar-agent-3").is_none(), "once in a turn");

        // With the work folded, the answer is the first message that shows.
        send(Update::TurnEnded(TurnEnd::Done), cx);
        assert!(bounds(cx, "avatar-agent-1").is_none());
        assert!(bounds(cx, "avatar-agent-3").is_some());
        // In a narrow chat they still fit.
        cx.simulate_resize(size(px(400.), px(700.)));
        settle(cx);
        let user = bounds(cx, "avatar-user-0").unwrap();
        assert!(user.left() >= px(0.), "{user:?}");
        assert!(bounds(cx, "avatar-agent-3").unwrap().right() <= px(400.));
    }

    #[gpui::test]
    fn a_script_takes_one_line_until_it_is_opened(cx: &mut TestAppContext) {
        let (events, _, _, cx) = open(cx);
        let script = Update::Tool(ToolUpdate {
            id: "t".into(),
            title: Some("python3 - <<'E'\nimport re\n\n    print(1)\nE".into()),
            kind: Some(ToolKind::Execute),
            status: Some(ToolStatus::Running),
            ..ToolUpdate::default()
        });
        for update in [Update::PromptSent("hi".into()), script] {
            events.unbounded_send(Event::Chat(update)).unwrap();
        }
        settle(cx);
        let height = |cx: &mut VisualTestContext| {
            let title = cx.debug_bounds("title-1").unwrap();
            title.size.height
        };
        let short = height(cx);
        assert!(short < px(30.), "{short:?}");
        click(cx, "header-1");
        assert!(height(cx) > short * 4., "all its lines");
        click(cx, "header-1");
        assert_eq!(height(cx), short);
        assert_eq!(one_line("a\n\n  b  \nc"), "a b c");
    }

    #[gpui::test]
    fn a_finished_turn_shows_its_answer_and_folds_its_work(cx: &mut TestAppContext) {
        let (events, _, _, cx) = open(cx);
        let send = |event, cx: &mut VisualTestContext| {
            events.unbounded_send(event).unwrap();
            settle(cx);
        };
        send(
            Event::Opened {
                session_id: "s".into(),
            },
            cx,
        );
        send(Event::Chat(Update::PromptSent("hi".into())), cx);
        let run = |status| ToolUpdate {
            id: "t".into(),
            title: Some(format!("cargo test {}", "--long-flag ".repeat(40))),
            kind: Some(ToolKind::Execute),
            status: Some(status),
            output: Some(OutputUpdate::Append("ok".into())),
            ..ToolUpdate::default()
        };
        // A running command twinkles, and its work shows as it goes.
        send(Event::Chat(Update::Tool(run(ToolStatus::Running))), cx);
        assert!(cx.debug_bounds("running").is_some());
        // A long title is cut short in its card while it pulses.
        let title = cx.debug_bounds("title-1").unwrap();
        assert!(title.right() <= cx.debug_bounds("entry-1").unwrap().right());
        // It opens by itself while it runs, with its title still in one line.
        let shown = cx.debug_bounds("entry-1").unwrap().size.height;
        assert!(title.size.height < px(30.), "{title:?}");
        // Opened by the user, the title wraps and the icons stay on its first line.
        click(cx, "header-1");
        let closed = cx.debug_bounds("entry-1").unwrap().size.height;
        assert!(closed < shown, "the output hides");
        click(cx, "header-1");
        let title = cx.debug_bounds("title-1").unwrap();
        let icon = cx.debug_bounds("running").unwrap();
        assert!(title.size.height > px(40.), "it wraps");
        assert!(icon.top() - title.top() < px(8.), "{icon:?} {title:?}");
        send(Event::Chat(Update::Tool(run(ToolStatus::Done))), cx);
        assert!(cx.debug_bounds("running").is_none());
        assert!(
            cx.debug_bounds("kind-Execute").is_some(),
            "a done command shows a terminal"
        );
        send(Event::Chat(Update::AgentChunk(chunk("All green."))), cx);
        assert!(cx.debug_bounds("entry-1").is_some());
        assert!(cx.debug_bounds("worked-0").is_none());

        // Once it ends, only the answer shows, below what the work took.
        send(Event::Chat(Update::TurnEnded(TurnEnd::Done)), cx);
        assert!(cx.debug_bounds("entry-1").is_none());
        assert!(cx.debug_bounds("entry-2").is_some());
        let worked = cx.debug_bounds("worked-0").unwrap();
        assert!(worked.top() < cx.debug_bounds("entry-2").unwrap().top());
        click(cx, "worked-0");
        assert!(cx.debug_bounds("entry-1").is_some());
        click(cx, "worked-0");
        assert!(cx.debug_bounds("entry-1").is_none());
    }

    #[test]
    fn says_how_long_a_turn_worked() {
        let time = |seconds| duration(Duration::from_secs(seconds));
        assert_eq!(time(12), "12s");
        assert_eq!(time(269), "4m 29s");
        assert_eq!(time(3780), "1h 3m");
    }

    #[gpui::test]
    fn shows_a_turn_as_it_arrives(cx: &mut TestAppContext) {
        let (events, view, opened, cx) = open(cx);
        let send = |update, cx: &mut VisualTestContext| {
            events.unbounded_send(Event::Chat(update)).unwrap();
            settle(cx);
        };
        events
            .unbounded_send(Event::Opened {
                session_id: "s".into(),
            })
            .unwrap();
        settle(cx);

        send(Update::PromptSent("hi".into()), cx);

        // Thoughts stay closed until clicked.
        send(Update::ThoughtChunk(chunk("hmm")), cx);
        assert!(cx.debug_bounds("body-1").is_none());
        click(cx, "header-1");
        assert!(cx.debug_bounds("body-1").is_some());

        // Streamed text grows one message.
        send(Update::AgentChunk(chunk("one\n\n")), cx);
        let short = cx.debug_bounds("entry-2").unwrap().size.height;
        send(Update::AgentChunk(chunk("two\n\nthree")), cx);
        assert!(cx.debug_bounds("entry-2").unwrap().size.height > short);
        assert_eq!(view.read_with(cx, |view, _| view.rows.len()), 3);

        // An edit shows its diff, and its file opens.
        let edit = ToolUpdate {
            id: "t".into(),
            title: Some("Edit a.rs".into()),
            locations: Some(vec!["/work/a.rs".into()]),
            ..Default::default()
        };
        send(Update::Tool(edit), cx);
        assert!(cx.debug_bounds("body-3").is_none());
        let diff = ToolContent::Diff {
            path: "/work/a.rs".into(),
            old: Some("one".into()),
            new: "two".into(),
        };
        send(
            Update::Tool(ToolUpdate {
                id: "t".into(),
                status: Some(ToolStatus::Done),
                content: Some(vec![diff]),
                ..Default::default()
            }),
            cx,
        );
        assert!(cx.debug_bounds("body-3").is_some());
        click(cx, "diff-file-3-0");
        assert_eq!(
            opened.read_with(cx, |opened, _| opened.files.clone()),
            [Path::new("/work/a.rs")]
        );
        click(cx, "header-3");
        assert!(cx.debug_bounds("body-3").is_none());
        click(cx, "file-3-0");
        assert_eq!(opened.read_with(cx, |opened, _| opened.files.len()), 2);

        // A new plan replaces the one shown.
        let step = |text: &str| PlanStep {
            text: text.into(),
            status: PlanStatus::Running,
        };
        send(Update::Plan(vec![step("a")]), cx);
        let short = cx.debug_bounds("entry-4").unwrap().size.height;
        send(Update::Plan(vec![step("a"), step("b")]), cx);
        assert!(cx.debug_bounds("entry-4").unwrap().size.height > short);
        assert!(cx.debug_bounds("entry-5").is_none());

        send(Update::TurnEnded(TurnEnd::Done), cx);
        // What the user closed stays closed.
        assert!(cx.debug_bounds("body-3").is_none());
    }

    #[gpui::test]
    fn a_recorded_subagent_in_the_background_leaves_the_chat_free(cx: &mut TestAppContext) {
        let (events, _, _, cx) = open(cx);
        let session_id = "s".into();
        events.unbounded_send(Event::Opened { session_id }).unwrap();
        let transcript = include_str!("../../tests/fixtures/acp/background_subagent.jsonl");
        // Up to the end of the subagent's command, while the turn waits for it.
        for line in transcript
            .lines()
            .take_while(|line| !line.contains("terminal_exit"))
        {
            let line: serde_json::Value = serde_json::from_str(line).unwrap();
            let (message, params) = (&line["message"], &line["message"]["params"]);
            let event = match message["method"].as_str() {
                Some("session/prompt") => {
                    let text = params["prompt"][0]["text"].as_str().unwrap();
                    Some(Event::Chat(Update::PromptSent(text.into())))
                }
                Some(method) if line["from"] == "agent" => {
                    crate::adapters::acp::translate::notification(method, params)
                }
                _ => None,
            };
            if let Some(event) = event {
                events.unbounded_send(event).unwrap();
            }
        }
        settle(cx);
        assert!(cx.debug_bounds("running-badge").is_some());
        assert!(
            cx.debug_bounds("running").is_some(),
            "the card has the loader"
        );
        assert!(cx.debug_bounds("stop").is_none() && cx.debug_bounds("send").is_some());
    }

    #[gpui::test]
    fn a_subagent_in_the_background_leaves_the_chat_free(cx: &mut TestAppContext) {
        let (events, _, _, cx) = open(cx);
        let send = |update, cx: &mut VisualTestContext| {
            events.unbounded_send(Event::Chat(update)).unwrap();
            settle(cx);
        };
        send(Update::PromptSent("make a pdf".into()), cx);
        assert!(cx.debug_bounds("stop").is_some());
        assert!(cx.debug_bounds("working-for").is_some());
        // Its call ends as it starts, and the turn waits for it.
        send(
            Update::Tool(ToolUpdate {
                id: "agent".into(),
                title: Some("PDF".into()),
                status: Some(ToolStatus::Done),
                subagent: Some("typst".into()),
                background: true,
                ..Default::default()
            }),
            cx,
        );
        send(Update::AgentChunk(chunk("It is working on it.")), cx);
        assert!(cx.debug_bounds("running-badge").is_some());
        assert!(
            cx.debug_bounds("running").is_some(),
            "the card has the loader"
        );
        assert!(cx.debug_bounds("stop").is_none() && cx.debug_bounds("send").is_some());
        // Only the subagent works, so the agent does not show as working.
        assert!(cx.debug_bounds("working-for").is_none());

        send(Update::TurnEnded(TurnEnd::Done), cx);
        assert!(cx.debug_bounds("running-badge").is_none());
        assert!(cx.debug_bounds("running").is_none());
    }

    #[gpui::test]
    fn a_subagent_shows_as_a_card_that_opens_its_panel(cx: &mut TestAppContext) {
        let (events, _, _, cx) = open(cx);
        let send = |update, cx: &mut VisualTestContext| {
            events.unbounded_send(Event::Chat(update)).unwrap();
            settle(cx);
        };
        let tool = |id: &str, status, change: &dyn Fn(&mut ToolUpdate)| {
            let mut update = ToolUpdate {
                id: id.into(),
                title: Some(id.into()),
                status: Some(status),
                ..Default::default()
            };
            change(&mut update);
            Update::Tool(update)
        };
        let height = |entry: &'static str, cx: &mut VisualTestContext| {
            cx.debug_bounds(entry)
                .map_or(px(0.), |bounds| bounds.size.height)
        };
        let launch = |update: &mut ToolUpdate| {
            update.subagent = Some("Explore".into());
            update.prompt = Some("Find the bug".into());
        };
        let child = |update: &mut ToolUpdate| update.parent = Some("agent".into());
        let said = |text: &str| Update::SubagentChunk {
            parent: "agent".into(),
            chunk: chunk(text),
        };
        send(tool("agent", ToolStatus::Running, &launch), cx);
        send(tool("read", ToolStatus::Done, &child), cx);
        send(tool("grep", ToolStatus::Running, &child), cx);
        send(said("Found it"), cx);
        // The calls and words are only in the panel, and leave no gap.
        assert!(cx.debug_bounds("subagent-0").is_some());
        assert_eq!(
            (
                height("entry-1", cx),
                height("entry-2", cx),
                height("entry-3", cx)
            ),
            (px(0.), px(0.), px(0.))
        );
        assert!(cx.debug_bounds("subagent-panel").is_none());

        // A badge over the input lists the running subagents.
        click(cx, "running-badge");
        click(cx, "running-subagent-0");
        assert!(cx.debug_bounds("running-list").is_none());
        // The sheet is its own space under the chat, in place of the input.
        let sheet = cx.debug_bounds("subagent-panel").unwrap();
        let card = cx.debug_bounds("subagent-0").unwrap();
        assert!(card.bottom() <= sheet.top(), "{card:?} {sheet:?}");
        // Clicking out of the drawer closes it.
        cx.simulate_click(card.center(), gpui::Modifiers::none());
        settle(cx);
        assert!(cx.debug_bounds("subagent-panel").is_none());

        click(cx, "subagent-0");
        for shown in [
            "subagent-prompt",
            "calls-1",
            "subagent-text-3",
            "subagent-working",
        ] {
            assert!(cx.debug_bounds(shown).is_some(), "{shown}");
        }
        assert!(cx.debug_bounds("call-2").is_none());
        click(cx, "calls-1");
        assert!(cx.debug_bounds("call-1").is_some() && cx.debug_bounds("call-2").is_some());

        send(tool("agent", ToolStatus::Done, &|_| {}), cx);
        assert!(cx.debug_bounds("subagent-working").is_none());
        click(cx, "close-subagent");
        assert!(cx.debug_bounds("running-badge").is_none());
        click(cx, "subagent-0");
        click(cx, "close-subagent");
        assert!(cx.debug_bounds("subagent-panel").is_none());
    }

    #[gpui::test]
    fn calls_that_are_done_fold_into_one_line(cx: &mut TestAppContext) {
        let (events, _, _, cx) = open(cx);
        let send = |update, cx: &mut VisualTestContext| {
            events.unbounded_send(Event::Chat(update)).unwrap();
            settle(cx);
        };
        let call = |id: &str, status| {
            Update::Tool(ToolUpdate {
                id: id.into(),
                title: Some(id.into()),
                kind: Some(ToolKind::Execute),
                status: Some(status),
                ..Default::default()
            })
        };
        send(Update::PromptSent("go".into()), cx);
        send(call("a", ToolStatus::Done), cx);
        send(call("b", ToolStatus::Running), cx);
        assert!(cx.debug_bounds("group-1").is_none());
        let before = cx.debug_bounds("title-2").unwrap().top();
        send(call("b", ToolStatus::Done), cx);
        assert!(cx.debug_bounds("group-1").is_some());
        assert!(cx.debug_bounds("title-1").is_none() && cx.debug_bounds("title-2").is_none());

        click(cx, "group-1");
        assert!(cx.debug_bounds("title-1").is_some());
        assert!(
            cx.debug_bounds("title-2").unwrap().top() > before,
            "under the line"
        );
        // One that comes later joins the open group.
        send(call("c", ToolStatus::Done), cx);
        assert!(cx.debug_bounds("title-3").is_some());
        click(cx, "group-1");
        assert!(cx.debug_bounds("title-1").is_none() && cx.debug_bounds("title-3").is_none());
    }

    #[gpui::test]
    fn a_command_in_the_background_shows_its_output_in_the_panel(cx: &mut TestAppContext) {
        let (events, _, _, cx) = open(cx);
        let send = |event, cx: &mut VisualTestContext| {
            events.unbounded_send(event).unwrap();
            settle(cx);
        };
        let server = |change: &dyn Fn(&mut ToolUpdate)| {
            let mut update = ToolUpdate {
                id: "t".into(),
                ..Default::default()
            };
            change(&mut update);
            Event::Chat(Update::Tool(update))
        };
        let print = |text: &str| {
            let text = text.to_owned();
            server(&move |it| it.output = Some(OutputUpdate::Append(text.clone())))
        };
        let session_id = "s".into();
        send(Event::Opened { session_id }, cx);
        send(Event::Chat(Update::PromptSent("serve".into())), cx);
        send(
            server(&|it| {
                it.title = Some("npm run dev".into());
                it.kind = Some(ToolKind::Execute);
                it.status = Some(ToolStatus::Done);
                it.background = true;
            }),
            cx,
        );
        send(Event::Chat(Update::AgentChunk(chunk("It runs."))), cx);
        send(Event::Chat(Update::TurnEnded(TurnEnd::Done)), cx);
        // It goes on after its turn, and leaves the input free.
        assert!(cx.debug_bounds("stop").is_none());
        click(cx, "running-badge");
        click(cx, "running-command-0");
        assert!(cx.debug_bounds("subagent-panel").is_some());
        assert!(cx.debug_bounds("no-output").is_some());
        send(print("one\n"), cx);
        assert!(cx.debug_bounds("output-1-1").is_some());
        send(print("two\n"), cx);
        assert!(cx.debug_bounds("output-1-2").is_some(), "as it arrives");

        send(server(&|it| it.exited = true), cx);
        assert!(cx.debug_bounds("subagent-working").is_none());
        assert!(cx.debug_bounds("output-1-2").is_some());
        click(cx, "close-subagent");
        assert!(cx.debug_bounds("running-badge").is_none());
    }

    #[gpui::test]
    fn commands_in_the_background_end_with_their_process(cx: &mut TestAppContext) {
        let (events, view, _, cx) = open(cx);
        let launch = |id: &str| {
            Event::Chat(Update::Tool(ToolUpdate {
                id: id.into(),
                status: Some(ToolStatus::Done),
                background: true,
                ..Default::default()
            }))
        };
        let status = |id: &str, cx: &mut VisualTestContext| {
            view.read_with(cx, |view, cx| {
                view.session.read(cx).chat().tool(id).unwrap().status
            })
        };
        events.unbounded_send(launch("past")).unwrap();
        let session_id = "s".into();
        events.unbounded_send(Event::Opened { session_id }).unwrap();
        settle(cx);
        assert!(cx.debug_bounds("running-badge").is_none());
        assert_eq!(status("past", cx), ToolStatus::Done);

        events.unbounded_send(launch("now")).unwrap();
        settle(cx);
        assert!(cx.debug_bounds("running-badge").is_some());
        let failure = Failure {
            command: "claude".into(),
            message: "gone".into(),
            stderr: String::new(),
        };
        events.unbounded_send(Event::Failed(failure)).unwrap();
        settle(cx);
        assert!(cx.debug_bounds("running-badge").is_none());
        assert_eq!(status("now", cx), ToolStatus::Cancelled);
    }

    #[gpui::test]
    fn follows_the_end_until_the_user_scrolls_up(cx: &mut TestAppContext) {
        let (events, view, _, cx) = open(cx);
        let say = |text: &str, cx: &mut VisualTestContext| {
            events
                .unbounded_send(Event::Chat(Update::AgentChunk(chunk(text))))
                .unwrap();
            settle(cx);
        };
        let top = |cx: &mut VisualTestContext| {
            view.read_with(cx, |view, cx| view.scroller.read(cx).logical_scroll_top())
        };
        events
            .unbounded_send(Event::Chat(Update::PromptSent("hi".into())))
            .unwrap();
        say(&"line\n\n".repeat(100), cx);
        let before = top(cx).offset_in_item;
        say(&"line\n\n".repeat(100), cx);
        let after = top(cx).offset_in_item;
        assert!(after > before && before > px(0.), "{before} {after}");

        view.update(cx, |view, cx| {
            view.scroller.update(cx, |scroller, cx| {
                let start = ListOffset {
                    item_ix: 0,
                    offset_in_item: px(0.),
                };
                scroller.scroll_to_offset(start, cx);
            });
        });
        settle(cx);
        say(&"line\n\n".repeat(100), cx);
        assert_eq!((top(cx).item_ix, top(cx).offset_in_item), (0, px(0.)));
    }

    #[gpui::test]
    fn answers_a_permission_with_the_chosen_option(cx: &mut TestAppContext) {
        let (events, _, opened, cx) = open(cx);
        let send = |update, cx: &mut VisualTestContext| {
            events.unbounded_send(Event::Chat(update)).unwrap();
            settle(cx);
        };
        let option = |id: &str, allows| PermissionOption {
            id: id.into(),
            name: id.into(),
            allows,
        };
        let request = |id: &str| Update::PermissionRequested {
            id: id.into(),
            tool: ToolUpdate {
                id: id.into(),
                title: Some("make".into()),
                ..Default::default()
            },
            options: vec![option("yes", true), option("no", false)],
        };
        let answer = |id: &str, option: &str| Command::Answer {
            id: id.into(),
            option: option.into(),
        };
        let sent = |cx: &mut VisualTestContext| {
            opened.update(cx, |opened, _| opened.commands.try_recv().ok())
        };
        send(Update::PromptSent("hi".into()), cx);
        send(request("a"), cx);
        send(request("b"), cx);

        // Two requests at once are answered on their own, in any order.
        click(cx, "answer-4-1");
        assert_eq!(sent(cx), Some(answer("b", "no")));
        send(
            Update::PermissionAnswered {
                id: "b".into(),
                option: "no".into(),
            },
            cx,
        );
        assert!(cx.debug_bounds("permission-4").is_none());
        assert!(cx.debug_bounds("permission-2").is_some());

        click(cx, "answer-2-0");
        assert_eq!(sent(cx), Some(answer("a", "yes")));
        assert_eq!(sent(cx), None);

        // Nothing can be answered after the turn ends.
        send(Update::TurnEnded(TurnEnd::Cancelled), cx);
        assert!(cx.debug_bounds("permission-2").is_none());
    }

    #[gpui::test]
    fn shows_what_a_command_prints_while_it_runs(cx: &mut TestAppContext) {
        let (events, view, _, cx) = open(cx);
        let tool = |output: &str, exit_code, status, cx: &mut VisualTestContext| {
            let update = ToolUpdate {
                id: "t".into(),
                title: Some("make".into()),
                status: Some(status),
                output: Some(OutputUpdate::Append(output.into())),
                exit_code,
                ..Default::default()
            };
            events
                .unbounded_send(Event::Chat(Update::Tool(update)))
                .unwrap();
            settle(cx);
        };
        tool("# one\n", None, ToolStatus::Running, cx);
        assert!(cx.debug_bounds("output-0-1").is_some());
        tool("\x1b[31m*two*\x1b[0m\n", None, ToolStatus::Running, cx);
        assert!(cx.debug_bounds("output-0-2").is_some());
        // What looks like Markdown stays as it was printed.
        let lines = view.read_with(cx, |view, _| view.rows[0].output.clone());
        assert_eq!(&lines[..], ["# one", "*two*"]);

        tool("", Some(2), ToolStatus::Failed, cx);
        assert!(cx.debug_bounds("exit-code-0-2").is_some());
        assert!(
            cx.debug_bounds("output-0-2").is_none(),
            "it closes when it ends"
        );
        click(cx, "header-0");
        assert!(cx.debug_bounds("output-0-2").is_some());

        // A long output has a fixed height, and draws only a part.
        tool(&"line\n".repeat(50_000), None, ToolStatus::Failed, cx);
        let height = cx.debug_bounds("output-0-50002").unwrap().size.height;
        assert!(height < px(MAX_BODY_HEIGHT + 20.));
    }

    #[gpui::test]
    fn shows_compactions_notices_and_images(cx: &mut TestAppContext) {
        let (events, view, _, cx) = open(cx);
        let send = |event, cx: &mut VisualTestContext| {
            events.unbounded_send(event).unwrap();
            settle(cx);
        };
        let compaction = |status, error: Option<&str>| {
            Event::Chat(Update::Compaction {
                id: "c".into(),
                status,
                summary: None,
                error: error.map(Into::into),
            })
        };
        send(compaction(CompactionStatus::Running, None), cx);
        assert!(cx.debug_bounds("compaction-Running-0").is_some());
        let summary = Update::CompactionSummary {
            id: "c".into(),
            text: "kept".into(),
        };
        send(Event::Chat(summary), cx);
        send(compaction(CompactionStatus::Done, None), cx);
        assert!(cx.debug_bounds("compaction-Done-0").is_some());
        assert!(cx.debug_bounds("body-0").is_none());
        click(cx, "header-0");
        assert!(cx.debug_bounds("body-0").is_some());
        send(compaction(CompactionStatus::Failed, Some("no room")), cx);
        assert!(cx.debug_bounds("compaction-error-0").is_some());

        let notice = |severity| {
            Event::AgentNotice(AgentNotice {
                severity,
                title: "MCP server unavailable".into(),
                description: Some("It did not start".into()),
            })
        };
        send(notice(Severity::Warning), cx);
        send(notice(Severity::Error), cx);
        assert!(cx.debug_bounds("notice-warning-0").is_some());
        assert!(cx.debug_bounds("notice-error-1").is_some());
        click(cx, "dismiss-0");
        assert!(cx.debug_bounds("notice-error-0").is_some());
        assert!(cx.debug_bounds("notice-error-1").is_none());
        assert_eq!(view.read_with(cx, |view, _| view.rows.len()), 1);

        let image = domain::image::Image::new(b"GIF89a".to_vec()).unwrap();
        let message = Message {
            images: vec![image.clone(), image],
            ..Message::default()
        };
        send(Event::Chat(Update::PromptSent(message)), cx);
        assert!(cx.debug_bounds("images-1-2").is_some());
    }

    #[gpui::test]
    fn answers_a_form_with_choices_and_text(cx: &mut TestAppContext) {
        let (events, _, opened, cx) = open(cx);
        let send = |update, cx: &mut VisualTestContext| {
            events.unbounded_send(Event::Chat(update)).unwrap();
            settle(cx);
        };
        let sent = |cx: &mut VisualTestContext| {
            opened.update(cx, |opened, _| opened.commands.try_recv().ok())
        };
        let choices = || {
            ["a", "b"]
                .map(|value| FormChoice {
                    value: value.into(),
                    title: value.to_uppercase(),
                    description: Some("why".into()),
                })
                .to_vec()
        };
        let field = |key: &str, required, kind| Field {
            key: key.into(),
            title: None,
            description: None,
            required,
            kind,
        };
        let form = |id: &str| {
            let (default, min, max) = (Vec::new(), None, None);
            Update::FormRequested(Form {
                id: id.into(),
                message: "Which?".into(),
                fields: vec![
                    field(
                        "one",
                        true,
                        Kind::One {
                            choices: choices(),
                            default: None,
                        },
                    ),
                    field(
                        "many",
                        false,
                        Kind::Many {
                            choices: choices(),
                            default,
                            min,
                            max,
                        },
                    ),
                    field("sure", false, Kind::Bool { default: None }),
                    field(
                        "note",
                        false,
                        Kind::Text {
                            default: None,
                            min_length: None,
                            max_length: None,
                            pattern: None,
                            format: None,
                        },
                    ),
                ],
                answer: FormAnswer::Waiting,
            })
        };
        send(Update::PromptSent("hi".into()), cx);
        send(form("1"), cx);
        click(cx, "send-form-1");
        assert!(cx.debug_bounds("error-one").is_some());
        assert_eq!(sent(cx), None, "a required field is empty");

        // One choice replaces the other, and several add up.
        click(cx, "pick-one-a");
        click(cx, "pick-one-b");
        click(cx, "pick-many-a");
        click(cx, "pick-many-b");
        click(cx, "pick-sure-No");
        click(cx, "field-note");
        let bounds = cx.debug_bounds("field-note").unwrap();
        let input = gpui::point(bounds.left() + px(40.), bounds.bottom() - px(14.));
        cx.simulate_click(input, Modifiers::default());
        settle(cx);
        cx.simulate_input("other");
        settle(cx);
        click(cx, "send-form-1");
        let values = [
            ("one", Value::Text("b".into())),
            ("many", Value::Many(vec!["a".into(), "b".into()])),
            ("sure", Value::Bool(false)),
            ("note", Value::Text("other".into())),
        ];
        let values = values.map(|(key, value)| (key.to_owned(), value));
        let answer = FormAnswer::Sent(values.into_iter().collect());
        let id = "1".to_owned();
        let expected = Command::AnswerForm {
            id: id.clone(),
            answer: answer.clone(),
        };
        assert_eq!(sent(cx), Some(expected));
        send(Update::FormAnswered { id, answer }, cx);
        assert!(cx.debug_bounds("answers-sent-1").is_some());
        assert!(cx.debug_bounds("form-1").is_none());

        send(form("2"), cx);
        click(cx, "skip-2");
        let (id, answer) = ("2".to_owned(), FormAnswer::Skipped);
        assert_eq!(sent(cx), Some(Command::AnswerForm { id, answer }));
        send(Update::TurnEnded(TurnEnd::Cancelled), cx);
        // The ended turn folds its work, the forms too.
        assert!(cx.debug_bounds("answers-cancelled-2").is_none());
        click(cx, "worked-0");
        assert!(cx.debug_bounds("answers-cancelled-2").is_some());
    }
}

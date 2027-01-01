//! A running Claude Code session: its chat, and the commands to its adapter.

use std::{
    collections::HashMap,
    ops::Range,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use agent_client_protocol::AcpAgentConfig;
use chrono::{DateTime, Utc};
use domain::{
    app_tool::{AppCall, AppResult},
    chat::{Chat, Entry, Message, SessionState, TurnEnd, Update},
    command::SlashCommand,
    form::FormAnswer,
    options::{OptionKind, SessionOption},
    usage::{ContextUse, UsageWindow},
};
use futures::{
    StreamExt as _,
    channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
};
use gpui::{AppContext as _, Context, EventEmitter, Task};

use crate::adapters::acp::{AgentNotice, Command, Event, Failure, Features, Start, open_session};

#[derive(Clone, Debug, PartialEq)]
pub enum SessionEvent {
    Opened {
        id: String,
    },
    /// These chat entries changed or are new.
    Changed(Range<usize>),
    /// [`Chat::state`] has another value.
    StateChanged,
    /// [`Session::title`] has another value.
    TitleChanged,
    /// [`Session::phase`] is no longer [`Phase::Open`] or will never be.
    Broken,
    /// Claude calls one of the app's tools; see [`Session::answer_app`].
    AppCall {
        id: String,
        call: AppCall,
    },
    Usage(Vec<UsageWindow>),
    /// Something failed that the session survives.
    Notice(String),
}

/// Whether the session can be used.
#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Opening,
    Open,
    LoginRequired,
    Failed(Failure),
}

pub struct Session {
    /// `None` until the adapter has opened the session.
    id: Option<String>,
    cwd: PathBuf,
    /// Other folders that the session reaches.
    folders: Vec<PathBuf>,
    phase: Phase,
    chat: Chat,
    title: Option<String>,
    /// When the chat last changed in this run of the app.
    last_activity: Option<DateTime<Utc>>,
    options: Vec<SessionOption>,
    features: Features,
    slash_commands: Vec<SlashCommand>,
    context: Option<ContextUse>,
    /// What the agent told and the user has not dismissed.
    notices: Vec<AgentNotice>,
    /// The user message that started the running turn, and when.
    turn_started: Option<(usize, Instant)>,
    /// How long the turns of this run of the app worked, by their user message.
    worked: HashMap<usize, Duration>,
    commands: UnboundedSender<Command>,
    _receive: Task<()>,
    /// The adapter, which ends when this is dropped. Tests have none.
    process: Option<Task<()>>,
}

impl EventEmitter<SessionEvent> for Session {}

impl Session {
    /// Starts an adapter process with a session in `cwd` that also reaches
    /// `folders`.
    pub fn open(
        adapter: AcpAgentConfig,
        cwd: PathBuf,
        folders: Vec<PathBuf>,
        start: Start,
        app_tools: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let (commands, events, process) =
            open_session(adapter, cwd.clone(), folders.clone(), start, app_tools);
        let mut session = Self::new(cwd, folders, commands, events, cx);
        session.process = Some(cx.background_spawn(process));
        session
    }

    /// A session that talks over these channels in place of an adapter process.
    pub fn new(
        cwd: PathBuf,
        folders: Vec<PathBuf>,
        commands: UnboundedSender<Command>,
        events: UnboundedReceiver<Event>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            id: None,
            cwd,
            folders,
            phase: Phase::Opening,
            chat: Chat::default(),
            title: None,
            last_activity: None,
            options: Vec::new(),
            features: Features::default(),
            slash_commands: Vec::new(),
            context: None,
            notices: Vec::new(),
            turn_started: None,
            worked: HashMap::new(),
            commands,
            _receive: Self::follow(events, cx),
            process: None,
        }
    }

    fn follow(mut events: UnboundedReceiver<Event>, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            while let Some(event) = events.next().await {
                if this.update(cx, |this, cx| this.receive(event, cx)).is_err() {
                    break;
                }
            }
        })
    }

    /// Starts another adapter process for this session, and keeps its chat.
    pub fn reconnect(
        &mut self,
        adapter: AcpAgentConfig,
        folders: Vec<PathBuf>,
        start: Start,
        app_tools: bool,
        cx: &mut Context<Self>,
    ) {
        let (commands, events, process) =
            open_session(adapter, self.cwd.clone(), folders.clone(), start, app_tools);
        self.folders = folders;
        self.attach(commands, events, cx);
        self.process = Some(cx.background_spawn(process));
    }

    /// Takes another connection in place of the broken one.
    pub(crate) fn attach(
        &mut self,
        commands: UnboundedSender<Command>,
        events: UnboundedReceiver<Event>,
        cx: &mut Context<Self>,
    ) {
        self.commands = commands;
        self._receive = Self::follow(events, cx);
        self.process = None;
        self.phase = Phase::Opening;
        cx.notify();
    }

    /// Ends the adapter. The task is done once it has ended.
    pub fn shut_down(&mut self) -> Task<()> {
        // Without a sender, the adapter has no more work.
        self.commands = unbounded().0;
        self.process.take().unwrap_or_else(|| Task::ready(()))
    }

    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    pub fn cwd(&self) -> &Path {
        &self.cwd
    }

    pub fn folders(&self) -> &[PathBuf] {
        &self.folders
    }

    pub fn chat(&self) -> &Chat {
        &self.chat
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    /// The title that Claude Code gave the session in this run of the app.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The first line of the first message, for a session without a title.
    pub fn first_message(&self) -> Option<&str> {
        self.chat.entries().iter().find_map(|entry| match entry {
            Entry::User(message) => message.text.trim().lines().next(),
            _ => None,
        })
    }

    pub fn last_activity(&self) -> Option<DateTime<Utc>> {
        self.last_activity
    }

    /// Empty until the adapter has sent them.
    pub fn options(&self) -> &[SessionOption] {
        &self.options
    }

    /// None until the adapter has started.
    pub fn features(&self) -> Features {
        self.features
    }

    /// Empty until the adapter has sent them.
    pub fn slash_commands(&self) -> &[SlashCommand] {
        &self.slash_commands
    }

    /// `None` until the agent has told it.
    pub fn context(&self) -> Option<ContextUse> {
        self.context
    }

    pub fn notices(&self) -> &[AgentNotice] {
        &self.notices
    }

    /// How long the turn that the user message at `user` started worked.
    /// `None` for a turn of an earlier run of the app.
    pub fn worked(&self, user: usize) -> Option<Duration> {
        self.worked.get(&user).copied()
    }

    /// How long the agent itself has worked on the current turn: `None` when
    /// it does not work, or only waits for the user or its subagents.
    /// `Some(None)` for a turn that an earlier run of the app started.
    pub fn working_for(&self) -> Option<Option<Duration>> {
        let working = self.chat.state() == SessionState::Working && self.chat.is_busy();
        working.then(|| self.turn_started.map(|(_, started)| started.elapsed()))
    }

    pub fn dismiss_notice(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.notices.len() {
            self.notices.remove(index);
            cx.notify();
        }
    }

    /// Sends a message, or holds it until the running turn ends. While the turn
    /// only waits for subagents in the background, it goes into the turn.
    pub fn prompt(&mut self, message: impl Into<Message>, cx: &mut Context<Self>) {
        if self.chat.is_busy() {
            self.chat.enqueue(message.into());
            cx.notify();
        } else {
            self.send(Command::Prompt(message.into()));
        }
    }

    /// Sends a waiting message now, into the running turn if there is one.
    pub fn steer_now(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(message) = self.chat.remove_waiting(index) {
            self.send(Command::Prompt(message));
            cx.notify();
        }
    }

    /// Takes a waiting message out of the queue, to drop or change it.
    pub fn remove_waiting(&mut self, index: usize, cx: &mut Context<Self>) -> Option<Message> {
        let message = self.chat.remove_waiting(index);
        cx.notify();
        message
    }

    pub fn move_waiting(&mut self, index: usize, up: bool, cx: &mut Context<Self>) {
        if up {
            self.chat.move_up(index);
        } else {
            self.chat.move_down(index);
        }
        cx.notify();
    }

    /// Whether a turn runs, also while it waits for the user or its subagents.
    pub fn is_running(&self) -> bool {
        matches!(
            self.chat.state(),
            SessionState::Working | SessionState::NeedsYou
        )
    }

    pub fn answer_form(&self, id: String, answer: FormAnswer) {
        self.send(Command::AnswerForm { id, answer });
    }

    pub fn rename(&self, title: String) {
        self.send(Command::Rename(title));
    }

    /// Gives Claude the result of its call `id`.
    pub fn answer_app(&self, id: String, result: AppResult) {
        self.send(Command::AnswerApp { id, result });
    }

    /// Answers the permission request `id` with one of its options.
    pub fn answer(&self, id: String, option: String) {
        self.send(Command::Answer { id, option });
    }

    /// Ends the running turn, and its subagents with it.
    pub fn stop(&self) {
        self.send(Command::Cancel);
    }

    pub fn set_option(&self, option: String, value: String) {
        self.send(Command::SetOption { option, value });
    }

    pub fn refresh_usage(&self) {
        self.send(Command::RefreshUsage);
    }

    fn send(&self, command: Command) {
        // It fails only after the adapter ended, which the chat already shows.
        let _ = self.commands.unbounded_send(command);
    }

    fn receive(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Features(features) => {
                self.features = features;
                cx.notify();
            }
            Event::Commands(commands) => {
                self.slash_commands = commands;
                cx.notify();
            }
            Event::Context(context) => {
                self.context = Some(context);
                cx.notify();
            }
            Event::AgentNotice(notice) => {
                self.notices.push(notice);
                cx.notify();
            }
            Event::Opened { session_id } => {
                // The commands of a loaded past ran in another process.
                self.end_commands(false, cx);
                self.id = Some(session_id.clone());
                self.phase = Phase::Open;
                cx.emit(SessionEvent::Opened { id: session_id });
                cx.notify();
            }
            Event::Chat(update) => self.apply(update, cx),
            Event::AppCall { id, call } => cx.emit(SessionEvent::AppCall { id, call }),
            Event::Usage(windows) => cx.emit(SessionEvent::Usage(windows)),
            Event::Title(title) => {
                self.title = Some(title).filter(|title| !title.trim().is_empty());
                cx.emit(SessionEvent::TitleChanged);
                cx.notify();
            }
            Event::Options(options) => {
                self.options = options;
                cx.notify();
            }
            Event::Mode(mode) => {
                let option = self
                    .options
                    .iter_mut()
                    .find(|option| option.kind == OptionKind::Mode);
                if let Some(option) = option {
                    option.current = mode;
                    cx.notify();
                }
            }
            Event::Notice(message) => cx.emit(SessionEvent::Notice(message)),
            Event::LoginRequired => self.break_off(Phase::LoginRequired, cx),
            Event::Failed(failure) => {
                let queued: Vec<_> = self.chat.queued().iter().map(|it| it.id.clone()).collect();
                for id in queued {
                    let reason = failure.message.clone();
                    self.apply(Update::QueuedRefused { id, reason }, cx);
                }
                if self.is_running() {
                    let reason = failure.message.clone();
                    self.apply(Update::TurnEnded(TurnEnd::Failed(reason)), cx);
                }
                self.break_off(Phase::Failed(failure), cx);
            }
        }
    }

    fn break_off(&mut self, phase: Phase, cx: &mut Context<Self>) {
        self.end_commands(true, cx);
        self.phase = phase;
        cx.emit(SessionEvent::Broken);
        cx.notify();
    }

    /// The commands in the background are gone with the process that ran them.
    fn end_commands(&mut self, stopped: bool, cx: &mut Context<Self>) {
        let runs = |entry: &Entry| matches!(entry, Entry::Tool(it) if it.runs_in_background());
        if self.chat.entries().iter().any(runs) {
            self.apply(Update::CommandsEnded { stopped }, cx);
        }
    }

    fn apply(&mut self, update: Update, cx: &mut Context<Self>) {
        let state = self.chat.state();
        // A loaded past also ends turns.
        let done = self.phase == Phase::Open && update == Update::TurnEnded(TurnEnd::Done);
        let starts = matches!(update, Update::PromptSent(_)) && self.turn_started.is_none();
        let ends = matches!(update, Update::TurnEnded(_));
        let changed = self.chat.apply(update);
        if self.phase == Phase::Open && starts {
            self.turn_started = Some((self.chat.entries().len() - 1, Instant::now()));
        }
        if ends && let Some((user, started)) = self.turn_started.take() {
            self.worked.insert(user, started.elapsed());
        }
        // Until the session is open, these are its past.
        if self.phase == Phase::Open {
            self.last_activity = Some(Utc::now());
        }
        cx.emit(SessionEvent::Changed(changed));
        if self.chat.state() != state {
            cx.emit(SessionEvent::StateChanged);
        }
        // Only a normal end goes on; after a stop or a failure the user decides.
        if done && let Some(message) = self.chat.take_next() {
            self.send(Command::Prompt(message));
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Entity, TestAppContext};

    use super::*;

    struct Harness {
        session: Entity<Session>,
        events: UnboundedSender<Event>,
        commands: UnboundedReceiver<Command>,
    }

    impl Harness {
        fn new(cx: &mut TestAppContext) -> Self {
            let (events, receiver) = unbounded();
            let (sender, commands) = unbounded();
            let session =
                cx.new(|cx| Session::new("/work".into(), Vec::new(), sender, receiver, cx));
            let harness = Self {
                session,
                events,
                commands,
            };
            harness.send(
                Event::Opened {
                    session_id: "s".into(),
                },
                cx,
            );
            harness
        }

        fn send(&self, event: Event, cx: &mut TestAppContext) {
            self.events.unbounded_send(event).unwrap();
            cx.run_until_parked();
        }

        fn prompt(&self, text: &str, cx: &mut TestAppContext) {
            self.session
                .update(cx, |session, cx| session.prompt(text, cx));
        }

        fn command(&mut self) -> Option<Command> {
            self.commands.try_recv().ok()
        }

        fn waiting(&self, cx: &mut TestAppContext) -> Vec<String> {
            self.session.read_with(cx, |session, _| {
                let waiting = session.chat().waiting().iter();
                waiting.map(|message| message.text.clone()).collect()
            })
        }
    }

    #[gpui::test]
    fn holds_messages_until_the_turn_ends(cx: &mut TestAppContext) {
        let mut harness = Harness::new(cx);
        harness.prompt("one", cx);
        assert_eq!(harness.command(), Some(Command::Prompt("one".into())));
        harness.send(Event::Chat(Update::PromptSent("one".into())), cx);

        harness.prompt("two", cx);
        harness.prompt("three", cx);
        assert_eq!(harness.command(), None);
        assert_eq!(harness.waiting(cx), ["two", "three"]);

        harness.send(Event::Chat(Update::TurnEnded(TurnEnd::Done)), cx);
        assert_eq!(harness.command(), Some(Command::Prompt("two".into())));
        assert_eq!(harness.command(), None);
        assert_eq!(harness.waiting(cx), ["three"]);
    }

    #[gpui::test]
    fn keeps_the_queue_after_a_stop_or_a_failure(cx: &mut TestAppContext) {
        let mut harness = Harness::new(cx);
        for end in [TurnEnd::Cancelled, TurnEnd::Failed("no".into())] {
            harness.send(Event::Chat(Update::PromptSent("go".into())), cx);
            harness.prompt("next", cx);
            harness.send(Event::Chat(Update::TurnEnded(end)), cx);
            assert_eq!(harness.command(), None);
        }
        assert_eq!(harness.waiting(cx), ["next", "next"]);

        // Idle, the queue is sent only when the user asks.
        harness
            .session
            .update(cx, |session, cx| session.steer_now(1, cx));
        assert_eq!(harness.command(), Some(Command::Prompt("next".into())));
        assert_eq!(harness.waiting(cx), ["next"]);
    }

    #[gpui::test]
    fn steers_edits_and_reorders_waiting_messages(cx: &mut TestAppContext) {
        let mut harness = Harness::new(cx);
        harness.send(Event::Chat(Update::PromptSent("go".into())), cx);
        for text in ["a", "b", "c"] {
            harness.prompt(text, cx);
        }

        harness
            .session
            .update(cx, |session, cx| session.steer_now(1, cx));
        assert_eq!(harness.command(), Some(Command::Prompt("b".into())));

        harness
            .session
            .update(cx, |session, cx| session.move_waiting(1, true, cx));
        assert_eq!(harness.waiting(cx), ["c", "a"]);

        let edited = harness
            .session
            .update(cx, |session, cx| session.remove_waiting(0, cx));
        assert_eq!(edited, Some("c".into()));
        assert_eq!(harness.waiting(cx), ["a"]);
        assert_eq!(harness.command(), None);
    }
}

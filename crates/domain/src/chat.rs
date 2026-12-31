//! A session's chat: its entries and state, built by [`Chat::apply`] from updates.

use std::{ops::Range, path::PathBuf};

use crate::{
    form::{Form, FormAnswer},
    image::Image,
    terminal::Output,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SessionState {
    #[default]
    Idle,
    Working,
    /// A permission request or a form waits for the user.
    NeedsYou,
    Done,
    Failed,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chat {
    entries: Vec<Entry>,
    queued: Vec<Queued>,
    /// Messages the app holds until the running turn ends, in sending order.
    waiting: Vec<Message>,
    state: SessionState,
    /// The first entry of the running or last turn.
    turn_start: usize,
}

/// A message sent during a turn, which the agent has not accepted yet.
#[derive(Clone, Debug, PartialEq)]
pub struct Queued {
    pub id: String,
    pub message: Message,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    User(Message),
    Agent(Message),
    Thought(Message),
    Tool(ToolCall),
    /// What the subagent launched by the call `parent` says.
    Subagent {
        parent: String,
        message: Message,
    },
    Plan(Vec<PlanStep>),
    Permission(Permission),
    Form(Form),
    Compaction(Compaction),
    /// The user stopped the turn.
    Cancelled,
    Error(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Message {
    pub id: Option<String>,
    pub text: String,
    pub images: Vec<Image>,
}

impl From<String> for Message {
    fn from(text: String) -> Self {
        Self {
            text,
            ..Self::default()
        }
    }
}

impl From<&str> for Message {
    fn from(text: &str) -> Self {
        text.to_owned().into()
    }
}

/// The agent makes room in its context.
#[derive(Clone, Debug, PartialEq)]
pub struct Compaction {
    pub id: String,
    pub status: CompactionStatus,
    /// What the agent keeps of the conversation.
    pub summary: String,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompactionStatus {
    Running,
    Done,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub title: String,
    pub kind: ToolKind,
    pub status: ToolStatus,
    pub content: Vec<ToolContent>,
    /// What the command of the call printed.
    pub output: Option<Output>,
    /// The files the call works on.
    pub locations: Vec<PathBuf>,
    /// The agent type, when this call launches a subagent. The call's title is
    /// then the subagent's description, and its status the subagent's state.
    pub subagent: Option<String>,
    /// What the call asked its subagent to do.
    pub prompt: Option<String>,
    /// The subagent or the command runs in the background: its call ends when
    /// it starts. The turn waits for a subagent, but not for a command.
    pub background: bool,
    /// The command of the call ended, also one in the background.
    pub exited: bool,
    /// The call that launched the subagent that made this call.
    pub parent: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolKind {
    Read,
    Edit,
    Delete,
    Move,
    Search,
    Execute,
    Think,
    Fetch,
    #[default]
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolStatus {
    #[default]
    Pending,
    Running,
    Done,
    Failed,
    Cancelled,
}

impl ToolStatus {
    pub fn is_finished(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ToolContent {
    Text(String),
    /// `old` is `None` for a new file.
    Diff {
        path: PathBuf,
        old: Option<String>,
        new: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum OutputUpdate {
    Append(String),
    /// The whole output until now.
    Replace(String),
}

/// New values for a tool call. `None` keeps the current value.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolUpdate {
    pub id: String,
    pub title: Option<String>,
    pub kind: Option<ToolKind>,
    pub status: Option<ToolStatus>,
    pub content: Option<Vec<ToolContent>>,
    pub output: Option<OutputUpdate>,
    pub exit_code: Option<i32>,
    pub locations: Option<Vec<PathBuf>>,
    pub subagent: Option<String>,
    pub prompt: Option<String>,
    pub background: bool,
    pub exited: bool,
    pub parent: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlanStep {
    pub text: String,
    pub status: PlanStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanStatus {
    Pending,
    Running,
    Done,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Permission {
    pub id: String,
    /// The tool call that needs the permission.
    pub tool_id: String,
    pub options: Vec<PermissionOption>,
    pub answer: Answer,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PermissionOption {
    pub id: String,
    pub name: String,
    pub allows: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answer {
    Waiting,
    /// The id of the chosen option.
    Chosen(String),
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Update {
    /// The app sent a prompt, which starts a turn.
    PromptSent(Message),
    /// The user sent a message during a turn.
    Queued {
        id: String,
        message: Message,
    },
    /// The agent took the queued message, in this turn or in a new one.
    QueuedAccepted {
        id: String,
    },
    QueuedRefused {
        id: String,
        reason: String,
    },
    /// A part of a user message, when a past session is loaded.
    UserChunk(Message),
    AgentChunk(Message),
    ThoughtChunk(Message),
    /// A part of what the subagent launched by the call `parent` says.
    SubagentChunk {
        parent: String,
        chunk: Message,
    },
    /// Creates the tool call or changes the one with the same id.
    Tool(ToolUpdate),
    /// Replaces the plan of the turn.
    Plan(Vec<PlanStep>),
    PermissionRequested {
        id: String,
        tool: ToolUpdate,
        options: Vec<PermissionOption>,
    },
    PermissionAnswered {
        id: String,
        option: String,
    },
    FormRequested(Form),
    FormAnswered {
        id: String,
        answer: FormAnswer,
    },
    /// Creates the compaction or changes the one with the same id.
    Compaction {
        id: String,
        status: CompactionStatus,
        summary: Option<String>,
        error: Option<String>,
    },
    /// The next piece of a compaction's summary.
    CompactionSummary {
        id: String,
        text: String,
    },
    TurnEnded(TurnEnd),
    /// The process that ran the commands in the background is gone. `stopped`
    /// when it was seen to go, and not in the past.
    CommandsEnded {
        stopped: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum TurnEnd {
    Done,
    Cancelled,
    /// The turn or its session broke off, with the reason.
    Failed(String),
}

/// What an entry is for a group of calls.
#[derive(Clone, Copy, PartialEq, Eq)]
enum GroupPart {
    Call,
    Between,
    Break,
}

/// Claude Code saves a stop as a message of the user, which comes back when the
/// session is resumed.
fn is_interruption(message: &Message) -> bool {
    message.images.is_empty()
        && matches!(
            message.text.trim(),
            "[Request interrupted by user]" | "[Request interrupted by user for tool use]"
        )
}

impl Chat {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn queued(&self) -> &[Queued] {
        &self.queued
    }

    /// The messages of the user, oldest first, with those that still wait. One
    /// sent several times in a row counts once.
    pub fn sent(&self) -> Vec<Message> {
        let entries = self.entries.iter().filter_map(|entry| match entry {
            Entry::User(message) => Some(message),
            _ => None,
        });
        let queued = self.queued.iter().map(|queued| &queued.message);
        let mut sent: Vec<Message> = Vec::new();
        for message in entries.chain(queued).chain(&self.waiting) {
            let empty = message.text.trim().is_empty() && message.images.is_empty();
            let again = (sent.last())
                .is_some_and(|last| last.text == message.text && last.images == message.images);
            if !empty && !again {
                sent.push(message.clone());
            }
        }
        sent
    }

    pub fn waiting(&self) -> &[Message] {
        &self.waiting
    }

    /// Holds a message until the running turn ends.
    pub fn enqueue(&mut self, message: Message) {
        self.waiting.push(message);
    }

    pub fn remove_waiting(&mut self, index: usize) -> Option<Message> {
        (index < self.waiting.len()).then(|| self.waiting.remove(index))
    }

    /// Moves a waiting message one place earlier; the first stays first.
    pub fn move_up(&mut self, index: usize) {
        if (1..self.waiting.len()).contains(&index) {
            self.waiting.swap(index - 1, index);
        }
    }

    /// Moves a waiting message one place later; the last stays last.
    pub fn move_down(&mut self, index: usize) {
        if index + 1 < self.waiting.len() {
            self.waiting.swap(index, index + 1);
        }
    }

    pub fn take_next(&mut self) -> Option<Message> {
        self.remove_waiting(0)
    }

    pub fn state(&self) -> SessionState {
        self.state
    }

    pub fn tool(&self, id: &str) -> Option<&ToolCall> {
        self.entries.iter().find_map(|entry| match entry {
            Entry::Tool(tool) if tool.id == id => Some(tool),
            _ => None,
        })
    }

    /// The user message whose turn the entry at `index` is part of.
    pub fn turn_of(&self, index: usize) -> Option<usize> {
        self.entries[..=index.min(self.entries.len().checked_sub(1)?)]
            .iter()
            .rposition(|entry| matches!(entry, Entry::User(_)))
    }

    /// The work of the finished turn that the user message at `user` started:
    /// what came between the message and the final answer. `None` while the
    /// turn runs, or for a turn without work.
    pub fn work(&self, user: usize) -> Option<Range<usize>> {
        if !matches!(self.entries.get(user), Some(Entry::User(_))) {
            return None;
        }
        let next = self.entries[user + 1..]
            .iter()
            .position(|entry| matches!(entry, Entry::User(_)))
            .map(|offset| user + 1 + offset);
        let running = matches!(self.state, SessionState::Working | SessionState::NeedsYou);
        if next.is_none() && running {
            return None;
        }
        let end = next.unwrap_or(self.entries.len());
        let is_final =
            |entry: &Entry| matches!(entry, Entry::Agent(_) | Entry::Cancelled | Entry::Error(_));
        let answer = self.entries[user + 1..end]
            .iter()
            .rposition(|entry| !is_final(entry))
            .map_or(user + 1, |last| user + 2 + last);
        (answer > user + 1).then_some(user + 1..answer)
    }

    /// Whether the entry at `index` ends the answer of a finished turn: the
    /// last thing Claude said before the next message, or before the end once
    /// the turn is over.
    pub fn ends_answer(&self, index: usize) -> bool {
        if !matches!(self.entries.get(index), Some(Entry::Agent(_))) {
            return false;
        }
        match self.entries[index + 1..]
            .iter()
            .find(|entry| matches!(entry, Entry::User(_) | Entry::Agent(_)))
        {
            Some(Entry::User(_)) => true,
            Some(_) => false,
            None => !matches!(self.state, SessionState::Working | SessionState::NeedsYou),
        }
    }

    /// The calls around the entry at `index` that one line stands for: two or
    /// more that are done and come one after another, with the thoughts and the
    /// given permissions between them.
    pub fn call_group(&self, index: usize) -> Option<Range<usize>> {
        let start = self.calls_start(index);
        let end = (index..self.entries.len())
            .find(|index| self.group_part(*index) == GroupPart::Break)
            .unwrap_or(self.entries.len());
        let is_call = |index: &usize| self.group_part(*index) == GroupPart::Call;
        let first = (start..end).find(is_call)?;
        let last = (start..end).rfind(|index| {
            is_call(index) || matches!(self.entries[*index], Entry::Permission(_))
        })?;
        let group = first..last + 1;
        (group.contains(&index) && group.clone().filter(is_call).count() > 1).then_some(group)
    }

    /// The first entry whose group can change with the entry at `index`.
    pub fn calls_start(&self, index: usize) -> usize {
        (0..index)
            .rev()
            .take_while(|index| self.group_part(*index) != GroupPart::Break)
            .last()
            .unwrap_or(index)
    }

    fn group_part(&self, index: usize) -> GroupPart {
        match self.entries.get(index) {
            // What a subagent does and says does not show between the calls.
            Some(Entry::Subagent { .. }) => GroupPart::Between,
            Some(Entry::Tool(tool)) if tool.parent.is_some() && self.parent(index).is_some() => {
                GroupPart::Between
            }
            Some(Entry::Tool(tool)) if tool.folds() => GroupPart::Call,
            Some(Entry::Thought(_)) => GroupPart::Between,
            Some(Entry::Permission(permission))
                if matches!(permission.answer, Answer::Chosen(_)) =>
            {
                GroupPart::Between
            }
            _ => GroupPart::Break,
        }
    }

    /// The tool call that launched the subagent which made the call at `index`.
    pub fn parent(&self, index: usize) -> Option<usize> {
        let parent = match self.entries.get(index)? {
            Entry::Tool(tool) => tool.parent.as_deref()?,
            Entry::Subagent { parent, .. } => parent,
            _ => return None,
        };
        self.entries
            .iter()
            .position(|entry| matches!(entry, Entry::Tool(tool) if tool.id == parent))
    }

    /// The calls that the subagent launched by the call `id` made.
    pub fn children<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a ToolCall> {
        self.entries.iter().filter_map(move |entry| match entry {
            Entry::Tool(tool) if tool.parent.as_deref() == Some(id) => Some(tool),
            _ => None,
        })
    }

    /// What the subagent launched by the call `id` did and said, in order.
    pub fn subagent_entries<'a>(&'a self, id: &'a str) -> impl Iterator<Item = usize> + 'a {
        (0..self.entries.len()).filter(move |index| match &self.entries[*index] {
            Entry::Tool(tool) => tool.parent.as_deref() == Some(id) && tool.id != id,
            Entry::Subagent { parent, .. } => parent == id,
            _ => false,
        })
    }

    pub fn running_subagents(&self) -> usize {
        (0..self.entries.len())
            .filter(|index| self.subagent_runs(*index))
            .count()
    }

    /// Whether the entry at `index` launched a subagent that still runs. One in the
    /// background runs until the turn that launched it ends, and one resumed in a
    /// later turn runs until that turn ends.
    pub fn subagent_runs(&self, index: usize) -> bool {
        let Some(Entry::Tool(tool)) = self.entries.get(index) else {
            return false;
        };
        let resumed = || {
            index < self.turn_start
                && (self.subagent_entries(&tool.id)).any(|entry| entry >= self.turn_start)
        };
        tool.subagent.is_some()
            && (!tool.status.is_finished()
                || tool.status == ToolStatus::Done
                    && self.is_running()
                    && (tool.background && index >= self.turn_start || resumed()))
    }

    /// Whether the agent works or waits for the user, and not just for its
    /// subagents in the background. Only then a new message waits for the turn.
    pub fn is_busy(&self) -> bool {
        self.is_running() && !self.waits_on_subagents()
    }

    /// The turn only waits for subagents in the background: what the agent
    /// started itself is done.
    fn waits_on_subagents(&self) -> bool {
        // A subagent that runs after its launch call is done runs in the background.
        let background = |index: usize| match &self.entries[index] {
            Entry::Tool(tool) => tool.status.is_finished() && self.subagent_runs(index),
            _ => false,
        };
        let main_runs = |entry: &Entry| match entry {
            Entry::Tool(tool) => tool.parent.is_none() && !tool.status.is_finished(),
            _ => false,
        };
        // A question for the user makes the state NeedsYou.
        self.state == SessionState::Working
            && (0..self.entries.len()).any(background)
            && !self.entries[self.turn_start..].iter().any(main_runs)
    }

    fn is_running(&self) -> bool {
        matches!(self.state, SessionState::Working | SessionState::NeedsYou)
    }

    /// The last thing that Claude said.
    pub fn last_agent_text(&self) -> Option<&str> {
        self.entries.iter().rev().find_map(|entry| match entry {
            Entry::Agent(message) => Some(message.text.trim()).filter(|text| !text.is_empty()),
            _ => None,
        })
    }

    /// Returns the entries that may have changed, including new ones at the end.
    pub fn apply(&mut self, update: Update) -> Range<usize> {
        let first = match &update {
            Update::Tool(tool) | Update::PermissionRequested { tool, .. } => self
                .entries
                .iter()
                .position(|entry| matches!(entry, Entry::Tool(known) if known.id == tool.id)),
            Update::Plan(_) => self.plan_index(),
            Update::PermissionAnswered { id, .. } => self.entries.iter().position(
                |entry| matches!(entry, Entry::Permission(permission) if permission.id == *id),
            ),
            Update::FormAnswered { id, .. } => self
                .entries
                .iter()
                .position(|entry| matches!(entry, Entry::Form(form) if form.id == *id)),
            Update::Compaction { id, .. } | Update::CompactionSummary { id, .. } => self
                .entries
                .iter()
                .position(|entry| matches!(entry, Entry::Compaction(known) if known.id == *id)),
            Update::TurnEnded(_) | Update::CommandsEnded { .. } => Some(0),
            Update::UserChunk(_) | Update::AgentChunk(_) | Update::ThoughtChunk(_) => {
                self.entries.len().checked_sub(1)
            }
            Update::SubagentChunk { parent, .. } => {
                self.subagent_text(parent).or(Some(self.entries.len()))
            }
            Update::PromptSent(_)
            | Update::FormRequested(_)
            | Update::Queued { .. }
            | Update::QueuedAccepted { .. }
            | Update::QueuedRefused { .. } => None,
        };
        let first = first.unwrap_or(self.entries.len());
        match update {
            Update::PromptSent(message) => {
                self.turn_start = self.entries.len();
                self.entries.push(Entry::User(message));
                self.state = SessionState::Working;
            }
            Update::Queued { id, message } => self.queued.push(Queued { id, message }),
            Update::QueuedAccepted { id } => {
                self.unqueue(&id);
                if self.state != SessionState::NeedsYou {
                    self.state = SessionState::Working;
                }
            }
            Update::QueuedRefused { id, reason } => {
                self.unqueue(&id);
                self.entries.push(Entry::Error(format!(
                    "The message was not delivered: {reason}"
                )));
            }
            Update::UserChunk(chunk) if is_interruption(&chunk) => {
                if self.entries.last() != Some(&Entry::Cancelled) {
                    self.entries.push(Entry::Cancelled);
                }
            }
            Update::UserChunk(chunk) => match self.entries.last_mut() {
                Some(Entry::User(message)) if message.continues_with(&chunk) => {
                    message.text += &chunk.text;
                    message.images.extend(chunk.images);
                }
                _ => self.entries.push(Entry::User(chunk)),
            },
            Update::AgentChunk(chunk) => match self.entries.last_mut() {
                Some(Entry::Agent(message)) if message.continues_with(&chunk) => {
                    message.text += &chunk.text;
                }
                _ => self.entries.push(Entry::Agent(chunk)),
            },
            Update::ThoughtChunk(chunk) => match self.entries.last_mut() {
                Some(Entry::Thought(message)) if message.continues_with(&chunk) => {
                    message.text += &chunk.text;
                }
                _ => self.entries.push(Entry::Thought(chunk)),
            },
            Update::SubagentChunk { parent, chunk } => match self.subagent_text(&parent) {
                Some(index) => {
                    let Entry::Subagent { message, .. } = &mut self.entries[index] else {
                        unreachable!("subagent_text finds a subagent's message");
                    };
                    message.text += &chunk.text;
                }
                None => self.entries.push(Entry::Subagent {
                    parent,
                    message: chunk,
                }),
            },
            Update::Tool(update) => self.update_tool(update),
            Update::Plan(steps) => self.set_plan(steps),
            Update::PermissionRequested { id, tool, options } => {
                let tool_id = tool.id.clone();
                self.update_tool(tool);
                let answer = Answer::Waiting;
                self.entries.push(Entry::Permission(Permission {
                    id,
                    tool_id,
                    options,
                    answer,
                }));
                self.state = SessionState::NeedsYou;
            }
            Update::PermissionAnswered { id, option } => self.answer(&id, option),
            Update::FormRequested(form) => {
                self.entries.push(Entry::Form(form));
                self.state = SessionState::NeedsYou;
            }
            Update::FormAnswered { id, answer } => self.answer_form(&id, answer),
            Update::Compaction {
                id,
                status,
                summary,
                error,
            } => {
                let known = self.compaction(id);
                known.status = status;
                known.error = error.or(known.error.take());
                if let Some(summary) = summary {
                    known.summary = summary;
                }
            }
            Update::CompactionSummary { id, text } => self.compaction(id).summary += &text,
            Update::TurnEnded(end) => self.end_turn(end),
            Update::CommandsEnded { stopped } => {
                for entry in &mut self.entries {
                    if let Entry::Tool(tool) = entry
                        && tool.runs_in_background()
                    {
                        tool.exited = true;
                        if stopped {
                            tool.status = ToolStatus::Cancelled;
                        }
                    }
                }
            }
        }
        first..self.entries.len()
    }

    /// Moves a queued message to the entries.
    fn unqueue(&mut self, id: &str) {
        if let Some(index) = self.queued.iter().position(|queued| queued.id == id) {
            let message = self.queued.remove(index).message;
            self.entries.push(Entry::User(message));
        }
    }

    /// The message that a chunk of the subagent launched by `parent` continues:
    /// its last entry, when that is a message.
    fn subagent_text(&self, parent: &str) -> Option<usize> {
        let last = self.subagent_entries(parent).last()?;
        // A subagent resumed in a later turn starts a new text.
        (last >= self.turn_start && matches!(self.entries[last], Entry::Subagent { .. }))
            .then_some(last)
    }

    fn update_tool(&mut self, update: ToolUpdate) {
        let known = self.entries.iter_mut().find_map(|entry| match entry {
            Entry::Tool(tool) if tool.id == update.id => Some(tool),
            _ => None,
        });
        if let Some(tool) = known {
            tool.update(update);
            return;
        }
        let mut tool = ToolCall {
            id: update.id.clone(),
            title: String::new(),
            kind: ToolKind::default(),
            status: ToolStatus::default(),
            content: Vec::new(),
            output: None,
            locations: Vec::new(),
            subagent: None,
            prompt: None,
            background: false,
            exited: false,
            parent: None,
        };
        tool.update(update);
        self.entries.push(Entry::Tool(tool));
    }

    fn set_plan(&mut self, steps: Vec<PlanStep>) {
        match self.plan_index() {
            Some(index) => self.entries[index] = Entry::Plan(steps),
            None => self.entries.push(Entry::Plan(steps)),
        }
    }

    /// The plan of the current turn.
    fn plan_index(&self) -> Option<usize> {
        let turn = self
            .entries
            .iter()
            .rposition(|entry| matches!(entry, Entry::User(_)));
        let turn = turn.unwrap_or(0);
        let plan = self.entries[turn..]
            .iter()
            .position(|entry| matches!(entry, Entry::Plan(_)));
        plan.map(|index| turn + index)
    }

    fn answer(&mut self, id: &str, option: String) {
        for permission in self.waiting_permissions() {
            if permission.id == id {
                permission.answer = Answer::Chosen(option.clone());
            }
        }
        self.resume_if_answered();
    }

    fn answer_form(&mut self, id: &str, answer: FormAnswer) {
        for form in self.waiting_forms() {
            if form.id == id {
                form.answer = answer.clone();
            }
        }
        self.resume_if_answered();
    }

    fn resume_if_answered(&mut self) {
        let waits =
            self.waiting_permissions().next().is_some() || self.waiting_forms().next().is_some();
        if self.state == SessionState::NeedsYou && !waits {
            self.state = SessionState::Working;
        }
    }

    /// The compaction `id`, which is added if it is new.
    fn compaction(&mut self, id: String) -> &mut Compaction {
        let known = self
            .entries
            .iter()
            .position(|entry| matches!(entry, Entry::Compaction(known) if known.id == id));
        let index = known.unwrap_or_else(|| {
            self.entries.push(Entry::Compaction(Compaction {
                id,
                status: CompactionStatus::Running,
                summary: String::new(),
                error: None,
            }));
            self.entries.len() - 1
        });
        match &mut self.entries[index] {
            Entry::Compaction(compaction) => compaction,
            _ => unreachable!("the index is that of a compaction"),
        }
    }

    fn end_turn(&mut self, end: TurnEnd) {
        // Nothing can answer these any more.
        for permission in self.waiting_permissions() {
            permission.answer = Answer::Cancelled;
        }
        for form in self.waiting_forms() {
            form.answer = FormAnswer::Cancelled;
        }
        if end != TurnEnd::Done {
            for entry in &mut self.entries {
                match entry {
                    Entry::Tool(tool) if !tool.status.is_finished() => {
                        tool.status = ToolStatus::Cancelled;
                    }
                    Entry::Compaction(compaction)
                        if compaction.status == CompactionStatus::Running =>
                    {
                        compaction.status = CompactionStatus::Cancelled;
                    }
                    _ => {}
                }
            }
        }
        self.state = match end {
            TurnEnd::Done => SessionState::Done,
            TurnEnd::Cancelled => {
                self.entries.push(Entry::Cancelled);
                SessionState::Idle
            }
            TurnEnd::Failed(reason) => {
                self.entries.push(Entry::Error(reason));
                SessionState::Failed
            }
        };
    }

    fn waiting_permissions(&mut self) -> impl Iterator<Item = &mut Permission> {
        self.entries.iter_mut().filter_map(|entry| match entry {
            Entry::Permission(permission) if permission.answer == Answer::Waiting => {
                Some(permission)
            }
            _ => None,
        })
    }

    fn waiting_forms(&mut self) -> impl Iterator<Item = &mut Form> {
        self.entries.iter_mut().filter_map(|entry| match entry {
            Entry::Form(form) if form.answer == FormAnswer::Waiting => Some(form),
            _ => None,
        })
    }
}

impl Message {
    /// Whether `chunk` belongs to this message. A chunk without an id continues any message.
    fn continues_with(&self, chunk: &Message) -> bool {
        chunk.id.is_none() || self.id == chunk.id
    }
}

impl ToolCall {
    fn update(&mut self, update: ToolUpdate) {
        let ToolUpdate {
            id: _,
            title,
            kind,
            status,
            content,
            output,
            exit_code,
            locations,
            subagent,
            prompt,
            background,
            exited,
            parent,
        } = update;
        if output.is_some() || exit_code.is_some() {
            let known = self.output.get_or_insert_default();
            match output {
                Some(OutputUpdate::Append(text)) => known.push(&text),
                Some(OutputUpdate::Replace(text)) => {
                    *known = Output::default();
                    known.push(&text);
                }
                None => {}
            }
            known.exit_code = exit_code.or(known.exit_code);
        }
        if let Some(title) = title {
            self.title = title;
        }
        if let Some(kind) = kind {
            self.kind = kind;
        }
        if let Some(status) = status {
            self.status = status;
        }
        if let Some(content) = content {
            self.content = content;
        }
        if let Some(locations) = locations {
            self.locations = locations;
        }
        if subagent.is_some() {
            self.subagent = subagent;
        }
        if prompt.is_some() {
            self.prompt = prompt;
        }
        self.background |= background;
        self.exited |= exited;
        if parent.is_some() {
            self.parent = parent;
        }
        if exited && self.background {
            self.read_closing_line();
        }
    }

    /// Whether the call left a command that still runs.
    pub fn runs_in_background(&self) -> bool {
        self.background
            && self.subagent.is_none()
            && self.status == ToolStatus::Done
            && !self.exited
    }

    /// How a command in the background ended, which only the last line of its
    /// output tells: "[exited with code 3]" or "[killed]".
    fn read_closing_line(&mut self) {
        let Some(output) = &mut self.output else {
            return;
        };
        let line = output.text().trim_end().lines().last().unwrap_or_default();
        if line == "[killed]" {
            self.status = ToolStatus::Cancelled;
            return;
        }
        let code = line
            .strip_prefix("[exited with code ")
            .and_then(|rest| rest.split(|c: char| c != '-' && !c.is_ascii_digit()).next())
            .and_then(|code| code.parse().ok());
        if let Some(code) = code {
            output.exit_code = Some(code);
            if code != 0 {
                self.status = ToolStatus::Failed;
            }
        }
    }

    /// Whether the call is one that a line can stand for once it is done. What
    /// an edit changed shows.
    fn folds(&self) -> bool {
        self.status.is_finished()
            && self.subagent.is_none()
            && !matches!(
                self.kind,
                ToolKind::Edit | ToolKind::Delete | ToolKind::Move
            )
            && !(self.content.iter()).any(|it| matches!(it, ToolContent::Diff { .. }))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn message(id: &str, text: &str) -> Message {
        Message {
            id: Some(id.into()),
            text: text.into(),
            ..Message::default()
        }
    }

    #[test]
    fn a_subagent_in_the_background_runs_until_its_turn_ends() {
        let mut chat = Chat::default();
        let launch = ToolUpdate {
            subagent: Some("Explore".into()),
            background: true,
            ..tool("agent", ToolStatus::Done)
        };
        chat.apply(Update::PromptSent("look".into()));
        chat.apply(Update::Tool(launch));
        assert!(chat.subagent_runs(1) && chat.running_subagents() == 1);
        assert!(!chat.is_busy(), "the agent only waits for its subagent");

        chat.apply(Update::Tool(tool("bash", ToolStatus::Running)));
        assert!(chat.is_busy(), "the agent works again");
        chat.apply(Update::Tool(tool("bash", ToolStatus::Done)));
        chat.apply(Update::TurnEnded(TurnEnd::Done));
        assert!(!chat.subagent_runs(1) && chat.running_subagents() == 0);

        chat.apply(Update::PromptSent("again".into()));
        assert!(!chat.subagent_runs(1), "an earlier turn's subagent is done");
        assert!(chat.is_busy());
    }

    #[test]
    fn a_saved_interruption_is_no_message_of_the_user() {
        let mut chat = Chat::default();
        for text in [
            "hi",
            "[Request interrupted by user]",
            "again",
            "[Request interrupted by user for tool use]",
            "why does it say [Request interrupted by user]",
        ] {
            chat.apply(Update::UserChunk(message(text, text)));
        }
        let shown: Vec<_> = (chat.entries().iter())
            .map(|entry| match entry {
                Entry::User(message) => message.text.as_str(),
                Entry::Cancelled => "cancelled",
                entry => panic!("{entry:?}"),
            })
            .collect();
        let quoted = "why does it say [Request interrupted by user]";
        assert_eq!(shown, ["hi", "cancelled", "again", "cancelled", quoted]);
        let sent: Vec<_> = chat.sent().into_iter().map(|it| it.text).collect();
        assert_eq!(sent, ["hi", "again", quoted]);
    }

    #[test]
    fn a_subagent_resumed_in_a_later_turn_runs_again() {
        let mut chat = Chat::default();
        let launch = ToolUpdate {
            subagent: Some("Explore".into()),
            ..tool("agent", ToolStatus::Done)
        };
        let said = |text: &str| Update::SubagentChunk {
            parent: "agent".into(),
            chunk: message("sub", text),
        };
        chat.apply(Update::PromptSent("look".into()));
        chat.apply(Update::Tool(launch));
        chat.apply(said("Half"));
        chat.apply(Update::TurnEnded(TurnEnd::Done));

        chat.apply(Update::PromptSent("continue".into()));
        chat.apply(Update::Tool(tool("resume", ToolStatus::Done)));
        assert_eq!(chat.running_subagents(), 0, "it has not started again yet");
        assert_eq!(chat.apply(said("Again")), 5..6, "its new text is new");
        assert!(chat.subagent_runs(1) && chat.running_subagents() == 1);
        assert!(!chat.is_busy(), "the agent only waits for its subagent");

        chat.apply(Update::TurnEnded(TurnEnd::Done));
        assert_eq!(chat.running_subagents(), 0);
    }

    #[test]
    fn a_subagent_says_its_text_apart_from_the_chat() {
        let mut chat = Chat::default();
        let said = |text: &str| Update::SubagentChunk {
            parent: "agent".into(),
            chunk: message("sub", text),
        };
        let launch = ToolUpdate {
            subagent: Some("Explore".into()),
            prompt: Some("Find the bug".into()),
            ..tool("agent", ToolStatus::Running)
        };
        let child = ToolUpdate {
            parent: Some("agent".into()),
            ..tool("read", ToolStatus::Done)
        };
        chat.apply(Update::Tool(launch));
        assert_eq!(chat.apply(said("Look")), 1..2);
        assert_eq!(chat.apply(said("ing")), 1..2);
        chat.apply(Update::Tool(child));
        chat.apply(said("Found it"));
        chat.apply(Update::AgentChunk(message("answer", "Fixed")));

        let text = |index: usize| match &chat.entries()[index] {
            Entry::Subagent { message, .. } => message.text.clone(),
            other => panic!("{other:?}"),
        };
        assert_eq!((text(1), text(3)), ("Looking".into(), "Found it".into()));
        assert_eq!(
            chat.subagent_entries("agent").collect::<Vec<_>>(),
            [1, 2, 3]
        );
        assert_eq!((chat.parent(1), chat.parent(3)), (Some(0), Some(0)));
        assert_eq!(chat.last_agent_text(), Some("Fixed"));
    }

    fn tool(id: &str, status: ToolStatus) -> ToolUpdate {
        ToolUpdate {
            id: id.into(),
            status: Some(status),
            ..ToolUpdate::default()
        }
    }

    fn request(id: &str, tool_id: &str) -> Update {
        Update::PermissionRequested {
            id: id.into(),
            tool: ToolUpdate {
                title: Some("cargo test".into()),
                kind: Some(ToolKind::Execute),
                ..tool(tool_id, ToolStatus::Pending)
            },
            options: vec![PermissionOption {
                id: "allow".into(),
                name: "Allow".into(),
                allows: true,
            }],
        }
    }

    fn chat(updates: impl IntoIterator<Item = Update>) -> Chat {
        let mut chat = Chat::default();
        for update in updates {
            let before = chat.clone();
            let changed = chat.apply(update);
            // Nothing outside the returned range changed.
            assert_eq!(
                before.entries[..changed.start],
                chat.entries[..changed.start]
            );
            assert_eq!(changed.end, chat.entries.len());
        }
        chat
    }

    /// The updates in a transcript recorded by the `acp_spike` example. The app
    /// has its own complete translation, in its ACP adapter.
    fn recorded(transcript: &str) -> Vec<Update> {
        let updates = transcript.lines().filter_map(|line| {
            let message = &serde_json::from_str::<Value>(line).unwrap()["message"];
            if message["method"] == "session/prompt" {
                let text = message["params"]["prompt"][0]["text"].as_str()?;
                return Some(Update::PromptSent(text.into()));
            }
            if message["result"]["stopReason"] == "end_turn" {
                return Some(Update::TurnEnded(TurnEnd::Done));
            }
            let update = &message["params"]["update"];
            let chunk = || Message {
                id: update["messageId"].as_str().map(Into::into),
                text: update["content"]["text"].as_str().unwrap().into(),
                ..Message::default()
            };
            match update["sessionUpdate"].as_str()? {
                "agent_message_chunk" => Some(Update::AgentChunk(chunk())),
                _ => None,
            }
        });
        updates.collect()
    }

    #[test]
    fn a_finished_turn_folds_its_work_up_to_the_answer() {
        let mut chat = chat([
            Update::PromptSent("fix it".into()),
            Update::ThoughtChunk(message("t", "hmm")),
            Update::Tool(tool("t1", ToolStatus::Done)),
            Update::AgentChunk(message("a", "Fixed.")),
        ]);
        assert_eq!(chat.work(0), None, "not while it runs");
        chat.apply(Update::TurnEnded(TurnEnd::Done));
        assert_eq!(chat.work(0), Some(1..3));
        assert_eq!(chat.turn_of(2), Some(0));
        assert_eq!(chat.work(1), None, "only a user message starts a turn");

        // A turn with only an answer has no work.
        chat.apply(Update::PromptSent("thanks".into()));
        chat.apply(Update::AgentChunk(message("b", "Sure.")));
        assert_eq!(chat.work(0), Some(1..3), "a later message ends the turn");
        chat.apply(Update::TurnEnded(TurnEnd::Done));
        assert_eq!(chat.work(4), None);
    }

    #[test]
    fn an_answer_ends_at_the_last_thing_claude_said_in_a_finished_turn() {
        let mut chat = chat([
            Update::PromptSent("fix it".into()),
            Update::AgentChunk(message("a", "Looking.")),
            Update::Tool(tool("t1", ToolStatus::Done)),
            Update::AgentChunk(message("b", "Fixed.")),
        ]);
        assert!(!chat.ends_answer(3), "not while it runs");
        chat.apply(Update::TurnEnded(TurnEnd::Done));
        assert_eq!(
            (0..4).map(|i| chat.ends_answer(i)).collect::<Vec<_>>(),
            [false, false, false, true]
        );

        chat.apply(Update::PromptSent("thanks".into()));
        assert!(chat.ends_answer(3), "a later message keeps it");
    }

    #[test]
    fn replays_the_recorded_turn() {
        let mut updates = recorded(include_str!("../../app/tests/fixtures/acp/say_hi.jsonl"));
        assert_eq!(updates.pop(), Some(Update::TurnEnded(TurnEnd::Done)));

        let mut chat = chat(updates);
        assert_eq!(chat.state(), SessionState::Working);
        chat.apply(Update::TurnEnded(TurnEnd::Done));

        assert_eq!(chat.state(), SessionState::Done);
        assert_eq!(
            chat.entries(),
            [
                Entry::User(Message {
                    id: None,
                    text: "say hi".into(),
                    ..Message::default()
                }),
                Entry::Agent(message("message-1", "Hi! What can I help you with today?")),
            ]
        );
    }

    #[test]
    fn chunks_join_only_their_own_message() {
        let chat = chat([
            Update::UserChunk(message("u", "fix ")),
            Update::UserChunk(message("u", "it")),
            Update::ThoughtChunk(message("a", "hm")),
            Update::ThoughtChunk(Message {
                id: None,
                text: "m".into(),
                ..Message::default()
            }),
            Update::AgentChunk(message("a", "one")),
            Update::AgentChunk(message("b", "two")),
            Update::Tool(tool("t", ToolStatus::Running)),
            Update::AgentChunk(message("b", "three")),
        ]);
        let [user, thought, one, two, Entry::Tool(_), three] = chat.entries() else {
            panic!("{:?}", chat.entries());
        };
        assert_eq!(*user, Entry::User(message("u", "fix it")));
        assert_eq!(*thought, Entry::Thought(message("a", "hmm")));
        assert_eq!(*one, Entry::Agent(message("a", "one")));
        assert_eq!(*two, Entry::Agent(message("b", "two")));
        assert_eq!(*three, Entry::Agent(message("b", "three")));
        // Loading history does not start a turn.
        assert_eq!(chat.state(), SessionState::Idle);
    }

    #[test]
    fn tool_updates_change_only_the_fields_they_carry() {
        let diff = ToolContent::Diff {
            path: "/work/a.rs".into(),
            old: Some("old".into()),
            new: "new".into(),
        };
        let chat = chat([
            Update::PromptSent("edit".into()),
            Update::Tool(ToolUpdate {
                title: Some("Edit a.rs".into()),
                kind: Some(ToolKind::Edit),
                locations: Some(vec!["/work/a.rs".into()]),
                ..tool("t", ToolStatus::Pending)
            }),
            Update::AgentChunk(message("a", "Editing")),
            Update::Tool(ToolUpdate {
                content: Some(vec![diff.clone()]),
                ..tool("t", ToolStatus::Running)
            }),
            Update::Tool(tool("t", ToolStatus::Done)),
        ]);
        assert_eq!(chat.entries().len(), 3);
        assert_eq!(
            chat.entries()[1],
            Entry::Tool(ToolCall {
                id: "t".into(),
                title: "Edit a.rs".into(),
                kind: ToolKind::Edit,
                status: ToolStatus::Done,
                content: vec![diff],
                output: None,
                locations: vec!["/work/a.rs".into()],
                subagent: None,
                prompt: None,
                background: false,
                exited: false,
                parent: None,
            })
        );
    }

    #[test]
    fn groups_the_calls_that_are_done() {
        let call = |id: &str, kind, status| {
            Update::Tool(ToolUpdate {
                kind: Some(kind),
                ..tool(id, status)
            })
        };
        let (read, run) = (ToolKind::Read, ToolKind::Execute);
        let mut chat = chat([
            Update::PromptSent("go".into()),
            Update::ThoughtChunk(message("t1", "hm")),
            call("a", read, ToolStatus::Done),
        ]);
        assert_eq!(chat.call_group(2), None, "one call shows by itself");
        chat.apply(Update::ThoughtChunk(message("t2", "hm")));
        chat.apply(call("b", run, ToolStatus::Running));
        assert_eq!(chat.call_group(2), None, "what runs shows");
        chat.apply(call("b", run, ToolStatus::Failed));
        chat.apply(Update::ThoughtChunk(message("t3", "hm")));
        assert_eq!(chat.call_group(1), None);
        for index in 2..5 {
            assert_eq!(chat.call_group(index), Some(2..5));
        }
        assert_eq!(chat.call_group(5), None, "the last thought is not between");
        assert_eq!(chat.calls_start(5), 1);

        chat.apply(call("edit", ToolKind::Edit, ToolStatus::Done));
        chat.apply(call("c", read, ToolStatus::Done));
        assert_eq!(chat.call_group(6), None);
        assert_eq!(chat.call_group(7), None, "an edit splits the calls");
    }

    #[test]
    fn a_command_waits_for_its_permission_outside_a_group() {
        let mut chat = chat([
            Update::PromptSent("go".into()),
            Update::Tool(tool("a", ToolStatus::Done)),
            Update::PermissionRequested {
                id: "p".into(),
                tool: tool("b", ToolStatus::Pending),
                options: Vec::new(),
            },
        ]);
        assert_eq!(chat.call_group(1), None);
        let (id, option) = ("p".into(), "yes".into());
        chat.apply(Update::PermissionAnswered { id, option });
        chat.apply(Update::Tool(tool("b", ToolStatus::Done)));
        assert_eq!(chat.call_group(3), Some(1..4), "with its permission");
    }

    #[test]
    fn a_command_in_the_background_runs_until_it_exits() {
        let launch = |id: &str| {
            Update::Tool(ToolUpdate {
                background: true,
                ..tool(id, ToolStatus::Done)
            })
        };
        let runs = |chat: &Chat, id: &str| chat.tool(id).unwrap().runs_in_background();
        let mut chat = chat([Update::PromptSent("go".into())]);
        for (id, line, status, code) in [
            ("ok", "[exited with code 0]\n", ToolStatus::Done, Some(0)),
            ("bad", "[exited with code 3]\n", ToolStatus::Failed, Some(3)),
            ("killed", "[killed]\n", ToolStatus::Cancelled, None),
            ("unknown", "", ToolStatus::Done, None),
        ] {
            chat.apply(launch(id));
            assert!(runs(&chat, id) && !chat.subagent_runs(chat.entries().len() - 1));
            chat.apply(Update::Tool(ToolUpdate {
                id: id.into(),
                output: Some(OutputUpdate::Replace(format!("hi\n{line}"))),
                ..ToolUpdate::default()
            }));
            chat.apply(Update::Tool(ToolUpdate {
                id: id.into(),
                exited: true,
                ..ToolUpdate::default()
            }));
            let tool = chat.tool(id).unwrap();
            assert!(!tool.runs_in_background());
            let exit_code = tool.output.as_ref().unwrap().exit_code;
            assert_eq!((tool.status, exit_code), (status, code), "{id}");
        }

        // It goes on after its turn, but not after its process.
        chat.apply(launch("server"));
        chat.apply(Update::TurnEnded(TurnEnd::Cancelled));
        assert!(runs(&chat, "server"));
        chat.apply(Update::CommandsEnded { stopped: true });
        assert!(!runs(&chat, "server"));
        assert_eq!(chat.tool("server").unwrap().status, ToolStatus::Cancelled);
        assert_eq!(chat.tool("ok").unwrap().status, ToolStatus::Done);
    }

    #[test]
    fn a_plan_is_replaced_within_its_turn() {
        let plan = |status| {
            vec![PlanStep {
                text: "Build".into(),
                status,
            }]
        };
        let chat = chat([
            Update::PromptSent("one".into()),
            Update::Plan(plan(PlanStatus::Pending)),
            Update::AgentChunk(message("a", "ok")),
            Update::Plan(plan(PlanStatus::Done)),
            Update::TurnEnded(TurnEnd::Done),
            Update::PromptSent("two".into()),
            Update::Plan(plan(PlanStatus::Running)),
        ]);
        let plans: Vec<_> = chat
            .entries()
            .iter()
            .filter_map(|entry| match entry {
                Entry::Plan(steps) => Some(steps[0].status),
                _ => None,
            })
            .collect();
        assert_eq!(plans, [PlanStatus::Done, PlanStatus::Running]);
    }

    #[test]
    fn answering_every_permission_resumes_the_turn() {
        let mut chat = chat([
            Update::PromptSent("test".into()),
            request("p1", "t1"),
            request("p2", "t2"),
        ]);
        assert_eq!(chat.state(), SessionState::NeedsYou);
        assert_eq!(chat.tool("t1").unwrap().title, "cargo test");

        let answer = |id: &str| Update::PermissionAnswered {
            id: id.into(),
            option: "allow".into(),
        };
        chat.apply(answer("p1"));
        assert_eq!(chat.state(), SessionState::NeedsYou);
        chat.apply(answer("p2"));
        assert_eq!(chat.state(), SessionState::Working);
        let Entry::Permission(permission) = &chat.entries()[2] else {
            panic!("{:?}", chat.entries());
        };
        assert_eq!(permission.answer, Answer::Chosen("allow".into()));
    }

    #[test]
    fn cancelling_closes_what_was_open() {
        let mut chat = chat([
            Update::PromptSent("test".into()),
            Update::Tool(tool("finished", ToolStatus::Done)),
            request("p", "open"),
            Update::TurnEnded(TurnEnd::Cancelled),
        ]);
        assert_eq!(chat.state(), SessionState::Idle);
        assert_eq!(chat.entries().last(), Some(&Entry::Cancelled));
        assert_eq!(chat.tool("finished").unwrap().status, ToolStatus::Done);
        assert_eq!(chat.tool("open").unwrap().status, ToolStatus::Cancelled);

        // A late answer does not revive the turn.
        chat.apply(Update::PermissionAnswered {
            id: "p".into(),
            option: "allow".into(),
        });
        assert_eq!(chat.state(), SessionState::Idle);
        let Entry::Permission(permission) = &chat.entries()[3] else {
            panic!("{:?}", chat.entries());
        };
        assert_eq!(permission.answer, Answer::Cancelled);
    }

    #[test]
    fn a_failed_turn_shows_its_reason_until_the_next_prompt() {
        let mut chat = chat([
            Update::PromptSent("hi".into()),
            Update::TurnEnded(TurnEnd::Failed("limit reached".into())),
        ]);
        assert_eq!(chat.state(), SessionState::Failed);
        assert_eq!(
            chat.entries().last(),
            Some(&Entry::Error("limit reached".into()))
        );

        chat.apply(Update::PromptSent("again".into()));
        assert_eq!(chat.state(), SessionState::Working);
    }

    #[test]
    fn a_queued_message_joins_the_chat_when_accepted() {
        let mut chat = Chat::default();
        let user = |text: &str| {
            Entry::User(Message {
                id: None,
                text: text.into(),
                ..Message::default()
            })
        };
        chat.apply(Update::PromptSent("one".into()));
        for id in ["a", "b"] {
            chat.apply(Update::Queued {
                id: id.into(),
                message: id.into(),
            });
        }
        assert_eq!((chat.entries().len(), chat.queued().len()), (1, 2));

        assert_eq!(chat.apply(Update::QueuedAccepted { id: "b".into() }), 1..2);
        assert_eq!(chat.entries(), [user("one"), user("b")]);

        // The turn ended first, so the message starts another one.
        chat.apply(Update::TurnEnded(TurnEnd::Done));
        chat.apply(Update::QueuedAccepted { id: "a".into() });
        assert_eq!(chat.state(), SessionState::Working);

        chat.apply(Update::Queued {
            id: "c".into(),
            message: "c".into(),
        });
        chat.apply(Update::QueuedRefused {
            id: "c".into(),
            reason: "no".into(),
        });
        // A refused message stays readable.
        assert_eq!(chat.entries()[3], user("c"));
        assert!(matches!(&chat.entries()[4], Entry::Error(reason) if reason.ends_with("no")));
        assert!(chat.queued().is_empty());
    }

    #[test]
    fn waiting_messages_keep_their_order() {
        let mut chat = Chat::default();
        for text in ["a", "b", "c"] {
            chat.enqueue(text.into());
        }
        let texts = |chat: &Chat| -> Vec<String> {
            chat.waiting().iter().map(|it| it.text.clone()).collect()
        };
        assert_eq!(texts(&chat), ["a", "b", "c"]);

        chat.move_up(0);
        chat.move_down(2);
        assert_eq!(texts(&chat), ["a", "b", "c"]);
        chat.move_up(2);
        assert_eq!(texts(&chat), ["a", "c", "b"]);
        chat.move_down(0);
        assert_eq!(texts(&chat), ["c", "a", "b"]);

        assert_eq!(chat.remove_waiting(1).map(|it| it.text), Some("a".into()));
        assert_eq!(chat.remove_waiting(5), None);
        assert_eq!(chat.take_next().map(|it| it.text), Some("c".into()));
        assert_eq!(chat.take_next().map(|it| it.text), Some("b".into()));
        assert_eq!(chat.take_next(), None);
        // Waiting messages are not in the chat.
        assert!(chat.entries().is_empty());
    }

    #[test]
    fn a_form_waits_until_it_is_answered() {
        let form = |id: &str| {
            Update::FormRequested(Form {
                id: id.into(),
                message: "Which?".into(),
                fields: Vec::new(),
                answer: FormAnswer::Waiting,
            })
        };
        let answered = |id: &str, answer| Update::FormAnswered {
            id: id.into(),
            answer,
        };
        let mut chat = chat([Update::PromptSent("go".into()), form("1"), form("2")]);
        chat.apply(request("p", "t"));
        assert_eq!(chat.apply(answered("1", FormAnswer::Skipped)), 1..5);
        assert_eq!(chat.state(), SessionState::NeedsYou);
        chat.apply(Update::PermissionAnswered {
            id: "p".into(),
            option: "allow".into(),
        });
        assert_eq!(chat.state(), SessionState::NeedsYou);
        chat.apply(answered("2", FormAnswer::Sent(Default::default())));
        assert_eq!(chat.state(), SessionState::Working);

        chat.apply(form("3"));
        chat.apply(Update::TurnEnded(TurnEnd::Cancelled));
        let Entry::Form(last) = &chat.entries()[5] else {
            panic!("{chat:?}")
        };
        assert_eq!(last.answer, FormAnswer::Cancelled);
        assert_eq!(chat.state(), SessionState::Idle);
    }

    #[test]
    fn a_compaction_changes_in_place() {
        let compaction = |id: &str, status, error: Option<&str>| Update::Compaction {
            id: id.into(),
            status,
            summary: None,
            error: error.map(Into::into),
        };
        let shown = |chat: &Chat, index: usize| match &chat.entries()[index] {
            Entry::Compaction(it) => (it.status, it.summary.clone(), it.error.clone()),
            other => panic!("{other:?}"),
        };
        let mut chat = chat([
            Update::PromptSent("go".into()),
            compaction("a", CompactionStatus::Running, None),
            Update::AgentChunk("hi".into()),
            compaction("a", CompactionStatus::Done, None),
        ]);
        for text in ["kept ", "this"] {
            chat.apply(Update::CompactionSummary {
                id: "a".into(),
                text: text.into(),
            });
        }
        assert_eq!(
            shown(&chat, 1),
            (CompactionStatus::Done, "kept this".into(), None)
        );
        chat.apply(compaction("b", CompactionStatus::Failed, Some("no room")));
        assert_eq!(shown(&chat, 3).2.as_deref(), Some("no room"));
        chat.apply(compaction("c", CompactionStatus::Running, None));
        chat.apply(Update::TurnEnded(TurnEnd::Cancelled));
        assert_eq!(shown(&chat, 4).0, CompactionStatus::Cancelled);
    }

    #[test]
    fn a_command_collects_its_output_and_a_message_its_images() {
        let output = |text: &str, exit_code| {
            Update::Tool(ToolUpdate {
                output: Some(OutputUpdate::Append(text.into())),
                exit_code,
                ..tool("t", ToolStatus::Running)
            })
        };
        let image = Image::new(b"GIF89a".to_vec()).unwrap();
        let picture = Message {
            images: vec![image.clone()],
            ..Message::default()
        };
        let chat = chat([
            Update::UserChunk("look".into()),
            Update::UserChunk(picture),
            output("one\n", None),
            output("two", Some(2)),
            Update::Tool(tool("t", ToolStatus::Failed)),
        ]);
        let [Entry::User(message), Entry::Tool(call)] = chat.entries() else {
            panic!("{chat:?}")
        };
        assert_eq!(
            (&*message.text, &message.images[..]),
            ("look", &[image][..])
        );
        let output = call.output.as_ref().unwrap();
        assert_eq!((output.text(), output.exit_code), ("one\ntwo", Some(2)));

        let mut chat = chat;
        chat.apply(Update::Tool(ToolUpdate {
            output: Some(OutputUpdate::Replace("all".into())),
            ..tool("t", ToolStatus::Done)
        }));
        assert_eq!(
            chat.tool("t").unwrap().output.as_ref().unwrap().text(),
            "all"
        );
    }
}

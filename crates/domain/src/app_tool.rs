//! The tools that the app gives Claude: what they are called, what they take
//! and what a call asks for. Carrying them out is up to the app.

use std::{path::PathBuf, time::Duration};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::chat::ToolKind;

/// The name of the MCP server that has the tools.
pub const SERVER: &str = "claude-ui";

/// The longest that a call waits, so that no client gives up on it.
pub const MAX_WAIT: Duration = Duration::from_secs(45);

/// The most lines of a terminal that one call gives.
pub const MAX_LINES: usize = 1000;

/// What Claude reads about the tools as a whole.
pub const INSTRUCTIONS: &str = "Tools to act on Claude UI, the desktop app that this chat runs in. \
    Use a terminal of the app for commands that need the user, such as sudo, which asks for a \
    password that only the user can type; use your own shell for everything else. The user sees \
    what you open, but it does not take their focus. Calls that wait answer within 45 seconds \
    with the state so far: call again to go on waiting.";

/// What a call asks for.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(
    tag = "name",
    content = "arguments",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum AppCall {
    GetAppContext {},
    NotifyUser {
        message: String,
    },
    RenameChat {
        title: String,
    },
    ListTerminals {},
    ReadTerminal {
        terminal: u64,
        #[serde(default)]
        lines: Lines,
        #[serde(default)]
        wait_seconds: Wait,
    },
    RunInTerminal {
        command: String,
        terminal: Option<u64>,
        folder: Option<PathBuf>,
        #[serde(default = "Wait::for_command")]
        wait_seconds: Wait,
    },
    WriteTerminal {
        terminal: u64,
        #[serde(default)]
        text: String,
        #[serde(default)]
        keys: Vec<Key>,
    },
    CloseTerminal {
        terminal: u64,
    },
    ListChats {},
    ReadChat {
        chat: String,
        #[serde(default = "default_messages")]
        messages: usize,
        #[serde(default)]
        wait_seconds: Wait,
    },
    OpenChat {
        message: String,
        project: Option<PathBuf>,
        bot: Option<String>,
    },
    SendToChat {
        chat: String,
        message: String,
    },
    StopChat {
        chat: String,
    },
    ReadBoard {
        path: PathBuf,
    },
    DrawOnBoard {
        path: PathBuf,
        #[serde(default)]
        elements: Vec<Shape>,
        #[serde(default)]
        remove: Vec<String>,
        mermaid: Option<String>,
    },
}

fn default_messages() -> usize {
    10
}

/// How long a call waits, at most [`MAX_WAIT`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "u64")]
pub struct Wait(pub Duration);

impl Wait {
    fn for_command() -> Self {
        Self(Duration::from_secs(10))
    }
}

impl From<u64> for Wait {
    fn from(seconds: u64) -> Self {
        Self(Duration::from_secs(seconds).min(MAX_WAIT))
    }
}

/// How many lines a call reads, at most [`MAX_LINES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(from = "usize")]
pub struct Lines(pub usize);

impl Default for Lines {
    fn default() -> Self {
        Self(100)
    }
}

impl From<usize> for Lines {
    fn from(lines: usize) -> Self {
        Self(lines.clamp(1, MAX_LINES))
    }
}

/// A key that Claude can press in a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Key {
    Enter,
    Escape,
    Tab,
    Up,
    Down,
    Left,
    Right,
    CtrlC,
    CtrlD,
}

/// An element of a board to add, or what changes in the one with its `id`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Shape {
    pub id: Option<String>,
    #[serde(rename = "type")]
    pub kind: Option<ShapeKind>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub height: Option<f64>,
    /// The text itself, or the label inside a shape.
    pub text: Option<String>,
    pub font_size: Option<f64>,
    pub stroke: Option<String>,
    pub fill: Option<String>,
    /// The elements that an arrow or line joins.
    pub from: Option<String>,
    pub to: Option<String>,
    /// Where an arrow, line or freehand stroke goes through.
    pub points: Option<Vec<[f64; 2]>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShapeKind {
    Rectangle,
    Diamond,
    Ellipse,
    Text,
    Arrow,
    Line,
    Freedraw,
}

/// What Claude gets back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppResult {
    pub text: String,
    /// A PNG.
    pub picture: Option<Vec<u8>>,
    pub failed: bool,
}

impl AppResult {
    pub fn done(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn json(value: &Value) -> Self {
        Self::done(format!("{value:#}"))
    }

    pub fn failed(reason: impl Into<String>) -> Self {
        Self {
            failed: true,
            ..Self::done(reason)
        }
    }
}

impl AppCall {
    /// Reads the call of the tool `name`. The error is for Claude.
    pub fn parse(name: &str, arguments: Value) -> Result<Self, String> {
        let arguments = if arguments.is_null() {
            json!({})
        } else {
            arguments
        };
        let call = json!({ "name": name, "arguments": arguments });
        serde_json::from_value(call).map_err(|error| format!("Wrong call of {name}: {error}"))
    }
}

/// Whether a tool with this name exists.
pub fn exists(name: &str) -> bool {
    TOOLS.iter().any(|tool| tool.name == name)
}

/// The tools that run without a question, by the names that Claude Code uses.
pub fn allowed() -> Vec<String> {
    let quiet = TOOLS.iter().filter(|tool| tool.quiet);
    quiet
        .map(|tool| format!("mcp__{SERVER}__{}", tool.name))
        .collect()
}

/// The tools as MCP lists them.
pub fn list() -> Vec<Value> {
    let tools = TOOLS.iter().map(|tool| {
        let (properties, required) = (tool.arguments)();
        json!({
            "name": tool.name,
            "description": tool.description,
            "inputSchema": {
                "type": "object",
                "properties": properties,
                "required": required,
                "additionalProperties": false,
            },
            "annotations": { "readOnlyHint": tool.quiet },
        })
    });
    tools.collect()
}

struct Tool {
    name: &'static str,
    description: &'static str,
    /// It only looks, or touches nothing but its own chat.
    quiet: bool,
    /// The properties of the arguments, and which are required.
    arguments: fn() -> (Value, &'static [&'static str]),
}

fn string(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn terminal() -> Value {
    json!({ "type": "integer", "description": "The id of the terminal, from list_terminals or run_in_terminal" })
}

fn wait(what: &str) -> Value {
    json!({
        "type": "integer",
        "minimum": 0,
        "maximum": MAX_WAIT.as_secs(),
        "description": what,
    })
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "get_app_context",
        description: "Tells what the app shows: its projects and bots, this chat, the open tabs of \
            this project or bot, and the active tab. Use it when the user says \"this file\" or \
            \"that chat\".",
        quiet: true,
        arguments: || (json!({}), &[]),
    },
    Tool {
        name: "notify_user",
        description: "Shows the user a desktop notification, which opens this chat when clicked. \
            The app already notifies when a turn ends or needs the user, so use it only for \
            something else.",
        quiet: true,
        arguments: || {
            (
                json!({ "message": string("One short sentence") }),
                &["message"],
            )
        },
    },
    Tool {
        name: "rename_chat",
        description: "Gives this chat another title.",
        quiet: true,
        arguments: || (json!({ "title": string("A few words") }), &["title"]),
    },
    Tool {
        name: "list_terminals",
        description: "Lists the terminals of the app that this chat can use: those it opened and \
            those the user shares, with their state.",
        quiet: true,
        arguments: || (json!({}), &[]),
    },
    Tool {
        name: "read_terminal",
        description: "Reads the last lines of a terminal and its state: idle, running, \
            waiting_for_password or ended. With wait_seconds it answers once the command ends or \
            asks for a password.",
        quiet: true,
        arguments: || {
            (
                json!({
                    "terminal": terminal(),
                    "lines": { "type": "integer", "minimum": 1, "maximum": MAX_LINES, "description": "How many lines, 100 by default" },
                    "wait_seconds": wait("How long to wait for the command, 0 by default"),
                }),
                &["terminal"],
            )
        },
    },
    Tool {
        name: "run_in_terminal",
        description: "Runs a command in a terminal that the user sees, with the user's own rights \
            and outside your sandbox. Without a terminal it opens a new one. If the command asks \
            for a password, the user is told and types it: wait with read_terminal, and never ask \
            for the password in the chat.",
        quiet: false,
        arguments: || {
            (
                json!({
                    "command": string("The command, as typed in a shell"),
                    "terminal": terminal(),
                    "folder": string("Where a new terminal opens: a folder of the project or bot, by default its own"),
                    "wait_seconds": wait("How long to wait for the command, 10 by default"),
                }),
                &["command"],
            )
        },
    },
    Tool {
        name: "write_terminal",
        description: "Types text and then presses keys in a terminal, to answer or interrupt a \
            program that runs there. It cannot answer a password.",
        quiet: false,
        arguments: || {
            (
                json!({
                    "terminal": terminal(),
                    "text": string("Text to type; it does not press Enter"),
                    "keys": {
                        "type": "array",
                        "items": { "enum": ["enter", "escape", "tab", "up", "down", "left", "right", "ctrl_c", "ctrl_d"] },
                        "description": "Keys to press after the text, in order",
                    },
                }),
                &["terminal"],
            )
        },
    },
    Tool {
        name: "close_terminal",
        description: "Closes a terminal that this chat opened, and ends what runs in it.",
        quiet: false,
        arguments: || (json!({ "terminal": terminal() }), &["terminal"]),
    },
    Tool {
        name: "list_chats",
        description: "Lists the chats of all projects and bots of the app, with their state: idle, \
            working, needs_you (it waits for the user), done or failed.",
        quiet: true,
        arguments: || (json!({}), &[]),
    },
    Tool {
        name: "read_chat",
        description: "Reads the last messages of another chat and its state. With wait_seconds it \
            answers once the chat stops working or needs the user.",
        quiet: true,
        arguments: || {
            (
                json!({
                    "chat": string("The id of the chat, from list_chats or open_chat"),
                    "messages": { "type": "integer", "minimum": 1, "description": "How many messages, 10 by default" },
                    "wait_seconds": wait("How long to wait for the chat, 0 by default"),
                }),
                &["chat"],
            )
        },
    },
    Tool {
        name: "open_chat",
        description: "Opens a new chat in a tab of its own and sends it a first message. It is a \
            full session that the user can follow and go on with, not a subagent: it knows nothing \
            of this chat, so the message must say everything. By default it opens in this project \
            or bot.",
        quiet: false,
        arguments: || {
            (
                json!({
                    "message": string("The first message"),
                    "project": string("The folder of another project of the app"),
                    "bot": string("The id of a bot of the app"),
                }),
                &["message"],
            )
        },
    },
    Tool {
        name: "send_to_chat",
        description: "Sends a message to another chat. If it is working, the message waits in its \
            queue.",
        quiet: false,
        arguments: || {
            (
                json!({ "chat": string("The id of the chat"), "message": string("The message") }),
                &["chat", "message"],
            )
        },
    },
    Tool {
        name: "stop_chat",
        description: "Stops what another chat is doing.",
        quiet: false,
        arguments: || (json!({ "chat": string("The id of the chat") }), &["chat"]),
    },
    Tool {
        name: "read_board",
        description: "Gets a drawing board, a .excalidraw file of the project or bot, as a list of \
            elements and as a picture. Use it to see what the user drew.",
        quiet: true,
        arguments: || (json!({ "path": string("The .excalidraw file") }), &["path"]),
    },
    Tool {
        name: "draw_on_board",
        description: "Draws on a board, a .excalidraw file of the project or bot, which the user \
            sees in a tab. A new file is created. Give elements to add, or with an id that is on \
            the board to change; or a Mermaid flowchart. Coordinates are pixels, with y going \
            down. Join shapes with arrows that name them in from and to. Look at the result with \
            read_board.",
        quiet: false,
        arguments: || {
            let number =
                |description: &str| json!({ "type": "number", "description": description });
            (
                json!({
                    "path": string("The .excalidraw file"),
                    "elements": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": string("A name of yours, to join or change it later"),
                                "type": { "enum": ["rectangle", "diamond", "ellipse", "text", "arrow", "line", "freedraw"] },
                                "x": number("Left edge"),
                                "y": number("Top edge"),
                                "width": number("Width"),
                                "height": number("Height"),
                                "text": string("The text, or the label inside a shape"),
                                "font_size": number("20 by default"),
                                "stroke": string("Color of lines and text, such as #1971c2"),
                                "fill": string("Color inside, such as #a5d8ff"),
                                "from": string("The id of the element where an arrow or line starts"),
                                "to": string("The id of the element where it ends"),
                                "points": {
                                    "type": "array",
                                    "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
                                    "description": "The points [x, y] of an arrow, line or freedraw on the board",
                                },
                            },
                            "additionalProperties": false,
                        },
                    },
                    "remove": { "type": "array", "items": { "type": "string" }, "description": "Ids of elements to delete" },
                    "mermaid": string("A Mermaid flowchart to add below what is there"),
                }),
                &["path"],
            )
        },
    },
];

/// How the chat shows a call: a title with the main argument, and its kind.
/// `tool` is the name that Claude Code gives it. `None` is not a tool of the app.
pub fn describe(tool: &str, input: &Value) -> Option<(String, ToolKind)> {
    let name = tool.strip_prefix("mcp__")?.strip_prefix(SERVER)?;
    let name = name.strip_prefix("__").filter(|name| exists(name))?;
    let text = |key: &str| input[key].as_str().unwrap_or_default();
    let terminal = || {
        let id = input["terminal"].as_u64();
        id.map(|id| format!(" {id}")).unwrap_or_default()
    };
    let (title, kind) = match name {
        "get_app_context" => ("Look at the app".into(), ToolKind::Read),
        "notify_user" => (format!("Notify: {}", text("message")), ToolKind::Other),
        "rename_chat" => (
            format!("Rename this chat: {}", text("title")),
            ToolKind::Other,
        ),
        "list_terminals" => ("List terminals".into(), ToolKind::Read),
        "read_terminal" => (format!("Read terminal{}", terminal()), ToolKind::Read),
        "run_in_terminal" => (
            format!("Run in terminal{}: {}", terminal(), text("command")),
            ToolKind::Execute,
        ),
        "write_terminal" => {
            let keys = input["keys"].as_array().into_iter().flatten();
            let keys: Vec<_> = keys.filter_map(Value::as_str).collect();
            let typed = [text("text"), &keys.join(" ")].join(" ");
            let title = format!("Type in terminal{}: {}", terminal(), typed.trim());
            (title, ToolKind::Execute)
        }
        "close_terminal" => (format!("Close terminal{}", terminal()), ToolKind::Other),
        "list_chats" => ("List chats".into(), ToolKind::Read),
        "read_chat" => ("Read another chat".into(), ToolKind::Read),
        "open_chat" => {
            let place = [text("project"), text("bot")].concat();
            let place = if place.is_empty() {
                place
            } else {
                format!(" in {place}")
            };
            let title = format!("Open a chat{place}: {}", text("message"));
            (title, ToolKind::Other)
        }
        "send_to_chat" => (
            format!("Write to another chat: {}", text("message")),
            ToolKind::Other,
        ),
        "stop_chat" => ("Stop another chat".into(), ToolKind::Other),
        "read_board" => (format!("Look at board {}", text("path")), ToolKind::Read),
        "draw_on_board" => (format!("Draw on {}", text("path")), ToolKind::Edit),
        _ => return None,
    };
    Some((title, kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_call_of_each_tool() {
        let samples = json!({
            "get_app_context": {},
            "notify_user": { "message": "m" },
            "rename_chat": { "title": "t" },
            "list_terminals": {},
            "read_terminal": { "terminal": 1 },
            "run_in_terminal": { "command": "ls" },
            "write_terminal": { "terminal": 1, "keys": ["ctrl_c"] },
            "close_terminal": { "terminal": 1 },
            "list_chats": {},
            "read_chat": { "chat": "c" },
            "open_chat": { "message": "m" },
            "send_to_chat": { "chat": "c", "message": "m" },
            "stop_chat": { "chat": "c" },
            "read_board": { "path": "a.excalidraw" },
            "draw_on_board": { "path": "a.excalidraw", "elements": [{ "type": "arrow", "from": "a", "to": "b" }] },
        });
        assert_eq!(samples.as_object().unwrap().len(), TOOLS.len());
        for tool in list() {
            let name = tool["name"].as_str().unwrap();
            AppCall::parse(name, samples[name].clone()).unwrap();
            assert!(describe(&format!("mcp__{SERVER}__{name}"), &samples[name]).is_some());
            // What the schema requires is what the parser misses.
            for key in tool["inputSchema"]["required"].as_array().unwrap() {
                let mut call = samples[name].clone();
                call.as_object_mut().unwrap().remove(key.as_str().unwrap());
                let error = AppCall::parse(name, call).unwrap_err();
                assert!(error.contains(key.as_str().unwrap()), "{error}");
            }
        }
    }

    #[test]
    fn says_what_is_wrong_with_a_call() {
        let wrong = |name, arguments| AppCall::parse(name, arguments).unwrap_err();
        assert!(wrong("fly", json!({})).contains("fly"));
        assert!(wrong("read_terminal", json!({ "terminal": "one" })).contains("one"));
        assert!(
            wrong("stop_chat", json!({ "chat": "c", "colour": 1 })).contains("colour"),
            "{}",
            wrong("stop_chat", json!({ "chat": "c", "colour": 1 }))
        );
        let shape = json!({ "path": "a", "elements": [{ "type": "star" }] });
        assert!(wrong("draw_on_board", shape).contains("star"));
        assert!(AppCall::parse("list_chats", Value::Null).is_ok());
    }

    #[test]
    fn limits_waits_and_lines() {
        let call = json!({ "terminal": 1, "lines": 5_000_000, "wait_seconds": 9_000 });
        let call = AppCall::parse("read_terminal", call).unwrap();
        let expected = AppCall::ReadTerminal {
            terminal: 1,
            lines: Lines(MAX_LINES),
            wait_seconds: Wait(MAX_WAIT),
        };
        assert_eq!(call, expected);
    }

    #[test]
    fn only_what_acts_asks_first() {
        let allowed = allowed();
        let quiet = |name: &str| allowed.contains(&format!("mcp__claude-ui__{name}"));
        for name in [
            "run_in_terminal",
            "write_terminal",
            "close_terminal",
            "open_chat",
            "send_to_chat",
            "stop_chat",
            "draw_on_board",
        ] {
            assert!(!quiet(name), "{name}");
        }
        assert_eq!(allowed.len(), TOOLS.len() - 7);
    }

    #[test]
    fn a_command_shows_whole() {
        let long = format!("sudo pacman -Syu {}", "x".repeat(500));
        let input = json!({ "command": long, "terminal": 3 });
        let (title, kind) = describe("mcp__claude-ui__run_in_terminal", &input).unwrap();
        assert_eq!(title, format!("Run in terminal 3: {long}"));
        assert_eq!(kind, ToolKind::Execute);
        assert_eq!(describe("mcp__other__run_in_terminal", &input), None);
        assert_eq!(describe("Bash", &input), None);
    }
}

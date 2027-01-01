# Design

## Context

See proposal.md for the motivation. What shapes the approach:

- Each chat has its own adapter process and connection (`adapters/acp/mod.rs`, `run` and `serve`). The background task talks to the UI over two channels: `Event` to `Session`, `Command` back. Permissions and forms already work this way: the request waits in `Requests` under an id, an event shows it, a command answers it.
- The installed adapter (0.120.1) advertises `mcpCapabilities.acp`: a client can declare an MCP server of type `acp`, and the adapter sends each MCP request to it as `mcp/message` on the same connection. It speaks MCP 2026-07-28: `server/discover`, `tools/list`, `tools/call`, no `initialize`.
- The crate `agent-client-protocol` 5.9 has the types behind `unstable_mcp_over_acp`. Its `with_mcp_server` helpers fit proxies and `session/new` only, not load, resume and fork.
- A terminal is a `Pty` whose grid `TerminalTab` reads. Neither knows whether a command runs. `Tab::space` puts a terminal in the bot or project that shows, and `Layout::open_tab` always activates.
- The title of an MCP call from the adapter is only `<server>: <tool>`; the arguments come in `rawInput`.

**Checked for the board.** `gpui-excalidraw` 0.1.9 (MIT) depends on `gpui-kit` 0.7, which brings another GPUI. In a temporary copy with `gpui-kit` 1.0.0, which uses our `gpui` 0.3.0, its library compiled with no errors and two deprecation warnings (it resolved `gpui-component` 1.2.0; ours is locked at 1.0.0). Its tests were not run there. `gpui-drawer` (MIT) follows GPUI from Zed's Git, has one 5,500-line view and little activity.

## Goals / Non-Goals

**Goals:** one path for all app tools; the identity of the caller comes from the connection, not from what Claude says; the rules are pure and tested in `domain`; each group of tools can ship on its own.

**Non-Goals:** tools for programs outside the app; opening files and diffs for the user; remote control; reading or typing in private terminals; exit codes of commands; live collaboration on boards; answering other chats' permissions.

## Decisions

### The tools are an MCP server over the ACP connection
Every session start (`New`, `Resume`, `Reconnect`, `Fork`, and the load after a fork) declares `McpServer::Acp { name: "claude-ui" }` when `initialize` advertises the capability and the setting is on. A handler for `MessageMcpRequest` answers `server/discover` and `tools/list` itself and turns `tools/call` into an app call.

- *Instead of* a local HTTP server: that needs a port, a token and a web server, and any local program could try it. *Instead of* a stdio helper program: that needs a second binary, a socket back to the app and packaging for each platform.
- The feature is unstable. All of it stays in one new file, `adapters/acp/app_tools.rs`, and the capability check makes its absence harmless.
- One connection is one chat, so the caller is known without trusting `sessionId`. Subagents count as their chat.

### Calls travel like permissions do
`Event::AppCall { id, call }` → `SessionEvent::AppCall` → `Workspace` (`ui/workspace/agent_tools.rs`) → `Command::AnswerApp { id, result }`. The open request waits in `Requests`, but the end of a turn does not cancel it, as a background subagent can still wait. An answer to a request that is gone is dropped.

`domain::app_tool` has the tool list with descriptions and JSON schemas, `AppCall` parsed from name and arguments, and `AppResult` (text, pictures, or an error for Claude). A wrong argument becomes a result with `isError`, so Claude can correct itself.

| Group | Tools | Ask first |
| --- | --- | --- |
| App | `get_app_context`, `notify_user`, `rename_chat` | no |
| Terminals | `list_terminals`, `read_terminal` | no |
| | `run_in_terminal`, `write_terminal`, `close_terminal` | by mode |
| Chats | `list_chats`, `read_chat` | no |
| | `open_chat`, `send_to_chat`, `stop_chat` | by mode |
| Board | `read_board` | no |
| | `draw_on_board` | by mode |

"No" is done with `_meta.claudeCode.options.allowedTools` in the session requests, which the adapter hands to Claude Code. The rest is left to Claude Code's modes, as the user decided: the app adds no dialog.

### Readable calls
`translate::tool_update` recognizes the tools of this server by `_meta.claudeCode.toolName`, else by the title, and builds title and kind from `rawInput`, such as "Run in terminal: `sudo pacman -Syu`" with the command's icon. Without this the user would approve a command without seeing it. It is display only: nothing is decided from it.

### Waits are short and repeated
`wait_seconds` is at most 45, so that no timeout of an MCP client cuts a call. A wait is a task in the workspace that ends on an event of the terminal or session, or on a timer. Two chats that wait for each other therefore both get an answer.

### State of a terminal
On Unix the adapter keeps a duplicate of the PTY's file and the id of the shell:

- **Running**: the foreground process group (`tcgetpgrp`) is not the shell's. Only on Linux: on macOS the shell runs inside `login`, so its group is not known.
- **Waiting for a password**: the terminal is in line mode without echo (`ICANON` on, `ECHO` off in `tcgetattr`). Shells and full-screen programs turn both off, so they do not count.
- **Idle**: the shell is in the foreground and there was no output for 500 ms, which also covers the moment before a command starts.

On macOS and Windows, where the running program is not known, no output for 2 seconds counts as idle. Windows cannot tell about passwords either. Markers around commands (OSC 133 or an echo) were rejected: they depend on the shell or show up in the terminal.

`write_terminal` and `run_in_terminal` check the password state right before they write. `run_in_terminal` also refuses a busy terminal. It removes escape characters, uses bracketed paste when the shell has it on, and then sends Enter. Text for Claude comes from the grid with its scrollback, never from the keyboard.

### Which terminals a chat reaches
The workspace keeps for each terminal its space (project or bot), `opened_by: Option<chat id>` and `shared: bool`. The rule is one pure function: same space, and shared or opened by this chat. "Stop sharing" clears both. A refused terminal gives the same error as one that does not exist.

### Opening without showing
`Layout::open_behind(space, tab)` adds a tab to a space without activating it, showing or hidden. `open_terminal` and `add_session` take whether to show. Terminals for Claude go to the space of the calling chat, not the one that shows.

### Chats
- `open_chat` answers once the session has its id, or failed. Ids like `new-3` never reach Claude.
- The origin line is part of the prompt's text, so it survives in Claude Code's history without a change of the message model.
- A past chat is opened behind and read once loaded, with the existing resume path.
- The limit of five counts chats with an `opened_by_agent` mark that work or need the user.

### The board is a crate of ours, taken from gpui-excalidraw
`crates/board` starts as a copy of its `src/`, icons and fonts at 0.1.9, with its MIT license, the license of the fonts, and a note of the origin and commit. `gpui_kit` imports become `gpui`, `gpui-base` and `gpui-component`, to keep our exact versions.

- *Instead of* depending on it: the published crate pulls another GPUI, and we must change it: remove its file menu and dialogs, keep only English and Spanish texts, report changes, take theme and focus from the app.
- *Instead of* writing one: model, hand-drawn rendering, attached arrows, Mermaid and PNG export are there and compile with our GPUI.
- *Instead of* a web view with Excalidraw: GPUI has none, and it would add a browser to each platform.
- Its model and rendering have no GPUI, so Claude's drawing and pictures are tested without a window.

### Board tabs
A board uses `Tab::File` with a path that ends in `.excalidraw`, so saved state, quick open and the tree work as they are; the workspace keeps `boards` beside `files` and picks by extension. `BoardTab` wraps the editor:

- After each change, 500 ms without another and no drag in progress, it writes the file through a temporary one. Closing the tab or the window writes at once. Scroll and zoom alone do not write.
- Before writing, and when the file changes on disk, it merges by element id: the higher `version` wins, then the lower `versionNonce`, as Excalidraw does.
- A file that does not parse is never written.

### How Claude draws
`draw_on_board` takes a path, `elements` to add or change by id, ids to `remove`, or `mermaid`. An element has a type, position, size, text, colors; an arrow may have `from` and `to` ids instead of points. The call is checked as a whole before anything changes, and applied as one undo step to the open board, which it opens behind if needed. `read_board` answers with the same form of elements and a PNG of at most 1600 pixels a side.

## Risks / Trade-offs

- **Commands leave Claude's environment.** A command in a terminal has all the rights of the user, also in a chat with a sandbox. → Only `sudo` asks for a password; other commands depend on the chat's mode. In a mode that allows everything they run unasked. This is the user's decision, and the settings switch says it.
- **sudo remembers the password** for some minutes in the same terminal, so later `sudo` commands of Claude there run without one, as they do where sudo needs none. → Stated in the setting's text; `sudo -k` or closing the terminal ends it.
- **Shared terminals can show secrets**, and Claude reads their scrollback. → Sharing is explicit, marked and can be taken back.
- **A chat can steer a freer one.** A chat that asks for permissions can write to one that does not. → The user chose control of all chats; writing asks by mode, and the origin line shows it.
- **MCP over ACP is unstable** → isolated, capability check, and a fixture test of the exchange.
- **The user types in Claude's terminal** at the same time, and both texts mix. → Accepted; the busy check covers running programs.
- **30,000 lines of foreign code** → own crate, dead parts removed, its tests kept; fixes from upstream are taken by hand.
- **The board drops fields that it does not know**, and an unknown element type makes a file unreadable. → The file stays as it is when it cannot be read; missing fields of older files get defaults.
- **Bigger app**: `resvg` and fonts. → `resvg` is already in the lock file; use that version.

## Migration Plan

New settings have serde defaults, so old state files load. An older version of the app opens board tabs as text. The groups of tasks can be released one by one: tools only exist once their group is in. To go back, turn the switch off.

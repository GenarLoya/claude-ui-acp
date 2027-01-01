# Proposal

## Why

Claude can only talk and use its own tools inside a chat: it cannot open another chat, use a terminal that the user sees, or show a drawing. So work that needs the user's machine or eyes stops: a command with `sudo` cannot run where Claude runs its commands, because nobody can type the password there.

## What Changes

- The app gives each chat a set of tools of its own, beside those of Claude Code. They need no setup, no open port and no extra program.
- **Terminals**: Claude opens terminal tabs, runs commands in them, reads their output and answers their programs. The user sees everything and types passwords; Claude never types one. Claude reaches only the terminals its chat opened and those the user shares, all of the project or bot that the chat runs in.
- **Chats**: Claude opens full chats (not subagents) in any project or bot with a first message, and lists, reads, writes to and stops any chat of the app.
- **Board**: a new Excalidraw-style drawing tab for `.excalidraw` files, for the user and Claude. Claude draws shapes, arrows and text or a Mermaid diagram, and gets the board back as elements and as a picture.
- **App**: Claude sees which projects, bots, tabs and file show, sends a desktop notification, and renames its own chat.
- What Claude opens never takes the focus from the user.
- The app adds no confirmation of its own to terminal commands: the permission mode of the chat decides, and `sudo` asks for its password.
- A setting turns the tools off, and another turns off the notifications that Claude sends.

## Capabilities

### New Capabilities

- `agent-tools`: how chats get the app's tools, their permissions and setting, and the tools about the app itself (context, notification, chat title).
- `agent-terminals`: what Claude can do in terminals, which ones it reaches, sharing, and passwords.
- `agent-chats`: opening, listing, reading, writing to and stopping other chats.
- `whiteboard`: board tabs over `.excalidraw` files, drawn by the user and by Claude.

### Modified Capabilities

- `app-shell`: the center tabs also host boards.
- `file-editor`: `.excalidraw` files open as boards instead of text.
- `notifications`: a setting for the notifications that Claude sends.

## Impact

- `crates/domain`: new `app_tool.rs` (the tools, their arguments and results); `state.rs` (settings, opening a tab without showing it).
- `crates/app/src/adapters/acp/`: declares the tools' server in every kind of session start, answers `mcp/message`, and shows the tools' calls readably.
- `crates/app/src/adapters/terminal.rs`, `ui/terminal_tab.rs`: text of the screen, whether a program runs, whether a password is asked.
- `crates/app/src/session.rs`, `ui/workspace/`: a new `agent_tools.rs` that carries out the calls; tab menu for sharing; `ui/board_tab.rs`.
- New workspace crate `crates/board`, taken from [gpui-excalidraw](https://github.com/LittleGuest/gpui-excalidraw) (MIT).
- Dependencies: feature `unstable_mcp_over_acp` of `agent-client-protocol`; `rustix` on Unix (already in the lock file); `resvg`, `perfect_freehand` and `tiny-skia` for the board.
- Needs an adapter that serves MCP over ACP; with an older one the chats work as before, without these tools.

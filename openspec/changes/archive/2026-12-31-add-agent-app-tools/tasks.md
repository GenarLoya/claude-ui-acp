# Tasks

Every group ends with `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and the tests of the crates it touched passing.

## 1. Channel

- [x] 1.1 Turn on `unstable_mcp_over_acp` and prove the channel in the `acp_spike` example with one tool that echoes: new, resumed and forked session, `allowedTools` in `_meta`, a call that takes 45 seconds, and a call by a subagent. Verify by running the spike with the real adapter, and save the exchange as `tests/fixtures/acp/app_tools.jsonl`.
- [x] 1.2 Add `domain/src/app_tool.rs`: tool list with schemas, `AppCall` from name and arguments, `AppResult`, and which tools need no question. Verify with unit tests for each tool, a missing argument, a wrong type and an unknown tool.
- [x] 1.3 Add `adapters/acp/app_tools.rs`: declare the server in every kind of start when the adapter supports it and the setting is on; answer `server/discover` and `tools/list`; send `tools/call` as `Event::AppCall` and answer with `Command::AnswerApp`. Verify with fake-adapter tests like the present ones: declared in all four starts, absent without the capability, an answered call, an answer after the turn ended.
- [x] 1.4 Pass calls through `Session` to a new `ui/workspace/agent_tools.rs`, with a helper for waits of at most 45 seconds. Verify with a workspace test that a call without a tool behind it answers with an error, and a wait that ends on the timer.
- [x] 1.5 Show app calls readably in `translate.rs` (title, kind, whole command). Verify with tests on the fixture for the card and the permission request.
- [x] 1.6 Add the setting "Let Claude use the app" to the Claude Code page, on by default, with a text on what terminal commands can do. Verify that an old state file loads with it on, and that a chat started with it off declares no server.

## 2. The app itself

- [x] 2.1 `get_app_context`: projects, bots, own chat, tabs of its space, active tab; without unreachable terminals. Verify with a workspace test for a project and a bot, with a private terminal open.
- [x] 2.2 `notify_user` with the setting "Claude sends one", the mute and the watched chat; tell Claude why none showed. Verify with `FakeNotifier` for each case and the click.
- [x] 2.3 `rename_chat` for the own chat only. Verify that the title changes during a turn and that an empty one is refused.

## 3. Terminals

- [x] 3.1 In `adapters/terminal.rs`, add the state (idle, running, password, ended) and the last lines as text with the scrollback; `rustix` as a Unix dependency. Verify with tests on a real shell: `sleep`, a `read -s` prompt, `exit`, and more lines than the screen; and the output-based state that Windows uses.
- [x] 3.2 Add `Layout::open_behind` and let `open_terminal` and `add_session` open without showing. Verify with domain tests for a showing and a hidden space, and a workspace test that the focus stays in the message input.
- [x] 3.3 Keep space, `opened_by` and `shared` for each terminal, with the pure rule in `domain`. Verify with a table test: own, shared, private, other chat, other project, bot.
- [x] 3.4 Add the tab menu "Share with Claude" / "Stop sharing" and the mark on the tab. Verify with a workspace test that sharing adds the terminal to the list and stopping removes it.
- [x] 3.5 `run_in_terminal`, `read_terminal`, `list_terminals` with waits, busy check and folder check. Verify with workspace tests on a real shell: a new terminal, a second command in it, a busy one, a folder outside.
- [x] 3.6 `write_terminal` (text and keys) and `close_terminal`. Verify that Ctrl+C ends `sleep`, that a `read` prompt gets its answer, and that a shared terminal is not closed.
- [x] 3.7 Password state: refuse to write, mark the tab, notify with a `Target::Terminal` that focuses the terminal. Verify with a `read -s` prompt: nothing written, one notification, and the text typed by the user is in no result.

## 4. Chats

- [x] 4.1 `open_chat` in the own or another project or bot, answering with the session id or the failure; the limit of five. Verify with `FakeClaude`: role and model of a bot, login needed, a sixth chat, no change of the active tab.
- [x] 4.2 `list_chats` and `read_chat` with waits, also for past chats, without thoughts and tool output. Verify with tests for a working chat that ends, one that needs the user, and a past one that loads.
- [x] 4.3 `send_to_chat` with the origin line, and `stop_chat`. Verify that an idle chat starts a turn, a working one queues, the own chat is refused, and a stop keeps the queue.

## 5. Board

- [x] 5.1 Create `crates/board` from gpui-excalidraw 0.1.9 with its licenses and origin note, move it to our `gpui`, `gpui-base`, `gpui-component` and `resvg` versions, and keep its tests. Verify that it builds with the locked versions and its tests pass, or list each one dropped with its removed part.
- [x] 5.2 Remove its file menu, dialogs, library panel and all languages but English and Spanish; take theme and focus from the app; report changes. Verify that the crate reads and writes no files on its own, and that `secondary-shift-p` reaches the app.
- [x] 5.3 Read older and incomplete files with defaults, and merge two scenes by `version` and `versionNonce`. Verify with files saved by excalidraw.com and unit tests of the merge.
- [x] 5.4 Add `ui/board_tab.rs` and `boards` in the workspace: open by extension, save after changes and on close, follow the disk, a notice with "Open as text" for a file that cannot be read. Verify with workspace tests for each, and for a restart.
- [x] 5.5 Add the action "New board" with a free name in the folder that shows. Verify through the command palette in a workspace test.
- [x] 5.6 `draw_on_board`: check the whole call, attach arrows by id, Mermaid, one undo step, open behind. Verify with unit tests for wrong elements and a missing target, and a workspace test that draws while a shape is dragged.
- [x] 5.7 `read_board` with elements and a PNG of at most 1600 pixels a side. Verify that the PNG decodes and shows a freehand stroke.

## 6. Whole

- [x] 6.1 Extend the ignored real-adapter test: Claude runs `echo` in a terminal, opens a chat and draws two boxes with an arrow. Verify by running it by hand; it uses quota.
- [ ] 6.2 Try by hand on Linux: `sudo true` in a chat that asks and one that does not, sharing and unsharing, and a drawing opened in excalidraw.com. Record the results of all new scenarios in `docs/acceptance.md`, with Windows pending, and describe the tools in `README.md`.

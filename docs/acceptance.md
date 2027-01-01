# Acceptance

Result of each spec scenario of the changes `bootstrap-claude-gui`, `extend-acp-client` and
`add-agent-app-tools`.

Nothing has been checked on Windows yet, so every Windows result is pending:
see https://github.com/GenLoya/claude-ui-acp/issues/1.
The Linux column says how the scenario was checked there:

- **real**: with real Claude Code turns, in an ignored test (in `ui/workspace/tests.rs`,
  `ui/workspace/tests/agent_tools.rs` or `tests/acp_adapter.rs`)
- **test**: by an automated test without Claude
- **screen**: seen in the running app

## app-shell

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| First launch | test, screen | pending |  |
| Choose a section | test, screen | pending |  |
| Hide a panel from its icon | test | pending |  |
| Toggle side panels | test | pending |  |
| Switch between sections | test | pending |  |
| Section without tabs | test | pending |  |
| Open from elsewhere | test | pending |  |
| Look at the settings and go back | test | pending |  |
| Change a setting | test | pending |  |
| Open a file from the settings | test | pending |  |
| Close a running chat tab | test | pending |  |
| A terminal among the tabs | test | pending |  |
| A board among the tabs | test, screen | pending | Reordering is tested with the other kinds of tabs. |
| Restart restores layout | test, screen | pending | With file tabs. The active tab can be scrolled out of view when there are many. |
| Missing file on restore | test | pending | Tested in `domain`. |

## agent-sessions

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| New session in a project | real | pending |  |
| Adapter missing or fails to start | test, screen | pending | Run with a path that does not exist. |
| Not logged in | test | pending | With a fake adapter. Never seen with a logged-out account. |
| Streaming reply | real | pending |  |
| Tool call with edit | real | pending |  |
| Steer during a turn | real | pending |  |
| Stop | real | pending | Through the adapter. The button is only tested with a fake session. |
| Approve a command | real | pending |  |
| Switch model | real | pending | Through the adapter. The menu is only tested with a fake session. |
| Turn completes | real | pending |  |
| Reopen after restart | real | pending | The window is rebuilt in the same process. |
| Pick a command | test, screen | pending | With a simulated adapter. |
| Command with input | test | pending |  |
| Slash inside a message | test | pending |  |
| Paste an image | test | pending | A real session described an image that was added as a file. |
| Image without text | test | pending |  |
| Image during a turn | test | pending |  |
| Drop another file | test | pending | The test adds the files without the drop itself. |
| Image not accepted | test | pending |  |
| History with images | test, screen | pending | With a simulated adapter. |
| Command runs | test | pending | The adapter's messages were recorded from a real command. The first output came after about 4 s. |
| Command fails | test | pending | From a real recording. |
| Background command | test | pending | From a real recording, in which the adapter sent no later output. |
| Markup in the output | test | pending |  |
| After a turn | real, test | pending |  |
| Nearly full | test, screen | pending | With a simulated adapter. |
| Automatic compaction | test | pending | Recorded from a real `/compact`, not from an automatic one. |
| Compaction fails | test | pending |  |
| MCP server unavailable | test, screen | pending | With a simulated adapter. |
| Dismiss | test | pending |  |

## projects

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| Add a folder | test, screen | pending | The user added a folder with the picker. |
| Add a duplicate | test | pending |  |
| Remove | test | pending |  |
| Select a session | test | pending |  |
| Switch tabs across projects | test | pending |  |
| Folder missing | test | pending |  |

## bots

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| Create a bot | test | pending |  |
| Invalid folder | test | pending |  |
| Delete a bot | test | pending |  |
| Open a bot | test, screen | pending |  |
| Role is applied | real | pending |  |
| Bot waiting for permission | test | pending |  |
| New conversation | test | pending |  |

## usage-limits

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| Initial read | real | pending | On one run the adapter had no limits for 60 s. The refresh action or the next turn reads them again. |
| Update pushed | test | pending |  |
| Countdown advances | screen | pending | With a simulated adapter. |
| Window exhausted | test, screen | pending | The color was seen with a simulated adapter. The tooltip is only tested. |
| Reset time passes | test, screen | pending | With a simulated adapter. |
| API key login | test | pending | With a fake session. Not tried with an API key. |
| Refresh | test | pending |  |

## subagents

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| Both scopes | test | pending |  |
| Malformed file | test | pending |  |
| Create in project scope | test | pending |  |
| Name clash | test | pending |  |
| Delete | test | pending |  |
| External change | test | pending |  |
| Subagent launched | real | pending |  |
| Subagent finishes | real | pending |  |

## notifications

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| Needs permission in background | test, screen | pending | With a simulated adapter; a click on the notification opened the chat. |
| Focused chat | test | pending |  |
| Indicator cleared | test | pending |  |
| Muted bot | test | pending | Tested with a muted project, which follows the same rule. |
| Notifications from Claude off | test | pending | The test does not finish a turn while they are off. |
| A terminal needs a password | test | pending | With a program that hides what is typed, as `sudo` does. |

## git-panel

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| Agent edits a file | real | pending | Shown after 0.24 s and 0.33 s in two runs. |
| Not a repository | test | pending |  |
| Stage a file | test | pending |  |
| Discard needs confirmation | test | pending |  |
| Discard untracked | test | pending |  |
| Open diff | test | pending |  |
| Commit with keyboard | test | pending |  |
| Commit fails | test | pending |  |
| Detached HEAD | test | pending | Tested in the adapter. |

## file-explorer

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| Expand a folder | test | pending |  |
| Show ignored files | test | pending |  |
| Agent creates a file | test | pending | The test creates the file, not an agent. |
| Open file | test | pending |  |
| Reveal active file | test | pending |  |
| Fuzzy find | test | pending |  |

## file-editor

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| Open a Rust file | screen | pending |  |
| Unknown file type | test | pending |  |
| Board file | test, screen | pending |  |
| Binary or very large file | test | pending |  |
| Save | test | pending |  |
| Close with unsaved changes | test | pending |  |
| Agent edits an open clean file | test | pending | The test edits the file, not an agent. |
| Conflict | real | pending |  |
| Find in file | test | pending | The search box opens and takes the query. The highlighted matches were not seen. |
| No language server | screen | pending | The app had no child processes with `.ts`, `.py` and `.rs` files open. |

## agent-questions

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| Claude asks a question | real | pending |  |
| Several forms | test | pending |  |
| Several choices | test | pending |  |
| Required field | test | pending |  |
| Unknown field | test | pending |  |
| Send the answers | real | pending |  |
| Skip | test | pending |  |
| Turn stopped | test | pending |  |

## session-management

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| Rename a past session | real | pending |  |
| Rename an open session | test | pending |  |
| Empty title | test | pending |  |
| Delete an open session | real | pending |  |
| Deletion fails | test | pending |  |
| Current chat of a bot | test | pending |  |
| Fork | real | pending |  |
| Fork a bot's chat | test | pending |  |
| Working session | test | pending |  |
| Adapter crash | real | pending |  |
| The session is gone | test | pending |  |

## agent-tools

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| New chat | real | pending |  |
| Resumed chat | test | pending | With a fake adapter. |
| Adapter without support | test | pending |  |
| Look without asking | test | pending | Which tools ask is tested in `domain`. Not seen with real Claude. |
| Run in a chat that asks | real | pending |  |
| Run in a chat that does not ask | pending | pending | To try by hand. |
| Permission for a command | real, test | pending | With `echo`, not with `sudo`. |
| Unknown terminal | test | pending |  |
| Long wait | test | pending | The limit is tested in `domain`. |
| User is typing | test | pending |  |
| This file | test | pending | With a chat and a terminal as the active tab. |
| Long task ends | test | pending | The test plays the click. The desktop's own notification was not seen. |
| Muted project | test | pending |  |
| Useful title | test | pending |  |
| Off | test | pending |  |

## agent-chats

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| Same project | real | pending |  |
| Another bot | test | pending |  |
| Chat that cannot start | test | pending | With a login that is missing. |
| Wait for the answer | test | pending |  |
| Past chat | test | pending |  |
| Idle chat | test | pending |  |
| Working chat | test | pending |  |
| Look at the chat | test | pending |  |
| Stop | test | pending |  |
| Chat that needs the user | test | pending | No tool answers for the user. |
| Sixth chat | test | pending |  |

## agent-terminals

These tests run on Linux with a real Bash.

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| Private terminal | test | pending |  |
| Another project | test | pending |  |
| Another chat's terminal | test | pending |  |
| Share | test | pending | To try by hand too. |
| Stop sharing | test | pending | To try by hand too. |
| Take back a terminal of Claude | test | pending |  |
| New terminal | real, test | pending |  |
| Busy terminal | test | pending |  |
| Folder outside the project | test | pending |  |
| sudo | test | pending | With a program that hides what is typed, as `sudo` does. `sudo` itself is still to try by hand. |
| Claude tries to type | test | pending |  |
| Platform that cannot tell | pending | pending | Only for Windows. |
| Follow a command | test | pending |  |
| Confirm | test | pending |  |
| Interrupt | test | pending |  |
| Shared terminal | test | pending |  |

## whiteboard

| Scenario | Linux | Windows | Notes |
|---|---|---|---|
| Open from the tree | test, screen | pending |  |
| New board | test | pending |  |
| File that is not a board | test | pending |  |
| Move a shape with an arrow | test | pending | In `board`. |
| Shortcuts of the app | test | pending |  |
| Close right after drawing | test | pending |  |
| Changed on disk | test | pending |  |
| Diagram of the architecture | real, test | pending |  |
| User is drawing | test | pending |  |
| One element is wrong | test | pending |  |
| Mermaid that cannot be read | test | pending |  |
| Board outside the project | test | pending |  |
| Sketch of the user | test | pending | Claude gets the picture; no real Claude has built from one. |

On 2026-12-31, a drawing made as Claude makes them (shapes with labels, joined arrows, a note
and a Mermaid diagram) opened in excalidraw.com with no warning and looked as it does in the app.
What the site kept of it, after moving it there, opened again in the app with all its 19 elements.

# agent-sessions Specification

## Purpose

Runs Claude Code sessions through an ACP agent process and renders them as a structured chat with tool calls, permission prompts, steering, model choice and stop.

## Requirements

### Requirement: Start a session over ACP
The system SHALL start Claude Code sessions by spawning the Claude Code ACP adapter as a child process, speaking ACP over its stdio, with the session's working directory set to the owning project or bot folder.

#### Scenario: New session in a project
- **WHEN** the user creates a new session in a project
- **THEN** the system initializes ACP, opens a new session rooted at the project folder, and opens a chat tab for it

#### Scenario: Adapter missing or fails to start
- **WHEN** the adapter process cannot be spawned or exits during initialization
- **THEN** the chat tab shows an error with the failing command and its stderr output, and no session is listed as running

#### Scenario: Not logged in
- **WHEN** the adapter reports that authentication is required
- **THEN** the chat shows that Claude Code needs a login and how to run it, and does not send the prompt

### Requirement: Structured chat rendering
The chat SHALL render user messages, streamed agent text as Markdown, thinking blocks (collapsed), tool calls with their status and file diffs, and the agent's plan. A user message SHALL be a bubble at the left, as wide as its text up to a part of the chat. Each tool call SHALL be a card with an icon for what it does and a badge with its state. The plan SHALL show how many of its steps are done. The actions of a message SHALL show while the pointer is on it, and always on the last one.

#### Scenario: New chat
- **WHEN** a session is open and has no messages
- **THEN** the chat shows the avatar of who answers and a welcome, until the first message

#### Scenario: Streaming reply
- **WHEN** the agent streams message chunks
- **THEN** the text appears incrementally in one agent message and the tab shows a working indicator until the turn ends

#### Scenario: Tool call with edit
- **WHEN** the agent reports a tool call that edits a file
- **THEN** the chat shows the tool call with its status and a collapsible diff with the count of added and removed lines, which stays when the diff is closed, and clicking the file path opens it in a file tab

#### Scenario: A finished turn
- **WHEN** a turn ends
- **THEN** the chat shows the user message, a "Worked for 4m 29s" line and the final answer; the work between them (thoughts, tool calls, permissions, forms) is folded under that line, which shows it again when clicked. A turn of an earlier run of the app says only "Worked"

#### Scenario: A running command
- **WHEN** a tool call is pending or running
- **THEN** its badge has a grid of twinkling squares in the theme's primary color and its title fades in and out until it finishes; its icon says what it does: a book for a read or search, a pencil for an edit, a terminal for a command and a wrench for any other tool

#### Scenario: A command of several lines
- **WHEN** a tool call has a title of several lines, or one longer than its card
- **THEN** the title takes one line, also while its output shows by itself, until the user opens the card

### Requirement: Groups of tool calls
The chat SHALL fold two or more finished tool calls that come one after another into one line that sums them up, such as "Read 2 files, ran 1 search and ran 2 commands", with the count of those that failed and of those that still run in the background. The thoughts and the answered permissions between the calls SHALL fold with them. Edits, subagents, calls that run and calls that wait for a permission SHALL NOT fold.

#### Scenario: Calls finish
- **WHEN** a second call in a row finishes
- **THEN** one line stands for both, and clicking it shows and folds them

#### Scenario: Edit between calls
- **WHEN** the agent edits a file between other calls
- **THEN** the edit shows with its diff, and the calls before and after it are in separate groups

### Requirement: Avatars
The chat SHALL show who writes beside the messages: the user at the left of each of their messages, and who answers at the right of the first message of each answer. The messages of the user SHALL be at the left of the chat, and the answers at the right. In the chats of a bot, who answers SHALL have the bot's avatar. The user SHALL have their desktop picture, or else the initial of their system user name.

#### Scenario: Chat of a bot
- **WHEN** a bot answers a message
- **THEN** the user's avatar shows at the left of the message, and the bot's at the right of the answer

#### Scenario: Edit the bot
- **WHEN** the user changes the avatar of a bot whose chat is open
- **THEN** the chat shows the new avatar at once

### Requirement: Prompting, steering and stop
The user SHALL be able to send prompts, mention files with `@`, queue messages while a turn runs, steer a queued message into the running turn, and stop a running turn.

#### Scenario: Queue during a turn
- **WHEN** the user submits a message while a turn is running
- **THEN** the message is shown as queued, is not sent to the agent, and the input clears

#### Scenario: Steer during a turn
- **WHEN** the user chooses "Steer now" on a queued message while a turn is running
- **THEN** the message leaves the queue and is sent to the agent as soon as the agent accepts it

#### Scenario: Stop
- **WHEN** the user presses stop during a turn, or Escape in the message input
- **THEN** the system sends an ACP cancel, the turn and its subagents stop, the turn ends with a cancelled state, and the draft stays

#### Scenario: Escape with open suggestions
- **WHEN** the user presses Escape while the input suggests files or commands
- **THEN** only the suggestions close, and the turn goes on

### Requirement: Sent messages in the input
Up and Down in the message input SHALL go through the messages that the user sent in the session, with their images, when the cursor has no line to move to in that direction. A session that was resumed SHALL offer its earlier messages too.

#### Scenario: Older message
- **WHEN** the user presses Up on the first line of the input
- **THEN** the input shows the message sent before, with the cursor at its end

#### Scenario: Back to the draft
- **WHEN** the user presses Down past the newest sent message
- **THEN** the input shows what it had before the user looked through the messages

#### Scenario: Changed message
- **WHEN** the user changes a sent message in the input
- **THEN** it becomes the draft, and the sent message in the chat stays as it was

#### Scenario: Open suggestions
- **WHEN** the input suggests files or commands
- **THEN** Up and Down move through the suggestions

### Requirement: File suggestions
While the user types `@` and part of a path, the message input SHALL suggest matching files and folders. Each suggestion SHALL show its name and a chip with the name of the folder that holds it.

#### Scenario: Files with the same name
- **WHEN** the user types `@mod` and both `widgets/mod.rs` and `two/mod.rs` exist
- **THEN** both show as `mod.rs`, one with the chip `widgets` and the other with the chip `two`

#### Scenario: Folder
- **WHEN** the user picks a folder in the suggestions
- **THEN** the input gets a mention of the folder's path

### Requirement: Managed message queue
Messages queued during a turn SHALL be kept by the app in order until they are sent. The user SHALL be able to edit, delete and reorder them. When a turn ends normally, the system SHALL send the first queued message as a new prompt.

#### Scenario: Next message after a turn
- **WHEN** a turn ends normally and the queue has messages
- **THEN** the first queued message is sent as a new prompt and the others stay queued in order

#### Scenario: Edit a queued message
- **WHEN** the user chooses edit on a queued message
- **THEN** the message leaves the queue and its text and images return to the input

#### Scenario: Delete a queued message
- **WHEN** the user deletes a queued message
- **THEN** it leaves the queue and is never sent

#### Scenario: A long queued message
- **WHEN** a queued message has several lines or does not fit the width of the queue
- **THEN** it takes one line that ends in an ellipsis, and its actions stay inside the queue

#### Scenario: Reorder the queue
- **WHEN** the user moves a queued message up or down
- **THEN** the queue order changes and messages are sent in the new order

#### Scenario: Stopped or failed turn
- **WHEN** a turn ends cancelled or failed, or the adapter exits
- **THEN** the queued messages stay queued and none is sent until the user sends one or a later turn ends normally

#### Scenario: Send a queued message while idle
- **WHEN** no turn is running and the user chooses "Send now" on a queued message
- **THEN** the message is sent as a new prompt

### Requirement: Permission prompts
The system SHALL show each ACP permission request inline with the options the agent offers, and SHALL send the chosen option back.

#### Scenario: Approve a command
- **WHEN** the agent requests permission to run a command
- **THEN** the chat shows the command and the offered options, of which only the first that allows stands out, the tool call says "Needs approval", the session state becomes "needs you", and choosing an option resumes the turn

### Requirement: Model and mode selection
The chat input SHALL offer the models and modes that the agent advertises, and SHALL apply a selection to the session.

#### Scenario: Switch model
- **WHEN** the user picks a different model in the input bar
- **THEN** the system sets that model on the session and later turns use it

### Requirement: Session state
Each session SHALL expose one state from: working, needs-you, done, failed, idle. Sidebar items, tab titles and notifications SHALL read it from there.

#### Scenario: Turn completes
- **WHEN** a turn ends normally
- **THEN** the session state becomes done and the sidebar item shows the done indicator

### Requirement: Resume sessions
The system SHALL list past sessions per project and SHALL reopen a past session with its history when the agent supports loading sessions.

#### Scenario: Reopen after restart
- **WHEN** the user opens a session from a previous app run
- **THEN** the system loads it through ACP and the chat shows the prior history

#### Scenario: Loading
- **WHEN** a session is opening and its chat has no messages yet
- **THEN** the chat shows skeleton placeholders where the messages go, until the session opens or a message arrives

#### Scenario: Interrupted turn in the history
- **WHEN** a resumed session has a turn that the user had stopped
- **THEN** the chat shows it as cancelled, as when it was stopped, and not as a message of the user

### Requirement: Slash commands
The message input SHALL list the commands that the session offers while the user types `/` and a command name at the start of a message. Each entry SHALL show the command's name and description. The list SHALL follow the changes that the agent reports.

#### Scenario: Pick a command
- **WHEN** the user types `/comp` in an empty input and presses Enter on the `compact` entry
- **THEN** the input contains `/compact ` with the cursor at its end, and nothing is sent yet

#### Scenario: Command with input
- **WHEN** the user picks a command that the agent describes with an input hint
- **THEN** the input shows that hint until the user types the command's input

#### Scenario: Slash inside a message
- **WHEN** the user types `/` after other text
- **THEN** no command list opens

### Requirement: Attachments
The user SHALL be able to add images to a message by pasting, by dropping files on the chat, and through a file picker. The images SHALL show above the input, where each can be removed, and SHALL be sent with the message. PNG, JPEG, GIF and WebP images up to 5 MB SHALL be accepted.

#### Scenario: Paste an image
- **WHEN** the user pastes an image from the clipboard and sends the message
- **THEN** the agent receives the text and the image, and the chat shows the image in the user's message

#### Scenario: Image without text
- **WHEN** the input has an image and no text
- **THEN** the message can be sent

#### Scenario: Image during a turn
- **WHEN** the user sends a message with an image while a turn runs
- **THEN** the message is queued with its image

#### Scenario: Drop another file
- **WHEN** the user drops a file that is not an image on the chat
- **THEN** the input gets a mention of its path, and the file's content is not attached

#### Scenario: Image not accepted
- **WHEN** the user adds an image that is too large or of another format
- **THEN** it is not attached, and a message says why

#### Scenario: History with images
- **WHEN** a past session whose messages have images is opened
- **THEN** the chat shows those images in the messages they belong to

### Requirement: Command output
The chat SHALL show the output of a command that the agent runs, as the agent sends it, as plain monospaced text, without terminal control sequences, in a collapsible block that scrolls. It SHALL show the exit code when the agent reports one other than zero.

#### Scenario: Command runs
- **WHEN** a command has printed some lines and still runs
- **THEN** its block shows those lines, and adds the later ones as they arrive

#### Scenario: Command fails
- **WHEN** a command ends with exit code 2
- **THEN** its block shows its output and the exit code 2

#### Scenario: Background command
- **WHEN** the agent sends more output of a command that runs in the background
- **THEN** the block shows the new output

#### Scenario: Markup in the output
- **WHEN** a command prints text that looks like Markdown
- **THEN** the block shows the characters as they were printed

### Requirement: Commands in the background
A command that runs in the background SHALL show as "In background" until it exits, also after its turn ends, and SHALL NOT keep the input from sending. The "N running" badge over the input SHALL list it with the running subagents. Choosing it SHALL open a panel with the command and its output as it arrives.

#### Scenario: Command exits
- **WHEN** a command in the background exits
- **THEN** it leaves the badge, and its card shows that it completed, its exit code when that is not zero, or that it was stopped

#### Scenario: Slow command
- **WHEN** the agent moves a command to the background because it takes too long
- **THEN** it shows as one that was started there

#### Scenario: Adapter exits
- **WHEN** the adapter exits while commands run in the background
- **THEN** they show as stopped

#### Scenario: Past session
- **WHEN** the user opens a past session that started commands in the background
- **THEN** none of them shows as running

### Requirement: Context use
The chat SHALL show which share of the context window the session uses, once the agent reports it, with the token counts in a tooltip.

#### Scenario: After a turn
- **WHEN** the agent reports 50,000 used tokens of 200,000
- **THEN** the input bar shows 25%, and its tooltip shows both counts

#### Scenario: Nearly full
- **WHEN** the session uses 80% or more of its context window
- **THEN** the indicator has the warning color

### Requirement: Compaction
The chat SHALL show each compaction of the context as an entry with its state: running, done, failed or cancelled. A summary SHALL be collapsed below it when the agent sends one.

#### Scenario: Automatic compaction
- **WHEN** the agent compacts the context during a turn
- **THEN** an entry shows that the context is being compacted, and then that it was compacted

#### Scenario: Compaction fails
- **WHEN** a compaction fails
- **THEN** its entry shows the reason that the agent gave

### Requirement: Notices
The chat SHALL show the agent's notices about the session apart from the conversation, each with its severity, title and description. The user SHALL be able to dismiss a notice.

#### Scenario: MCP server unavailable
- **WHEN** the agent sends a warning notice that an MCP server is unavailable
- **THEN** the chat shows it above the input with the warning color, and not as a message from Claude

#### Scenario: Dismiss
- **WHEN** the user dismisses a notice
- **THEN** it disappears, and the conversation does not change

### Requirement: Claude accounts
Every project and bot SHALL run Claude Code in the default Claude account, else the one Claude Code uses on its own; the account SHALL only be chosen globally, not per project or bot. An account SHALL only change the login: its folder SHALL link everything of `~/.claude` (skills, agents, commands, plugins, settings, history…) except the login and the caches of its organization, as Orca's profiles do, and the app SHALL link what `~/.claude` gets later when it starts or the accounts change. An empty folder SHALL give the account one that the app makes; a folder that Orca made SHALL work as it is. The app passes the folder as `CLAUDE_CONFIG_DIR` when it starts the adapter to open, resume, list, rename or delete sessions. The login command that a chat shows SHALL use the same account.

#### Scenario: One account for all
- **WHEN** the default account is Work
- **THEN** a new chat of any project or bot runs with Work's folder, Work lists the past sessions of every project, and the menus of projects and bots offer no account

#### Scenario: Manage accounts
- **WHEN** the user adds the accounts Work and Home on the Accounts page of the settings and makes Work the default
- **THEN** new chats run in Work; removing Work takes them back to the one Claude Code uses on its own, and the folder of Work stays on disk

#### Scenario: Switch an open chat
- **WHEN** the default account changes while a chat is open
- **THEN** the chat goes on with the same session in the new account, once its running turn ends

#### Scenario: Only the login changes
- **WHEN** the user adds the account Work without a folder
- **THEN** the app makes its folder, and a chat in Work has the skills, agents and settings of `~/.claude` but asks to log in to Work

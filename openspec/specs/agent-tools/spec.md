# agent-tools Specification

## Purpose

Gives Claude tools to act on the app itself from any of its chats, with the permissions of the chat, and lets the user turn them off.

## Requirements

### Requirement: App tools in every chat
The system SHALL offer the app's tools to each chat that it starts, resumes, reconnects or forks, when the adapter supports it, without any setup by the user. A call SHALL act as the chat that made it, also when a subagent of that chat makes it.

#### Scenario: New chat
- **WHEN** the user starts a chat with an adapter that supports the tools
- **THEN** Claude can use the app's tools in the first turn

#### Scenario: Resumed chat
- **WHEN** the user reopens a past chat after a restart
- **THEN** Claude can use the app's tools there too

#### Scenario: Adapter without support
- **WHEN** the adapter does not support tools that the app serves
- **THEN** the chat opens and works without them, and shows no error

### Requirement: Permissions of the tools
Tools that only look, rename the chat itself or notify SHALL run without asking. Every other app tool SHALL follow the permission mode of the chat. The app SHALL NOT add a confirmation of its own.

#### Scenario: Look without asking
- **WHEN** Claude lists the terminals in a chat that asks for permissions
- **THEN** no permission is requested

#### Scenario: Run in a chat that asks
- **WHEN** Claude runs a command in a terminal, and the chat's mode asks for permissions
- **THEN** the chat shows a permission request, and nothing runs until the user allows it

#### Scenario: Run in a chat that does not ask
- **WHEN** Claude runs a command in a terminal, and the chat's mode allows everything
- **THEN** the command goes to the terminal without a question

### Requirement: Readable calls
The chat SHALL show each call of an app tool with what it does and its main argument, in the card and in the permission request. A command SHALL show whole, as it will be sent.

#### Scenario: Permission for a command
- **WHEN** Claude asks to run `sudo pacman -Syu` in a terminal
- **THEN** the request says that it runs in a terminal of the app and shows `sudo pacman -Syu`

### Requirement: Calls that fail or wait
A call that cannot be done SHALL answer with a reason that Claude can act on. A call that waits for something SHALL answer within 45 seconds with the state so far, so that Claude can ask again.

#### Scenario: Unknown terminal
- **WHEN** Claude reads a terminal that was closed
- **THEN** the call fails, saying that there is no such terminal

#### Scenario: Long wait
- **WHEN** Claude waits for a command that takes ten minutes
- **THEN** the call answers in at most 45 seconds, saying that the command still runs

### Requirement: Focus stays with the user
What an app tool opens SHALL NOT take the keyboard focus, activate a tab, or switch the section, project or bot that shows. When the section that it belongs to shows, its tab SHALL be visible among the tabs.

#### Scenario: User is typing
- **WHEN** Claude opens a terminal while the user types a message
- **THEN** the terminal shows as a new tab, and the keys keep going to the message

### Requirement: See the app
Claude SHALL be able to ask for the projects and bots of the app, the chat it runs in, the tabs of its own project or bot, and what the active tab shows. The answer SHALL leave out the terminals that Claude cannot reach.

#### Scenario: This file
- **WHEN** the user has `main.rs` active and asks Claude about "this file"
- **THEN** Claude can find out that the active tab shows `main.rs`

### Requirement: Notify the user
Claude SHALL be able to send a desktop notification with its own text. It SHALL name the project or bot, and a click SHALL open the chat. It SHALL NOT show while the project or bot is muted, the setting is off, or the user looks at that chat; Claude SHALL be told so.

#### Scenario: Long task ends
- **WHEN** Claude notifies "The build is ready" while the app is in the background
- **THEN** a notification with that text shows, and clicking it opens the chat

#### Scenario: Muted project
- **WHEN** Claude notifies from a chat of a muted project
- **THEN** nothing shows, and Claude is told that the project is muted

### Requirement: Rename its own chat
Claude SHALL be able to give the chat it runs in another title, and no other chat. An empty title SHALL be refused.

#### Scenario: Useful title
- **WHEN** Claude renames its chat to "Fix the login"
- **THEN** the tab and the sidebar show that title, and the turn goes on

### Requirement: Turn the tools off
The Claude Code page of the settings SHALL have a switch for the app's tools, on at first. A change SHALL apply to chats that start or reconnect after it.

#### Scenario: Off
- **WHEN** the user turns the switch off and starts a chat
- **THEN** Claude has none of the app's tools there

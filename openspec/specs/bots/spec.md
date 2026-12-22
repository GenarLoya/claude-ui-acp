# bots Specification

## Purpose

Defines bots: named, persistent Claude Code agents with a working folder, a role prompt and a model, each with its own chat that survives restarts. Automations are out of scope.

## Requirements

### Requirement: Define a bot
The user SHALL be able to create, edit and delete a bot with a name, a working folder, a role prompt, an optional model, and an optional avatar color or emoji.

#### Scenario: Create a bot
- **WHEN** the user creates a bot named "Release notes" with a folder and role prompt
- **THEN** it appears in the Bots section with its name and a role excerpt, and is persisted

#### Scenario: Default folder
- **WHEN** the user creates a bot named "Release Notes" without choosing a folder
- **THEN** its folder is `~/claude-ui/bots/release-notes`, follows the name while the user types it, and is created when the bot is saved

#### Scenario: Chosen folder
- **WHEN** the user types or browses to another folder
- **THEN** that folder stays whatever the name becomes

#### Scenario: Invalid folder
- **WHEN** the user saves a bot whose chosen folder does not exist
- **THEN** the save is refused with a message naming the folder

#### Scenario: Delete a bot
- **WHEN** the user deletes a bot and confirms
- **THEN** the bot is removed from the sidebar and store, any running session of it is stopped, and no files in its folder are deleted

### Requirement: Bot chat
Each bot SHALL have a home chat, its first session, whose session starts in the bot's folder with the bot's role prompt applied as system prompt context and its model selected.

#### Scenario: Open a bot
- **WHEN** the user clicks a bot
- **THEN** its home chat opens, resuming it if it exists, otherwise starting a new one

#### Scenario: Role is applied
- **WHEN** a new bot session starts
- **THEN** the role prompt is passed to the agent as appended system prompt for that session, not as a visible user message

### Requirement: Bot status in the sidebar
Each bot item SHALL show its session state indicator, last-activity time and a one-line summary of the latest agent message.

#### Scenario: Bot waiting for permission
- **WHEN** a bot's session requests a permission
- **THEN** the bot item shows the needs-you indicator

### Requirement: Bot tabs
Each bot SHALL have its own tabs, kept apart from those of the other bots and the projects. Opening a chat of a bot, or a file or diff while a bot shows, SHALL show that bot's tabs and add the tab there. The bot that shows SHALL be remembered across restarts.

#### Scenario: Switching bots
- **WHEN** the user has a chat of bot A open and opens bot B
- **THEN** only bot B's tabs show, and opening bot A again shows its tabs as they were

### Requirement: Bot chats
The user SHALL be able to start more chats for a bot. A bot SHALL list its chats under it like a project lists its sessions, joined to it by tree lines, with the home chat first as "Home Chat" and the others newest first, and SHALL fold and unfold like a project.

#### Scenario: New conversation
- **WHEN** the user chooses "New chat" on a bot
- **THEN** a new session starts with the bot's settings and is listed under the home chat, which the bot keeps opening

#### Scenario: Chat actions
- **WHEN** the user opens the menu of any bot chat, including the home chat
- **THEN** it offers the same actions as a project session

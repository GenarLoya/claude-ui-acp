# agent-chats Specification

## Purpose

Lets Claude start and follow full chats of the app, each with its own tab and history, to split work or continue it elsewhere under the user's eyes.

## Requirements

### Requirement: Open a chat
Claude SHALL be able to open a chat with a first message in its own project or bot, or in any other of the app. The chat SHALL be like one that the user starts: with a tab, the role and model of its bot, its own permission mode, and a place in the history. Claude SHALL get its id.

#### Scenario: Same project
- **WHEN** Claude opens a chat with the message "Write the tests of the parser"
- **THEN** a new chat tab appears in the project and works on that message, and the user can go on in it

#### Scenario: Another bot
- **WHEN** Claude opens a chat in the bot Reviewer
- **THEN** the chat runs in that bot's folder with its role

#### Scenario: Chat that cannot start
- **WHEN** the new chat needs a login or its adapter fails
- **THEN** Claude is told why, and the tab shows the problem as usual

### Requirement: List and read chats
Claude SHALL be able to list the chats of the app that are not archived, with title, project or bot, state and last activity, and to read the last messages of any of them. Reading SHALL give the messages of the user and the answers, without thoughts and tool output. It SHALL be able to wait until the chat stops working.

#### Scenario: Wait for the answer
- **WHEN** Claude reads a chat that works and waits for it
- **THEN** the call answers when that chat ends its turn or needs the user, with its last answer and its state

#### Scenario: Past chat
- **WHEN** Claude reads a chat that is not open
- **THEN** the app opens it in a tab without showing it, and Claude gets its messages

### Requirement: Write to a chat
Claude SHALL be able to send a message to any other chat. A chat that works SHALL queue it as it does with the user's. Writing to its own chat SHALL be refused.

#### Scenario: Idle chat
- **WHEN** Claude writes to an idle chat
- **THEN** that chat starts a turn with the message

#### Scenario: Working chat
- **WHEN** Claude writes to a chat that works
- **THEN** the message waits in its queue, where the user can edit or delete it

### Requirement: Origin of a message
Every message that Claude sends to a chat SHALL start with a line that says which chat it comes from, seen by the user and by the Claude that receives it, also after a restart.

#### Scenario: Look at the chat
- **WHEN** the user opens a chat that another one wrote to
- **THEN** the message says "From the chat “Fix the login”" above its text

### Requirement: Stop a chat
Claude SHALL be able to stop the running turn of any other chat, as the user's stop does.

#### Scenario: Stop
- **WHEN** Claude stops a chat that works
- **THEN** its turn ends as cancelled, and its queue stays

### Requirement: Decisions stay with the user
Claude SHALL NOT be able to answer the permission requests or forms of another chat, or to change its mode, model or account.

#### Scenario: Chat that needs the user
- **WHEN** a chat that Claude opened asks for a permission
- **THEN** Claude sees that it needs the user, and only the user can answer

### Requirement: Limit of chats at work
At most five chats that Claude opened SHALL work at the same time in the app. Opening one more SHALL be refused until one ends.

#### Scenario: Sixth chat
- **WHEN** five chats that Claude opened are working and any chat opens another
- **THEN** none opens, and Claude is told to wait for one to end

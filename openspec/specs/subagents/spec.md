# subagents Specification

## Purpose

Lets the user manage Claude Code subagent definitions (user and project scope) and see the subagents running inside a session.

## Requirements

### Requirement: List subagent definitions
The system SHALL list subagent definitions in the settings, showing name, description, scope and model: those of the user scope (`~/.claude/agents/*.md`) on a Subagents page, and those of the project that shows (`<project>/.claude/agents/*.md`) on a page of that project, named after it.

#### Scenario: User scope
- **WHEN** the user opens the Subagents page of the settings
- **THEN** the user-scope definitions are listed

#### Scenario: Project scope
- **WHEN** the user opens the settings page of the project that shows
- **THEN** its project-scope definitions are listed

#### Scenario: No project
- **WHEN** no project shows
- **THEN** the settings have no project page

#### Scenario: Malformed file
- **WHEN** a definition file has invalid or missing frontmatter
- **THEN** it is listed with an error marker and the reason, and opening it shows the raw file in an editor tab

### Requirement: Create, edit and delete definitions
The user SHALL be able to create a definition in a chosen scope with name, description, tools, model and prompt body, edit any of these, and delete a definition. Files SHALL be written as Markdown with YAML frontmatter in the format Claude Code reads.

#### Scenario: Create in project scope
- **WHEN** the user creates subagent "reviewer" in project scope
- **THEN** `<project>/.claude/agents/reviewer.md` is written with that frontmatter and body, and it appears in the list

#### Scenario: Name clash
- **WHEN** the user creates a definition whose file already exists in that scope
- **THEN** the save is refused and the existing file is not overwritten

#### Scenario: Delete
- **WHEN** the user deletes a definition and confirms
- **THEN** the file is removed and the list updates

#### Scenario: External change
- **WHEN** a definition file changes on disk outside the app
- **THEN** the list reflects the change without a restart

### Requirement: Running subagents in a session
The chat SHALL show each subagent the agent launches as a card with its state, description and start time, over what it is doing (the last call it made or "Starting…"), its type, the time it took and its call count. While subagents run, a "N running" badge over the input SHALL list them, with the commands in the background, to open one. A subagent in the background SHALL show as running until the turn that launched it ends, and while the agent only waits for such subagents the input SHALL send into the turn instead of queuing. What the subagent does and says SHALL NOT show in the chat itself. Clicking the card SHALL open a drawer that rises from the bottom over the dimmed chat, which closes it when clicked, with the subagent's description, type, state, time and calls, its prompt (folded, with "Show full message"), its calls grouped in summaries such as "Used 2 tools, ran 1 command · 1 failed" that open to the calls, what it said, and "Working…" while it runs. The session SHALL show a count of running subagents.

#### Scenario: Subagent launched
- **WHEN** the agent launches a subagent during a turn
- **THEN** a card appears with state running, the badge over the input counts it, and the tab shows the running-subagent count

#### Scenario: Open a subagent
- **WHEN** the user clicks the card of a subagent
- **THEN** a panel opens with its prompt, the summaries of its calls and what it said, and it updates while the subagent works
- **AND** clicking a summary shows its calls, and the close button closes the panel

#### Scenario: Subagent resumed
- **WHEN** the agent resumes in a later turn a subagent that an earlier turn launched
- **THEN** once the subagent works again its card shows running and the badge counts it until that turn ends, and the input sends into the turn

#### Scenario: Subagent finishes
- **WHEN** the subagent completes
- **THEN** its card shows done and how long it took, the panel shows its report, and the count decreases

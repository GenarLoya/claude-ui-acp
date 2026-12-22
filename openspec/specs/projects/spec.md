# projects Specification

## Purpose

Lets the user register local folders as projects and see and start the Claude Code sessions of each project from the sidebar.

## Requirements

### Requirement: Add and remove projects
The user SHALL be able to add a local folder as a project through a folder picker, and remove a project without deleting any files.

#### Scenario: Add a folder
- **WHEN** the user picks a folder through "Add project"
- **THEN** the project appears in the Projects section, named after the folder, and is persisted

#### Scenario: Add a duplicate
- **WHEN** the user adds a folder that is already a project
- **THEN** no duplicate is created and the existing project is selected

#### Scenario: Remove
- **WHEN** the user removes a project
- **THEN** it leaves the sidebar and the persisted list, and the folder and its Claude Code history on disk are untouched

### Requirement: Other folders
A project or bot SHALL be able to have other folders besides the one its sessions run in. Its new sessions SHALL reach them as additional workspace roots, and their files SHALL be offered after `@` by their whole path.

#### Scenario: Add a folder
- **WHEN** the user chooses "Add folder…" in the menu of a project or bot and picks folders
- **THEN** they are listed in that menu to be removed, and the next session it starts reaches them

#### Scenario: Mention a file of another folder
- **WHEN** the user types `@` and part of the name of a file in another folder
- **THEN** the file is offered, and choosing it mentions its whole path

### Requirement: Project sessions in the sidebar
Each project item SHALL expand to list its sessions, joined to it by tree lines, with title, state indicator and last-activity time, and SHALL offer an action to start a new session.

#### Scenario: Select a session
- **WHEN** the user clicks a session under a project
- **THEN** its chat tab opens or is focused, and the right panel switches to that project

### Requirement: Active project
The project of the focused tab SHALL be the active project. The Git panel and the file explorer SHALL show the active project.

#### Scenario: Switch tabs across projects
- **WHEN** the user focuses a tab that belongs to a different project
- **THEN** the Git panel and the file explorer switch to that project

#### Scenario: Folder missing
- **WHEN** a project's folder no longer exists
- **THEN** the project shows a missing-folder warning and offers to remove it

### Requirement: Tabs of each project
Each project SHALL have its own tabs, kept apart from those of the other projects and of each bot. Opening a chat, file or diff of a project SHALL show that project's tabs and add the tab there. The project that shows SHALL be remembered across restarts.

#### Scenario: Open a chat of another project
- **WHEN** the tabs of one project show and the user opens a chat of another project
- **THEN** the tabs of the other project show, as they were, with the chat active

#### Scenario: Select a project
- **WHEN** the user clicks a project in the sidebar
- **THEN** its tabs show

#### Scenario: Older saved tabs
- **WHEN** the app starts with tabs saved by a version that kept the tabs of all projects together
- **THEN** each tab goes to the tabs of its project

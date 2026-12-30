## MODIFIED Requirements

### Requirement: Center tabs
The center area SHALL host tabs of three kinds, agent chats, files and terminals, which the user can activate, reorder and close.

#### Scenario: Close a running chat tab
- **WHEN** the user closes the tab of a chat whose session is still running
- **THEN** the tab closes and the session keeps running, still listed in the sidebar so it can be reopened

#### Scenario: A terminal among the tabs
- **WHEN** the user opens a terminal while a file tab is open
- **THEN** the terminal shows as one more tab, which can be reordered and closed like the others

### Requirement: Settings section
The Settings icon SHALL show the settings like a section: the sidebar lists their pages, Terminal among them, and the center area shows the chosen page in place of the tabs. The right panel and its icons SHALL be hidden meanwhile. Each change SHALL apply at once. Choosing another section SHALL show its tabs as they were.

#### Scenario: Look at the settings and go back
- **WHEN** the user has a chat open, chooses Settings, and then chooses Projects
- **THEN** the chat and the right panel show again, and its session was not interrupted

#### Scenario: Change a setting
- **WHEN** the user turns off a kind of notification
- **THEN** it is saved without another step

#### Scenario: Open a file from the settings
- **WHEN** the user opens a file with quick open while the settings show
- **THEN** the section from before shows, with the file in a tab

#### Scenario: Terminal page
- **WHEN** the user chooses Settings
- **THEN** Terminal is one of the pages in the sidebar

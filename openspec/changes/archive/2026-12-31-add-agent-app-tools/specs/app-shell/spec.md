# Spec Delta

## MODIFIED Requirements

### Requirement: Center tabs
The center area SHALL host tabs of four kinds, agent chats, files, terminals and boards, which the user can activate, reorder and close.

#### Scenario: Close a running chat tab
- **WHEN** the user closes the tab of a chat whose session is still running
- **THEN** the tab closes and the session keeps running, still listed in the sidebar so it can be reopened

#### Scenario: A terminal among the tabs
- **WHEN** the user opens a terminal while a file tab is open
- **THEN** the terminal shows as one more tab, which can be reordered and closed like the others

#### Scenario: A board among the tabs
- **WHEN** the user opens a board while a chat tab is open
- **THEN** the board shows as one more tab, which can be reordered and closed like the others

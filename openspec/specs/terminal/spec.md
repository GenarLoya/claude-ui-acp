# terminal Specification

## Purpose

Defines the integrated terminal: shells that run in center tabs, in the folder of the project or bot that shows, how they are used and ended, and their settings.

## Requirements

### Requirement: Open a terminal in a tab
The system SHALL open an integrated terminal in a center tab, running the configured shell in the folder of the project or bot that shows. It SHALL open with `ctrl-\``, from the command palette, and from a button next to the tabs. Each opening SHALL add a new terminal; the tab SHALL be named after the shell and the folder.

#### Scenario: Open a terminal in a project
- **WHEN** a chat of project `app` is active and the user presses `ctrl-\``
- **THEN** a new terminal tab opens and its shell runs in the folder of `app`

#### Scenario: Open a terminal in a bot
- **WHEN** a bot's chat is active and the user opens a terminal
- **THEN** the shell runs in the bot's own folder and the tab stays with the bot's tabs

#### Scenario: Two terminals
- **WHEN** the user opens a terminal twice
- **THEN** there are two terminal tabs, each with its own shell

### Requirement: Use the terminal
While a terminal has the focus it SHALL send the keys to its shell, Tab included, except the app's shortcuts. It SHALL show the output with its colors, let the user select text with the mouse and copy it, paste text, and scroll back through earlier output. It SHALL follow the size of its tab.

#### Scenario: Run a command
- **WHEN** the user types `echo hi` and Enter in a terminal
- **THEN** `hi` shows below the command

#### Scenario: Tab completes in the shell
- **WHEN** the user presses Tab in a terminal
- **THEN** the shell gets the Tab, and the focus stays in the terminal

#### Scenario: Copy and paste
- **WHEN** the user selects output with the mouse and copies it, then pastes in the terminal
- **THEN** the clipboard holds the selected text, and the pasted text goes to the shell

#### Scenario: Resize
- **WHEN** the window gets wider
- **THEN** the shell is told the new number of columns

### Requirement: End of a terminal
Closing a terminal tab SHALL end its shell. When the shell ends on its own, the tab SHALL stay and say that it ended. Terminal tabs SHALL NOT be restored after a restart.

#### Scenario: Close the tab
- **WHEN** the user closes a terminal tab
- **THEN** its shell process ends

#### Scenario: The shell exits
- **WHEN** the user types `exit` in a terminal
- **THEN** the tab shows that the shell ended, and stays until closed

#### Scenario: Restart
- **WHEN** the user quits with a terminal tab open and launches again
- **THEN** the other tabs come back and the terminal tab does not

### Requirement: Terminal settings
The Settings section SHALL have a Terminal page with the shell to run, empty for the platform's default, and the font size of terminals. A change SHALL apply to terminals opened after it.

#### Scenario: Choose a shell
- **WHEN** the user sets the shell to `cmd.exe` and opens a terminal
- **THEN** the new terminal runs `cmd.exe`

#### Scenario: Default shell
- **WHEN** the shell is empty
- **THEN** a new terminal runs PowerShell on Windows and the user's login shell elsewhere

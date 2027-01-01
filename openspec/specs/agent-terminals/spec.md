# agent-terminals Specification

## Purpose

Lets Claude work in terminals that the user sees, so that commands which need the user, such as those that ask for a password, can run.

## Requirements

### Requirement: Terminals that Claude reaches
A chat SHALL reach only the terminals that it opened and the ones that the user shares, and only those of the project or bot that it runs in. Any other terminal SHALL be neither listed nor readable, and a call on it SHALL answer as if it did not exist.

#### Scenario: Private terminal
- **WHEN** the user has a terminal open that is not shared, and Claude lists the terminals
- **THEN** it is not in the list

#### Scenario: Another project
- **WHEN** the user shares a terminal of project `web`, and a chat of project `api` lists the terminals
- **THEN** it is not in the list

#### Scenario: Another chat's terminal
- **WHEN** one chat opened a terminal, and another chat of the same project lists the terminals
- **THEN** it is not in the list until the user shares it

### Requirement: Share a terminal
The menu of a terminal's tab SHALL let the user share the terminal with Claude and stop sharing it. The tab SHALL show which terminals Claude reaches. Sharing SHALL give the chats of that project or bot the output that the terminal already has.

#### Scenario: Share
- **WHEN** the user shares a terminal that shows an error
- **THEN** its tab is marked, and Claude can read the error

#### Scenario: Stop sharing
- **WHEN** the user stops sharing the terminal
- **THEN** the mark goes, and Claude can no longer read it or write to it

#### Scenario: Take back a terminal of Claude
- **WHEN** the user stops sharing a terminal that Claude opened
- **THEN** that chat loses it too, and the terminal goes on for the user

### Requirement: Run a command
Claude SHALL be able to run a command in a terminal that it reaches, or in a new one that opens in the folder of its project or bot, or in another folder of it. The command SHALL show in the terminal as if it were typed. The answer SHALL have the last lines of the terminal and its state: idle, running, waiting for a password, or ended.

#### Scenario: New terminal
- **WHEN** Claude runs `cargo build` without naming a terminal
- **THEN** a terminal tab opens in the project's folder and runs it, and Claude gets its output

#### Scenario: Busy terminal
- **WHEN** Claude runs a command in a terminal where a program still runs
- **THEN** nothing is typed, and Claude is told that the terminal is busy

#### Scenario: Folder outside the project
- **WHEN** Claude asks for a terminal in a folder that is not in its project or bot
- **THEN** no terminal opens, and Claude is told why

### Requirement: Passwords stay with the user
While a program in the terminal asks for a password, Claude SHALL NOT be able to type in that terminal. The app SHALL mark its tab and, unless the user looks at it, notify the user. Claude SHALL be told that it waits for the user, and SHALL never receive what the user types there.

#### Scenario: sudo
- **WHEN** Claude runs `sudo pacman -Syu` and sudo asks for the password
- **THEN** a notification says that a terminal needs the password, clicking it shows the terminal with the focus, and after the user types it the command goes on

#### Scenario: Claude tries to type
- **WHEN** Claude writes to a terminal that asks for a password
- **THEN** nothing is typed, and Claude is told that only the user can answer

#### Scenario: Platform that cannot tell
- **WHEN** the platform does not let the app know that a password is asked, as on Windows
- **THEN** the terminal works as any other, and its state is never "waiting for a password"

### Requirement: Read and follow
Claude SHALL be able to read the last lines of a terminal that it reaches, up to 1000, as plain text, and to wait until its command ends, a password is asked, or the time is over.

#### Scenario: Follow a command
- **WHEN** Claude waits for a command that ends after ten seconds
- **THEN** the call answers right after that, with its last lines and the state idle

### Requirement: Answer programs
Claude SHALL be able to type text and send the keys Enter, Escape, Tab, the arrows, Ctrl+C and Ctrl+D to a program in a terminal that it reaches.

#### Scenario: Confirm
- **WHEN** a program asks "Proceed? [Y/n]" and Claude types `y` and Enter
- **THEN** the program goes on

#### Scenario: Interrupt
- **WHEN** Claude sends Ctrl+C to a server that runs
- **THEN** the server stops, and the terminal is idle

### Requirement: Close a terminal
Claude SHALL be able to close the terminals that its chat opened, and no others. Closing a chat SHALL leave its terminals open.

#### Scenario: Shared terminal
- **WHEN** Claude tries to close a terminal that the user opened and shared
- **THEN** it stays open, and Claude is told why

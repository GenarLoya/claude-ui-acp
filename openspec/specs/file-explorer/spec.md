# file-explorer Specification

## Purpose

Shows the active project's files as a tree in the right panel so the user can find and open files.

## Requirements

### Requirement: Project file tree
The Files section SHALL show the active project's folder as a lazily expanded tree, folders first then files, each sorted by name. Entries matched by the project's `.gitignore` and the `.git` folder SHALL be hidden by default.

#### Scenario: Expand a folder
- **WHEN** the user expands a folder
- **THEN** its direct children are read and shown

#### Scenario: Show ignored files
- **WHEN** the user turns on "show ignored"
- **THEN** ignored entries appear, dimmed

### Requirement: Live updates
The tree SHALL reflect files created, deleted or renamed on disk in expanded folders without a manual refresh, and SHALL offer a manual refresh.

#### Scenario: Agent creates a file
- **WHEN** a session creates a file in an expanded folder
- **THEN** the file appears in the tree within two seconds

### Requirement: Open and reveal
Clicking a file SHALL open it in a file tab. The user SHALL be able to reveal the focused file tab in the tree and to reveal an entry in the OS file manager.

#### Scenario: Open file
- **WHEN** the user clicks a file in the tree
- **THEN** it opens in a file tab, or the existing tab for it is focused

#### Scenario: Reveal active file
- **WHEN** the user runs "Reveal in tree" on a file tab
- **THEN** the tree expands to that file and selects it

### Requirement: Git state in the tree
The tree SHALL mark each file that git reports as changed with the letter and color that the Git panel gives it, and each folder that holds one with a dot. It SHALL follow changes on disk, in the project's or bot's own folder and in the added ones.

#### Scenario: Changed file
- **WHEN** a file below a folder of the tree is changed or created
- **THEN** its row shows the letter of its state, and the folders above it show a dot

#### Scenario: Several changes in a folder
- **WHEN** a folder holds changes of different kinds
- **THEN** its dot has the color of a conflict if there is one, else that of a change if there is one, else that of a new file

#### Scenario: No repository
- **WHEN** a folder is in no git repository
- **THEN** its files and folders show no mark

### Requirement: Added folders in the tree
The other folders of a project or bot SHALL show below its own folder, each with a badge that marks it as added. The menu of an added folder SHALL offer to remove it from the project or bot, without deleting anything on disk. The menu of the project's or bot's own folder SHALL NOT offer it.

#### Scenario: Remove an added folder
- **WHEN** the user chooses "Remove from workspace" in the menu of an added folder
- **THEN** it leaves the tree and the Git panel, new sessions do not reach it, and its files stay on disk

#### Scenario: Own folder
- **WHEN** the user opens the menu of the project's own folder, of a bot's own folder, or of a folder inside an added one
- **THEN** it offers no removal

### Requirement: Drag to the chat
The user SHALL be able to drag a file or folder of the tree and drop it on the chat. It SHALL be added to the message as if it was dropped from the OS file manager.

#### Scenario: Drop a file or folder
- **WHEN** the user drags a folder or a file that is not an image from the tree and drops it on the chat
- **THEN** the input gets a mention of its path, and the tree neither opens nor folds it

#### Scenario: Drop an image
- **WHEN** the user drops an image of the tree on the chat
- **THEN** it is attached to the message

### Requirement: Quick open
The app SHALL offer a fuzzy file finder over the active project's non-ignored files. Each file SHALL show its name and a chip with the name of the folder that holds it.

#### Scenario: Fuzzy find
- **WHEN** the user opens quick open and types "notpy"
- **THEN** files like `src/notes.py` are listed, and pressing Enter opens the selected one

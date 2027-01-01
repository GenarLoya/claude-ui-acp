# whiteboard Specification

## Purpose

Offers drawing boards in the style of Excalidraw inside the app, kept in `.excalidraw` files, where the user and Claude draw together.

## Requirements

### Requirement: Boards in tabs
A `.excalidraw` file SHALL open as a board in a center tab, from anywhere that files open. "New board", in the command palette, SHALL make one in the folder of the project or bot that shows. Board tabs SHALL come back after a restart.

#### Scenario: Open from the tree
- **WHEN** the user clicks `flow.excalidraw` in the file tree
- **THEN** a tab shows its drawing

#### Scenario: New board
- **WHEN** the user runs "New board" in project `app`
- **THEN** an empty board opens in a tab, kept in a new `.excalidraw` file in the folder of `app`

#### Scenario: File that is not a board
- **WHEN** a `.excalidraw` file cannot be read as a drawing
- **THEN** the tab says why and offers to open it as text, and the file does not change

### Requirement: Draw on a board
The user SHALL be able to draw rectangles, diamonds, ellipses, lines, arrows, freehand strokes and text; select, move, resize, rotate, copy and delete them; change their colors and strokes; attach arrows to shapes; undo and redo; and pan and zoom. The board SHALL follow the light or dark theme of the app.

#### Scenario: Move a shape with an arrow
- **WHEN** the user moves a shape that an arrow is attached to
- **THEN** the arrow follows it

#### Scenario: Shortcuts of the app
- **WHEN** the user presses `secondary-shift-p` on a board
- **THEN** the app's command palette opens

### Requirement: Saved at once
A board SHALL save its changes on its own shortly after each one. Its file SHALL open in Excalidraw, and drawings made there SHALL open here. A save that fails SHALL show an error and keep the drawing.

#### Scenario: Close right after drawing
- **WHEN** the user draws a shape and closes the tab at once
- **THEN** the file has the shape

#### Scenario: Changed on disk
- **WHEN** another program changes the file of an open board
- **THEN** the board shows the change and keeps what the user drew since, taking the newer version of each element

### Requirement: Claude draws
Claude SHALL be able to add, change and remove elements of a board in the folders of its project or bot, naming shapes so that arrows attach to them, or to add a diagram written in Mermaid. A board that does not exist SHALL be created. The drawing SHALL show in its tab as it changes, and one undo SHALL take back one call.

#### Scenario: Diagram of the architecture
- **WHEN** Claude draws two boxes and an arrow between them on `docs/flow.excalidraw`
- **THEN** the board opens as a tab without taking the focus, and shows the boxes joined by the arrow

#### Scenario: User is drawing
- **WHEN** Claude draws on a board while the user drags a shape there
- **THEN** both changes stay

#### Scenario: One element is wrong
- **WHEN** an element of a call has an unknown type or an arrow to a shape that does not exist
- **THEN** nothing changes, and Claude is told which element and why

#### Scenario: Mermaid that cannot be read
- **WHEN** the Mermaid text has an error
- **THEN** nothing changes, and Claude is told the reason

#### Scenario: Board outside the project
- **WHEN** Claude draws on a path outside its project or bot
- **THEN** nothing is written, and Claude is told why

### Requirement: Claude sees the board
Claude SHALL be able to get a board of its project or bot as a list of elements and as a picture, with what the user drew on it.

#### Scenario: Sketch of the user
- **WHEN** the user sketches a screen by hand and asks Claude to build it
- **THEN** Claude gets a picture of the board with the sketch

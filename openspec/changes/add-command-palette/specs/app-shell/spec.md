## ADDED Requirements

### Requirement: Command palette
The app SHALL offer a command palette, toggled with `secondary-shift-p`, that lists the actions available where the focus was, each with its readable name and its shortcut, filtered fuzzily as the user types, and runs the chosen one where the focus was.

#### Scenario: Open and close
- **WHEN** the user presses `secondary-shift-p`
- **THEN** the palette opens with the focus in its field
- **AND WHEN** the user presses Escape, presses `secondary-shift-p` again, or moves the focus out of it
- **THEN** the palette closes and the focus goes back to where it was

#### Scenario: Filter
- **WHEN** the user types "left panel"
- **THEN** "workspace: toggle left panel" is the first row and is chosen

#### Scenario: Show the shortcut
- **WHEN** the palette lists an action that has a shortcut where the focus was
- **THEN** its row shows that shortcut on the right

#### Scenario: Run in the right context
- **WHEN** the user chooses a row with ↑/↓ and presses Enter, or clicks it
- **THEN** the palette closes, the focus goes back to the element that had it, and the action runs there

#### Scenario: Recent first
- **WHEN** the user opens the palette with nothing typed after running actions from it
- **THEN** those actions come first, the most recent at the top, and the others follow by name

#### Scenario: One picker at a time
- **WHEN** the user opens the palette while quick open shows, or quick open while the palette shows
- **THEN** the one that showed closes

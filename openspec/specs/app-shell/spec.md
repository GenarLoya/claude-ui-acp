# app-shell Specification

## Purpose

Defines the main window: a bar of icons at the left edge, a left sidebar for bots and projects, a tabbed center area, a floating right panel for Git and files, and a status bar. Layout and open tabs persist across restarts.

## Requirements

### Requirement: Workspace layout
The app SHALL show a single main window with, from left to right: a bar of icons, a left sidebar and a center tab area, with a right panel floating inside the center area. A status bar SHALL span the full width below them.

The icons SHALL be Bots and Projects, with Settings at the bottom. The right panel SHALL float as a card over the right edge of the center area, below its tab bar, and SHALL switch between Git and Files with tabs of its own. A button at the end of the tab bar SHALL show and hide it. Each side panel SHALL show one section at a time.

#### Scenario: First launch
- **WHEN** the user launches the app with no saved state
- **THEN** the window shows the bar of icons, the empty Projects section, an empty center area with a prompt to add a project, the right panel, and the status bar

#### Scenario: Choose a section
- **WHEN** the user clicks an icon whose section is not showing
- **THEN** its side panel shows that section, and opens if it was hidden

#### Scenario: Hide a panel from its icon
- **WHEN** the user clicks the icon of the section that is showing, or the right panel's button in the tab bar
- **THEN** that side panel hides

#### Scenario: Switch the right panel
- **WHEN** the user picks Git or Files at the top of the right panel
- **THEN** the panel shows it, and stays open

#### Scenario: Toggle side panels
- **WHEN** the user toggles the left sidebar
- **THEN** it hides or shows and the center area resizes to fill the space

#### Scenario: Toggle the right panel
- **WHEN** the user toggles the right panel
- **THEN** it hides or shows over the center area, which keeps its width, and the open tab, such as a chat, fits and centers in the space left of the panel

### Requirement: Tabs of each section
The Bots and Projects sections SHALL each have their own tabs, active tab and selected bot or project. Choosing one of these sections SHALL show the center area and the right panel as they were in it.

#### Scenario: Switch between sections
- **WHEN** the user has a bot's chat open, chooses Projects, and then chooses Bots again
- **THEN** Projects shows its own tabs, and Bots shows the bot's chat again

#### Scenario: Section without tabs
- **WHEN** the user chooses a section that has no open tab
- **THEN** the center area shows no tab, and the tabs of the other section stay open in it

#### Scenario: Open from elsewhere
- **WHEN** the user clicks the notification of a chat that belongs to the other section
- **THEN** that section shows with the chat active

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

### Requirement: Appearance
The Appearance page of the settings SHALL let the user choose the mode (System, Light or Dark), a theme for light and one for dark from the themes that the app brings, the font of the interface and of code from the installed fonts, and their sizes. Each choice SHALL apply to the whole window at once and SHALL be kept across restarts. "Default" SHALL leave the interface in the system's font and code in the font that the app brings. A System theme SHALL follow the system when it turns light or dark.

#### Scenario: Choose a light theme
- **WHEN** the user picks Light on the Appearance page
- **THEN** the window turns light at once, and is light after a restart

#### Scenario: Choose a dark theme
- **WHEN** the user picks Tokyo Night as the dark theme while the mode is dark
- **THEN** the window shows Tokyo Night at once, and whenever it is dark later

#### Scenario: Choose the size of code
- **WHEN** the user picks 11 as the size of the code font
- **THEN** code shows at that size at once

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

### Requirement: Persisted app state
The app SHALL save projects, bots, panel visibility, sections and sizes, and the open tabs of each section to a local state store, and SHALL restore them on the next launch.

#### Scenario: Restart restores layout
- **WHEN** the user quits with two file tabs and one chat tab open and relaunches
- **THEN** the same tabs reopen in the same order with the same active tab

#### Scenario: Missing file on restore
- **WHEN** a file that was open in a tab no longer exists at launch
- **THEN** that tab is dropped and the other tabs restore normally

### Requirement: Problem toasts
The app SHALL show the problems of the window, such as a failed save or rename, as error toasts that stay until the user closes them. The same problem again SHALL replace its toast instead of stacking another.

#### Scenario: A problem happens
- **WHEN** renaming a session fails
- **THEN** an error toast with the reason appears, and the status bar does not show it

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

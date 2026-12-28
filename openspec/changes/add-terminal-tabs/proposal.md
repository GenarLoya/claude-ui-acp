## Why

To run a command in a project the user has to leave the app for another terminal, in the right folder. Files already open in center tabs; a terminal should open the same way, inside the app, in the folder of the project or bot that shows.

## What Changes

- A new kind of center tab: an integrated terminal that runs the user's shell in the folder of the active project or bot (or of the active tab's project).
- It opens with a shortcut (`ctrl-\``), from the command palette, and from a button next to the tabs; several can be open at once.
- The terminal takes every key while it has the focus, Tab and Ctrl+Tab included only where the app does not bind them (Ctrl+Tab keeps switching tabs).
- Text can be selected with the mouse and copied, pasted, and scrolled back.
- Closing the tab ends its shell; when the shell ends on its own, the tab says so.
- A new "Terminal" page in Settings: the shell to run (empty = the platform default) and the font size.
- Terminal tabs are not restored after a restart: their shells are gone.

## Capabilities

### New Capabilities

- `terminal`: integrated terminal tabs and their settings.

### Modified Capabilities

- `app-shell`: the center tabs host terminals too, and the Settings section has a Terminal page.

## Impact

- New dependency `alacritty_terminal` (terminal emulation and the PTY, ConPTY on Windows), as Zed uses.
- `crates/domain/src/state.rs`: `Tab::Terminal`, `SettingsPage::Terminal`, `Settings.terminal` (shell, font size); terminal tabs dropped on restore.
- `crates/app/src/ui/terminal_tab.rs` (new): the view, drawing the grid, keys to bytes, selection, scrollback.
- `crates/app/src/adapters/terminal.rs` (new): starting the shell and the PTY behind a small interface the view talks to.
- `crates/app/src/ui/workspace/` (`mod.rs`, `tabs.rs`): `NewTerminal` action and binding, tab button, opening, closing.
- `crates/app/src/ui/settings_view.rs`: the Terminal page.
- Tests in `crates/app/src/ui/workspace/tests.rs`, the terminal view and the domain.

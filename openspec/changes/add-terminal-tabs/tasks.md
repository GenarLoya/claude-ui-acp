# Tasks

## 1. Domain

- [x] 1.1 Add `Tab::Terminal { folder, id }` with its space (the folder's project, or the bot that shows), and make `drop_lost_tabs` drop terminal tabs; verify with a domain test that a saved layout with a terminal tab loads without it.
- [x] 1.2 Add `SettingsPage::Terminal` and `Settings.terminal { shell, font_size }` with serde defaults; verify that an old state file still loads.

## 2. Adapter

- [x] 2.1 Add `alacritty_terminal` to `crates/app/Cargo.toml` and `adapters/terminal.rs`: start the shell (configured or platform default) in a folder with `tty::new` + `EventLoop`, forward wakeup/title/exit events on a channel, and expose `write`, `resize`, `close` and the shared `Term`; verify with a test that runs `echo hi` and finds `hi` in the grid.

## 3. Terminal view

- [x] 3.1 `ui/terminal_tab.rs`: draw the grid as rows of styled runs with theme colors, the cursor and the selection; resize the PTY from the tab's size; verify with a unit test on the runs built from a `Term` fed with colored text.
- [x] 3.2 Keys to bytes in the `Terminal` key context, with `tab`/`shift-tab` bound there so the Root does not move the focus; Ctrl+C copies when there is a selection; paste; verify with unit tests of the key mapping.
- [x] 3.3 Mouse selection (drag, double, triple click), copy, wheel scrollback, back to the bottom on typing; the "shell ended" notice; verify in the workspace test of 4.3.

## 4. Workspace

- [x] 4.1 `NewTerminal` action bound to `ctrl-\``, a button in the tab bar, opening in `active_folder()` or the project/bot that shows, a notice with no folder; the tab's icon and name; closing the tab ends the shell.
- [x] 4.2 The Terminal settings page: shell field and font size, saved at once and used by new terminals.
- [x] 4.3 Tests in `crates/app/src/ui/workspace/tests.rs`: the shortcut opens a terminal tab in the project's folder; typing `echo hi` + Enter shows `hi`; Tab stays in the terminal; closing the tab ends the shell; the terminal does not come back after a restart; the Terminal settings page saves the shell.

## 5. Verification

- [x] 5.1 `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` green (but the two known Windows failures).

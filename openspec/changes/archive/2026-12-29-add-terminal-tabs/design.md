# Design

## Context

Center tabs are `domain::state::Tab` values (`Chat`, `File`, `Diff`) kept per space in `Layout`; the workspace keeps a view per open tab (`files`, `diffs`, chats) in `crates/app/src/ui/workspace/tabs.rs`, and `drop_lost_tabs` drops tabs that cannot come back on launch. Settings pages are `SettingsPage` values rendered by `settings_view.rs`. Neither gpui 0.3 nor gpui-component 1.0 has a terminal element (checked in `~/.cargo/registry`). gpui-base's Root binds `tab`/`shift-tab` to focus moves in its key context.

`alacritty_terminal` 0.26 (the core of Alacritty, also used by Zed) gives the terminal emulation (`Term`, its grid, colors, selection, scrollback) and the PTY: `tty::new` starts a shell with a working directory, on Windows through ConPTY, and `EventLoop` moves bytes between the PTY and `Term` on its own thread.

## Goals / Non-Goals

**Goals:** a usable shell in a tab: colors, cursor, keys, resize, selection with copy, paste, scrollback, a shell and font size setting.

**Non-Goals:** split panes; restoring terminals after a restart; links and file paths that open on click; search in the output; mouse reporting to programs (vim's mouse, etc.); a per-project shell; themes for the 16 ANSI colors beyond deriving them from the app theme.

## Decisions

- **`alacritty_terminal` for the emulation and the PTY.** Writing a VT parser and ConPTY bindings is the bulk of a terminal; this crate is maintained, cross-platform and already proven embedded in a GPUI app. `portable-pty` + `vte` was the alternative; it would still need our own grid, scrollback and selection.
- **An adapter owns the PTY.** `adapters/terminal.rs` starts `tty::new` + `EventLoop` with a listener that forwards alacritty events (wakeup, title, exit, clipboard) over a channel, and exposes `write(bytes)`, `resize(cols, rows)`, `close()` and the shared `Arc<FairMutex<Term>>`. The view only reads the grid under the lock and sends bytes. This keeps the platform code out of the UI, as the git and files adapters do.
- **Drawing.** Each frame, the view locks the term, walks `renderable_content()` once and builds one `StyledText` per row with runs for color, bold, italic and underline (cells with the same style join into one run), using the app's mono font (`assets::MONO_FONT`) at the configured size. Cell width comes from measuring one character of that font; the rows × columns given to the PTY come from the tab's bounds divided by the cell size, sent again only when they change. The cursor and the selection are painted as quads over the rows. Default foreground/background come from the theme; the 16 ANSI colors use a fixed palette tuned for light and dark, and 256/true colors come from the cells.
- **Keys.** The terminal view has its own key context, `Terminal`. It handles `on_key_down` and turns the keystroke into bytes (text as typed; Enter, Backspace, Tab, Escape, arrows, Home/End, PageUp/Down, Delete, F-keys, and Ctrl+letter as control codes, honoring the term's app-cursor mode). To keep the Root's focus moves from taking Tab, the `Terminal` context binds `tab` and `shift-tab` to its own `SendTab`/`SendBackTab` actions: the deepest context wins in GPUI. Workspace shortcuts with Ctrl/Cmd+Shift or Cmd stay with the app; Ctrl+C sends ^C unless there is a selection, in which case it copies. Paste is `ctrl-shift-v` (and `cmd-v` on macOS) and `ctrl-v` when nothing else claims it.
- **Mouse.** Drag selects through alacritty's `Selection` (double click a word, triple click a line); the wheel scrolls the scrollback (`Scroll::Delta`); typing jumps back to the bottom.
- **Tab model.** `Tab::Terminal { folder, id }` where `id` is a number unique in the run. It goes in the space of the folder's project, or the bot's space while a bot shows, like files (`Tab::space`). `drop_lost_tabs` drops every terminal tab, so none comes back after a restart. The workspace keeps `terminals: HashMap<u64, Entity<TerminalTab>>`; closing the tab drops the entity, whose `Drop` closes the PTY and ends the shell.
- **Opening.** `NewTerminal` action bound to `ctrl-\`` in the Workspace context; the folder is `active_folder()` (the project or bot of the active tab), else the project or bot that shows; with none, nothing opens and a notice says to open a project. A `+`-terminal button sits in the tab bar's suffix. Being an action, it lists in the command palette on its own.
- **Settings.** `Settings.terminal: TerminalSettings { shell: Option<String>, font_size: f32 }` with `#[serde(default)]` (font size defaults to the code font size). The shell string is split as a program and its arguments. Changes apply to new terminals only, which keeps running ones simple.

## Risks / Trade-offs

- [ConPTY behavior differs by Windows build] → rely on alacritty's handling, which already covers it; test on the user's Windows 11.
- [Drawing a large grid every frame costs] → one `StyledText` per row with joined runs; redraw only on wakeup events from the PTY thread.
- [Key mapping gaps (Alt combos, IME)] → cover the common keys, insert text from `key_char`; list the rest as limitations.
- [New dependency weight] → `alacritty_terminal` pulls `vte` and a few small crates; accepted for the feature.
- [Tests need a real shell] → unit-test the key mapping and the row runs on a `Term` fed with bytes; one workspace test runs the platform shell with `echo` and is skipped where no shell starts.

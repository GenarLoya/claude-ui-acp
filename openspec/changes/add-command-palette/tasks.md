# Tasks

## 1. Palette view

- [x] 1.1 Add `humanize(name)` in `crates/app/src/ui/command_palette.rs` (`workspace::ToggleLeftPanel` → "workspace: toggle left panel", `input::MoveUp` → "input: move up"); verify with a unit test.
- [x] 1.2 Add the `CommandPalette` view over `gpui_component::command::Command` with `filterable(false)`: fuzzy ranking with `nucleo_matcher` from `on_query`, recent actions first for an empty query, rows with the name and `Kbd::binding_for_action_in` against the kept focus, events `Run(action)` and `Close` from `on_confirm`, `on_cancel` and `on_focus_out`; verify with a unit test of the ranking and order (`cargo test -p claude-ui command_palette`).

## 2. Workspace

- [x] 2.1 Add the `ToggleCommandPalette` action, bind it to `secondary-shift-p` in `bind_keys`, and mount the palette like quick open: keep `window.focused(cx)` and `window.available_actions(cx)` before opening, close quick open when it opens and the palette when quick open opens; verify with the workspace tests in 3.1.
- [x] 2.2 On `Run`, record the action as recent, close the palette, focus the kept handle and `window.dispatch_action`; on `Close`, give the focus back; verify with the workspace tests in 3.1.

## 3. Verification

- [x] 3.1 Add tests in `crates/app/src/ui/workspace/tests.rs`: the shortcut opens the palette and Escape closes it; typing "left panel" puts ToggleLeftPanel first and Enter hides the left panel; its row shows the `secondary-b` shortcut; opening the palette closes quick open and the other way round.
- [x] 3.2 Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test`, all green apart from failures that predate this change, which are reported.

## Workflow follow-up

- Archive the change once it is applied, which moves the requirement into `openspec/specs/app-shell/spec.md`.

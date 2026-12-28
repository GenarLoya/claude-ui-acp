# Proposal

## Why

The app's actions can only be reached through their shortcuts or scattered buttons, and nothing lists which ones exist where the focus is. A command palette, as in Zed, lets the user find and run any of them by name and learn their shortcuts.

## What Changes

- New command palette, opened and closed with `secondary-shift-p`, closed by Escape or when it loses the focus.
- It lists every action available where the focus was when it opened, with a readable name (`workspace::ToggleLeftPanel` → "workspace: toggle left panel") and its shortcut, if any, on the right.
- Typing filters the list fuzzily, best match first; ↑/↓ choose and Enter runs the action on the element that had the focus, so its key context applies.
- With nothing typed, the actions used recently in the session come first.
- The palette and quick open never show together: opening one closes the other.
- Out of scope: a keymap the user can change, actions that take arguments, and keeping the recent actions across restarts.

## Capabilities

### New Capabilities

_None._

### Modified Capabilities

- `app-shell`: adds the "Command palette" requirement.

## Impact

- `crates/app/src/ui/command_palette.rs` (new), built on gpui-component's `command::Command` palette, already a dependency.
- `crates/app/src/ui/workspace/` (`mod.rs`, `tabs.rs`): a `ToggleCommandPalette` action and binding, mounting next to quick open, the recent actions.
- `crates/app/src/ui/workspace/tests.rs`: tests for the palette.
- No new dependencies and no saved state.

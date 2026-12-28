# Design

## Context

Quick open (`ui/quick_open.rs`) is a modal picker the workspace mounts in `quick_open: Option<(Entity<QuickOpen>, Subscription)>` and toggles in `toggle_quick_open` (`workspace/tabs.rs`). Workspace actions come from `actions!(workspace, [...])` and are bound in `bind_keys` under the "Workspace" key context.

What the installed crates already give (checked in `~/.cargo/registry`):
- gpui 0.3 `Window`: `available_actions(cx)` (actions with a listener on the focused element's path, plus global ones), `highest_precedence_binding_for_action_in(action, &focus)`, `focused(cx)`, `dispatch_action(action, cx)` (runs on the element focused when called).
- `Action::name()` returns `"namespace::Name"`.
- gpui-component 1.0 `command::{Command, CommandState, CommandItem}`: a palette with a field, a virtual list, ↑/↓/Enter/Escape, clicks, `on_query`, `on_confirm`, `on_cancel`, and `filterable(false)` for a host that filters on its own. `kbd::Kbd::binding_for_action_in` renders a shortcut.

## Goals / Non-Goals

**Goals:** reuse gpui-component's palette for the field, list and keys; keep quick open as it is.

**Non-Goals:** turning quick open into the same component (see Decisions).

## Decisions

1. **Build on `gpui_component::command::Command`**, not on quick open's pattern. It already does what quick open does by hand, plus scrolling and clicks. Moving quick open onto it too would be a separate refactor with no behavior change, so it stays out.

2. **The palette filters itself, with `nucleo_matcher`.** `Command`'s own filter is a substring match that keeps the original order, so "left panel" would not rank and scattered letters would not match. The palette sets `filterable(false)`, takes the query from `on_query`, ranks with `nucleo_matcher` (already used by quick open) and hands `Command` the rows in that order. `Command` highlights the first row when the query changes, so Enter runs the best match.

3. **Rows are custom content, not `CommandItem::action`.** With `action`, `Command` dispatches from its own field, where the key context is the palette's and not the element that had the focus, and looks shortcuts up from there. Each row instead renders its name and `Kbd::binding_for_action_in(action, &previous_focus)`, and `on_confirm` tells the workspace which action to run.

4. **What to list is read when it opens.** Before moving the focus, the workspace keeps `window.focused(cx)` (or its own handle if nothing has it) and reads `window.available_actions(cx)`, leaving out `ToggleCommandPalette`. The palette gets both.

5. **Running:** the workspace closes the palette, focuses the kept handle and calls `window.dispatch_action`. That call reads the focus right away and runs the action on the next tick, so it reaches that element with its key contexts.

6. **Closing on lost focus:** the palette tracks a focus handle around `Command` and closes on `on_focus_out`, so clicks inside it (field or rows) do not close it.

7. **Recent actions** live in the workspace as action names, most recent first, deduplicated, only in memory. With an empty query they lead, and the rest follow by readable name.

8. **Readable name:** `"workspace::ToggleLeftPanel"` → `"workspace: toggle left panel"`: `::` becomes `: `, `_` becomes a space, and a word starts at each uppercase letter that follows a lowercase letter or digit. A unit test covers names like `input::MoveUp`.

## Risks / Trade-offs

- [gpui-component's internal actions (input editing, lists) show up where they apply] → that is the intended "every action in context"; their names read well enough after humanizing.
- [An action whose shortcut has several keystrokes shows only the first in `Kbd`] → none of the app's bindings have more than one keystroke.
- [`available_actions` reads the last rendered frame] → the palette opens from a key press or a click, after a frame, so it is current.

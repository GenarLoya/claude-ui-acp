## Context

`Chat` (`crates/domain/src/chat.rs`) holds `queued: Vec<Queued>`, filled by `Update::Queued` and emptied by `QueuedAccepted`/`QueuedRefused`. All three come from the adapter's `steer()` (`crates/app/src/adapters/acp/mod.rs:601`), which the adapter loop calls for any `Command::Prompt` that arrives while a turn runs. `claude-agent-acp` (`_session/steering`) pushes the message into Claude Code's input at once and offers no way to withdraw it, so a message can only be managed before the app sends it.

## Goals / Non-Goals

**Goals:**
- Queue messages in the app while a turn runs; edit, delete, reorder them.
- Send the next queued message when a turn ends normally.
- Keep steering as an explicit per-message action.

**Non-Goals:**
- Withdrawing a message already handed to the adapter.
- Keeping the queue across app restarts.
- Merging several queued messages into one prompt.

## Decisions

- **The queue lives in `Chat`.** The waiting messages are session chat state shown by the UI, like `entries`. Add a domain list of waiting messages (`Message` with text and images) with `enqueue`, `remove(index) -> Message`, `move_up/down(index)` and `take_next()`. Unit-testable without the adapter.
- **The existing `Queued*` updates stay for steering in flight.** "Steer now" sends `Command::Prompt` while the adapter has a running turn, which the adapter loop already turns into a steer (it emits `Queued`, then `QueuedAccepted`/`QueuedRefused`). The UI shows these as "Steering…". No adapter change.
- **`Session` decides queue vs. send.** `Session::prompt` checks `chat.state()`: while `Working` or `NeedsYou` it enqueues locally; otherwise it sends. On `Update::TurnEnded(TurnEnd::Done)` it takes the next waiting message and sends it as a prompt. Cancelled, failed and adapter exit leave the queue alone. Alternative considered: draining in the adapter loop; rejected because the UI must edit the queue, and the adapter thread does not own UI state.
- **Edit means "back to the input".** Editing removes the message from the queue and puts its text and images in the input bar; submitting re-queues it at the end (or sends it if idle). No inline editor. Simplest behavior that covers fixing a message.
- **"Send now" when idle.** The same action sends a prompt when no turn runs, so a queue kept after a stop can be resumed.

## Risks / Trade-offs

- [UI state lags the adapter: a turn ends in the adapter just before the app sees `TurnEnded`] → "Steer now" may arrive with no turn running; the adapter's `promptRequired` path already starts a new turn, so the message is not lost.
- [A failed turn followed by auto-send could repeat the failure] → Only a normal end sends the next message.
- [Behavior change: Enter during a turn no longer steers] → "Steer now" is one click on the queued row.

## Why

A message sent during a turn is steered into that turn at once: the adapter pushes it to Claude Code and it cannot be taken back. The "Queued" row only lasts for the request's round trip, so the user cannot fix, drop or reorder a follow-up they typed while the agent works.

## What Changes

- A message submitted while a turn runs waits in a queue owned by the app instead of being steered.
- The user can edit, delete and reorder queued messages.
- When a turn ends normally, the app sends the first queued message as a new prompt; the rest wait for the turns that follow, in order.
- Each queued message has a "Steer now" action that sends it into the running turn (today's steering behavior).
- After a stop or a failed turn the queue is kept and does not send by itself.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `agent-sessions`: steering during a turn becomes an explicit action on a queued message; a managed queue is added.

## Impact

- `crates/domain/src/chat.rs`: queue of messages waiting for the turn to end, with edit, remove and move operations.
- `crates/app/src/session.rs`: queue on submit while working, send the next message when a turn ends, steer on request.
- `crates/app/src/ui/input_bar.rs`: queue rows with edit, delete, move and "Steer now" actions.
- `crates/app/src/adapters/acp/mod.rs`: unchanged; a prompt sent during a running turn is still steered.

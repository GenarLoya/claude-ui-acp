## 1. Domain queue

- [x] 1.1 Add the waiting-message list to `Chat` with enqueue, remove, move up/down and take-next, keeping the steering `Queued*` list as is
- [x] 1.2 Unit tests in `chat.rs` for order, remove, move at the edges and take-next on an empty queue

## 2. Session behavior

- [x] 2.1 `Session::prompt` enqueues while the chat is `Working` or `NeedsYou`, sends otherwise
- [x] 2.2 On `TurnEnded(Done)` send the next waiting message; leave the queue on cancel, failure and adapter exit
- [x] 2.3 Add steer-now (sends the message as a prompt; steers when a turn runs), delete, move and edit (returns the message) on `Session`
- [x] 2.4 Tests: queue during a turn, auto-send after a normal end, no send after stop, steer-now during a turn

## 3. Input bar

- [x] 3.1 Render waiting messages with edit, delete, up/down and "Steer now" ("Send now" when idle); show in-flight steers as "Steering…"
- [x] 3.2 Edit puts the message's text and images back into the input
- [x] 3.3 UI tests in `input_bar.rs` / `workspace/tests.rs` for the queue actions

## 4. Check

- [x] 4.1 `cargo test` and `cargo clippy` pass; `openspec validate manage-message-queue --strict` passes

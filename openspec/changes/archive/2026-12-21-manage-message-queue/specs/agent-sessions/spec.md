## MODIFIED Requirements

### Requirement: Prompting, steering and stop
The user SHALL be able to send prompts, mention files with `@`, queue messages while a turn runs, steer a queued message into the running turn, and stop a running turn.

#### Scenario: Queue during a turn
- **WHEN** the user submits a message while a turn is running
- **THEN** the message is shown as queued, is not sent to the agent, and the input clears

#### Scenario: Steer during a turn
- **WHEN** the user chooses "Steer now" on a queued message while a turn is running
- **THEN** the message leaves the queue and is sent to the agent as soon as the agent accepts it

#### Scenario: Stop
- **WHEN** the user presses stop during a turn
- **THEN** the system sends an ACP cancel and the turn ends with a cancelled state

## ADDED Requirements

### Requirement: Managed message queue
Messages queued during a turn SHALL be kept by the app in order until they are sent. The user SHALL be able to edit, delete and reorder them. When a turn ends normally, the system SHALL send the first queued message as a new prompt.

#### Scenario: Next message after a turn
- **WHEN** a turn ends normally and the queue has messages
- **THEN** the first queued message is sent as a new prompt and the others stay queued in order

#### Scenario: Edit a queued message
- **WHEN** the user chooses edit on a queued message
- **THEN** the message leaves the queue and its text and images return to the input

#### Scenario: Delete a queued message
- **WHEN** the user deletes a queued message
- **THEN** it leaves the queue and is never sent

#### Scenario: Reorder the queue
- **WHEN** the user moves a queued message up or down
- **THEN** the queue order changes and messages are sent in the new order

#### Scenario: Stopped or failed turn
- **WHEN** a turn ends cancelled or failed, or the adapter exits
- **THEN** the queued messages stay queued and none is sent until the user sends one or a later turn ends normally

#### Scenario: Send a queued message while idle
- **WHEN** no turn is running and the user chooses "Send now" on a queued message
- **THEN** the message is sent as a new prompt

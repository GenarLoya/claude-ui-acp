# Spec Delta

## MODIFIED Requirements

### Requirement: Notification settings
The user SHALL be able to turn session notifications on or off per event kind (needs-you, done, failed), those that Claude sends by itself, and mute a single project or bot.

#### Scenario: Muted bot
- **WHEN** a muted bot finishes a turn
- **THEN** no desktop notification is raised but the sidebar indicator still updates

#### Scenario: Notifications from Claude off
- **WHEN** the user turns off the notifications that Claude sends, and Claude sends one
- **THEN** none shows, and those of finished turns still do

#### Scenario: A terminal needs a password
- **WHEN** a terminal that Claude uses asks for a password while needs-you notifications are off
- **THEN** no notification shows, and the tab of the terminal is still marked

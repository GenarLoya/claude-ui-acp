# usage-limits Specification

## Purpose

Shows the user's Claude usage-limit windows (5-hour, weekly and per-model weekly) with reset countdowns in the status bar, using what the ACP adapter reports.

## Requirements

### Requirement: Collect usage windows
The system SHALL read usage-limit windows from the ACP adapter, querying quota status after connecting and applying every quota status update the adapter pushes. Each window SHALL have its usage percent and reset time. The windows SHALL be kept per Claude account, the one the session runs in.

#### Scenario: Initial read
- **WHEN** the first adapter connection finishes initialization
- **THEN** the system requests quota status and stores any windows it returns

#### Scenario: Update pushed
- **WHEN** the adapter pushes a quota status update
- **THEN** the stored windows are replaced and the status bar re-renders

#### Scenario: Limits of another account
- **WHEN** a session of the account Home reports its windows while the default account is Work
- **THEN** the status bar keeps showing the windows of Work, and the accounts list shows those of Home

### Requirement: Switch the default account
The status bar SHALL show the default account. Clicking it SHALL list Claude Code's own account and every added account, each with its windows or "Usage unavailable", the default one checked, and a "Manage Accounts…" item.

#### Scenario: Choose the default account
- **WHEN** the user picks the account Home in the list
- **THEN** Home becomes the default account, the list closes and the status bar shows its windows

#### Scenario: Manage accounts
- **WHEN** the user picks "Manage Accounts…"
- **THEN** the settings open on the Accounts page

### Requirement: Status bar display
The status bar SHALL show each known window of the default account as a label, a small meter, the used percent and the time until reset (for example "5h 34% 2h 59m", "7d 12% 5d 12h"). The meter SHALL change color when a window is at a warning level or exhausted.

#### Scenario: Countdown advances
- **WHEN** a minute passes
- **THEN** each reset countdown updates without a new read

#### Scenario: Window exhausted
- **WHEN** a window is rejected (limit reached)
- **THEN** its meter shows the exhausted color and hovering it shows the exact reset time

#### Scenario: Reset time passes
- **WHEN** a window's reset time passes
- **THEN** the window is shown as unknown until the next read

### Requirement: No data available
When the adapter reports no windows (for example API-key logins or before any read), the status bar SHALL show a neutral "limits unavailable" item instead of meters.

#### Scenario: API key login
- **WHEN** quota status returns no windows
- **THEN** the status bar shows "limits unavailable" with a tooltip explaining that limits come from a claude.ai subscription login

### Requirement: Manual refresh
The status bar SHALL offer a refresh action that requests quota status again, from one open session of each account.

#### Scenario: Refresh
- **WHEN** the user clicks the refresh icon
- **THEN** the system requests quota status and updates the display

# Spec Delta

## MODIFIED Requirements

### Requirement: Open files in editor tabs
The system SHALL open text files in a file tab backed by the code editor, showing line numbers and syntax highlighting based on the file extension. A `.excalidraw` file SHALL open as a board instead, unless the user asks to open it as text.

#### Scenario: Open a Rust file
- **WHEN** the user opens `main.rs`
- **THEN** a file tab shows its content with Rust syntax highlighting

#### Scenario: Unknown file type
- **WHEN** the user opens a file whose language is not recognized
- **THEN** it opens as plain text

#### Scenario: Binary or very large file
- **WHEN** the user opens a binary file or a file larger than the size limit
- **THEN** the tab shows a notice instead of the content and offers to open it in the OS default app

#### Scenario: Board file
- **WHEN** the user opens `flow.excalidraw`
- **THEN** its tab shows the drawing and not its text

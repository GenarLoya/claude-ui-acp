//! A shell in a center tab.

use std::{
    path::Path,
    time::{Duration, Instant},
};

use alacritty_terminal::{
    Term,
    event::EventListener,
    grid::{Dimensions as _, Scroll},
    index::{Column, Line, Point, Side},
    selection::{Selection, SelectionType},
    term::{TermMode, cell::Flags},
    vte::ansi::{Color, CursorShape, NamedColor, Rgb},
};
use domain::{app_tool::Key, terminal::TerminalState};
use futures::StreamExt as _;
use gpui::{
    App, Bounds, ClipboardItem, Context, EventEmitter, FocusHandle, Focusable, Font, Hsla,
    InteractiveElement as _, IntoElement, KeyBinding, KeyDownEvent, Keystroke, MouseButton,
    MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Render, ScrollEvent, SharedString,
    Styled as _, Task, TextAlign, TextRun, Window, actions, canvas, div, fill, font, point, px,
    size,
};
use gpui_component::{ActiveTheme as _, v_flex};

use crate::adapters::terminal::{self, Event, Grid, Pty, Size};

actions!(terminal, [SendTab, SendBackTab, Copy, Paste]);

const KEY_CONTEXT: &str = "Terminal";

pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        // Deeper than the Root's focus moves, so Tab reaches the shell.
        KeyBinding::new("tab", SendTab, context),
        KeyBinding::new("shift-tab", SendBackTab, context),
        KeyBinding::new("ctrl-shift-c", Copy, context),
        KeyBinding::new("ctrl-shift-v", Paste, context),
        KeyBinding::new("ctrl-v", Paste, context),
        KeyBinding::new("cmd-c", Copy, context),
        KeyBinding::new("cmd-v", Paste, context),
    ]);
    // Off macOS the workspace's shortcuts use Ctrl, which shells need.
    if !cfg!(target_os = "macos") {
        cx.bind_keys(
            ["ctrl-b", "ctrl-w", "ctrl-s", "ctrl-p"]
                .map(|key| KeyBinding::new(key, gpui::NoAction, context)),
        );
    }
}

/// A terminal without output for this long, whose shell waits, is idle.
const SETTLED: Duration = Duration::from_millis(500);

/// The same where the platform does not tell whether a program runs.
const SETTLED_BLIND: Duration = Duration::from_secs(2);

/// A program can hide what is typed only after it wrote its question.
const PASSWORD_CHECK: Duration = Duration::from_millis(200);

/// Whether the shell waits for a command. `runs` is `None` where the platform
/// does not tell whether a program runs.
fn is_idle(runs: Option<bool>, quiet: Duration) -> bool {
    match runs {
        Some(runs) => !runs && quiet >= SETTLED,
        None => quiet >= SETTLED_BLIND,
    }
}

/// The tab's label changed, or whether it asks for a password.
pub struct TerminalChanged;

pub struct TerminalTab {
    pty: Result<Pty, SharedString>,
    label: SharedString,
    exited: bool,
    /// When something was last written or typed.
    last_change: Instant,
    asks_for_password: bool,
    password_check: Option<Task<()>>,
    font_size: Pixels,
    /// Where the grid was drawn, and the size of a cell.
    area: Option<(Bounds<Pixels>, gpui::Size<Pixels>)>,
    /// Lines of the wheel not yet scrolled.
    wheel: f32,
    focus: FocusHandle,
    _events: Task<()>,
}

impl EventEmitter<TerminalChanged> for TerminalTab {}

impl Focusable for TerminalTab {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TerminalTab {
    pub fn new(shell: Option<&str>, folder: &Path, font_size: f32, cx: &mut Context<Self>) -> Self {
        let size = Size {
            columns: 80,
            lines: 24,
            cell_width: 8,
            cell_height: 16,
        };
        let label = format!("{} · {}", shell_name(shell), folder_name(folder)).into();
        let (pty, events) = match terminal::start(shell, folder, size) {
            Ok((pty, events)) => (Ok(pty), Some(events)),
            Err(error) => (
                Err(format!("The shell did not start: {error}").into()),
                None,
            ),
        };
        let events = cx.spawn(async move |this, cx| {
            let Some(mut events) = events else { return };
            while let Some(event) = events.next().await {
                let alive = this.update(cx, |this, cx| {
                    if event == Event::Exited && !this.exited {
                        this.exited = true;
                        this.asks_for_password = false;
                        cx.emit(TerminalChanged);
                    }
                    this.last_change = cx.background_executor().now();
                    this.check_password_soon(cx);
                    cx.notify();
                });
                if alive.is_err() {
                    break;
                }
            }
        });
        Self {
            pty,
            label,
            exited: false,
            last_change: cx.background_executor().now(),
            asks_for_password: false,
            password_check: None,
            font_size: px(font_size),
            area: None,
            wheel: 0.,
            focus: cx.focus_handle(),
            _events: events,
        }
    }

    pub fn label(&self) -> SharedString {
        if self.exited {
            format!("{} (ended)", self.label).into()
        } else {
            self.label.clone()
        }
    }

    fn check_password_soon(&mut self, cx: &mut Context<Self>) {
        if self.password_check.is_some() {
            return;
        }
        self.password_check = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PASSWORD_CHECK).await;
            // The terminal was closed if this fails.
            let _ = this.update(cx, |this, cx| {
                this.password_check = None;
                let asks =
                    !this.exited && (this.pty.as_ref()).is_ok_and(|pty| pty.asks_for_password());
                if asks != this.asks_for_password {
                    this.asks_for_password = asks;
                    cx.emit(TerminalChanged);
                    cx.notify();
                }
            });
        }));
    }

    pub fn asks_for_password(&self) -> bool {
        self.asks_for_password
    }

    pub fn state(&self, cx: &App) -> TerminalState {
        let Some(pty) = self.pty.as_ref().ok().filter(|_| !self.exited) else {
            return TerminalState::Ended;
        };
        if pty.asks_for_password() {
            return TerminalState::WaitingForPassword;
        }
        let quiet = cx.background_executor().now() - self.last_change;
        if is_idle(pty.runs_a_program(), quiet) {
            TerminalState::Idle
        } else {
            TerminalState::Running
        }
    }

    /// Whether a program runs that would read what is typed.
    pub fn is_busy(&self) -> bool {
        let pty = self.pty.as_ref().ok();
        pty.is_some_and(|pty| pty.runs_a_program().unwrap_or(true))
    }

    /// The last lines as text, or why there are none.
    pub fn last_lines(&self, count: usize) -> String {
        match &self.pty {
            Ok(pty) => pty.last_lines(count),
            Err(error) => error.to_string(),
        }
    }

    /// Types a command for Claude and runs it.
    pub fn run(&mut self, command: &str, cx: &mut Context<Self>) {
        self.type_text(command.trim_end(), cx);
        self.press(Key::Enter, cx);
    }

    /// Types text for Claude, without what would control the terminal.
    pub fn type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let plain = |c: &char| !c.is_control() || matches!(c, '\n' | '\t');
        self.insert(&text.chars().filter(plain).collect::<String>(), cx);
    }

    pub fn press(&mut self, key: Key, cx: &mut Context<Self>) {
        let keystroke = Keystroke::parse(match key {
            Key::Enter => "enter",
            Key::Escape => "escape",
            Key::Tab => "tab",
            Key::Up => "up",
            Key::Down => "down",
            Key::Left => "left",
            Key::Right => "right",
            Key::CtrlC => "ctrl-c",
            Key::CtrlD => "ctrl-d",
        });
        let app_cursor = (self.pty.as_ref())
            .is_ok_and(|pty| pty.term().lock().mode().contains(TermMode::APP_CURSOR));
        if let Some(bytes) = keystroke.ok().and_then(|it| key_bytes(&it, app_cursor)) {
            self.send(bytes, cx);
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus, cx);
    }

    #[cfg(test)]
    pub(crate) fn screen(&self) -> Vec<String> {
        self.pty
            .as_ref()
            .map(|pty| terminal::tests::screen(pty.term()))
            .unwrap_or_default()
    }

    /// The middle of a cell of the screen in the window.
    #[cfg(test)]
    pub(crate) fn position(&self, line: usize, column: usize) -> gpui::Point<Pixels> {
        let (bounds, cell) = self.area.expect("a drawn terminal");
        bounds.origin
            + gpui::point(
                cell.width * (column as f32 + 0.5),
                cell.height * (line as f32 + 0.5),
            )
    }

    fn send(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        let Ok(pty) = &self.pty else { return };
        if self.exited {
            return;
        }
        // Typing goes back to the newest output.
        let mut term = pty.term().lock();
        term.scroll_display(Scroll::Bottom);
        term.selection = None;
        drop(term);
        pty.write(bytes);
        self.last_change = cx.background_executor().now();
        self.check_password_soon(cx);
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Ok(pty) = &self.pty else { return };
        let keystroke = &event.keystroke;
        let ctrl_c = keystroke.modifiers.control
            && !keystroke.modifiers.shift
            && !keystroke.modifiers.alt
            && keystroke.key == "c";
        if ctrl_c && pty.term().lock().selection.is_some() {
            cx.stop_propagation();
            return self.copy(cx);
        }
        let app_cursor = pty.term().lock().mode().contains(TermMode::APP_CURSOR);
        if let Some(bytes) = key_bytes(keystroke, app_cursor) {
            cx.stop_propagation();
            self.send(bytes, cx);
        }
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        let Ok(pty) = &self.pty else { return };
        let mut term = pty.term().lock();
        if let Some(text) = term.selection_to_string() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
        term.selection = None;
        drop(term);
        cx.notify();
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.insert(&text, cx);
        }
    }

    /// Sends a text as pasted.
    fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        let Ok(pty) = &self.pty else { return };
        if text.is_empty() {
            return;
        }
        let bracketed = pty.term().lock().mode().contains(TermMode::BRACKETED_PASTE);
        let text = text.replace("\r\n", "\r").replace('\n', "\r");
        let text = if bracketed {
            format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', ""))
        } else {
            text
        };
        self.send(text.into_bytes(), cx);
    }

    /// The cell under a position in the window.
    fn cell_at(&self, position: gpui::Point<Pixels>, term: &Grid) -> Option<(Point, Side)> {
        let (bounds, cell) = self.area?;
        let term = term.lock();
        let x = (position.x - bounds.origin.x).max(px(0.));
        let y = (position.y - bounds.origin.y).max(px(0.));
        let column = ((x / cell.width) as usize).min(term.columns().saturating_sub(1));
        let line = ((y / cell.height) as usize).min(term.screen_lines().saturating_sub(1));
        let side = if (x / cell.width).fract() < 0.5 {
            Side::Left
        } else {
            Side::Right
        };
        let offset = term.grid().display_offset() as i32;
        Some((Point::new(Line(line as i32 - offset), Column(column)), side))
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus(window, cx);
        let Ok(pty) = &self.pty else { return };
        let Some((point, side)) = self.cell_at(event.position, pty.term()) else {
            return;
        };
        let kind = match event.click_count {
            1 => SelectionType::Simple,
            2 => SelectionType::Semantic,
            _ => SelectionType::Lines,
        };
        pty.term().lock().selection = Some(Selection::new(kind, point, side));
        cx.notify();
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            return;
        }
        let Ok(pty) = &self.pty else { return };
        let Some((point, side)) = self.cell_at(event.position, pty.term()) else {
            return;
        };
        if let Some(selection) = &mut pty.term().lock().selection {
            selection.update(point, side);
        }
        cx.notify();
    }

    fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (Ok(pty), Some((_, cell))) = (&self.pty, self.area) else {
            return;
        };
        self.wheel += event.delta.pixel_delta(cell.height).y / cell.height;
        let lines = self.wheel.trunc();
        if lines != 0. {
            self.wheel -= lines;
            pty.term()
                .lock()
                .scroll_display(Scroll::Delta(lines as i32));
            cx.notify();
        }
    }

    /// Gives the shell the size of the tab.
    fn fit(&mut self, bounds: Bounds<Pixels>, cell: gpui::Size<Pixels>) {
        let Ok(pty) = &mut self.pty else { return };
        let size = Size {
            columns: (bounds.size.width / cell.width).floor().max(2.) as u16,
            lines: (bounds.size.height / cell.height).floor().max(1.) as u16,
            cell_width: f32::from(cell.width).round() as u16,
            cell_height: f32::from(cell.height).round() as u16,
        };
        let term = pty.term().lock();
        let changed = term.columns() != usize::from(size.columns)
            || term.screen_lines() != usize::from(size.lines);
        drop(term);
        if changed {
            pty.resize(size);
        }
        self.area = Some((bounds, cell));
    }
}

/// The program of the shell without its folder, or the platform's shell.
fn shell_name(shell: Option<&str>) -> String {
    let program = match shell.and_then(|shell| shell.split_whitespace().next()) {
        Some(program) => program.to_owned(),
        None if cfg!(windows) => "powershell".to_owned(),
        None => std::env::var("SHELL").unwrap_or_else(|_| "sh".to_owned()),
    };
    Path::new(&program)
        .file_stem()
        .map_or(program.clone(), |stem| stem.to_string_lossy().into_owned())
}

fn folder_name(folder: &Path) -> String {
    folder
        .file_name()
        .unwrap_or(folder.as_os_str())
        .to_string_lossy()
        .into_owned()
}

/// What the shell gets for a keystroke; `None` leaves it to the app.
pub fn key_bytes(keystroke: &Keystroke, app_cursor: bool) -> Option<Vec<u8>> {
    let modifiers = &keystroke.modifiers;
    if modifiers.platform {
        return None;
    }
    // xterm's code for modified keys: 1 + shift + 2 alt + 4 ctrl.
    let code = 1
        + u8::from(modifiers.shift)
        + 2 * u8::from(modifiers.alt)
        + 4 * u8::from(modifiers.control);
    let cursor = |letter: char| {
        Some(match (code, app_cursor) {
            (1, true) => format!("\x1bO{letter}"),
            (1, false) => format!("\x1b[{letter}"),
            _ => format!("\x1b[1;{code}{letter}"),
        })
    };
    let tilde = |number: u8| {
        Some(match code {
            1 => format!("\x1b[{number}~"),
            _ => format!("\x1b[{number};{code}~"),
        })
    };
    let text = match keystroke.key.as_str() {
        "enter" => Some("\r".to_owned()),
        "backspace" if modifiers.control => Some("\x08".to_owned()),
        "backspace" => Some("\x7f".to_owned()),
        "tab" if modifiers.shift => Some("\x1b[Z".to_owned()),
        "tab" => Some("\t".to_owned()),
        "escape" => Some("\x1b".to_owned()),
        "up" => cursor('A'),
        "down" => cursor('B'),
        "right" => cursor('C'),
        "left" => cursor('D'),
        "home" => cursor('H'),
        "end" => cursor('F'),
        "insert" => tilde(2),
        "delete" => tilde(3),
        "pageup" => tilde(5),
        "pagedown" => tilde(6),
        "f1" => cursor('P').map(|it| it.replace('[', "O")),
        "f2" => cursor('Q').map(|it| it.replace('[', "O")),
        "f3" => cursor('R').map(|it| it.replace('[', "O")),
        "f4" => cursor('S').map(|it| it.replace('[', "O")),
        "f5" => tilde(15),
        "f6" => tilde(17),
        "f7" => tilde(18),
        "f8" => tilde(19),
        "f9" => tilde(20),
        "f10" => tilde(21),
        "f11" => tilde(23),
        "f12" => tilde(24),
        _ => None,
    };
    if let Some(text) = text {
        return Some(text.into_bytes());
    }
    let mut bytes = if modifiers.control {
        let key = keystroke.key.as_str();
        let control = match key {
            "space" | "@" | "2" => 0,
            "[" => 0x1b,
            "\\" => 0x1c,
            "]" => 0x1d,
            "6" | "^" => 0x1e,
            "-" | "_" => 0x1f,
            _ => {
                let mut chars = key.chars();
                match (chars.next(), chars.next()) {
                    (Some(letter), None) if letter.is_ascii_alphabetic() => {
                        letter.to_ascii_lowercase() as u8 & 0x1f
                    }
                    _ => return None,
                }
            }
        };
        vec![control]
    } else {
        let text = match keystroke.key.as_str() {
            "space" => " ",
            _ => keystroke.key_char.as_deref()?,
        };
        text.as_bytes().to_vec()
    };
    if modifiers.alt {
        bytes.insert(0, 0x1b);
    }
    Some(bytes)
}

/// The 16 ANSI colors, readable on light and dark backgrounds.
const ANSI: [u32; 16] = [
    0x1e1e1e, 0xcd3131, 0x0dbc79, 0xc4a000, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xc8c8c8, 0x767676,
    0xf14c4c, 0x23d18b, 0xd7ba7d, 0x3b8eea, 0xd670d6, 0x29b8db, 0xf2f2f2,
];

fn rgb(color: Rgb) -> Hsla {
    gpui::rgb(u32::from(color.r) << 16 | u32::from(color.g) << 8 | u32::from(color.b)).into()
}

/// The 256 colors of xterm past the 16 ANSI ones.
fn indexed(index: u8) -> Hsla {
    let channel = |value: u8| if value == 0 { 0 } else { 55 + value * 40 };
    match index {
        0..16 => gpui::rgb(ANSI[usize::from(index)]).into(),
        16..232 => {
            let index = index - 16;
            rgb(Rgb {
                r: channel(index / 36),
                g: channel(index / 6 % 6),
                b: channel(index % 6),
            })
        }
        _ => {
            let gray = 8 + (index - 232) * 10;
            rgb(Rgb {
                r: gray,
                g: gray,
                b: gray,
            })
        }
    }
}

#[derive(Clone, Copy)]
struct Palette {
    foreground: Hsla,
    background: Hsla,
}

impl Palette {
    fn color(&self, color: Color) -> Hsla {
        match color {
            Color::Spec(color) => rgb(color),
            Color::Indexed(index) => indexed(index),
            Color::Named(name) => match name {
                NamedColor::Foreground | NamedColor::BrightForeground | NamedColor::Cursor => {
                    self.foreground
                }
                NamedColor::DimForeground => self.foreground.opacity(0.7),
                NamedColor::Background => self.background,
                name if (name as usize) < 16 => indexed(name as u8),
                // The dim colors follow the bright ones in `NamedColor`.
                name => {
                    let index = name as usize - NamedColor::DimBlack as usize;
                    indexed(index as u8).opacity(0.7)
                }
            },
        }
    }
}

/// A piece of a row with one style, which starts at `column`.
struct Run {
    column: usize,
    text: String,
    color: Hsla,
    background: Option<Hsla>,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
}

impl Run {
    fn same_style(&self, other: &Run) -> bool {
        (
            self.color,
            self.background,
            self.bold,
            self.italic,
            self.underline,
            self.strike,
        ) == (
            other.color,
            other.background,
            other.bold,
            other.italic,
            other.underline,
            other.strike,
        )
    }
}

/// What a frame draws: the runs of each row, the cursor and the cell size.
struct Frame {
    rows: Vec<Vec<Run>>,
    cursor: Option<(usize, usize, CursorShape)>,
}

fn frame<T: EventListener>(term: &Term<T>, palette: &Palette, selection: Hsla) -> Frame {
    let content = term.renderable_content();
    let offset = content.display_offset as i32;
    let mut rows: Vec<Vec<Run>> = (0..term.screen_lines()).map(|_| Vec::new()).collect();
    for indexed in content.display_iter {
        let cell = indexed.cell;
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            continue;
        }
        let Some(row) = usize::try_from(indexed.point.line.0 + offset)
            .ok()
            .and_then(|row| rows.get_mut(row))
        else {
            continue;
        };
        let (mut color, mut background) = (palette.color(cell.fg), palette.color(cell.bg));
        if cell.flags.contains(Flags::INVERSE) {
            (color, background) = (background, color);
        }
        if cell.flags.contains(Flags::DIM) {
            color = color.opacity(0.7);
        }
        if cell.flags.contains(Flags::HIDDEN) {
            color = background;
        }
        let selected = content
            .selection
            .is_some_and(|range| range.contains(indexed.point));
        let background = if selected {
            Some(selection)
        } else {
            (background != palette.background).then_some(background)
        };
        let run = Run {
            column: indexed.point.column.0,
            text: cell.c.to_string(),
            color,
            background,
            bold: cell.flags.contains(Flags::BOLD),
            italic: cell.flags.contains(Flags::ITALIC),
            underline: cell.flags.intersects(Flags::ALL_UNDERLINES),
            strike: cell.flags.contains(Flags::STRIKEOUT),
        };
        match row.last_mut() {
            Some(last) if last.same_style(&run) && !cell.flags.contains(Flags::WIDE_CHAR) => {
                last.text.push(cell.c);
            }
            _ => row.push(run),
        }
    }
    let cursor = &content.cursor;
    let shown = content.mode.contains(TermMode::SHOW_CURSOR) && cursor.shape != CursorShape::Hidden;
    let cursor = usize::try_from(cursor.point.line.0 + offset)
        .ok()
        .filter(|_| shown)
        .map(|row| (row, cursor.point.column.0, cursor.shape));
    Frame { rows, cursor }
}

impl Render for TerminalTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let palette = Palette {
            foreground: theme.foreground,
            background: theme.background,
        };
        let (selection, background) = (theme.selection, theme.background);
        let font = font(theme.mono_font_family.clone());
        let font_size = self.font_size;
        let text_system = window.text_system();
        let font_id = text_system.resolve_font(&font);
        let cell = size(
            text_system
                .advance(font_id, font_size, 'm')
                .map_or(font_size * 0.6, |advance| advance.width),
            (font_size * 1.3).round(),
        );
        let focused = self.focus.is_focused(window);
        let grid = match &self.pty {
            Ok(pty) => pty.term().clone(),
            Err(error) => {
                return v_flex()
                    .size_full()
                    .items_center()
                    .justify_center()
                    .text_color(theme.danger)
                    .child(error.clone())
                    .into_any_element();
            }
        };
        let this = cx.entity().downgrade();
        let ended = self.exited.then(|| {
            div()
                .debug_selector(|| "terminal-ended".into())
                .px_3()
                .py_1()
                .text_sm()
                .text_color(theme.muted_foreground)
                .border_t_1()
                .border_color(theme.border)
                .child("The shell ended. Close the tab or open a new terminal.")
        });
        v_flex()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .debug_selector(|| "terminal".into())
            .size_full()
            .bg(background)
            .on_action(cx.listener(|this, _: &SendTab, _, cx| this.send(b"\t".to_vec(), cx)))
            .on_action(
                cx.listener(|this, _: &SendBackTab, _, cx| this.send(b"\x1b[Z".to_vec(), cx)),
            )
            .on_action(cx.listener(|this, _: &Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &Paste, _, cx| this.paste(cx)))
            .on_key_down(cx.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_scroll(cx.listener(Self::scroll))
            .child(
                div().flex_1().min_h_0().px_2().pt_1().child(
                    canvas(
                        move |bounds, _, cx| {
                            this.update(cx, |this, _| this.fit(bounds, cell)).ok();
                            frame(&grid.lock(), &palette, selection)
                        },
                        move |bounds, frame, window, cx| {
                            paint(
                                bounds, frame, cell, &font, font_size, focused, &palette, window,
                                cx,
                            );
                        },
                    )
                    .size_full(),
                ),
            )
            .children(ended)
            .into_any_element()
    }
}

#[allow(clippy::too_many_arguments)]
fn paint(
    bounds: Bounds<Pixels>,
    frame: Frame,
    cell: gpui::Size<Pixels>,
    font: &Font,
    font_size: Pixels,
    focused: bool,
    palette: &Palette,
    window: &mut Window,
    cx: &mut App,
) {
    let origin = |row: usize, column: usize| {
        bounds.origin + point(cell.width * column as f32, cell.height * row as f32)
    };
    for (row, runs) in frame.rows.iter().enumerate() {
        for run in runs {
            if let Some(background) = run.background {
                let width = cell.width * run.text.chars().count() as f32;
                window.paint_quad(fill(
                    Bounds::new(origin(row, run.column), size(width, cell.height)),
                    background,
                ));
            }
        }
    }
    if let Some((row, column, shape)) = frame.cursor {
        let at = origin(row, column);
        let cursor = match shape {
            CursorShape::Beam => Bounds::new(at, size(px(2.), cell.height)),
            CursorShape::Underline => Bounds::new(
                at + point(px(0.), cell.height - px(2.)),
                size(cell.width, px(2.)),
            ),
            _ => Bounds::new(at, cell),
        };
        if focused || shape != CursorShape::Block {
            window.paint_quad(fill(cursor, palette.foreground.opacity(0.6)));
        } else {
            window.paint_quad(gpui::outline(
                cursor,
                palette.foreground,
                gpui::BorderStyle::Solid,
            ));
        }
    }
    for (row, runs) in frame.rows.into_iter().enumerate() {
        for run in runs {
            if run.text.trim().is_empty() {
                continue;
            }
            let mut font = font.clone();
            if run.bold {
                font = font.bold();
            }
            if run.italic {
                font = font.italic();
            }
            let style = TextRun {
                len: run.text.len(),
                font,
                color: run.color,
                background_color: None,
                underline: run.underline.then(|| gpui::UnderlineStyle {
                    thickness: px(1.),
                    color: Some(run.color),
                    wavy: false,
                }),
                strikethrough: run.strike.then(|| gpui::StrikethroughStyle {
                    thickness: px(1.),
                    color: Some(run.color),
                }),
            };
            let line = window
                .text_system()
                .shape_line(run.text.into(), font_size, &[style], None);
            line.paint(
                origin(row, run.column),
                cell.height,
                TextAlign::Left,
                None,
                window,
                cx,
            )
            .ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(key: &'static str, app_cursor: bool) -> Option<String> {
        let keystroke = Keystroke::parse(key).unwrap();
        let keystroke = &keystroke;
        key_bytes(keystroke, app_cursor).map(|bytes| String::from_utf8(bytes).unwrap())
    }

    #[test]
    fn a_quiet_shell_is_idle() {
        let short = Duration::from_millis(600);
        assert!(is_idle(Some(false), short));
        assert!(!is_idle(Some(false), Duration::from_millis(100)));
        assert!(!is_idle(Some(true), Duration::from_mins(1)));
        // Without knowing what runs, it takes longer to be sure.
        assert!(!is_idle(None, short));
        assert!(is_idle(None, Duration::from_secs(2)));
    }

    #[test]
    fn turns_keys_into_what_a_shell_reads() {
        assert_eq!(bytes("enter", false).unwrap(), "\r");
        assert_eq!(bytes("tab", false).unwrap(), "\t");
        assert_eq!(bytes("shift-tab", false).unwrap(), "\x1b[Z");
        assert_eq!(bytes("backspace", false).unwrap(), "\x7f");
        assert_eq!(bytes("ctrl-c", false).unwrap(), "\x03");
        assert_eq!(bytes("ctrl-w", false).unwrap(), "\x17");
        assert_eq!(bytes("ctrl-[", false).unwrap(), "\x1b");
        assert_eq!(bytes("up", false).unwrap(), "\x1b[A");
        assert_eq!(bytes("up", true).unwrap(), "\x1bOA");
        assert_eq!(bytes("ctrl-left", true).unwrap(), "\x1b[1;5D");
        assert_eq!(bytes("delete", false).unwrap(), "\x1b[3~");
        assert_eq!(bytes("shift-pageup", false).unwrap(), "\x1b[5;2~");
        assert_eq!(bytes("f1", false).unwrap(), "\x1bOP");
        assert_eq!(bytes("f5", false).unwrap(), "\x1b[15~");
        assert_eq!(bytes("space", false).unwrap(), " ");
        assert_eq!(bytes("cmd-v", false), None);
    }

    #[test]
    fn types_text_as_it_comes_and_alt_with_an_escape_first() {
        let typed = |keystroke: Keystroke| {
            key_bytes(&keystroke, false).map(|bytes| String::from_utf8(bytes).unwrap())
        };
        let mut a = Keystroke::parse("a").unwrap();
        a.key_char = Some("A".into());
        assert_eq!(typed(a).unwrap(), "A");
        let mut alt = Keystroke::parse("alt-b").unwrap();
        alt.key_char = Some("b".into());
        assert_eq!(typed(alt).unwrap(), "\x1bb");
    }

    #[test]
    fn names_the_tab_after_the_shell_and_folder() {
        assert_eq!(shell_name(Some("/usr/bin/fish -l")), "fish");
        assert_eq!(shell_name(Some("pwsh.exe -NoLogo")), "pwsh");
        assert_eq!(folder_name(Path::new("/work/app")), "app");
    }

    #[test]
    fn draws_rows_as_runs_of_one_style() {
        use alacritty_terminal::{
            event::VoidListener,
            term::{Config, test::TermSize},
            vte::ansi::Processor,
        };
        let mut term = Term::new(Config::default(), &TermSize::new(12, 2), VoidListener);
        Processor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new()
            .advance(&mut term, b"\x1b[1;31mred\x1b[0m ok");
        let palette = Palette {
            foreground: gpui::black(),
            background: gpui::white(),
        };
        let frame = frame(&term, &palette, gpui::blue());
        let first: Vec<_> = frame.rows[0]
            .iter()
            .map(|run| {
                (
                    run.column,
                    run.text.trim_end(),
                    run.color == indexed(1),
                    run.bold,
                )
            })
            .collect();
        assert_eq!(first, [(0, "red", true, true), (3, " ok", false, false)]);
        assert_eq!(
            frame.cursor.map(|(row, column, _)| (row, column)),
            Some((0, 6))
        );
    }
}

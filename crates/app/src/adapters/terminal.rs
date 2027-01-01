//! Runs a shell in a pseudo terminal, which `alacritty_terminal` emulates.

use std::{
    borrow::Cow,
    collections::HashMap,
    io,
    path::Path,
    sync::{Arc, OnceLock},
};

use alacritty_terminal::{
    Term,
    event::{Event as AlacrittyEvent, EventListener, OnResize as _, WindowSize},
    event_loop::{EventLoop, EventLoopSender, Msg, Notifier},
    grid::Dimensions as _,
    index::{Column, Point},
    sync::FairMutex,
    term::{Config, test::TermSize},
    tty,
};
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

/// What the shell did that the view shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// New output, or anything else that changes the grid.
    Changed,
    Title(String),
    /// The shell ended.
    Exited,
}

/// Hands the events of the emulation to the view.
#[derive(Clone)]
pub struct Listener {
    events: UnboundedSender<Event>,
    /// Answers to the shell's requests, like the cursor position that ConPTY
    /// asks for on start; set once the loop runs.
    pty: Arc<OnceLock<EventLoopSender>>,
}

impl EventListener for Listener {
    fn send_event(&self, event: AlacrittyEvent) {
        let event = match event {
            AlacrittyEvent::Wakeup => Event::Changed,
            AlacrittyEvent::Title(title) => Event::Title(title),
            AlacrittyEvent::ChildExit(_) | AlacrittyEvent::Exit => Event::Exited,
            AlacrittyEvent::PtyWrite(text) => {
                if let Some(pty) = self.pty.get() {
                    let _ = pty.send(Msg::Input(text.into_bytes().into()));
                }
                return;
            }
            _ => return,
        };
        // A closed receiver means that the terminal is being dropped.
        let _ = self.events.unbounded_send(event);
    }
}

pub type Grid = Arc<FairMutex<Term<Listener>>>;

/// A running shell; dropping it ends the shell.
pub struct Pty {
    term: Grid,
    notifier: Notifier,
    /// The same terminal as the shell's.
    #[cfg(unix)]
    file: std::fs::File,
    #[cfg(target_os = "linux")]
    shell: u32,
}

/// The size of the grid, and of a cell in pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub columns: u16,
    pub lines: u16,
    pub cell_width: u16,
    pub cell_height: u16,
}

impl Size {
    fn window(self) -> WindowSize {
        WindowSize {
            num_lines: self.lines.max(1),
            num_cols: self.columns.max(2),
            cell_width: self.cell_width.max(1),
            cell_height: self.cell_height.max(1),
        }
    }

    fn grid(self) -> TermSize {
        let window = self.window();
        TermSize::new(window.num_cols.into(), window.num_lines.into())
    }
}

/// Starts `shell` (a program and its arguments; `None` is the platform's) in
/// `folder`.
pub fn start(
    shell: Option<&str>,
    folder: &Path,
    size: Size,
) -> io::Result<(Pty, UnboundedReceiver<Event>)> {
    let shell = shell.and_then(|shell| {
        let mut words = shell.split_whitespace().map(str::to_owned);
        let program = words.next()?;
        Some(tty::Shell::new(program, words.collect()))
    });
    let options = tty::Options {
        shell,
        working_directory: Some(folder.to_owned()),
        drain_on_exit: true,
        env: HashMap::from([
            ("TERM".to_owned(), "xterm-256color".to_owned()),
            ("COLORTERM".to_owned(), "truecolor".to_owned()),
        ]),
        #[cfg(windows)]
        escape_args: true,
    };
    let (events, receiver) = unbounded();
    let listener = Listener {
        events,
        pty: Arc::default(),
    };
    let term = Arc::new(FairMutex::new(Term::new(
        Config::default(),
        &size.grid(),
        listener.clone(),
    )));
    let pty = tty::new(&options, size.window(), 0)?;
    #[cfg(unix)]
    let file = pty.file().try_clone()?;
    #[cfg(target_os = "linux")]
    let shell = pty.child().id();
    let event_loop = EventLoop::new(term.clone(), listener.clone(), pty, true, false)?;
    let sender = event_loop.channel();
    let _ = listener.pty.set(event_loop.channel());
    event_loop.spawn();
    Ok((
        Pty {
            term,
            notifier: Notifier(sender),
            #[cfg(unix)]
            file,
            #[cfg(target_os = "linux")]
            shell,
        },
        receiver,
    ))
}

impl Pty {
    pub fn term(&self) -> &Grid {
        &self.term
    }

    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let _ = self.notifier.0.send(Msg::Input(bytes.into()));
    }

    /// Whether a program asks for a text that it does not show. Shells and
    /// full-screen programs also hide what is typed, but read each key.
    pub fn asks_for_password(&self) -> bool {
        #[cfg(unix)]
        {
            use rustix::termios::{LocalModes, tcgetattr};
            tcgetattr(&self.file).is_ok_and(|terminal| {
                let modes = terminal.local_modes;
                modes.contains(LocalModes::ICANON) && !modes.contains(LocalModes::ECHO)
            })
        }
        #[cfg(not(unix))]
        false
    }

    /// Whether a program of the shell runs in the foreground. `None` where the
    /// platform does not tell.
    pub fn runs_a_program(&self) -> Option<bool> {
        #[cfg(target_os = "linux")]
        {
            let group = rustix::termios::tcgetpgrp(&self.file).ok()?;
            Some(group.as_raw_nonzero().get().unsigned_abs() != self.shell)
        }
        #[cfg(not(target_os = "linux"))]
        None
    }

    /// The last lines with text, also those scrolled away.
    pub fn last_lines(&self, count: usize) -> String {
        let term = self.term.lock();
        let start = Point::new(term.topmost_line(), Column(0));
        let end = Point::new(term.bottommost_line(), term.last_column());
        let text = term.bounds_to_string(start, end);
        let lines: Vec<_> = text.trim_end().lines().map(str::trim_end).collect();
        lines[lines.len().saturating_sub(count)..].join("\n")
    }

    pub fn resize(&mut self, size: Size) {
        self.term.lock().resize(size.grid());
        self.notifier.on_resize(size.window());
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        let _ = self.notifier.0.send(Msg::Shutdown);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::time::{Duration, Instant};

    use alacritty_terminal::index::Line;

    use super::*;

    /// The lines that show, without trailing blanks.
    pub(crate) fn screen(term: &Grid) -> Vec<String> {
        let term = term.lock();
        let grid = term.grid();
        (0..grid.screen_lines())
            .map(|line| {
                let row = &grid[Line(line as i32)];
                let text: String = (0..grid.columns()).map(|c| row[Column(c)].c).collect();
                text.trim_end().to_owned()
            })
            .collect()
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn knows_what_the_shell_does() {
        let size = Size {
            columns: 80,
            lines: 5,
            cell_width: 8,
            cell_height: 16,
        };
        let folder = tempfile::tempdir().unwrap();
        let (pty, _events) = start(Some("/bin/bash --norc"), folder.path(), size).unwrap();
        let wait = |what: &str, done: &dyn Fn() -> bool| {
            let start = Instant::now();
            while !done() {
                let screen = pty.last_lines(20);
                assert!(
                    start.elapsed() < Duration::from_secs(20),
                    "{what}: {screen}"
                );
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        wait("the prompt", &|| pty.last_lines(1).ends_with(['$', '#']));
        assert_eq!(pty.runs_a_program(), Some(false));
        assert!(!pty.asks_for_password(), "the shell reads keys");

        pty.write(&b"sleep 30\r"[..]);
        wait("sleep", &|| pty.runs_a_program() == Some(true));
        assert!(!pty.asks_for_password());
        pty.write(&b"\x03"[..]);
        wait("the end", &|| pty.runs_a_program() == Some(false));

        // `stty` as sudo does it.
        pty.write(&b"sh -c 'stty -echo; read secret; stty echo; echo got it'\r"[..]);
        wait("the question", &|| pty.asks_for_password());
        pty.write(&b"hunter2\r"[..]);
        wait("the answer", &|| pty.last_lines(5).contains("\ngot it"));
        assert!(!pty.last_lines(100).contains("hunter2"));

        pty.write(&b"seq 1 50\r"[..]);
        wait("all lines", &|| pty.last_lines(100).contains("\n50\n"));
        assert!(pty.last_lines(100).contains("\n1\n2\n"), "scrolled away");
        assert_eq!(pty.last_lines(3).lines().count(), 3);
    }

    #[test]
    fn runs_a_command_in_the_folder() {
        let folder = tempfile::tempdir().unwrap();
        let size = Size {
            columns: 80,
            lines: 24,
            cell_width: 8,
            cell_height: 16,
        };
        let (pty, _events) = start(None, folder.path(), size).unwrap();
        pty.write(&b"echo hi\r"[..]);
        let start = Instant::now();
        while !screen(pty.term()).iter().any(|line| line == "hi") {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "{:#?}",
                screen(pty.term())
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

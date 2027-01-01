//! A drawing board in a center tab, which keeps its file up to date on its own.

use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use board::{
    core::{
        binding::refresh_derived,
        file::{self, Drawing},
        types,
    },
    ui::editor::{BoardEvent, Editor},
};
use futures::StreamExt as _;
use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, PathPromptOptions, Render, SharedString, Styled as _, Subscription, Task,
    Window, div,
};
use gpui_component::{ActiveTheme as _, Sizable as _, Theme, button::Button, v_flex};

use crate::{
    adapters::{
        files::{Attachment, attachment, replace_file},
        watch::watch,
    },
    sketch::Sketch,
};

/// The extension of the files that open as boards.
pub const EXTENSION: &str = "excalidraw";

/// How long a change waits for others before it is saved.
const SAVE_DELAY: Duration = Duration::from_millis(500);

pub enum BoardTabEvent {
    /// The drawing was read, and can take the focus.
    Ready,
    /// The user wants to see the file in the text editor.
    OpenAsText,
    /// [`BoardTab::is_unsaved`] may have another value.
    SaveChanged,
}

enum View {
    /// Nothing to draw on, and why. The file is never written.
    Notice(SharedString),
    Board(Board),
}

struct Board {
    editor: Entity<Editor>,
    /// The drawing that the board and the file had in common last.
    base: Drawing,
    /// The text of the file then. `None` when there was no file.
    disk: Option<String>,
    _subscription: Subscription,
}

pub struct BoardTab {
    path: PathBuf,
    view: View,
    /// Why the last save failed, or something else did.
    error: Option<SharedString>,
    unsaved: bool,
    saving: Option<Task<()>>,
    _watch: Task<()>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<BoardTabEvent> for BoardTab {}

/// Whether the file of `path` opens as a board.
pub fn is_board(path: &Path) -> bool {
    (path.extension()).is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION))
}

impl BoardTab {
    /// With `create`, a missing file is an empty board, and the first change makes it.
    pub fn new(path: PathBuf, create: bool, cx: &mut Context<Self>) -> Self {
        let watched = path.clone();
        let watch = cx.spawn(async move |this, cx| {
            // The folder, because many programs replace a file to save it.
            let folder = watched.parent().unwrap_or(&watched).to_owned();
            let started = cx
                .background_spawn(async move { watch(&folder, false) })
                .await;
            let (_watch, mut changes) = match started {
                Ok(started) => started,
                Err(error) => {
                    eprintln!("cannot watch {}: {error}", watched.display());
                    return;
                }
            };
            // Again, for a change between the first reading and the watch.
            if this.update(cx, |this, cx| this.read(cx)).is_err() {
                return;
            }
            while let Some(paths) = changes.next().await {
                if paths.contains(&watched) && this.update(cx, |this, cx| this.read(cx)).is_err() {
                    return;
                }
            }
        });
        let subscriptions = [
            cx.observe_global::<Theme>(|this, cx| this.apply_theme(cx)),
            // Whatever closes the tab or the app, the last changes are kept.
            cx.on_release(|this, cx| {
                this.write(cx);
            }),
            cx.on_app_quit(|this, cx| {
                this.write(cx);
                async {}
            }),
        ];
        let mut this = Self {
            path,
            view: View::Notice(SharedString::default()),
            error: None,
            unsaved: false,
            saving: None,
            _watch: watch,
            _subscriptions: subscriptions,
        };
        match this.read_file() {
            Ok(None) if create => this.show(Drawing::default(), None, cx),
            read => this.take(read, cx),
        }
        this
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the file lacks changes that could not be saved.
    pub fn is_unsaved(&self) -> bool {
        self.unsaved
    }

    /// Why there is no board, if so.
    pub fn problem(&self) -> Option<SharedString> {
        match &self.view {
            View::Notice(notice) => Some(notice.clone()),
            View::Board(_) => None,
        }
    }

    pub fn drawing(&self, cx: &App) -> Option<Drawing> {
        match &self.view {
            View::Notice(_) => None,
            View::Board(board) => Some(board.editor.read(cx).drawing()),
        }
    }

    #[cfg(test)]
    pub(crate) fn editor(&self) -> Option<&Entity<Editor>> {
        match &self.view {
            View::Notice(_) => None,
            View::Board(board) => Some(&board.editor),
        }
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let View::Board(board) = &self.view else {
            return false;
        };
        (board.editor).update(cx, |editor, cx| editor.focus(window, cx));
        true
    }

    /// Draws for Claude, and saves it.
    pub fn draw(&mut self, sketch: &Sketch, cx: &mut Context<Self>) -> Result<(), String> {
        let View::Board(board) = &self.view else {
            return Err("this is not a board".into());
        };
        board.editor.update(cx, |editor, cx| {
            cx.notify();
            editor.draw(|scene| sketch.apply(scene))
        })?;
        self.save(cx);
        match &self.error {
            Some(error) if self.unsaved => Err(format!("It was drawn, but: {error}")),
            _ => Ok(()),
        }
    }

    fn apply_theme(&self, cx: &mut Context<Self>) {
        if let View::Board(board) = &self.view {
            let theme = theme(cx);
            board.editor.update(cx, |editor, cx| {
                editor.set_theme(theme);
                cx.notify();
            });
        }
    }

    /// The text of the file; `None` when there is none.
    fn read_file(&self) -> io::Result<Option<String>> {
        match std::fs::read_to_string(&self.path) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Follows the file after a change on disk. It is read here and not in the
    /// background, so that an older text never comes after a save.
    fn read(&mut self, cx: &mut Context<Self>) {
        let read = self.read_file();
        self.take(read, cx);
    }

    fn take(&mut self, read: io::Result<Option<String>>, cx: &mut Context<Self>) {
        let has_board = matches!(self.view, View::Board(_));
        match read {
            Ok(Some(text)) if !has_board => match file::read(&text) {
                Ok(drawing) => self.show(drawing, Some(text), cx),
                Err(error) => {
                    self.view = View::Notice(format!("This file is not a drawing: {error}").into());
                }
            },
            Ok(None) if !has_board => {
                self.view = View::Notice("This file does not exist any more".into());
            }
            Err(error) if !has_board => {
                self.view = View::Notice(format!("Cannot read the file: {error}").into());
            }
            Ok(Some(text)) => match self.follow(text, cx) {
                // The file may lack what the user drew since.
                Ok(true) => self.changed(cx),
                // The file is a drawing again, so saving works again.
                Ok(false) if self.error.is_some() => self.changed(cx),
                Ok(false) => {}
                Err(error) => self.error = Some(error),
            },
            // The drawing stays; saving a change makes the file again.
            Ok(None) | Err(_) => {}
        }
        cx.notify();
    }

    fn show(&mut self, drawing: Drawing, disk: Option<String>, cx: &mut Context<Self>) {
        let theme = theme(cx);
        let editor = cx.new(|_| {
            let mut editor = Editor::new();
            editor.set_theme(theme);
            editor.open(drawing);
            editor
        });
        let subscription = cx.subscribe(&editor, |this, _, event, cx| match event {
            BoardEvent::Touched => this.changed(cx),
            BoardEvent::PickImage => this.pick_image(cx),
            BoardEvent::Dropped(paths) => this.add_images(paths.clone(), cx),
        });
        // Opening settles arrows and labels, which is no change of the user.
        let base = editor.read(cx).drawing();
        self.view = View::Board(Board {
            editor,
            base,
            disk,
            _subscription: subscription,
        });
        self.error = None;
        cx.emit(BoardTabEvent::Ready);
    }

    /// Takes in the file's `text`, if it is new. Tells whether it was.
    fn follow(&mut self, text: String, cx: &mut App) -> Result<bool, SharedString> {
        let View::Board(board) = &mut self.view else {
            return Ok(false);
        };
        if board.disk.as_ref() == Some(&text) {
            return Ok(false);
        }
        let mut theirs = file::read(&text).map_err(|error| {
            let message = "Another program changed the file to something that is not a drawing";
            SharedString::from(format!("{message}: {error}"))
        })?;
        // As the board shows it, so that this alone is nothing to save.
        refresh_derived(&mut theirs.scene);
        if theirs.background.is_empty() {
            theirs.background.clone_from(&board.base.background);
        }
        board.editor.update(cx, |editor, cx| {
            editor.follow(&board.base, &theirs);
            cx.notify();
        });
        board.base = theirs;
        board.disk = Some(text);
        Ok(true)
    }

    /// Saves soon, so that one stroke or word is not many saves.
    fn changed(&mut self, cx: &mut Context<Self>) {
        if self.saving.is_some() {
            return;
        }
        self.saving = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(SAVE_DELAY).await;
                let saved = this.update(cx, |this, cx| {
                    let drags = match &this.view {
                        View::Board(board) => board.editor.read(cx).is_interacting(),
                        View::Notice(_) => false,
                    };
                    if !drags {
                        this.saving = None;
                        this.save(cx);
                    }
                    !drags
                });
                if saved.unwrap_or(true) {
                    return;
                }
            }
        }));
    }

    /// Saves at once. Tells whether the file has the drawing now.
    pub fn save(&mut self, cx: &mut Context<Self>) -> bool {
        self.write(cx);
        cx.emit(BoardTabEvent::SaveChanged);
        cx.notify();
        !self.unsaved
    }

    fn write(&mut self, cx: &mut App) {
        match self.try_write(cx) {
            Ok(()) => {
                self.unsaved = false;
                self.error = None;
            }
            Err(error) => {
                self.unsaved = true;
                self.error = Some(error);
            }
        }
    }

    fn try_write(&mut self, cx: &mut App) -> Result<(), SharedString> {
        let current = |this: &mut Self, cx: &mut App| {
            let View::Board(board) = &this.view else {
                return None;
            };
            let drawing = board.editor.update(cx, |editor, _| {
                editor.stamp(&board.base);
                editor.drawing()
            });
            (!drawing.same(&board.base)).then_some(drawing)
        };
        if current(self, cx).is_none() {
            return Ok(());
        }
        // What another program wrote in the meantime stays.
        let failed = |error: io::Error| SharedString::from(format!("Cannot save: {error}"));
        if let Some(text) = self.read_file().map_err(failed)? {
            self.follow(text, cx)?;
        }
        let Some(drawing) = current(self, cx) else {
            return Ok(());
        };
        let text = file::write(&drawing).map_err(|error| format!("Cannot save: {error}"))?;
        replace_file(&self.path, &text).map_err(failed)?;
        if let View::Board(board) = &mut self.view {
            board.base = drawing;
            board.disk = Some(text);
        }
        Ok(())
    }

    fn pick_image(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(picked) = picked.await else {
                return;
            };
            // The tab is gone if this fails.
            let _ = this.update(cx, |this, cx| match picked {
                Ok(Some(paths)) => this.add_images(paths, cx),
                Ok(None) => {}
                Err(error) => {
                    this.error = Some(format!("Cannot choose a picture: {error}").into());
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn add_images(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async move {
            let read = |path: &PathBuf| attachment(path);
            paths.iter().map(read).collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |this, cx| {
                let View::Board(board) = &this.view else {
                    return;
                };
                let editor = board.editor.clone();
                for attachment in read {
                    match attachment {
                        Attachment::Image(image) => editor.update(cx, |editor, cx| {
                            let mime = image.format.mime_type();
                            editor.insert_image_bytes(&image.data, mime, None);
                            cx.notify();
                        }),
                        Attachment::Mention(path) => {
                            let name = path.file_name().unwrap_or_default().display();
                            this.error = Some(format!("{name} is not a picture").into());
                        }
                        Attachment::Refused(reason) => this.error = Some(reason.into()),
                    }
                }
                this.changed(cx);
                cx.notify();
            });
        })
        .detach();
    }
}

fn theme(cx: &App) -> types::Theme {
    if cx.theme().mode.is_dark() {
        types::Theme::Dark
    } else {
        types::Theme::Light
    }
}

impl Render for BoardTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match &self.view {
            View::Notice(notice) => v_flex()
                .debug_selector(|| "board-notice".into())
                .size_full()
                .items_center()
                .justify_center()
                .gap_3()
                .px_6()
                .text_color(cx.theme().muted_foreground)
                .child(div().text_center().child(notice.clone()))
                .child(
                    div().debug_selector(|| "open-as-text".into()).child(
                        Button::new("open-as-text")
                            .small()
                            .outline()
                            .label("Open as text")
                            .on_click(cx.listener(|_, _, _, cx| {
                                cx.emit(BoardTabEvent::OpenAsText);
                            })),
                    ),
                )
                .into_any_element(),
            View::Board(board) => div()
                .debug_selector(|| "board".into())
                .size_full()
                .child(board.editor.clone())
                .into_any_element(),
        };
        v_flex()
            .size_full()
            .children(self.error.clone().map(|error| {
                div()
                    .debug_selector(|| "board-error".into())
                    .px_3()
                    .py_1()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(error)
            }))
            .child(div().flex_1().min_h_0().child(content))
    }
}

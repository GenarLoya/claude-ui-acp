//! A file in a center tab, with the editor.

use std::{
    io,
    path::{Path, PathBuf},
    time::Duration,
};

use domain::state::AutoSave;

use futures::StreamExt as _;
use gpui::{
    AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Task, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_component::{
    ActiveTheme as _, Sizable as _,
    button::Button,
    h_flex,
    input::{Editor, EditorState, InputEvent},
    v_flex,
};

use crate::adapters::{
    files::{Content, read_file},
    watch::watch,
};

/// How long [`AutoSave::AfterDelay`] waits after the last change.
const AUTO_SAVE_DELAY: Duration = Duration::from_secs(1);

pub enum FileEvent {
    /// The file was read, and can take the focus.
    Ready,
    /// [`FileTab::is_unsaved`] has another value.
    UnsavedChanged,
    Saved,
}

enum Buffer {
    Reading,
    /// Nothing to edit, and why.
    Notice(SharedString),
    Text(Text),
}

struct Text {
    editor: Entity<EditorState>,
    /// The text on disk, as far as the user has accepted it. `None` when the
    /// file was deleted.
    saved: Option<String>,
    unsaved: bool,
    /// What another program has written over unsaved changes. The inner `None`
    /// is a deleted file.
    conflict: Option<Option<String>>,
    /// The editor's changes, and its losing the focus.
    _subscriptions: [Subscription; 2],
}

pub struct FileTab {
    path: PathBuf,
    buffer: Buffer,
    error: Option<SharedString>,
    auto_save: AutoSave,
    /// The save that waits for [`AUTO_SAVE_DELAY`] without changes.
    auto_saving: Option<Task<()>>,
    _watch: Task<()>,
    _window_activation: Subscription,
}

impl EventEmitter<FileEvent> for FileTab {}

impl FileTab {
    pub fn new(
        path: PathBuf,
        auto_save: AutoSave,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let watched = path.clone();
        let watch = cx.spawn_in(window, async move |this, cx| {
            let read = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.read(window, cx);
            };
            // The folder, because many programs replace a file to save it.
            let folder = watched.parent().unwrap_or(&watched).to_owned();
            let started = cx
                .background_spawn(async move { watch(&folder, false) })
                .await;
            // Only now, so that no change is lost between the two.
            if this.update_in(cx, read).is_err() {
                return;
            }
            let (_watch, mut changes) = match started {
                Ok(started) => started,
                Err(error) => {
                    eprintln!("cannot watch {}: {error}", watched.display());
                    return;
                }
            };
            while let Some(paths) = changes.next().await {
                if paths.contains(&watched) && this.update_in(cx, read).is_err() {
                    return;
                }
            }
        });
        let window_activation = cx.observe_window_activation(window, |this, window, cx| {
            let saves = matches!(
                this.auto_save,
                AutoSave::OnFocusChange | AutoSave::OnWindowChange
            );
            if saves && !window.is_window_active() {
                this.auto_save_now(window, cx);
            }
        });
        Self {
            path,
            buffer: Buffer::Reading,
            error: None,
            auto_save,
            auto_saving: None,
            _watch: watch,
            _window_activation: window_activation,
        }
    }

    pub fn set_auto_save(&mut self, auto_save: AutoSave) {
        self.auto_save = auto_save;
        self.auto_saving = None;
    }

    /// Waits for more changes before saving, with [`AutoSave::AfterDelay`].
    fn changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.auto_save != AutoSave::AfterDelay || !self.is_unsaved() {
            self.auto_saving = None;
            return;
        }
        self.auto_saving = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(AUTO_SAVE_DELAY).await;
            let _ = this.update_in(cx, |this, window, cx| this.auto_save_now(window, cx));
        }));
    }

    /// Saves unsaved changes, unless a change on disk waits for the user's
    /// choice.
    fn auto_save_now(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.auto_saving = None;
        if matches!(&self.buffer, Buffer::Text(text) if text.unsaved && text.conflict.is_none()) {
            self.save(window, cx);
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn is_unsaved(&self) -> bool {
        matches!(&self.buffer, Buffer::Text(text) if text.unsaved)
    }

    #[cfg(test)]
    pub(crate) fn text(&self, cx: &gpui::App) -> Option<String> {
        let Buffer::Text(text) = &self.buffer else {
            return None;
        };
        Some(text.editor.read(cx).value().to_string())
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Buffer::Text(text) = &self.buffer else {
            return false;
        };
        text.editor
            .update(cx, |editor, cx| editor.focus(window, cx));
        true
    }

    /// Reads the file, at first and after each change on disk.
    fn read(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let content = cx.background_spawn(async move { read_file(&path) });
        cx.spawn_in(window, async move |this, cx| {
            let content = content.await;
            // The view is gone when its tab was closed.
            let _ = this.update_in(cx, |this, window, cx| this.show(content, window, cx));
        })
        .detach();
    }

    fn show(&mut self, content: io::Result<Content>, window: &mut Window, cx: &mut Context<Self>) {
        let disk = match content {
            Ok(Content::Text(text)) => Some(text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            // Unsaved text stays, and saving reports the problem.
            other if !self.is_unsaved() => {
                self.buffer = Buffer::Notice(match other {
                    Ok(Content::TooLarge) => "This file is larger than 5 MB".into(),
                    Ok(_) => "This file is not text in UTF-8".into(),
                    Err(error) => format!("Cannot read the file: {error}").into(),
                });
                return cx.notify();
            }
            _ => return,
        };
        match (&mut self.buffer, disk) {
            (Buffer::Text(text), disk) if text.saved == disk => text.conflict = None,
            (Buffer::Text(text), disk)
                if disk.as_deref() == Some(text.editor.read(cx).value().as_ref()) =>
            {
                text.saved = disk;
                text.conflict = None;
            }
            (Buffer::Text(text), Some(disk)) if !text.unsaved => {
                text.saved = Some(disk.clone());
                set_text(&text.editor, disk, window, cx);
            }
            (Buffer::Text(text), disk) => text.conflict = Some(disk),
            (_, Some(disk)) => {
                self.buffer = Buffer::Text(self.edit(disk, window, cx));
                cx.emit(FileEvent::Ready);
            }
            (_, None) => self.buffer = Buffer::Notice("This file does not exist any more".into()),
        }
        self.update_unsaved(cx);
        cx.notify();
    }

    fn edit(&self, text: String, window: &mut Window, cx: &mut Context<Self>) -> Text {
        let language = language(&self.path);
        let editor = cx.new(|cx| {
            EditorState::new(window, cx)
                .language(language)
                .line_number(true)
                .default_value(text.clone())
        });
        let changes = cx.subscribe_in(&editor, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::Change) {
                this.update_unsaved(cx);
                this.changed(window, cx);
            }
        });
        let focus = gpui::Focusable::focus_handle(editor.read(cx), cx);
        let focus_out = cx.on_focus_out(&focus, window, |this, _, window, cx| {
            if this.auto_save == AutoSave::OnFocusChange {
                this.auto_save_now(window, cx);
            }
        });
        Text {
            editor,
            saved: Some(text),
            unsaved: false,
            conflict: None,
            _subscriptions: [changes, focus_out],
        }
    }

    fn update_unsaved(&mut self, cx: &mut Context<Self>) {
        let Buffer::Text(text) = &mut self.buffer else {
            return;
        };
        let unsaved = text.saved.as_deref() != Some(text.editor.read(cx).value().as_ref());
        if unsaved != text.unsaved {
            text.unsaved = unsaved;
            cx.emit(FileEvent::UnsavedChanged);
            cx.notify();
        }
    }

    /// Writes the file, unless another program has changed it. `Saved` follows.
    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Buffer::Text(text) = &self.buffer else {
            return;
        };
        if text.conflict.is_some() {
            self.error = Some("Choose which version to keep before saving".into());
            return cx.notify();
        }
        let (path, saved) = (self.path.clone(), text.saved.clone());
        let new = text.editor.read(cx).value().to_string();
        let written = cx.background_spawn({
            let new = new.clone();
            async move { write(&path, saved.as_deref(), &new) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let written = written.await;
            // The view is gone when its tab was closed, and the file is written.
            let _ = this.update_in(cx, |this, window, cx| {
                match written {
                    Ok(true) => {
                        if let Buffer::Text(text) = &mut this.buffer {
                            text.saved = Some(new);
                        }
                        this.error = None;
                        this.update_unsaved(cx);
                        cx.emit(FileEvent::Saved);
                    }
                    // Shows the conflict.
                    Ok(false) => this.read(window, cx),
                    Err(error) => {
                        this.error = Some(format!("Cannot save the file: {error}").into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn resolve(&mut self, reload: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Buffer::Text(text) = &mut self.buffer else {
            return;
        };
        let Some(disk) = text.conflict.take() else {
            return;
        };
        text.saved.clone_from(&disk);
        if let Some(disk) = disk.filter(|_| reload) {
            set_text(&text.editor, disk, window, cx);
        }
        self.error = None;
        self.update_unsaved(cx);
        cx.notify();
    }

    fn render_conflict(&self, deleted: bool, cx: &Context<Self>) -> impl IntoElement {
        let message = if deleted {
            "This file was deleted on disk, and you have unsaved changes"
        } else {
            "This file changed on disk, and you have unsaved changes"
        };
        h_flex()
            .debug_selector(|| "conflict".into())
            .px_3()
            .py_2()
            .gap_2()
            .text_sm()
            .border_b_1()
            .border_color(cx.theme().warning)
            .child(div().flex_1().child(message))
            .when(!deleted, |banner| {
                banner.child(div().debug_selector(|| "reload".into()).child(
                    Button::new("reload").small().label("Reload").on_click(
                        cx.listener(|this, _, window, cx| this.resolve(true, window, cx)),
                    ),
                ))
            })
            .child(
                div().debug_selector(|| "keep-mine".into()).child(
                    Button::new("keep-mine")
                        .small()
                        .label("Keep mine")
                        .on_click(
                            cx.listener(|this, _, window, cx| this.resolve(false, window, cx)),
                        ),
                ),
            )
    }
}

/// Returns `false`, without writing, when the file no longer has the text `saved`.
fn write(path: &Path, saved: Option<&str>, new: &str) -> io::Result<bool> {
    let disk = match std::fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    if disk.as_deref() != saved.map(str::as_bytes) {
        return Ok(false);
    }
    std::fs::write(path, new)?;
    Ok(true)
}

/// Replaces the text, which the user can undo, and keeps the cursor's place.
fn set_text(editor: &Entity<EditorState>, text: String, window: &mut Window, cx: &mut gpui::App) {
    editor.update(cx, |editor, cx| {
        let position = editor.cursor_position();
        editor.replace_all(text, window, cx);
        editor.set_cursor_position(position, window, cx);
    });
}

/// The name that the editor knows the file's language by.
fn language(path: &Path) -> String {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_lowercase();
    // `.env`, `.env.local` and `prod.env` are lines of shell variables.
    if name == ".env" || name.starts_with(".env.") || name.ends_with(".env") {
        return "bash".into();
    }
    match path.extension() {
        // The editor takes common extensions as names.
        Some(extension) => match extension.to_string_lossy().to_lowercase().as_str() {
            "mjs" | "cjs" | "jsx" => "javascript".into(),
            "mts" | "cts" => "typescript".into(),
            "htm" => "html".into(),
            extension => extension.into(),
        },
        None if name == "cargo.lock" => "toml".into(),
        None => "text".into(),
    }
}

impl Render for FileTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let conflict = match &self.buffer {
            Buffer::Text(Text {
                conflict: Some(disk),
                ..
            }) => Some(disk.is_none()),
            _ => None,
        };
        let content = match &self.buffer {
            Buffer::Reading => div().into_any_element(),
            Buffer::Notice(notice) => {
                let path = self.path.clone();
                v_flex()
                    .debug_selector(|| "file-notice".into())
                    .size_full()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .text_color(cx.theme().muted_foreground)
                    .child(notice.clone())
                    .child(
                        Button::new("open-externally")
                            .small()
                            .outline()
                            .label("Open in the default app")
                            .on_click(move |_, _, cx| cx.open_with_system(&path)),
                    )
                    .into_any_element()
            }
            Buffer::Text(text) => div()
                .debug_selector(|| "editor".into())
                .size_full()
                .font_family(cx.theme().mono_font_family.clone())
                .text_size(px(13.))
                .child(Editor::new(&text.editor).h_full().bordered(false))
                .into_any_element(),
        };
        v_flex()
            .size_full()
            .children(conflict.map(|deleted| self.render_conflict(deleted, cx)))
            .children(self.error.clone().map(|error| {
                div()
                    .px_3()
                    .py_1()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(error)
            }))
            .child(div().flex_1().min_h_0().child(content))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_files_highlight_as_shell() {
        for name in [".env", ".env.local", ".ENV.production", "prod.env"] {
            assert_eq!(language(Path::new(name)), "bash", "{name}");
        }
        assert_eq!(language(Path::new("environment.rs")), "rs");
    }
}

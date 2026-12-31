//! The message input of a chat: text with `@` mentions, the session's options,
//! and the buttons that send and stop.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use domain::{
    chat::{Message, SessionState},
    command::{self, SlashCommand},
    image::{Image, ImageError, ImageFormat},
    mention,
    options::{Choice, OptionKind, SessionOption},
};
use gpui::{
    Anchor, AnyElement, AppContext as _, ClipboardEntry, ClipboardItem, Context, Entity,
    FontWeight, InteractiveElement as _, IntoElement, ObjectFit, ParentElement as _,
    PathPromptOptions, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    StyledImage as _, Subscription, Task, Window, div, img, prelude::FluentBuilder as _, px,
    relative,
};
use gpui_component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonRounded, ButtonVariants as _},
    h_flex,
    input::{
        Enter, Escape, IndentInline, InlineToken, InputEvent, InputToken, MoveDown, MoveUp,
        Textarea, TextareaState,
    },
    menu::{DropdownMenu as _, PopupMenuItem},
    progress::ProgressCircle,
    spinner::Spinner,
    tooltip::Tooltip,
    v_flex,
};

use crate::{
    adapters::{
        files::{Attachment, attachment, project_files},
        git::{self, Branches},
    },
    session::{Phase, Session, SessionEvent},
    ui::{chat::one_line, image_viewer::open_image, path_row::path_row},
};

const MAX_MATCHES: usize = 8;

/// The roundness of the input and of the queue above it.
const CARD_RADIUS: f32 = 12.;

pub struct InputBar {
    session: Entity<Session>,
    pub(super) text: Entity<TextareaState>,
    /// The project's files and folders, as of the last time a mention was started.
    files: Vec<String>,
    /// Those of `files` that are folders.
    file_folders: HashSet<String>,
    load_files: Option<Task<()>>,
    list: Option<List>,
    /// The commands that `list` was made from.
    commands: Vec<SlashCommand>,
    /// The images that go with the message, by their number in the text.
    images: Images,
    /// Why something was not attached.
    problem: Option<SharedString>,
    /// Where the mention or command starts whose list the user closed with Escape.
    dismissed: Option<usize>,
    /// The sent message that the input shows, while the user looks through them.
    recalled: Option<Recalled>,
    /// Whether the messages that wait show, or only their header.
    queue_open: bool,
    /// The branches of the session's folder; `None` outside a repository.
    branches: Option<Branches>,
    load_branches: Option<Task<()>>,
    /// The folder's path was copied a moment ago.
    folder_copied: bool,
    _subscriptions: [Subscription; 3],
}

/// The images of a message, by their number in its text.
type Images = Vec<(usize, Image, Arc<gpui::Image>)>;

struct Recalled {
    /// The sent messages when the user started to look through them.
    messages: Vec<Message>,
    /// The one in the input.
    index: usize,
    /// What the input had before.
    draft: (String, Images),
}

/// The open list of files or commands.
struct List {
    start: usize,
    items: Items,
    selected: usize,
}

enum Items {
    Files(Vec<String>),
    Commands(Vec<SlashCommand>),
}

impl List {
    fn len(&self) -> usize {
        match &self.items {
            Items::Files(files) => files.len(),
            Items::Commands(commands) => commands.len(),
        }
    }

    /// The text that the selected item puts in the message.
    fn text(&self) -> Option<String> {
        match &self.items {
            Items::Files(files) => files.get(self.selected).map(|path| mention::text(path)),
            Items::Commands(commands) => commands.get(self.selected).map(command::text),
        }
    }
}

/// `text` as a Markdown quote, and an empty line to write below it.
fn quote(text: &str) -> String {
    let lines: Vec<_> = (text.trim().lines())
        .map(|line| match line.is_empty() {
            true => ">".to_owned(),
            false => format!("> {line}"),
        })
        .collect();
    format!("{}\n\n", lines.join("\n"))
}

/// The chip of an attached image in the text.
fn image_token(number: usize) -> InlineToken {
    InlineToken::new(format!("image:{number}"), format!("[Image #{number}]"))
        .with_label(format!("Image #{number}"))
}

/// The chip of a mentioned file, `path` with `/`, named as the file.
fn file_token(path: &str) -> InlineToken {
    let name = path.rsplit('/').next().unwrap_or(path);
    InlineToken::new(
        format!("file:{path}"),
        mention::text(path).trim_end().to_owned(),
    )
    .with_label(name.to_owned())
}

/// A copied picture as Claude reads it. Windows copies most of them as BMP,
/// which Claude does not read, so those go as PNG.
fn clipboard_image(image: &gpui::Image) -> Result<Image, ImageError> {
    if image.format != gpui::ImageFormat::Bmp {
        return Image::new(image.bytes.clone());
    }
    let bmp = image::load_from_memory_with_format(&image.bytes, image::ImageFormat::Bmp)
        .map_err(|_| ImageError::Format)?;
    let mut png = std::io::Cursor::new(Vec::new());
    bmp.write_to(&mut png, image::ImageFormat::Png)
        .map_err(|_| ImageError::Format)?;
    Image::new(png.into_inner())
}

/// An image as the window draws it.
pub fn picture(image: &Image) -> Arc<gpui::Image> {
    let format = match image.format {
        ImageFormat::Png => gpui::ImageFormat::Png,
        ImageFormat::Jpeg => gpui::ImageFormat::Jpeg,
        ImageFormat::Gif => gpui::ImageFormat::Gif,
        ImageFormat::Webp => gpui::ImageFormat::Webp,
    };
    Arc::new(gpui::Image::from_bytes(format, image.data.to_vec()))
}

impl InputBar {
    pub fn new(session: Entity<Session>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(1, 10)
                .submit_on_enter(true)
                .placeholder("Message Claude, @ for files, / for commands")
        });
        let subscriptions = [
            cx.subscribe_in(&text, window, |this, _, event, window, cx| match event {
                InputEvent::Change => this.update_list(cx),
                InputEvent::PressEnter { shift: false, .. } => this.submit(window, cx),
                _ => {}
            }),
            cx.observe(&session, |this, session, cx| {
                let is_commands = matches!(
                    &this.list,
                    Some(List {
                        items: Items::Commands(_),
                        ..
                    })
                );
                let typed = this.text.read(cx).value().starts_with('/');
                if (is_commands || typed) && session.read(cx).slash_commands() != this.commands {
                    this.update_list(cx);
                }
                cx.notify();
            }),
            // A turn can change the branch, and so can the user elsewhere.
            cx.subscribe(&session, |this, _, event, cx| {
                if *event == SessionEvent::StateChanged {
                    this.load_branches(cx);
                }
            }),
        ];
        let mut bar = Self {
            session,
            text,
            files: Vec::new(),
            file_folders: HashSet::new(),
            load_files: None,
            list: None,
            commands: Vec::new(),
            images: Vec::new(),
            problem: None,
            dismissed: None,
            recalled: None,
            queue_open: true,
            branches: None,
            load_branches: None,
            folder_copied: false,
            _subscriptions: subscriptions,
        };
        bar.load_branches(cx);
        bar
    }

    fn load_branches(&mut self, cx: &mut Context<Self>) {
        let folder = self.session.read(cx).cwd().to_owned();
        let task = cx.spawn(async move |this, cx| {
            let branches = cx.background_spawn(async move { git::branches(&folder) });
            let branches = branches.await.ok().flatten();
            this.update(cx, |this, cx| {
                this.branches = branches;
                cx.notify();
            })
            .ok();
        });
        self.load_branches = Some(task);
    }

    fn switch_branch(&mut self, branch: String, cx: &mut Context<Self>) {
        let folder = self.session.read(cx).cwd().to_owned();
        let task = cx.spawn(async move |this, cx| {
            let switched = cx.background_spawn(async move { git::switch(&folder, &branch) });
            let switched = switched.await;
            this.update(cx, |this, cx| {
                this.problem = switched.err().map(Into::into);
                this.load_branches(cx);
            })
            .ok();
        });
        self.load_branches = Some(task);
    }

    fn copy_folder(&mut self, cx: &mut Context<Self>) {
        let folder = self.session.read(cx).cwd().display().to_string();
        cx.write_to_clipboard(ClipboardItem::new_string(folder));
        self.folder_copied = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(2)).await;
            this.update(cx, |this, cx| {
                this.folder_copied = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.text.update(cx, |text, cx| text.focus(window, cx));
    }

    /// Quotes `text` at the cursor, to answer below it.
    pub fn reply_to(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        let quote = quote(text);
        self.text.update(cx, |input, cx| {
            let value = input.value();
            let before = value[..input.cursor()].chars().next_back();
            let quote = match before {
                Some(before) if before != '\n' => format!("\n\n{quote}"),
                _ => quote,
            };
            input.insert(quote, window, cx);
            input.focus(window, cx);
        });
    }

    /// A message to a broken session would be lost.
    fn is_usable(&self, cx: &Context<Self>) -> bool {
        matches!(self.session.read(cx).phase(), Phase::Opening | Phase::Open)
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.has_message(cx) || !self.is_usable(cx) {
            return;
        }
        let text = self.text.read(cx).value().trim().to_owned();
        let images = self.images.drain(..).map(|(_, image, _)| image).collect();
        let message = Message {
            id: None,
            text,
            images,
        };
        self.session
            .update(cx, |session, cx| session.prompt(message, cx));
        self.text
            .update(cx, |text, cx| text.set_value("", window, cx));
        self.list = None;
        self.recalled = None;
        self.problem = None;
        cx.notify();
    }

    fn has_message(&self, cx: &Context<Self>) -> bool {
        !self.images.is_empty() || !self.text.read(cx).value().trim().is_empty()
    }

    fn update_list(&mut self, cx: &mut Context<Self>) {
        let state = self.text.read(cx);
        let (text, cursor) = (state.value(), state.cursor());
        let had_files = matches!(
            &self.list,
            Some(List {
                items: Items::Files(_),
                ..
            })
        );
        let commands = command::at_cursor(&text, cursor).map(|(range, query)| {
            self.commands = self.session.read(cx).slash_commands().to_vec();
            let found = command::search(&self.commands, query, MAX_MATCHES);
            (range.start, Items::Commands(found))
        });
        let found = commands.or_else(|| {
            let (range, query) = mention::at_cursor(&text, cursor)?;
            let found = mention::search(&self.files, query, MAX_MATCHES);
            Some((range.start, Items::Files(found)))
        });
        if found.is_none() {
            self.dismissed = None;
        }
        let found = found.filter(|(start, _)| self.dismissed != Some(*start));
        self.list = found.map(|(start, items)| List {
            start,
            items,
            selected: 0,
        });
        if !had_files
            && matches!(
                &self.list,
                Some(List {
                    items: Items::Files(_),
                    ..
                })
            )
        {
            self.reload_files(cx);
        }
        cx.notify();
    }

    /// Attaches an image, or says why it cannot.
    fn add_image(
        &mut self,
        image: Result<Image, ImageError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let session = self.session.read(cx);
        let accepts = session.features().images || *session.phase() == Phase::Opening;
        match image {
            Ok(_) if !accepts => {
                self.problem = Some("This version of Claude Code takes no images".into());
            }
            Ok(image) => {
                let picture = picture(&image);
                let number = self.images.last().map_or(1, |(last, ..)| last + 1);
                self.images.push((number, image, picture));
                self.problem = None;
                // A paste comes while the text input is busy.
                cx.defer_in(window, move |this, window, cx| {
                    this.put_token(image_token(number), window, cx);
                });
            }
            Err(error) => self.problem = Some(error.to_string().into()),
        }
        cx.notify();
    }

    #[cfg(test)]
    pub fn draft(&self, cx: &gpui::App) -> String {
        self.text.read(cx).value().to_string()
    }

    /// Attaches the images among `paths`, and mentions the other files.
    pub fn add_files(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let read = cx.background_spawn(async move {
            paths
                .iter()
                .map(|path| attachment(path))
                .collect::<Vec<_>>()
        });
        cx.spawn_in(window, async move |this, cx| {
            let attachments = read.await;
            // The view is gone only when its window is closing.
            let _ = this.update_in(cx, |this, window, cx| {
                let mut problem = None;
                for attachment in attachments {
                    match attachment {
                        Attachment::Image(image) => this.add_image(Ok(image), window, cx),
                        Attachment::Mention(path) => this.mention(&path, window, cx),
                        Attachment::Refused(reason) => problem = Some(reason.into()),
                    }
                }
                this.problem = problem.or(this.problem.take());
                this.focus(window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn mention(&self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let cwd = self.session.read(cx).cwd();
        let path = match path.strip_prefix(cwd) {
            // The session's own folder has no shorter name.
            Ok(relative) if !relative.as_os_str().is_empty() => relative,
            _ => path,
        };
        let path = path.display().to_string();
        let path = if cfg!(windows) {
            path.replace('\\', "/")
        } else {
            path
        };
        self.put_token(file_token(&path), window, cx);
    }

    /// Puts `token` at the cursor, apart from the words around it.
    fn put_token(&self, token: InlineToken, window: &mut Window, cx: &mut Context<Self>) {
        self.text.update(cx, |input, cx| {
            let value = input.value();
            let before = value[..input.cursor()].chars().next_back();
            if before.is_some_and(|before| !before.is_whitespace()) {
                input.insert(" ", window, cx);
            }
            let text = token.text().clone();
            if input.replace_with_token(token, window, cx).is_err() {
                input.insert(text, window, cx);
            }
            input.insert(" ", window, cx);
        });
    }

    /// Takes the image out of the message, and its mark out of the text.
    fn remove_image(&mut self, number: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.images.retain(|(it, ..)| *it != number);
        let id = image_token(number).id().clone();
        self.text.update(cx, |input, cx| {
            let found = input.tokens().iter().find(|span| *span.token().id() == id);
            if let Some(range) = found.map(|span| span.range()) {
                input.set_selections(vec![(range, false)], cx);
                input.replace("", window, cx);
            }
        });
        cx.notify();
    }

    /// Takes what the text input cannot. Returns whether there was any.
    fn paste(&mut self, item: &ClipboardItem, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // A Windows screenshot comes as a picture and also as its saved file.
        let picture = (item.entries.iter()).any(|entry| matches!(entry, ClipboardEntry::Image(_)));
        let mut taken = false;
        for entry in &item.entries {
            match entry {
                ClipboardEntry::Image(image) => {
                    self.add_image(clipboard_image(image), window, cx);
                    taken = true;
                }
                ClipboardEntry::ExternalPaths(_) if picture => {}
                ClipboardEntry::ExternalPaths(paths) => {
                    self.add_files(paths.paths().to_vec(), window, cx);
                    taken = true;
                }
                ClipboardEntry::String(_) => {}
            }
        }
        taken
    }

    fn pick_files(&self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Attach".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = paths.await;
            // The view is gone only when its window is closing.
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(Ok(Some(paths))) => this.add_files(paths, window, cx),
                Ok(Err(error)) => {
                    this.problem = Some(format!("Cannot open the file picker: {error}").into());
                    cx.notify();
                }
                Ok(Ok(None)) | Err(_) => {}
            });
        })
        .detach();
    }

    fn reload_files(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let (folder, others) = (session.cwd().to_owned(), session.folders().to_vec());
        // Those of the other folders go by their whole path.
        let files = cx.background_spawn(async move {
            let mut files = project_files(&folder);
            let mut folders: HashSet<_> = mention::folders(&files).into_iter().collect();
            for other in others {
                let root = other.to_string_lossy().replace('\\', "/");
                let root = root.trim_end_matches('/');
                let found = project_files(&other);
                let whole = |it: &String| format!("{root}/{it}");
                folders.extend(mention::folders(&found).iter().map(whole));
                folders.insert(root.to_owned());
                files.extend(found.iter().map(whole));
            }
            files.extend(folders.iter().cloned());
            (files, folders)
        });
        self.load_files = Some(cx.spawn(async move |this, cx| {
            let (files, folders) = files.await;
            // The view is gone only when its window is closing.
            let _ = this.update(cx, |this, cx| {
                this.files = files;
                this.file_folders = folders;
                if matches!(
                    &this.list,
                    Some(List {
                        items: Items::Files(_),
                        ..
                    })
                ) {
                    this.update_list(cx);
                }
            });
        }));
    }

    /// Moves the selection, and returns whether there is a list to move in.
    fn select(&mut self, down: bool, cx: &mut Context<Self>) -> bool {
        let Some(list) = self.list.as_mut().filter(|list| list.len() > 0) else {
            return false;
        };
        let count = list.len();
        list.selected = (list.selected + if down { 1 } else { count - 1 }) % count;
        cx.notify();
        true
    }

    /// Puts the selected item in the text, and returns whether there was one.
    fn accept(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(list) = self.list.take() else {
            return false;
        };
        cx.notify();
        let Some(new) = list.text() else {
            return false;
        };
        let file = match &list.items {
            Items::Files(files) => files.get(list.selected).cloned(),
            Items::Commands(_) => None,
        };
        // The cursor can have moved since the list opened.
        let state = self.text.read(cx);
        let (value, cursor) = (state.value(), state.cursor());
        let found = match list.items {
            Items::Files(_) => mention::at_cursor(&value, cursor),
            Items::Commands(_) => command::at_cursor(&value, cursor),
        };
        let Some((range, _)) = found.filter(|(range, _)| range.start == list.start) else {
            return false;
        };
        self.text.update(cx, |text, cx| {
            text.set_selections(vec![(range, false)], cx);
            text.replace(if file.is_some() { "" } else { &new }, window, cx);
        });
        if let Some(file) = file {
            self.put_token(file_token(&file), window, cx);
        }
        true
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) -> bool {
        self.dismissed = self.list.take().map(|list| list.start);
        cx.notify();
        self.dismissed.is_some()
    }

    fn render_list(&self, list: &List, cx: &Context<Self>) -> impl IntoElement {
        let (name, item) = match list.items {
            Items::Files(_) => ("mentions", "mention"),
            Items::Commands(_) => ("commands", "command"),
        };
        let rows: Vec<AnyElement> = match &list.items {
            Items::Files(files) => {
                let root = self.session.read(cx).cwd().file_name().unwrap_or_default();
                let root = root.to_string_lossy();
                (files.iter())
                    .map(|path| {
                        let is_folder = self.file_folders.contains(path);
                        path_row(path, &root, is_folder, cx).into_any_element()
                    })
                    .collect()
            }
            Items::Commands(commands) => commands
                .iter()
                .map(|command| {
                    let description = command.description.lines().next();
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_3()
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .child(format!("/{}", command.name)),
                        )
                        .children(description.map(|description| {
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(description.to_owned())
                        }))
                        .into_any_element()
                })
                .collect(),
        };
        v_flex()
            .debug_selector(move || name.into())
            .occlude()
            .absolute()
            .bottom(relative(1.))
            .left_0()
            .w_full()
            .mb_1()
            .p_1()
            .text_sm()
            .bg(cx.theme().popover)
            .border_1()
            .border_color(cx.theme().border)
            .rounded(cx.theme().radius)
            .children(rows.into_iter().enumerate().map(|(index, content)| {
                h_flex()
                    .id((item, index))
                    .debug_selector(move || format!("{item}-{index}"))
                    .px_2()
                    .py_1()
                    .cursor_pointer()
                    .when(index == list.selected, |row| row.bg(cx.theme().accent))
                    .child(content)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if let Some(list) = &mut this.list {
                            list.selected = index;
                        }
                        this.accept(window, cx);
                        this.focus(window, cx);
                    }))
            }))
    }

    fn render_images(&self, cx: &Context<Self>) -> impl IntoElement {
        h_flex()
            .flex_wrap()
            .gap_2()
            .children(
                self.images
                    .iter()
                    .enumerate()
                    .map(|(index, (number, _, picture))| {
                        let number = *number;
                        let image = picture.clone();
                        div()
                            .id(("image", index))
                            .debug_selector(move || format!("image-{index}"))
                            .cursor_pointer()
                            .on_click(move |_, window, cx| {
                                open_image(image.clone(), format!("Image #{number}"), window, cx)
                            })
                            .relative()
                            .size(px(64.))
                            .rounded(cx.theme().radius)
                            .border_1()
                            .border_color(cx.theme().border)
                            .child(
                                img(picture.clone())
                                    .size_full()
                                    .object_fit(ObjectFit::Contain),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .bottom_0()
                                    .left_0()
                                    .px_1()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().background.opacity(0.8))
                                    .text_xs()
                                    .child(format!("#{number}")),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .top_0()
                                    .right_0()
                                    .rounded(cx.theme().radius)
                                    .bg(cx.theme().background)
                                    .debug_selector(move || format!("remove-image-{index}"))
                                    // Not to open the image too.
                                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .child(
                                        Button::new(("remove-image", index))
                                            .ghost()
                                            .xsmall()
                                            .icon(IconName::Close)
                                            .tooltip("Remove")
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.remove_image(number, window, cx);
                                            })),
                                    ),
                            )
                    }),
            )
    }

    /// The messages that wait for the turn to end, and those being steered into it.
    fn render_queue(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let chat = self.session.read(cx).chat();
        let (steering, waiting) = (chat.queued(), chat.waiting());
        if steering.is_empty() && waiting.is_empty() {
            return None;
        }
        let running = matches!(chat.state(), SessionState::Working | SessionState::NeedsYou);
        let (send_label, send_tooltip) = if running {
            ("Steer", "Send it into this turn now")
        } else {
            ("Send", "Send it now")
        };
        let last = waiting.len().saturating_sub(1);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let this = cx.weak_entity();
        let row = |text: &str, images: bool| {
            h_flex()
                // To cut the text, not to push the buttons out.
                .min_w_0()
                .gap_2()
                .text_sm()
                .child(div().flex_1().min_w_0().truncate().child(one_line(text)))
                .when(images, |row| {
                    row.child(
                        Icon::new(gpui_kit_assets::IconName::Paperclip)
                            .xsmall()
                            .text_color(muted),
                    )
                })
        };
        let steering = steering.iter().map(|queued| {
            let message = &queued.message;
            h_flex()
                .debug_selector(|| "queued".into())
                .gap_2()
                .child(Spinner::new().xsmall().color(muted))
                .child(row(&message.text, !message.images.is_empty()).flex_1())
                .child(div().text_xs().text_color(muted).child("Steering…"))
        });
        let waiting = waiting.iter().enumerate().map(|(index, message)| {
            let this = this.clone();
            let item =
                move |label: &'static str,
                      act: fn(&mut Self, usize, &mut Window, &mut Context<Self>)| {
                    let this = this.clone();
                    PopupMenuItem::new(label).on_click(move |_, window, cx| {
                        this.update(cx, |this, cx| act(this, index, window, cx))
                            .ok();
                    })
                };
            h_flex()
                .debug_selector(move || format!("waiting-{index}"))
                .gap_2()
                .child(
                    Icon::new(gpui_kit_assets::IconName::ListEnd)
                        .small()
                        .text_color(muted),
                )
                .child(row(&message.text, !message.images.is_empty()).flex_1())
                .child(
                    div()
                        .debug_selector(move || format!("waiting-menu-{index}"))
                        .child(
                            Button::new(("waiting-menu", index))
                                .ghost()
                                .xsmall()
                                .icon(IconName::ChevronDown)
                                .tooltip("Edit, move or delete")
                                .dropdown_menu_with_anchor(
                                    Anchor::BottomRight,
                                    move |menu, _, _| {
                                        menu.item(item("Edit", |this, index, window, cx| {
                                            this.edit_waiting(index, window, cx);
                                        }))
                                        .item(
                                            item("Move up", |this, index, _, cx| {
                                                this.session.update(cx, |session, cx| {
                                                    session.move_waiting(index, true, cx);
                                                });
                                            })
                                            .disabled(index == 0),
                                        )
                                        .item(
                                            item("Move down", |this, index, _, cx| {
                                                this.session.update(cx, |session, cx| {
                                                    session.move_waiting(index, false, cx);
                                                });
                                            })
                                            .disabled(index == last),
                                        )
                                        .separator()
                                        .item(item(
                                            "Delete",
                                            |this, index, _, cx| {
                                                this.session.update(cx, |session, cx| {
                                                    session.remove_waiting(index, cx);
                                                });
                                            },
                                        ))
                                    },
                                ),
                        ),
                )
                .child(
                    div()
                        .debug_selector(move || format!("steer-{index}"))
                        .child(
                            Button::new(("steer", index))
                                .ghost()
                                .xsmall()
                                .icon(Icon::new(gpui_kit_assets::IconName::CornerDownLeft))
                                .label(send_label)
                                .tooltip(send_tooltip)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.session
                                        .update(cx, |session, cx| session.steer_now(index, cx));
                                })),
                        ),
                )
        });
        let open = self.queue_open;
        let chevron = if open {
            IconName::ChevronUp
        } else {
            IconName::ChevronDown
        };
        Some(
            v_flex()
                .debug_selector(|| "queue".into())
                .mx_2()
                // It tucks under the top of the input.
                .mb(px(-CARD_RADIUS))
                .px_3()
                .pt_2()
                .pb(px(CARD_RADIUS + 6.))
                .gap_1p5()
                .border_1()
                .border_color(theme.border)
                .rounded_t(px(CARD_RADIUS))
                .bg(theme.secondary)
                .child(
                    h_flex()
                        .id("queue-toggle")
                        .debug_selector(|| "queue-toggle".into())
                        .gap_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .cursor_pointer()
                        .child("Queued")
                        .child(Icon::new(chevron).xsmall().text_color(muted))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.queue_open = !this.queue_open;
                            cx.notify();
                        })),
                )
                .when(open, |queue| queue.children(steering).children(waiting)),
        )
    }

    /// The session's folder, which a click copies, and its branch, which a click changes.
    fn render_place(&self, cx: &Context<Self>) -> impl IntoElement {
        let folder = self.session.read(cx).cwd();
        let name = folder.file_name().map_or_else(
            || folder.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let folder_icon = if self.folder_copied {
            Icon::new(IconName::Check)
        } else {
            Icon::new(gpui_kit_assets::IconName::Folder)
        };
        let muted = cx.theme().muted_foreground;
        let branch = self.branches.clone().map(|branches| {
            let this = cx.weak_entity();
            let label = branches
                .current
                .clone()
                .unwrap_or_else(|| "Detached".into());
            div().debug_selector(|| "branch".into()).child(
                Button::new("branch")
                    .ghost()
                    .xsmall()
                    .text_color(muted)
                    .icon(Icon::new(gpui_kit_assets::IconName::GitBranch))
                    .label(label)
                    .tooltip("Switch branch")
                    .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
                        let menu = menu.max_h(px(400.)).scrollable(true);
                        branches.all.iter().fold(menu, |menu, branch| {
                            let (this, name) = (this.clone(), branch.clone());
                            let current = branches.current.as_ref() == Some(branch);
                            menu.item(
                                PopupMenuItem::new(branch.clone())
                                    .checked(current)
                                    .on_click(move |_, _, cx| {
                                        if !current {
                                            this.update(cx, |this, cx| {
                                                this.switch_branch(name.clone(), cx);
                                            })
                                            .ok();
                                        }
                                    }),
                            )
                        })
                    }),
            )
        });
        h_flex()
            .debug_selector(|| "place".into())
            .gap_1()
            .px_1()
            .pt_1()
            .child(
                div().debug_selector(|| "folder".into()).child(
                    Button::new("folder")
                        .ghost()
                        .xsmall()
                        .text_color(muted)
                        .icon(folder_icon)
                        .label(name)
                        .tooltip(format!("Copy {}", folder.display()))
                        .on_click(cx.listener(|this, _, _, cx| this.copy_folder(cx))),
                ),
            )
            .children(branch)
    }

    /// Puts a waiting message back in the input, to change and send it again.
    fn edit_waiting(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(message) = self
            .session
            .update(cx, |session, cx| session.remove_waiting(index, cx))
        else {
            return;
        };
        self.recalled = None;
        self.put_message(message, window, cx);
    }

    fn put_message(&mut self, message: Message, window: &mut Window, cx: &mut Context<Self>) {
        let images = (message.images.into_iter().enumerate())
            .map(|(index, image)| {
                let shown = picture(&image);
                (index + 1, image, shown)
            })
            .collect();
        self.put_text(message.text, images, window, cx);
    }

    /// Replaces what the input has, with the cursor at the end.
    fn put_text(
        &mut self,
        text: String,
        images: Images,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let end = text.len();
        // No list opens for a command or mention at the end: it would take the keys.
        self.dismissed = command::at_cursor(&text, end)
            .or_else(|| mention::at_cursor(&text, end))
            .map(|(range, _)| range.start);
        self.list = None;
        self.images = images;
        self.text.update(cx, |input, cx| {
            input.set_value(text, window, cx);
            input.set_selections(vec![(end..end, false)], cx);
        });
        cx.notify();
    }

    /// Shows an older or newer sent message if the key that is being handled
    /// does not move the cursor, so on the first or last line, also a wrapped one.
    fn recall_at_edge(&self, older: bool, window: &mut Window, cx: &mut Context<Self>) {
        let place = |this: &Self, cx: &Context<Self>| {
            let input = this.text.read(cx);
            (input.value(), input.selections())
        };
        let before = place(self, cx);
        cx.defer_in(window, move |this, window, cx| {
            if place(this, cx) == before {
                this.recall(older, window, cx);
            }
        });
    }

    fn recall(&mut self, older: bool, window: &mut Window, cx: &mut Context<Self>) {
        let value = self.text.read(cx).value();
        // A changed message is a new draft.
        let recalled = self.recalled.take().filter(|recalled| {
            let message = &recalled.messages[recalled.index];
            let images = self.images.iter().map(|(_, image, _)| image);
            message.text == *value && images.eq(&message.images)
        });
        let recalled = match (recalled, older) {
            (Some(recalled), true) => Recalled {
                index: recalled.index.saturating_sub(1),
                ..recalled
            },
            (Some(recalled), false) if recalled.index + 1 < recalled.messages.len() => Recalled {
                index: recalled.index + 1,
                ..recalled
            },
            (Some(recalled), false) => {
                let (text, images) = recalled.draft;
                return self.put_text(text, images, window, cx);
            }
            (None, true) => {
                let messages = self.session.read(cx).chat().sent();
                let Some(index) = messages.len().checked_sub(1) else {
                    return;
                };
                let draft = (value.to_string(), self.images.clone());
                Recalled {
                    messages,
                    index,
                    draft,
                }
            }
            (None, false) => return,
        };
        let message = recalled.messages[recalled.index].clone();
        self.recalled = Some(recalled);
        self.put_message(message, window, cx);
    }

    fn render_context(&self, cx: &Context<Self>) -> Option<impl IntoElement> {
        let context = self.session.read(cx).context()?;
        let percent = context.percent()?.min(100.);
        let theme = cx.theme();
        let (name, color) = if context.is_nearly_full() {
            ("context-warning", theme.warning)
        } else {
            ("context", theme.muted_foreground)
        };
        let (used, size) = (grouped(context.used), grouped(context.size));
        let tooltip = format!("{used} of {size} tokens of the context window are in use");
        Some(
            h_flex()
                .id("context")
                .debug_selector(move || format!("{name}-{percent:.0}"))
                .gap_1()
                .px_1()
                .text_xs()
                .text_color(color)
                .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                .child(
                    ProgressCircle::new("context-circle")
                        .xsmall()
                        .color(color)
                        .value(percent as f32),
                )
                .child(format!("{percent:.0}%")),
        )
    }

    fn render_option(&self, option: &SessionOption, cx: &Context<Self>) -> impl IntoElement {
        let id = SharedString::from(format!("option-{}", option.id));
        let selector = id.to_string();
        let session = self.session.clone();
        let label = option.current_name().to_owned();
        // The permission mode shows as a shield, which says its name on hover.
        let (label, tooltip) = match option.kind {
            OptionKind::Mode => (None, format!("{}: {label}", option.name)),
            OptionKind::Model => (Some(label), option.name.clone()),
        };
        let option = option.clone();
        div().debug_selector(move || selector).child(
            Button::new(id)
                .ghost()
                .xsmall()
                .text_color(cx.theme().muted_foreground)
                .when_some(label, |button, label| button.label(label))
                .when(option.kind == OptionKind::Mode, |button| {
                    button.icon(Icon::new(gpui_kit_assets::IconName::Shield))
                })
                .tooltip(tooltip)
                .dropdown_menu_with_anchor(Anchor::BottomLeft, move |menu, _, _| {
                    option.choices.iter().fold(
                        menu.max_h(px(400.)).scrollable(true),
                        |menu, choice| {
                            let (session, option_id, value) =
                                (session.clone(), option.id.clone(), choice.id.clone());
                            menu.item(
                                PopupMenuItem::new(choice_label(choice))
                                    .checked(choice.id == option.current)
                                    .on_click(move |_, _, cx| {
                                        session
                                            .read(cx)
                                            .set_option(option_id.clone(), value.clone());
                                    }),
                            )
                        },
                    )
                }),
        )
    }
}

/// A number with its thousands apart, such as `200,000`.
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

fn choice_label(choice: &Choice) -> String {
    match &choice.description {
        Some(description) => format!("{} · {description}", choice.name),
        None => choice.name.clone(),
    }
}

impl Render for InputBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let session = self.session.read(cx);
        // Subagents in the background leave the input free.
        let running = session.chat().is_busy();
        let empty = !self.has_message(cx);
        let hint = command::hint(session.slash_commands(), &self.text.read(cx).value())
            .map(|hint| hint.to_owned());
        let this = cx.weak_entity();
        let clicked = cx.weak_entity();
        let send_tooltip = if running {
            "Queue for after this turn"
        } else {
            "Send"
        };

        let theme = cx.theme();
        let (modes, models): (Vec<_>, Vec<_>) = session
            .options()
            .iter()
            .partition(|option| option.kind == OptionKind::Mode);
        let round = |button: Button| button.small().rounded(ButtonRounded::Size(px(999.)));
        let card = v_flex()
            .relative()
            .p_2()
            .gap_1()
            .border_1()
            .border_color(theme.border)
            .rounded(px(CARD_RADIUS))
            .bg(theme.popover)
            // While the list of files is open, it gets these keys before the text.
            .capture_action(cx.listener(|this, _: &MoveUp, window, cx| {
                if this.select(false, cx) {
                    cx.stop_propagation();
                } else {
                    this.recall_at_edge(true, window, cx);
                }
            }))
            .capture_action(cx.listener(|this, _: &MoveDown, window, cx| {
                if this.select(true, cx) {
                    cx.stop_propagation();
                } else {
                    this.recall_at_edge(false, window, cx);
                }
            }))
            .capture_action(cx.listener(|this, enter: &Enter, window, cx| {
                if !enter.shift && !enter.secondary && this.accept(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &IndentInline, window, cx| {
                if this.accept(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .capture_action(cx.listener(|this, _: &Escape, _, cx| {
                let session = this.session.read(cx);
                let runs = session.is_running();
                if this.dismiss(cx) {
                    cx.stop_propagation();
                } else if runs {
                    this.session.read(cx).stop();
                    cx.stop_propagation();
                }
            }))
            .when(!self.images.is_empty(), |bar| {
                bar.child(self.render_images(cx))
            })
            .children(self.problem.clone().map(|problem| {
                div()
                    .debug_selector(|| "attach-problem".into())
                    .px_2()
                    .text_sm()
                    .text_color(theme.danger)
                    .child(problem)
            }))
            .child(
                Textarea::new(&self.text)
                    .appearance(false)
                    .on_paste(move |item, window, cx| {
                        this.update(cx, |this, cx| this.paste(item, window, cx))
                            .unwrap_or(false)
                    })
                    .token(|token, _, _| {
                        let icon = match token.token().id().starts_with("image:") {
                            true => gpui_kit_assets::IconName::Image,
                            false => gpui_kit_assets::IconName::File,
                        };
                        InputToken::new(token).icon(Icon::new(icon))
                    })
                    .on_token_click(move |event, window, cx| {
                        let id = event.token().id();
                        let number: Option<usize> =
                            id.strip_prefix("image:").and_then(|n| n.parse().ok());
                        let (Some(number), Some(bar)) = (number, clicked.upgrade()) else {
                            return;
                        };
                        let image = (bar.read(cx).images.iter())
                            .find(|(it, ..)| *it == number)
                            .map(|(.., picture)| picture.clone());
                        if let Some(image) = image {
                            open_image(image, format!("Image #{number}"), window, cx);
                        }
                    }),
            )
            .children(hint.map(|hint| {
                div()
                    .debug_selector(|| "command-hint".into())
                    .px_2()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(hint)
            }))
            .child(
                h_flex()
                    .gap_1()
                    .child(
                        div().debug_selector(|| "attach".into()).child(
                            Button::new("attach")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Plus)
                                .tooltip("Attach images or mention files")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.pick_files(window, cx);
                                })),
                        ),
                    )
                    .children(
                        modes
                            .into_iter()
                            .map(|option| self.render_option(option, cx)),
                    )
                    .child(div().flex_1())
                    .children(
                        models
                            .into_iter()
                            .map(|option| self.render_option(option, cx)),
                    )
                    .children(self.render_context(cx))
                    .when(running, |bar| {
                        bar.child(Spinner::new().small().color(theme.muted_foreground))
                    })
                    // While a turn runs, the button stops it until there is a message to queue.
                    .map(|bar| {
                        if running && empty {
                            bar.child(
                                div().debug_selector(|| "stop".into()).child(
                                    round(Button::new("stop"))
                                        .icon(IconName::Square)
                                        .tooltip("Stop this turn (Esc)")
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.session.read(cx).stop();
                                        })),
                                ),
                            )
                        } else {
                            bar.child(
                                div().debug_selector(|| "send".into()).child(
                                    round(Button::new("send"))
                                        .primary()
                                        .icon(IconName::ArrowUp)
                                        .tooltip(send_tooltip)
                                        .disabled(empty || !self.is_usable(cx))
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.submit(window, cx);
                                        })),
                                ),
                            )
                        }
                    }),
            )
            .when_some(
                self.list.as_ref().filter(|list| list.len() > 0),
                |bar, list| bar.child(self.render_list(list, cx)),
            );

        v_flex()
            .debug_selector(|| "input-bar".into())
            .m_3()
            .children(self.render_queue(cx))
            .child(card)
            .child(self.render_place(cx))
    }
}

#[cfg(test)]
mod tests {
    use domain::{
        chat::{TurnEnd, Update},
        options::OptionKind,
    };
    use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
    use gpui::{Modifiers, TestAppContext, VisualTestContext, size};

    use super::*;
    use crate::adapters::acp::{Command, Event, Features};
    use domain::usage::ContextUse;

    struct Harness {
        bar: Entity<InputBar>,
        events: UnboundedSender<Event>,
        commands: UnboundedReceiver<Command>,
        folder: tempfile::TempDir,
    }

    /// The bar at the bottom of a window, as in a chat.
    struct BottomBar(Entity<InputBar>);

    impl Render for BottomBar {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            v_flex()
                .size_full()
                .child(div().flex_1())
                .child(self.0.clone())
        }
    }

    fn open(cx: &mut TestAppContext) -> (Harness, &mut VisualTestContext) {
        open_with(cx, Vec::new())
    }

    /// With the session reaching `folders` besides its own.
    fn open_with(
        cx: &mut TestAppContext,
        folders: Vec<PathBuf>,
    ) -> (Harness, &mut VisualTestContext) {
        cx.update(gpui_component::init);
        // Files are listed on a real disk.
        cx.executor().allow_parking();
        let folder = tempfile::tempdir().unwrap();
        for file in ["alpha.rs", "beta.rs", "be ta.md"] {
            std::fs::write(folder.path().join(file), "").unwrap();
        }
        let (events, receiver) = unbounded();
        let (sender, commands) = unbounded();
        let cwd = folder.path().to_owned();
        let session = cx.new(|cx| Session::new(cwd, folders, sender, receiver, cx));
        let (window, cx) = cx.add_window_view(|window, cx| {
            BottomBar(cx.new(|cx| InputBar::new(session, window, cx)))
        });
        let bar = window.read_with(cx, |window, _| window.0.clone());
        cx.simulate_resize(size(px(800.), px(700.)));
        cx.update(|window, cx| bar.update(cx, |bar, cx| bar.focus(window, cx)));
        settle(cx);
        (
            Harness {
                bar,
                events,
                commands,
                folder,
            },
            cx,
        )
    }

    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..3 {
            cx.run_until_parked();
            cx.update(|window, cx| window.draw(cx).clear(cx));
        }
    }

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let center = cx.debug_bounds(selector).expect(selector).center();
        cx.simulate_click(center, Modifiers::default());
        settle(cx);
    }

    impl Harness {
        fn keys(&self, keys: &str, cx: &mut VisualTestContext) {
            cx.simulate_keystrokes(keys);
            settle(cx);
        }

        fn send(&self, event: Event, cx: &mut VisualTestContext) {
            self.events.unbounded_send(event).unwrap();
            settle(cx);
        }

        fn text(&self, cx: &mut VisualTestContext) -> String {
            self.bar
                .read_with(cx, |bar, cx| bar.text.read(cx).value().to_string())
        }

        fn command(&mut self) -> Option<Command> {
            self.commands.try_recv().ok()
        }
    }

    #[gpui::test]
    fn enter_sends_and_shift_enter_adds_a_line(cx: &mut TestAppContext) {
        let (mut harness, cx) = open(cx);
        harness.keys("enter", cx);
        assert_eq!(harness.command(), None);

        cx.simulate_input("one");
        harness.keys("shift-enter", cx);
        cx.simulate_input("two");
        harness.keys("enter", cx);
        assert_eq!(harness.command(), Some(Command::Prompt("one\ntwo".into())));
        assert_eq!(harness.text(cx), "");

        cx.simulate_input("three");
        settle(cx);
        click(cx, "send");
        assert_eq!(harness.command(), Some(Command::Prompt("three".into())));
    }

    #[gpui::test]
    fn mentions_the_files_of_the_other_folders_by_their_whole_path(cx: &mut TestAppContext) {
        let other = tempfile::tempdir().unwrap();
        std::fs::write(other.path().join("gamma.md"), "").unwrap();
        let (harness, cx) = open_with(cx, vec![other.path().to_owned()]);
        cx.simulate_input("@gam");
        settle(cx);
        harness.keys("enter", cx);
        let root = other.path().to_string_lossy().replace('\\', "/");
        assert_eq!(harness.text(cx), mention::text(&format!("{root}/gamma.md")));
    }

    #[gpui::test]
    fn suggests_files_and_folders_with_the_folder_that_holds_them(cx: &mut TestAppContext) {
        let (harness, cx) = open(cx);
        let folder = harness.folder.path();
        for file in ["one/widgets/mod.rs", "two/mod.rs"] {
            let file = folder.join(file);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, "").unwrap();
        }
        cx.simulate_input("@mod");
        settle(cx);
        assert!(cx.debug_bounds("parent-widgets-mod.rs").is_some());
        assert!(cx.debug_bounds("parent-two-mod.rs").is_some());
        harness.keys("escape", cx);
        cx.simulate_input(" @widg");
        settle(cx);
        assert!(cx.debug_bounds("parent-one-widgets").is_some());
        harness.keys("enter", cx);
        assert_eq!(harness.text(cx), "@mod @one/widgets ");
    }

    #[gpui::test]
    fn mentions_a_file(cx: &mut TestAppContext) {
        let (mut harness, cx) = open(cx);
        cx.simulate_input("see @be");
        settle(cx);
        // "beta.rs" and "be ta.md", shortest first.
        assert!(cx.debug_bounds("mention-1").is_some());
        assert!(cx.debug_bounds("mention-2").is_none());
        harness.keys("enter", cx);
        assert_eq!(harness.text(cx), "see @beta.rs ");
        assert!(cx.debug_bounds("mentions").is_none());

        cx.simulate_input("@be");
        settle(cx);
        harness.keys("down", cx);
        harness.keys("tab", cx);
        assert_eq!(harness.text(cx), "see @beta.rs @\"be ta.md\" ");
        // Each mention is one chip, named as its file.
        let labels: Vec<_> = cx.read(|cx| {
            (harness.bar.read(cx).text.read(cx).tokens().iter())
                .map(|span| span.token().label().clone())
                .collect()
        });
        assert_eq!(labels, ["beta.rs", "be ta.md"]);

        cx.simulate_input("@al");
        settle(cx);
        click(cx, "mention-0");
        assert!(harness.text(cx).ends_with("@alpha.rs "));

        // After Escape, Enter sends the text as it is.
        cx.simulate_input("@al");
        settle(cx);
        harness.keys("escape", cx);
        cx.simulate_input("p");
        settle(cx);
        assert!(cx.debug_bounds("mentions").is_none());
        harness.keys("enter", cx);
        let Some(Command::Prompt(sent)) = harness.command() else {
            panic!("nothing sent")
        };
        assert!(sent.text.ends_with("@alp"), "{sent:?}");

        // A new file is offered the next time.
        std::fs::write(harness.folder.path().join("gamma.rs"), "").unwrap();
        cx.simulate_input("@gam");
        settle(cx);
        assert!(cx.debug_bounds("mention-0").is_some());
    }

    /// Opens the menu at `selector` and picks its item at `position`.
    fn pick(
        harness: &Harness,
        cx: &mut VisualTestContext,
        selector: &'static str,
        position: usize,
    ) {
        click(cx, selector);
        for _ in 0..=position {
            harness.keys("down", cx);
        }
        harness.keys("enter", cx);
    }

    #[gpui::test]
    fn copies_the_folder_and_switches_the_branch(cx: &mut TestAppContext) {
        let (harness, cx) = open(cx);
        let folder = harness.folder.path();
        click(cx, "folder");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied, Some(folder.display().to_string()));
        assert!(cx.debug_bounds("branch").is_none(), "not a repository");

        let git = |args: &[&str]| {
            let done = std::process::Command::new("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t", "-C"])
                .arg(folder)
                .args(args)
                .status()
                .unwrap();
            assert!(done.success(), "{args:?}");
        };
        git(&["init", "--quiet", "--initial-branch=main"]);
        git(&["commit", "--quiet", "--allow-empty", "-m", "one"]);
        git(&["branch", "feature"]);
        let started = Event::Chat(Update::PromptSent("hi".into()));
        harness.send(started, cx);
        wait(cx, || git::branches(folder).ok().flatten().is_some());
        settle_until(cx, "branch");

        pick(&harness, cx, "branch", 0);
        wait(cx, || {
            let branches = git::branches(folder).ok().flatten();
            branches.and_then(|it| it.current).as_deref() == Some("feature")
        });
    }

    /// Lets the background work run until `done`.
    fn wait(cx: &mut VisualTestContext, mut done: impl FnMut() -> bool) {
        for _ in 0..200 {
            if done() {
                return;
            }
            cx.run_until_parked();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("timed out");
    }

    fn settle_until(cx: &mut VisualTestContext, selector: &'static str) {
        for _ in 0..200 {
            settle(cx);
            if cx.debug_bounds(selector).is_some() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("no {selector}");
    }

    #[gpui::test]
    fn manages_the_messages_that_wait_for_the_turn(cx: &mut TestAppContext) {
        let (mut harness, cx) = open(cx);
        let opened = Event::Opened {
            session_id: "s".into(),
        };
        harness.send(opened, cx);
        harness.send(Event::Chat(Update::PromptSent("go".into())), cx);
        for text in ["a", "b", "c"] {
            cx.simulate_input(text);
            harness.keys("enter", cx);
        }
        assert_eq!(harness.command(), None);
        assert!(cx.debug_bounds("waiting-2").is_some());

        // Edit, Move up, Move down, Delete; a disabled item is skipped.
        pick(&harness, cx, "waiting-menu-0", 2);
        click(cx, "steer-0");
        assert_eq!(harness.command(), Some(Command::Prompt("b".into())));

        // The queue folds to its header.
        click(cx, "queue-toggle");
        assert!(cx.debug_bounds("waiting-0").is_none());
        click(cx, "queue-toggle");

        pick(&harness, cx, "waiting-menu-0", 0);
        assert_eq!(harness.text(cx), "c");
        assert!(cx.debug_bounds("waiting-0").is_none());
        harness.keys("enter", cx);
        assert!(cx.debug_bounds("waiting-0").is_some());

        harness.send(Event::Chat(Update::TurnEnded(TurnEnd::Done)), cx);
        assert_eq!(harness.command(), Some(Command::Prompt("c".into())));
        assert!(cx.debug_bounds("waiting-0").is_none());
    }

    #[gpui::test]
    fn a_long_waiting_message_stays_in_one_line_of_the_queue(cx: &mut TestAppContext) {
        let (harness, cx) = open(cx);
        let opened = Event::Opened {
            session_id: "s".into(),
        };
        harness.send(opened, cx);
        harness.send(Event::Chat(Update::PromptSent("go".into())), cx);
        cx.simulate_input("short");
        harness.keys("enter", cx);
        cx.simulate_input(&"many words ".repeat(60));
        harness.keys("shift-enter", cx);
        cx.simulate_input("and a second line");
        harness.keys("enter", cx);

        let bounds = |cx: &mut VisualTestContext, name| cx.debug_bounds(name).unwrap();
        let (short, long) = (bounds(cx, "waiting-0"), bounds(cx, "waiting-1"));
        assert_eq!(long.size.height, short.size.height);
        assert_eq!(bounds(cx, "steer-1").right(), bounds(cx, "steer-0").right());
        assert!(bounds(cx, "steer-1").right() <= bounds(cx, "queue").right());
    }

    #[gpui::test]
    fn stops_a_turn_and_shows_what_waits(cx: &mut TestAppContext) {
        let (mut harness, cx) = open(cx);
        assert!(cx.debug_bounds("stop").is_none());
        harness.send(Event::Chat(Update::PromptSent("hi".into())), cx);
        click(cx, "stop");
        assert_eq!(harness.command(), Some(Command::Cancel));

        let queued = Update::Queued {
            id: "q".into(),
            message: "more".into(),
        };
        harness.send(Event::Chat(queued), cx);
        assert!(cx.debug_bounds("queued").is_some());
        harness.send(Event::Chat(Update::QueuedAccepted { id: "q".into() }), cx);
        assert!(cx.debug_bounds("queued").is_none());

        harness.send(Event::Chat(Update::TurnEnded(TurnEnd::Cancelled)), cx);
        assert!(cx.debug_bounds("stop").is_none());
    }

    // On macOS these keys first move to the start or end of the text.
    #[cfg(not(target_os = "macos"))]
    #[gpui::test]
    fn up_and_down_go_through_the_sent_messages(cx: &mut TestAppContext) {
        let (mut harness, cx) = open(cx);
        cx.simulate_input("draft");
        harness.keys("up", cx);
        assert_eq!(harness.text(cx), "draft", "nothing was sent");

        let wrapped = "many words ".repeat(30).trim().to_owned();
        let picture = Message {
            images: vec![Image::new(GIF.to_vec()).unwrap()],
            ..Message::from("look".to_owned())
        };
        for message in [
            "/first".to_owned().into(),
            "one\ntwo".to_owned().into(),
            picture,
            wrapped.clone().into(),
            wrapped.clone().into(),
        ] {
            harness.send(Event::Chat(Update::PromptSent(message)), cx);
        }
        harness.send(Event::Chat(Update::TurnEnded(TurnEnd::Done)), cx);

        harness.keys("up", cx);
        assert_eq!(harness.text(cx), wrapped);
        harness.keys("up", cx);
        assert_eq!(harness.text(cx), wrapped, "it moves in the wrapped text");
        for _ in 0..12 {
            if harness.text(cx) == wrapped {
                harness.keys("up", cx);
            }
        }
        assert_eq!(harness.text(cx), "look");
        let images =
            |cx: &mut VisualTestContext| (harness.bar).read_with(cx, |bar, _| bar.images.len());
        assert_eq!(images(cx), 1);
        harness.keys("up", cx);
        assert_eq!((harness.text(cx).as_str(), images(cx)), ("one\ntwo", 0));
        harness.keys("up", cx);
        assert_eq!(harness.text(cx), "one\ntwo", "its first line");
        harness.keys("up", cx);
        assert_eq!(harness.text(cx), "/first");
        assert!(cx.debug_bounds("commands").is_none());
        harness.keys("up", cx);
        assert_eq!(harness.text(cx), "/first", "the oldest");

        // Down goes back to the draft.
        harness.keys("down", cx);
        harness.keys("down", cx);
        harness.keys("down", cx);
        assert_eq!(harness.text(cx), wrapped);
        harness.keys("down", cx);
        assert_eq!(harness.text(cx), "draft");
        harness.keys("down", cx);
        assert_eq!(harness.text(cx), "draft");

        // A changed message is a draft of its own.
        for _ in 0..20 {
            if harness.text(cx) != "one\ntwo" {
                harness.keys("up", cx);
            }
        }
        cx.simulate_input("!");
        harness.keys("down", cx);
        assert_eq!(harness.text(cx), "one\ntwo!");
        harness.keys("up", cx);
        harness.keys("up", cx);
        assert_eq!(harness.text(cx), wrapped);
        harness.keys("down", cx);
        assert_eq!(harness.text(cx), "one\ntwo!");
        harness.keys("enter", cx);
        assert_eq!(harness.command(), Some(Command::Prompt("one\ntwo!".into())));
    }

    #[gpui::test]
    fn escape_stops_a_turn(cx: &mut TestAppContext) {
        let (mut harness, cx) = open(cx);
        harness.keys("escape", cx);
        assert_eq!(harness.command(), None, "nothing runs");

        harness.send(Event::Chat(Update::PromptSent("hi".into())), cx);
        cx.simulate_input("see @al");
        settle(cx);
        assert!(cx.debug_bounds("mentions").is_some());
        harness.keys("escape", cx);
        assert_eq!(harness.command(), None, "it only closes the list");
        harness.keys("escape", cx);
        assert_eq!(harness.command(), Some(Command::Cancel));
        assert_eq!(harness.text(cx), "see @al", "the draft stays");
    }

    #[gpui::test]
    fn picks_a_model(cx: &mut TestAppContext) {
        let (mut harness, cx) = open(cx);
        let choice = |id: &str| Choice {
            id: id.into(),
            name: id.to_uppercase(),
            description: None,
        };
        let model = SessionOption {
            id: "model".into(),
            name: "Model".into(),
            kind: OptionKind::Model,
            current: "opus".into(),
            choices: vec![choice("opus"), choice("haiku")],
        };
        harness.send(Event::Options(vec![model]), cx);
        click(cx, "option-model");
        harness.keys("down", cx);
        harness.keys("down", cx);
        harness.keys("enter", cx);
        let picked = Command::SetOption {
            option: "model".into(),
            value: "haiku".into(),
        };
        assert_eq!(harness.command(), Some(picked));
    }

    fn command(name: &str, hint: Option<&str>) -> SlashCommand {
        SlashCommand {
            name: name.into(),
            description: format!("Does {name}"),
            hint: hint.map(Into::into),
        }
    }

    #[gpui::test]
    fn picks_a_slash_command(cx: &mut TestAppContext) {
        let (mut harness, cx) = open(cx);
        // The list opens even if the commands arrive after the slash.
        cx.simulate_input("/comp");
        settle(cx);
        assert!(cx.debug_bounds("commands").is_none());
        let commands = vec![command("clear", None), command("compact", Some("how"))];
        harness.send(Event::Commands(commands), cx);
        assert!(cx.debug_bounds("command-0").is_some());
        assert!(cx.debug_bounds("command-1").is_none());

        harness.keys("enter", cx);
        assert_eq!(harness.text(cx), "/compact ");
        assert_eq!(harness.command(), None, "nothing is sent yet");
        assert!(cx.debug_bounds("command-hint").is_some());
        cx.simulate_input("x");
        settle(cx);
        assert!(cx.debug_bounds("command-hint").is_none());
        harness.keys("enter", cx);
        assert_eq!(
            harness.command(),
            Some(Command::Prompt("/compact x".into()))
        );

        cx.simulate_input("/");
        settle(cx);
        harness.keys("down", cx);
        harness.keys("tab", cx);
        assert_eq!(harness.text(cx), "/compact ");
        harness.keys("enter", cx);
        harness.command();

        // A slash after other text is no command, and Escape closes the list.
        cx.simulate_input("see /");
        settle(cx);
        assert!(cx.debug_bounds("commands").is_none());
        harness.keys("enter", cx);
        cx.simulate_input("/");
        settle(cx);
        harness.keys("escape", cx);
        assert!(cx.debug_bounds("commands").is_none());
    }

    const GIF: &[u8] = b"GIF89a";

    fn paste(harness: &Harness, entry: ClipboardEntry, cx: &mut VisualTestContext) {
        cx.write_to_clipboard(ClipboardItem {
            entries: vec![entry],
        });
        harness.keys(
            if cfg!(target_os = "macos") {
                "cmd-v"
            } else {
                "ctrl-v"
            },
            cx,
        );
    }

    #[gpui::test]
    fn sends_pasted_images_also_without_text(cx: &mut TestAppContext) {
        let (mut harness, cx) = open(cx);
        harness.send(
            Event::Features(Features {
                images: true,
                ..Features::default()
            }),
            cx,
        );
        harness.send(
            Event::Opened {
                session_id: "s".into(),
            },
            cx,
        );
        let image = |format, bytes: &[u8]| {
            ClipboardEntry::Image(gpui::Image::from_bytes(format, bytes.to_vec()))
        };
        paste(&harness, image(gpui::ImageFormat::Gif, GIF), cx);
        paste(&harness, image(gpui::ImageFormat::Gif, GIF), cx);
        assert!(cx.debug_bounds("image-1").is_some());
        click(cx, "remove-image-1");
        assert!(cx.debug_bounds("image-1").is_none());

        paste(&harness, image(gpui::ImageFormat::Bmp, b"BM"), cx);
        assert!(cx.debug_bounds("attach-problem").is_some());
        assert!(cx.debug_bounds("image-1").is_none());

        click(cx, "send");
        let image = Image::new(GIF.to_vec()).unwrap();
        // The second image went with its chip.
        let message = Message {
            text: "[Image #1]".into(),
            images: vec![image],
            ..Message::default()
        };
        assert_eq!(harness.command(), Some(Command::Prompt(message)));
        assert!(cx.debug_bounds("image-0").is_none());
        assert!(cx.debug_bounds("attach-problem").is_none());
    }

    #[gpui::test]
    fn pastes_a_windows_picture_once_and_as_png(cx: &mut TestAppContext) {
        let (harness, cx) = open(cx);
        let mut bmp = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(2, 2)
            .write_to(&mut bmp, image::ImageFormat::Bmp)
            .unwrap();
        let file = harness.folder.path().join("Screenshot.png");
        std::fs::write(&file, GIF).unwrap();
        // As Windows copies a screenshot: the picture, and its file.
        cx.write_to_clipboard(ClipboardItem {
            entries: vec![
                ClipboardEntry::Image(gpui::Image::from_bytes(
                    gpui::ImageFormat::Bmp,
                    bmp.into_inner(),
                )),
                ClipboardEntry::ExternalPaths(gpui::ExternalPaths(vec![file].into())),
            ],
        });
        harness.keys(
            if cfg!(target_os = "macos") {
                "cmd-v"
            } else {
                "ctrl-v"
            },
            cx,
        );
        settle(cx);
        let images: Vec<_> = cx.read(|cx| {
            (harness.bar.read(cx).images.iter())
                .map(|(_, image, _)| image.format)
                .collect()
        });
        assert_eq!(images, [ImageFormat::Png]);
        assert!(cx.debug_bounds("attach-problem").is_none());
    }

    #[gpui::test]
    fn attaches_dropped_images_and_mentions_other_files(cx: &mut TestAppContext) {
        let (harness, cx) = open(cx);
        let picture = harness.folder.path().join("a.gif");
        std::fs::write(&picture, GIF).unwrap();
        let outside = tempfile::tempdir().unwrap();
        let other = outside.path().join("notes.txt");
        std::fs::write(&other, "").unwrap();
        let paths = vec![
            picture,
            harness.folder.path().join("be ta.md"),
            other.clone(),
        ];
        cx.simulate_input("see");
        cx.update(|window, cx| {
            harness
                .bar
                .update(cx, |bar, cx| bar.add_files(paths.clone(), window, cx));
        });
        settle(cx);
        assert!(cx.debug_bounds("image-0").is_some());
        let mut other = other.display().to_string();
        if cfg!(windows) {
            other = other.replace('\\', "/");
        }
        let expected = format!("see @\"be ta.md\" @{other} [Image #1] ");
        assert_eq!(harness.text(cx), expected);

        // An agent that takes no images gets none.
        harness.send(
            Event::Opened {
                session_id: "s".into(),
            },
            cx,
        );
        cx.update(|window, cx| {
            let paths = paths[..1].to_vec();
            harness
                .bar
                .update(cx, |bar, cx| bar.add_files(paths, window, cx));
        });
        settle(cx);
        assert!(cx.debug_bounds("attach-problem").is_some());
        assert!(cx.debug_bounds("image-1").is_none());
    }

    #[gpui::test]
    fn shows_how_full_the_context_is(cx: &mut TestAppContext) {
        let (harness, cx) = open(cx);
        let context = |used| {
            Event::Context(ContextUse {
                used,
                size: 200_000,
            })
        };
        harness.send(context(50_000), cx);
        assert!(cx.debug_bounds("context-25").is_some());
        harness.send(context(170_000), cx);
        assert!(cx.debug_bounds("context-warning-85").is_some());
        assert_eq!(
            [grouped(7), grouped(1_000), grouped(200_000)],
            ["7", "1,000", "200,000"]
        );
    }
}

//! The Files tab of the right panel: a folder as a tree, and below it the
//! other folders of its project or bot. Each of them folds.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui::{
    App, AppContext as _, Context, Div, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, ScrollStrategy, SharedString, StatefulInteractiveElement as _,
    Styled as _, UniformListScrollHandle, Window, div, prelude::FluentBuilder as _, px,
    uniform_list,
};
use gpui_component::{
    ActiveTheme as _, Icon, IconName, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
    menu::{ContextMenuExt as _, PopupMenuItem},
    v_flex,
};

use domain::state::Bot;

use crate::{
    adapters::{
        files::{Entry, list_folder},
        git::ChangeKind,
    },
    ui::{avatar::bot_avatar, git_panel::change_mark},
};

const ROW_HEIGHT: f32 = 24.;
const INDENT: f32 = 14.;

/// A file or folder of the tree being dragged, such as to a chat.
#[derive(Clone)]
pub struct DraggedPath {
    pub path: PathBuf,
    name: SharedString,
}

impl Render for DraggedPath {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .text_sm()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .border_1()
            .border_color(cx.theme().border)
            .child(self.name.clone())
    }
}

pub enum TreeEvent {
    OpenFile(PathBuf),
    /// Show the active file tab in the tree.
    RevealActive,
    /// Open a terminal in a folder.
    OpenTerminal(PathBuf),
    /// Take one of the other folders out of the project or bot.
    RemoveFolder(PathBuf),
}

pub struct FileTree {
    root: PathBuf,
    /// The other folders, each a folder at the top of the tree.
    others: Vec<PathBuf>,
    /// The bot whose own folder `root` is.
    bot: Option<Bot>,
    /// The expanded folders. An empty list can also be one still being read.
    folders: HashMap<PathBuf, Vec<Entry>>,
    /// The files that git reports as changed.
    changes: HashMap<PathBuf, ChangeKind>,
    /// The folders that hold any of them, each with the change that its dot shows.
    changed_folders: HashMap<PathBuf, ChangeKind>,
    show_ignored: bool,
    selected: Option<PathBuf>,
    /// Scroll to the selected entry when its folder has been read.
    reveal: bool,
    error: Option<SharedString>,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<TreeEvent> for FileTree {}

impl FileTree {
    pub fn new(root: PathBuf, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            root: root.clone(),
            others: Vec::new(),
            bot: None,
            folders: HashMap::new(),
            changes: HashMap::new(),
            changed_folders: HashMap::new(),
            show_ignored: false,
            selected: None,
            reveal: false,
            error: None,
            scroll: UniformListScrollHandle::new(),
        };
        this.expand(root, cx);
        this
    }

    /// Shows `others` below the folder; those that stay keep their state.
    pub fn set_others(&mut self, others: Vec<PathBuf>, cx: &mut Context<Self>) {
        if others == self.others {
            return;
        }
        for gone in self.others.iter().filter(|it| !others.contains(it)) {
            self.folders.retain(|open, _| !open.starts_with(gone));
        }
        self.others = others;
        cx.notify();
    }

    pub fn set_bot(&mut self, bot: Option<Bot>, cx: &mut Context<Self>) {
        if bot != self.bot {
            self.bot = bot;
            cx.notify();
        }
    }

    /// Marks the files that changed since the last commit, and their folders.
    pub fn set_changes(&mut self, changes: HashMap<PathBuf, ChangeKind>, cx: &mut Context<Self>) {
        if changes == self.changes {
            return;
        }
        self.changed_folders.clear();
        for (path, kind) in &changes {
            let kind = folder_change(*kind);
            for folder in path.ancestors().skip(1) {
                let shown = self
                    .changed_folders
                    .entry(folder.to_owned())
                    .or_insert(kind);
                if urgency(kind) > urgency(*shown) {
                    *shown = kind;
                }
            }
        }
        self.changes = changes;
        cx.notify();
    }

    fn expand(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.folders.entry(folder.clone()).or_default();
        self.read(folder, cx);
    }

    fn read(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        let show_ignored = self.show_ignored;
        let list = cx.background_spawn({
            let folder = folder.clone();
            async move { list_folder(&folder, show_ignored) }
        });
        cx.spawn(async move |this, cx| {
            let list = list.await;
            // The tree is gone when its project was removed.
            let _ = this.update(cx, |this, cx| {
                // It was closed, or listed in the other way, meanwhile.
                if this.show_ignored != show_ignored || !this.folders.contains_key(&folder) {
                    return;
                }
                match list {
                    Ok(entries) => {
                        this.error = None;
                        this.folders.insert(folder, entries);
                    }
                    Err(error) if folder == this.root => {
                        this.error = Some(error.to_string().into())
                    }
                    // Its parent's own change takes it away.
                    Err(_) => this.close(&folder),
                }
                this.scroll_to_revealed();
                cx.notify();
            });
        })
        .detach();
    }

    fn close(&mut self, folder: &Path) {
        self.folders.retain(|open, _| !open.starts_with(folder));
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        for folder in self.folders.keys().cloned().collect::<Vec<_>>() {
            self.read(folder, cx);
        }
    }

    /// Reads the expanded folders that hold any of the changed `paths` again.
    pub fn changed(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        // It decides what other folders show.
        if paths
            .iter()
            .any(|path| path.file_name().is_some_and(|name| name == ".gitignore"))
        {
            return self.refresh(cx);
        }
        let touched = |folder: &&PathBuf| {
            paths
                .iter()
                .any(|path| path.parent() == Some(folder) || path == *folder)
        };
        for folder in self
            .folders
            .keys()
            .filter(touched)
            .cloned()
            .collect::<Vec<_>>()
        {
            self.read(folder, cx);
        }
    }

    /// Expands the tree down to `path` and selects it.
    pub fn reveal(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(root) = (std::iter::once(&self.root).chain(&self.others))
            .find(|root| path.starts_with(root))
            .cloned()
        else {
            return;
        };
        self.selected = Some(path.to_owned());
        self.reveal = true;
        let inside = |folder: &&Path| folder.starts_with(&root);
        let folders = path
            .ancestors()
            .skip(1)
            .take_while(inside)
            .map(Path::to_owned);
        for folder in folders.collect::<Vec<_>>() {
            self.expand(folder, cx);
        }
        cx.notify();
    }

    fn scroll_to_revealed(&mut self) {
        let Some(selected) = self.selected.clone().filter(|_| self.reveal) else {
            return;
        };
        if let Some(row) = self
            .rows()
            .iter()
            .position(|(_, entry)| entry.path == selected)
        {
            self.reveal = false;
            self.scroll.scroll_to_item(row, ScrollStrategy::Center);
        }
    }

    fn click(&mut self, entry: &Entry, cx: &mut Context<Self>) {
        self.selected = Some(entry.path.clone());
        self.reveal = false;
        if !entry.is_folder {
            cx.emit(TreeEvent::OpenFile(entry.path.clone()));
        } else if self.folders.contains_key(&entry.path) {
            self.close(&entry.path);
        } else {
            self.expand(entry.path.clone(), cx);
        }
        cx.notify();
    }

    /// The visible entries, with their depth.
    fn rows(&self) -> Vec<(usize, Entry)> {
        let mut rows = Vec::new();
        for other in std::iter::once(&self.root).chain(&self.others) {
            let entry = Entry {
                path: other.clone(),
                is_folder: true,
                ignored: false,
            };
            rows.push((0, entry));
            self.add_rows(other, 1, &mut rows);
        }
        rows
    }

    fn add_rows(&self, folder: &Path, depth: usize, rows: &mut Vec<(usize, Entry)>) {
        for entry in self.folders.get(folder).into_iter().flatten() {
            rows.push((depth, entry.clone()));
            if entry.is_folder {
                self.add_rows(&entry.path, depth + 1, rows);
            }
        }
    }

    fn render_row(
        &self,
        index: usize,
        depth: usize,
        entry: &Entry,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let open = self.folders.contains_key(&entry.path);
        let icon = match (entry.is_folder, open) {
            (true, true) => IconName::FolderOpen,
            (true, false) => IconName::FolderClosed,
            (false, _) => IconName::File,
        };
        let name = entry.name();
        let selector = format!("tree-{name}");
        let (clicked, path) = (entry.clone(), entry.path.clone());
        let (tree, is_folder) = (cx.weak_entity(), entry.is_folder);
        // The first folder is where the sessions run, so it stays.
        let is_other = depth == 0 && entry.path != self.root;
        let change = if is_folder {
            self.changed_folders.get(&entry.path)
        } else {
            self.changes.get(&entry.path)
        };
        let mark = change.map(|kind| change_mark(*kind, cx));
        let mark_selector = format!("tree-{}-{name}", if is_folder { "dot" } else { "change" });
        let dragged = DraggedPath {
            path: entry.path.clone(),
            name: name.clone().into(),
        };
        h_flex()
            .id(("tree", index))
            .debug_selector(move || selector)
            .h(px(ROW_HEIGHT))
            .pl(px(12. + INDENT * depth as f32))
            .pr_2()
            .gap_2()
            .text_sm()
            .cursor_pointer()
            .when(entry.ignored, |row| {
                row.text_color(cx.theme().muted_foreground).opacity(0.6)
            })
            .when(self.selected.as_ref() == Some(&entry.path), |row| {
                row.bg(cx.theme().accent)
            })
            .hover(|row| row.bg(cx.theme().accent))
            .on_click(cx.listener(move |this, _, _, cx| this.click(&clicked, cx)))
            .on_drag(dragged, |dragged, _, _, cx| {
                cx.stop_propagation();
                cx.new(|_| dragged.clone())
            })
            .child(
                Icon::new(icon)
                    .xsmall()
                    .text_color(cx.theme().muted_foreground),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .when_some(mark, |label, (_, color, _)| label.text_color(color))
                    .child(name),
            )
            .when(depth == 0 && entry.path == self.root, |row| {
                row.children(self.bot.as_ref().map(|bot| render_bot_badge(bot, cx)))
            })
            .when(is_other, |row| row.child(render_other_badge(cx)))
            .when_some(mark, |row, (letter, color, _)| {
                let mark = div()
                    .debug_selector(move || match is_folder {
                        true => mark_selector,
                        false => format!("{mark_selector}-{letter}"),
                    })
                    .flex_none()
                    .ml_auto();
                row.child(if is_folder {
                    mark.size(px(6.)).mr(px(2.)).rounded_full().bg(color)
                } else {
                    mark.text_xs().text_color(color).child(letter)
                })
            })
            .context_menu(move |menu, _, _| {
                let (reveal, folder, removed) = (path.clone(), path.clone(), path.clone());
                let (tree, remover) = (tree.clone(), tree.clone());
                menu.when(is_folder, |menu| {
                    menu.item(
                        PopupMenuItem::new("Open in terminal").on_click(move |_, _, cx| {
                            let folder = folder.clone();
                            let _ =
                                tree.update(cx, |_, cx| cx.emit(TreeEvent::OpenTerminal(folder)));
                        }),
                    )
                })
                .item(
                    PopupMenuItem::new("Show in file manager")
                        .on_click(move |_, _, cx| cx.reveal_path(&reveal)),
                )
                .when(is_other, |menu| {
                    menu.separator()
                        .item(PopupMenuItem::new("Remove from workspace").on_click(
                            move |_, _, cx| {
                                let folder = removed.clone();
                                let _ = remover
                                    .update(cx, |_, cx| cx.emit(TreeEvent::RemoveFolder(folder)));
                            },
                        ))
                })
            })
    }
}

impl Render for FileTree {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let rows = self.rows();
        let count = rows.len();
        let render_rows = cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
            let visible = range.clone().zip(&rows[range]);
            visible
                .map(|(index, (depth, entry))| {
                    this.render_row(index, *depth, entry, cx).into_any_element()
                })
                .collect::<Vec<_>>()
        });
        let button = |id: &'static str, icon, tooltip: &'static str| {
            Button::new(id).ghost().xsmall().icon(icon).tooltip(tooltip)
        };
        v_flex()
            .debug_selector(|| "file-tree".into())
            .size_full()
            .child(
                h_flex()
                    .justify_end()
                    .px_3()
                    .py_1()
                    .child(
                        div().debug_selector(|| "reveal-active".into()).child(
                            button("reveal-active", IconName::Frame, "Reveal in tree").on_click(
                                cx.listener(|_, _, _, cx| cx.emit(TreeEvent::RevealActive)),
                            ),
                        ),
                    )
                    .child(
                        div().debug_selector(|| "show-ignored".into()).child(
                            button("show-ignored", IconName::Eye, "Show ignored files")
                                .selected(self.show_ignored)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_ignored = !this.show_ignored;
                                    this.refresh(cx);
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(
                        button("refresh-tree", IconName::RefreshCw, "Refresh")
                            .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                    ),
            )
            .children(self.error.clone().map(|error| {
                div()
                    .p_3()
                    .text_sm()
                    .text_color(cx.theme().danger)
                    .child(error)
            }))
            .child(
                uniform_list("files", count, render_rows)
                    .track_scroll(&self.scroll)
                    .flex_1()
                    .min_h_0(),
            )
    }
}

/// What the folder of a file with this change shows: only whether something
/// conflicts, changed, or is just new.
fn folder_change(kind: ChangeKind) -> ChangeKind {
    match kind {
        ChangeKind::Conflicted => ChangeKind::Conflicted,
        ChangeKind::Added | ChangeKind::Untracked => ChangeKind::Untracked,
        ChangeKind::Modified | ChangeKind::Deleted | ChangeKind::Renamed => ChangeKind::Modified,
    }
}

fn urgency(kind: ChangeKind) -> u8 {
    match kind {
        ChangeKind::Conflicted => 2,
        ChangeKind::Modified | ChangeKind::Deleted | ChangeKind::Renamed => 1,
        ChangeKind::Added | ChangeKind::Untracked => 0,
    }
}

/// Marks the own folder of a bot.
fn render_bot_badge(bot: &Bot, cx: &App) -> impl IntoElement {
    badge("bot-folder", cx)
        .pl_0p5()
        .child(bot_avatar(bot, px(14.), cx))
        .child("bot folder")
}

/// Marks a folder that the user added to the project or bot.
fn render_other_badge(cx: &App) -> impl IntoElement {
    badge("other-folder", cx)
        .pl_1p5()
        .child(Icon::new(IconName::Plus).xsmall())
        .child("added folder")
}

fn badge(selector: &'static str, cx: &App) -> Div {
    h_flex()
        .debug_selector(move || selector.into())
        .flex_none()
        .gap_1()
        .pr_1p5()
        .rounded_full()
        .border_1()
        .border_color(cx.theme().border)
        .text_xs()
        .text_color(cx.theme().muted_foreground)
}

//! The Git tab of the right panel: the state of each folder of a project or
//! bot, and below them the changes of the chosen one.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use gpui::{
    App, AppContext as _, Context, Entity, EventEmitter, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::{ActiveTheme as _, h_flex, tooltip::Tooltip, v_flex};

use super::git_panel::{GitEvent, GitPanel};
use crate::adapters::git::ChangeKind;

const ROW_HEIGHT: f32 = 28.;
/// More folders than fit in this height scroll.
const MAX_LIST_HEIGHT: f32 = 6.5 * ROW_HEIGHT;

/// What happened in the panel of `folder`.
pub struct FolderEvent {
    pub folder: PathBuf,
    pub event: GitEvent,
}

struct Folder {
    path: PathBuf,
    panel: Entity<GitPanel>,
    _subscriptions: [Subscription; 2],
}

pub struct GitFolders {
    /// The folder that the sessions run in, and then the others.
    folders: Vec<Folder>,
    /// The folder that the user chose to see.
    chosen: Option<PathBuf>,
}

impl EventEmitter<FolderEvent> for GitFolders {}

impl GitFolders {
    pub fn new(
        root: PathBuf,
        others: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            folders: vec![Self::folder(root, window, cx)],
            chosen: None,
        };
        this.set_others(others, window, cx);
        this
    }

    fn folder(path: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Folder {
        let panel = cx.new(|cx| GitPanel::new(path.clone(), window, cx));
        let folder = path.clone();
        let _subscriptions = [
            cx.subscribe(&panel, move |_, _, event: &GitEvent, cx| {
                cx.emit(FolderEvent {
                    folder: folder.clone(),
                    event: event.clone(),
                });
            }),
            cx.observe(&panel, |_, _, cx| cx.notify()),
        ];
        Folder {
            path,
            panel,
            _subscriptions,
        }
    }

    /// Shows `others` after the first folder; those that stay keep their state.
    pub fn set_others(
        &mut self,
        others: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mut known = self.folders.split_off(1);
        for path in others {
            let index = known.iter().position(|folder| folder.path == path);
            self.folders.push(match index {
                Some(index) => known.remove(index),
                None => Self::folder(path, window, cx),
            });
        }
        cx.notify();
    }

    pub fn refresh(&self, cx: &mut Context<Self>) {
        for folder in &self.folders {
            folder.panel.update(cx, |panel, cx| panel.refresh(cx));
        }
    }

    /// Reads all the folders soon.
    pub fn refresh_soon(&self, cx: &mut Context<Self>) {
        for folder in &self.folders {
            folder.panel.update(cx, |panel, cx| panel.refresh_soon(cx));
        }
    }

    pub fn refresh_folder(&self, path: &Path, cx: &mut Context<Self>) {
        for folder in self.folders.iter().filter(|folder| folder.path == path) {
            folder.panel.update(cx, |panel, cx| panel.refresh_soon(cx));
        }
    }

    /// The changed files of all the folders.
    pub fn changed_paths(&self, cx: &App) -> HashMap<PathBuf, ChangeKind> {
        (self.folders.iter())
            .flat_map(|folder| folder.panel.read(cx).changed_paths())
            .collect()
    }

    /// The folder whose changes show: the chosen one, or else the first in a
    /// repository.
    fn shown(&self, cx: &Context<Self>) -> &Folder {
        let chosen = self.chosen.as_ref();
        (self.folders.iter())
            .find(|folder| Some(&folder.path) == chosen)
            .or_else(|| (self.folders.iter()).find(|folder| folder.panel.read(cx).head().is_some()))
            .unwrap_or(&self.folders[0])
    }

    fn render_folder(&self, index: usize, shown: bool, cx: &Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let folder = &self.folders[index];
        let name = (folder.path.file_name().unwrap_or(folder.path.as_os_str()))
            .to_string_lossy()
            .into_owned();
        let panel = folder.panel.read(cx);
        let count = panel.changed_files();
        let is_repository = panel.head().is_some();
        let state: SharedString = match panel.head() {
            Some(head) => head.to_owned().into(),
            None => panel.problem(),
        };
        let selector = format!("git-folder-{name}");
        let count_selector = format!("git-count-{name}-{count}");
        let whole = SharedString::from(folder.path.display().to_string());
        let chosen = folder.path.clone();
        h_flex()
            .id(("git-folder", index))
            .debug_selector(move || selector)
            .h(px(ROW_HEIGHT))
            .flex_none()
            .px_3()
            .gap_2()
            .text_sm()
            .cursor_pointer()
            .when(shown, |row| row.bg(theme.accent))
            .hover(|row| row.bg(theme.accent))
            .tooltip(move |window, cx| Tooltip::new(whole.clone()).build(window, cx))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.chosen = Some(chosen.clone());
                cx.notify();
            }))
            .child(div().flex_none().max_w(px(180.)).truncate().child(name))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(state),
            )
            .when(is_repository, |row| {
                let color = match count {
                    0 => theme.muted_foreground,
                    _ => theme.warning,
                };
                row.child(
                    div()
                        .debug_selector(move || count_selector)
                        .flex_none()
                        .text_xs()
                        .text_color(color)
                        .child(count.to_string()),
                )
            })
    }
}

impl Render for GitFolders {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown(cx);
        let (path, panel) = (shown.path.clone(), shown.panel.clone());
        let rows: Vec<_> = (0..self.folders.len())
            .map(|index| self.render_folder(index, self.folders[index].path == path, cx))
            .collect();
        v_flex()
            .size_full()
            // One folder needs no list.
            .when(rows.len() > 1, |view| {
                view.child(
                    v_flex()
                        .id("git-folders")
                        .debug_selector(|| "git-folders".into())
                        .flex_none()
                        .max_h(px(MAX_LIST_HEIGHT))
                        .overflow_y_scroll()
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .children(rows),
                )
            })
            .child(div().flex_1().min_h_0().child(panel))
    }
}

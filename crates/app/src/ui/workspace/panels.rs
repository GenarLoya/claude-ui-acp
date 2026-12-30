//! The right panel, which follows the active project.

use std::path::{Path, PathBuf};

use domain::state::{self, Owner, RightTab, Section, SettingsPage};
use futures::StreamExt as _;
use gpui::{
    AppContext as _, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, Styled as _, Subscription, Task, Window, div, prelude::FluentBuilder as _, px,
};
use gpui_component::{
    ActiveTheme as _, Selectable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};
use ignore::gitignore::Gitignore;

use super::Workspace;
use crate::{
    adapters::{git, watch::watch},
    ui::{
        agents_panel::{AgentsEvent, AgentsPanel},
        file_tree::{FileTree, TreeEvent},
        git_folders::{FolderEvent, GitFolders},
        git_panel::GitEvent,
    },
};

pub(super) struct ProjectPanels {
    pub(super) git: Entity<GitFolders>,
    pub(super) files: Entity<FileTree>,
    _subscriptions: [Subscription; 3],
}

/// Follows the changes on disk in the active project.
pub(super) struct ProjectWatch {
    folder: PathBuf,
    _task: Task<()>,
    /// Follow its other folders that are in a repository.
    others: Vec<(PathBuf, Task<()>)>,
}

impl Workspace {
    /// The folder that the right panel shows: that of the focused tab.
    pub(super) fn active_folder(&self) -> Option<PathBuf> {
        match self.active_tab() {
            Some(state::Tab::Chat { owner, .. }) => self.folder(owner),
            Some(
                state::Tab::File { project, .. }
                | state::Tab::Diff { project, .. }
                | state::Tab::Terminal {
                    folder: project, ..
                },
            ) => Some(project.clone()),
            None => match self.state.layout.section {
                Section::Projects => self.state.layout.project.clone(),
                Section::Bots => self.folder(&Owner::Bot(self.state.layout.bot.clone()?)),
            },
        }
    }

    pub(super) fn update_active_project(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let project = self.state.layout.project.clone();
        self.agents
            .update(cx, |agents, cx| agents.set_project(project.as_deref(), cx));
        // The project's page goes with the project.
        if project.is_none() && self.state.layout.settings_page == SettingsPage::Project {
            self.state.layout.settings_page = SettingsPage::Notifications;
            let page = SettingsPage::Notifications;
            self.settings
                .update(cx, |settings, cx| settings.show(page, cx));
        }
        let folder = self.active_folder();
        if self.watch.as_ref().map(|watch| &watch.folder) == folder.as_ref() {
            return;
        }
        self.watch = folder.as_ref().map(|folder| ProjectWatch {
            folder: folder.clone(),
            _task: watch_folder(folder.clone(), folder.clone(), cx),
            others: Vec::new(),
        });
        self.watch_others(cx);
        let Some(folder) = folder else { return };
        if let Some(panels) = self.project_panels.get(&folder) {
            // Nothing watched them while another project was active.
            panels.git.update(cx, |git, cx| git.refresh(cx));
            panels.files.update(cx, |files, cx| files.refresh(cx));
            return;
        }
        let (others, bot) = (self.other_folders(&folder), self.bot_of(&folder));
        let git = cx.new(|cx| GitFolders::new(folder.clone(), others.clone(), window, cx));
        let files = cx.new(|cx| {
            let mut files = FileTree::new(folder.clone(), cx);
            files.set_others(others, cx);
            files.set_bot(bot, cx);
            files
        });
        let (git_folder, tree_folder) = (folder.clone(), folder.clone());
        let marked = files.downgrade();
        let subscriptions = [
            cx.observe(&git, move |_, git, cx| {
                let changes = git.read(cx).changed_paths(cx);
                // The tree is gone when its project was removed.
                let _ = marked.update(cx, |files, cx| files.set_changes(changes, cx));
            }),
            cx.subscribe_in(
                &git,
                window,
                move |this, _, FolderEvent { folder, event }, window, cx| match event {
                    GitEvent::OpenDiff { path, staged } => {
                        let tab = state::Tab::Diff {
                            project: git_folder.clone(),
                            repository: (*folder != git_folder).then(|| folder.clone()),
                            path: path.clone(),
                            staged: *staged,
                        };
                        this.open_tab(tab, window, cx);
                    }
                    GitEvent::Failed(error) => this.notice(error.clone(), cx),
                },
            ),
            cx.subscribe_in(
                &files,
                window,
                move |this, _, event, window, cx| match event {
                    TreeEvent::OpenFile(path) => {
                        this.open_file(tree_folder.clone(), path.clone(), window, cx);
                    }
                    TreeEvent::RevealActive => this.reveal_active_file(cx),
                    TreeEvent::OpenTerminal(folder) => {
                        this.open_terminal(tree_folder.clone(), folder, window, cx);
                    }
                    TreeEvent::RemoveFolder(folder) => {
                        // The tree shows those of all that run in its folder.
                        for owner in this.known_owners() {
                            if this.folder(&owner).as_ref() == Some(&tree_folder) {
                                this.remove_folder(&owner, folder, window, cx);
                            }
                        }
                    }
                },
            ),
        ];
        self.project_panels.insert(
            folder,
            ProjectPanels {
                git,
                files,
                _subscriptions: subscriptions,
            },
        );
    }

    /// The other folders of the projects and bots that run in `folder`.
    fn other_folders(&self, folder: &Path) -> Vec<PathBuf> {
        let mut others: Vec<PathBuf> = Vec::new();
        for owner in self.known_owners() {
            if self.folder(&owner).as_deref() != Some(folder) {
                continue;
            }
            for other in self.state.folders(&owner) {
                if !others.contains(other) {
                    others.push(other.clone());
                }
            }
        }
        others
    }

    /// The bot whose own folder `folder` is.
    fn bot_of(&self, folder: &Path) -> Option<state::Bot> {
        (self.state.bots.iter())
            .find(|bot| bot.folder == folder)
            .cloned()
    }

    /// Follows the other folders of the active project, and only those.
    fn watch_others(&mut self, cx: &mut Context<Self>) {
        let Some(project) = self.watch.as_ref().map(|watch| watch.folder.clone()) else {
            return;
        };
        let folders = self.other_folders(&project);
        let Some(watch) = &mut self.watch else { return };
        watch.others.retain(|(folder, _)| folders.contains(folder));
        for folder in folders {
            if !watch.others.iter().any(|(watched, _)| *watched == folder) {
                let task = watch_folder(project.clone(), folder.clone(), cx);
                watch.others.push((folder, task));
            }
        }
    }

    /// Shows the other folders of `owner`, and its bot, in its panels.
    pub(super) fn update_other_folders(
        &mut self,
        owner: &Owner,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(folder) = self.folder(owner) else {
            return;
        };
        if let Some(panels) = self.project_panels.get(&folder) {
            let (others, bot) = (self.other_folders(&folder), self.bot_of(&folder));
            panels
                .git
                .update(cx, |git, cx| git.set_others(others.clone(), window, cx));
            panels.files.update(cx, |files, cx| {
                files.set_others(others, cx);
                files.set_bot(bot, cx);
            });
        }
        self.watch_others(cx);
    }

    pub(super) fn follow_agents(
        agents: &Entity<AgentsPanel>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Subscription {
        cx.subscribe_in(agents, window, |this, _, event, window, cx| {
            let AgentsEvent::OpenFile(path) = event;
            // The user's own definitions are in no project.
            let project = this
                .active_folder()
                .or_else(|| path.parent().map(Path::to_owned))
                .unwrap_or_default();
            this.open_file(project, path.clone(), window, cx);
        })
    }

    pub(super) fn reveal_active_file(&mut self, cx: &mut Context<Self>) {
        let Some(state::Tab::File { project, path }) = self.active_tab().cloned() else {
            return self.notice("Focus a file tab to reveal its file", cx);
        };
        let Some(panels) = self.project_panels.get(&project) else {
            return;
        };
        panels.files.update(cx, |files, cx| files.reveal(&path, cx));
        self.state.layout.right_tab = RightTab::Files;
        self.state.layout.right_visible = true;
        self.save(cx);
    }

    /// Something changed in `folder`, which is that of `project` or another
    /// one that it has.
    fn project_changed(
        &mut self,
        project: &Path,
        folder: &Path,
        paths: &[PathBuf],
        git: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(panels) = self.project_panels.get(project) else {
            return;
        };
        panels
            .files
            .update(cx, |files, cx| files.changed(paths, cx));
        if git {
            panels
                .git
                .update(cx, |git, cx| git.refresh_folder(folder, cx));
            for ((repository, ..), diff) in &self.diffs {
                if repository == folder {
                    diff.update(cx, |diff, cx| diff.refresh(cx));
                }
            }
        }
    }

    pub(super) fn render_right_panel(&self, cx: &Context<Self>) -> impl IntoElement {
        let right_tab = self.state.layout.right_tab;
        let panels = self
            .active_folder()
            .and_then(|folder| self.project_panels.get(&folder));
        let content = panels.map(|panels| match right_tab {
            RightTab::Git => panels.git.clone().into_any_element(),
            RightTab::Files => panels.files.clone().into_any_element(),
        });
        let theme = cx.theme();
        let choice = |tab: RightTab, label: &'static str| {
            let id = SharedString::from(format!("right-{label}"));
            let selector = id.to_string();
            div().debug_selector(move || selector).child(
                Button::new(id)
                    .xsmall()
                    .label(label)
                    .when(right_tab == tab, |button| button.selected(true))
                    .when(right_tab != tab, |button| button.ghost())
                    .on_click(cx.listener(move |this, _, _, cx| this.choose_right(tab, cx))),
            )
        };
        // A card that floats over the window's background.
        v_flex()
            .debug_selector(|| "right-panel".into())
            .size_full()
            .p_2()
            .child(
                v_flex()
                    .size_full()
                    .overflow_hidden()
                    .border_1()
                    .border_color(theme.border)
                    .rounded(px(10.))
                    .bg(theme.sidebar)
                    .shadow_lg()
                    .child(
                        h_flex()
                            .gap_1()
                            .p_1p5()
                            .border_b_1()
                            .border_color(theme.border)
                            .child(choice(RightTab::Git, "Git"))
                            .child(choice(RightTab::Files, "Files")),
                    )
                    .child(div().flex_1().min_h_0().children(content.or_else(|| {
                        let text = div()
                            .p_3()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child("No active project");
                        Some(text.into_any_element())
                    }))),
            )
    }
}

/// Whether the Git panel can show something else after `path` changed.
fn concerns_git(path: &Path, folder: &Path, ignored: &Gitignore) -> bool {
    let Ok(relative) = path.strip_prefix(folder) else {
        return true;
    };
    match relative.strip_prefix(".git") {
        // Objects and locks change much more often than what they lead to.
        Ok(inside) => {
            inside == Path::new("index")
                || inside == Path::new("HEAD")
                || inside.starts_with("refs")
        }
        Err(_) => !ignored
            .matched_path_or_any_parents(relative, false)
            .is_ignore(),
    }
}

/// Follows `folder`, which is that of `project` or another one that it has. The
/// others can be as large as a home folder, so only repositories are followed.
fn watch_folder(project: PathBuf, watched: PathBuf, cx: &mut Context<Workspace>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let started = cx
            .background_spawn({
                let (folder, is_other) = (watched.clone(), watched != project);
                // Large folders take a while.
                async move {
                    if is_other && !git::is_repository(&folder) {
                        return None;
                    }
                    let (ignored, _) = Gitignore::new(folder.join(".gitignore"));
                    Some(watch(&folder, true).map(|started| (started, ignored)))
                }
            })
            .await;
        let Some(started) = started else { return };
        let ((_watch, mut changes), ignored) = match started {
            Ok(started) => started,
            Err(error) => {
                let message = format!("Changes in {} do not show: {error}", watched.display());
                // The window is closing if this fails.
                let _ = this.update(cx, |this, cx| this.notice(message, cx));
                return;
            }
        };
        while let Some(mut paths) = changes.next().await {
            while let Ok(more) = changes.try_recv() {
                paths.extend(more);
            }
            let git = paths
                .iter()
                .any(|path| concerns_git(path, &watched, &ignored));
            let changed = |this: &mut Workspace, cx: &mut Context<Workspace>| {
                this.project_changed(&project, &watched, &paths, git, cx);
            };
            if this.update(cx, changed).is_err() {
                return;
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use ignore::gitignore::GitignoreBuilder;

    use super::*;

    #[test]
    fn only_some_changes_concern_git() {
        let mut builder = GitignoreBuilder::new("/p");
        builder.add_line(None, "target/").unwrap();
        builder.add_line(None, "*.log").unwrap();
        let ignored = builder.build().unwrap();
        let concerns = |path: &str| concerns_git(Path::new(path), Path::new("/p"), &ignored);
        for path in [
            "/p/src/a.rs",
            "/p/.git/index",
            "/p/.git/HEAD",
            "/p/.git/refs/heads/main",
        ] {
            assert!(concerns(path), "{path}");
        }
        for path in [
            "/p/target/debug/a",
            "/p/a.log",
            "/p/.git/index.lock",
            "/p/.git/objects/ab/c",
        ] {
            assert!(!concerns(path), "{path}");
        }
    }
}

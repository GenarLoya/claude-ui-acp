//! The dialogs that the sidebar and the status bar open.

use std::path::{Path, PathBuf};

use domain::state::{LeftTab, Owner, Project, Space};
use gpui::{AppContext as _, Context, PathPromptOptions, Window};

use super::Workspace;
use crate::ui::{
    bot_form::BotForm,
    dialogs::{confirm, open_form},
};

impl Workspace {
    pub(super) fn pick_project(&self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Add project".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = paths.await;
            // The window is closing if this fails.
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(Ok(Some(paths))) => {
                    for path in paths {
                        this.add_project(path, window, cx);
                    }
                }
                Ok(Err(error)) => {
                    this.notice(format!("Cannot open the folder picker: {error}"), cx);
                }
                Ok(Ok(None)) | Err(_) => {}
            });
        })
        .detach();
    }

    /// Lets the user choose other folders for `owner`'s sessions.
    pub(super) fn pick_folders(&self, owner: Owner, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: Some("Add folder".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = paths.await;
            // The window is closing if this fails.
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(Ok(Some(paths))) => this.add_folders(&owner, paths, window, cx),
                Ok(Err(error)) => {
                    this.notice(format!("Cannot open the folder picker: {error}"), cx);
                }
                Ok(Ok(None)) | Err(_) => {}
            });
        })
        .detach();
    }

    /// New sessions of `owner` reach `paths` too, and list their files after `@`.
    pub(super) fn add_folders(
        &mut self,
        owner: &Owner,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for path in paths {
            self.state.add_folder(owner, path);
        }
        self.update_other_folders(owner, window, cx);
        self.save(cx);
        cx.notify();
    }

    pub(super) fn remove_folder(
        &mut self,
        owner: &Owner,
        path: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.state.remove_folder(owner, path);
        self.update_other_folders(owner, window, cx);
        self.save(cx);
        cx.notify();
    }

    /// Adds a folder, or selects the project that it already is.
    pub fn add_project(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.state.add_project(&path) {
            self.read_past_sessions(vec![Owner::Project(path.clone())], cx);
        }
        self.select_project(path, window, cx);
    }

    pub(super) fn select_project(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.collapsed.remove(&Owner::Project(path.clone()));
        self.check_folders();
        self.show_project(path, window, cx);
    }

    /// Shows the Projects section with the tabs of the project at `path`.
    pub(super) fn show_project(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_section(LeftTab::Projects, window, cx);
        self.state.layout.show_space(Space::Project(path));
        self.tab_changed(window, cx);
        self.save(cx);
    }

    pub(super) fn ask_remove_project(
        &self,
        project: &Project,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let owner = Owner::Project(project.path.clone());
        let title = format!("Remove {}?", project.name());
        let description = "Its folder and its Claude Code history stay on disk.";
        self.ask_remove(owner, title, description, "Remove", window, cx);
    }

    pub(super) fn ask_remove_bot(&self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let owner = Owner::Bot(id.to_owned());
        let title = format!("Delete {}?", self.owner_name(&owner));
        let description = "This also stops its session. The files in its folder stay.";
        self.ask_remove(owner, title, description, "Delete", window, cx);
    }

    fn ask_remove(
        &self,
        owner: Owner,
        title: String,
        description: &str,
        ok: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let this = cx.entity();
        confirm(
            title,
            description.to_owned(),
            ok,
            window,
            cx,
            move |window, cx| {
                this.update(cx, |this, cx| this.remove(&owner, window, cx));
            },
        );
    }

    fn remove(&mut self, owner: &Owner, window: &mut Window, cx: &mut Context<Self>) {
        // Dropping a session stops its adapter.
        self.chats.retain(|chat| chat.owner != *owner);
        match owner {
            Owner::Project(path) => {
                self.state.remove_project(path);
                self.project_panels.remove(path);
            }
            Owner::Bot(id) => {
                self.state.remove_bot(id);
            }
        }
        self.tab_changed(window, cx);
        self.save(cx);
    }

    /// Creates a bot, or edits the one with `id`.
    pub(super) fn edit_bot(&self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity();
        let title = if id.is_some() { "Edit bot" } else { "New bot" };
        let bot = id.as_deref().and_then(|id| self.state.bot(id)).cloned();
        let models = self.models.clone();
        let home = self.services.home.clone();
        let form = cx.new(|cx| {
            let save = move |draft, window: &mut Window, cx: &mut gpui::App| {
                this.update(cx, |this, cx| {
                    let id = this
                        .state
                        .save_bot(id.as_deref(), draft)
                        .map_err(|e| e.to_string())?;
                    let owner = Owner::Bot(id);
                    this.update_other_folders(&owner, window, cx);
                    this.update_chat_avatars(&owner, cx);
                    this.read_past_sessions(vec![owner], cx);
                    this.check_folders();
                    this.save(cx);
                    Ok(())
                })
            };
            BotForm::new(bot.as_ref(), models, home, save, window, cx)
        });
        open_form(title, form, window, cx);
    }

    /// Asks before unsaved files are lost, and then closes the window itself.
    pub(super) fn may_close_window(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let unsaved = self.unsaved_files(cx) + self.unsaved_boards(cx);
        if unsaved == 0 {
            return true;
        }
        let title = match unsaved {
            1 => "Close without saving 1 file?".to_owned(),
            unsaved => format!("Close without saving {unsaved} files?"),
        };
        let description = "Your unsaved changes will be lost.";
        confirm(title, description, "Close", window, cx, |window, _| {
            window.remove_window()
        });
        false
    }
}

//! Adding and removing projects. Neither touches the folder itself.

use std::path::Path;

use crate::state::{AppState, Owner, Project, Tab};

impl Project {
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or(self.path.as_os_str())
            .to_string_lossy()
            .into_owned()
    }

    pub fn is_archived(&self, session: &str) -> bool {
        self.archived.iter().any(|archived| archived == session)
    }

    /// Moves `session` into or out of the archived sessions.
    pub fn set_archived(&mut self, session: &str, archived: bool) {
        self.archived.retain(|it| it != session);
        if archived {
            self.archived.push(session.to_owned());
        }
    }
}

impl AppState {
    /// Returns whether the folder was not a project yet.
    pub fn add_project(&mut self, path: &Path) -> bool {
        let is_new = !self.projects.iter().any(|project| project.path == path);
        if is_new {
            self.projects.push(Project {
                path: path.to_owned(),
                muted: false,
                account: None,
                archived: Vec::new(),
                folders: Vec::new(),
            });
        }
        is_new
    }

    /// Also closes the project's tabs.
    pub fn remove_project(&mut self, path: &Path) {
        self.projects.retain(|project| project.path != path);
        if self.layout.project.as_deref() == Some(path) {
            self.layout.project = None;
        }
        let owner = Owner::Project(path.to_owned());
        self.layout.retain_all_tabs(|tab| match tab {
            Tab::Chat { owner: of, .. } => *of != owner,
            Tab::File { project, .. }
            | Tab::Diff { project, .. }
            | Tab::Terminal {
                folder: project, ..
            } => project != path,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_is_added_once() {
        let mut state = AppState::default();
        assert!(state.add_project(Path::new("/work/app")));
        assert!(!state.add_project(Path::new("/work/app")));
        assert!(state.add_project(Path::new("/other/app")));
        assert_eq!(state.projects.len(), 2);
        assert_eq!(state.projects[0].name(), "app");
    }

    #[test]
    fn archives_a_session_once() {
        let mut state = AppState::default();
        state.add_project(Path::new("/a"));
        let project = &mut state.projects[0];
        project.set_archived("s1", true);
        project.set_archived("s1", true);
        project.set_archived("s2", true);
        assert_eq!(project.archived, ["s1", "s2"]);
        assert!(project.is_archived("s1"));

        project.set_archived("s1", false);
        assert!(!project.is_archived("s1"));
        assert_eq!(project.archived, ["s2"]);
    }

    #[test]
    fn removing_a_project_closes_only_its_tabs() {
        let mut state = AppState::default();
        for path in ["/a", "/b"] {
            state.add_project(Path::new(path));
            let owner = Owner::Project(path.into());
            state.layout.open_tab(Tab::Chat {
                owner,
                session_id: path.into(),
            });
            state.layout.open_tab(Tab::File {
                project: path.into(),
                path: "/x".into(),
            });
        }
        state.remove_project(Path::new("/a"));
        assert_eq!(state.projects.len(), 1);
        assert_eq!(state.layout.tabs.len(), 2);
        assert_eq!(state.layout.active_tab, Some(1));
    }
}

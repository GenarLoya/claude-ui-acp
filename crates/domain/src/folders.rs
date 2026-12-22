//! The other folders of a project or bot, which its sessions reach besides
//! the one they run in.

use std::path::{Path, PathBuf};

use crate::state::{AppState, Owner};

impl AppState {
    /// The other folders of `owner`, in the order they were added.
    pub fn folders(&self, owner: &Owner) -> &[PathBuf] {
        match owner {
            Owner::Project(path) => (self.projects.iter())
                .find(|project| project.path == *path)
                .map_or(&[], |project| &project.folders),
            Owner::Bot(id) => self.bot(id).map_or(&[], |bot| &bot.folders),
        }
    }

    /// Returns whether `folder` was added: the one the sessions run in, and a
    /// folder already there, are not.
    pub fn add_folder(&mut self, owner: &Owner, folder: PathBuf) -> bool {
        let Some((main, folders)) = self.folders_mut(owner) else {
            return false;
        };
        let is_new = folder != main && !folders.contains(&folder);
        if is_new {
            folders.push(folder);
        }
        is_new
    }

    pub fn remove_folder(&mut self, owner: &Owner, folder: &Path) {
        if let Some((_, folders)) = self.folders_mut(owner) {
            folders.retain(|it| it != folder);
        }
    }

    /// The folder that the sessions run in, and the others.
    fn folders_mut(&mut self, owner: &Owner) -> Option<(PathBuf, &mut Vec<PathBuf>)> {
        match owner {
            Owner::Project(path) => (self.projects.iter_mut())
                .find(|project| project.path == *path)
                .map(|project| (project.path.clone(), &mut project.folders)),
            Owner::Bot(id) => {
                let bot = self.bot_mut(id)?;
                Some((bot.folder.clone(), &mut bot.folders))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_gets_other_folders_once() {
        let mut state = AppState::default();
        state.add_project(Path::new("/work/app"));
        let owner = Owner::Project("/work/app".into());
        assert!(state.add_folder(&owner, "/work/docs".into()));
        assert!(!state.add_folder(&owner, "/work/docs".into()), "once");
        assert!(!state.add_folder(&owner, "/work/app".into()), "not its own");
        assert!(state.add_folder(&owner, "/work/lib".into()));
        assert_eq!(
            state.folders(&owner),
            [PathBuf::from("/work/docs"), "/work/lib".into()]
        );

        state.remove_folder(&owner, Path::new("/work/docs"));
        assert_eq!(state.folders(&owner), [PathBuf::from("/work/lib")]);
        let unknown = Owner::Bot("none".into());
        assert!(!state.add_folder(&unknown, "/x".into()));
        assert!(state.folders(&unknown).is_empty());
    }
}

//! Claude accounts: each is a folder of Claude Code's configuration with its
//! own login, which shares the rest with `~/.claude`. Projects and bots
//! choose one.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{
    bot::next_id,
    state::{AppState, Owner, Settings},
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub name: String,
    /// What Claude Code gets as `CLAUDE_CONFIG_DIR`.
    pub folder: PathBuf,
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum AccountError {
    #[error("The account needs a name")]
    NoName,
    #[error("The account needs a folder")]
    NoFolder,
}

impl Settings {
    pub fn account(&self, id: &str) -> Option<&Account> {
        self.accounts.iter().find(|account| account.id == id)
    }

    /// Adds an account, or edits the one with `id`. Returns its id.
    pub fn save_account(
        &mut self,
        id: Option<&str>,
        name: &str,
        folder: PathBuf,
    ) -> Result<String, AccountError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(AccountError::NoName);
        }
        if folder.as_os_str().is_empty() {
            return Err(AccountError::NoFolder);
        }
        let accounts = &mut self.accounts;
        if let Some(account) = id.and_then(|id| accounts.iter_mut().find(|a| a.id == id)) {
            account.name = name.to_owned();
            account.folder = folder;
            return Ok(account.id.clone());
        }
        let id = self.next_account_id();
        self.accounts.push(Account {
            id: id.clone(),
            name: name.to_owned(),
            folder,
        });
        Ok(id)
    }

    /// The id that the next account gets, such as `account-2`.
    pub fn next_account_id(&self) -> String {
        next_id("account", self.accounts.iter().map(|a| a.id.as_str()))
    }

    /// Removes the account, also as the default. Its folder stays.
    pub fn remove_account(&mut self, id: &str) {
        self.accounts.retain(|account| account.id != id);
        if self.default_account.as_deref() == Some(id) {
            self.default_account = None;
        }
    }

    pub fn set_default_account(&mut self, account: Option<String>) {
        self.default_account = account.filter(|id| self.account(id).is_some());
    }
}

impl AppState {
    /// The account that `owner`'s sessions use: its own, else the default.
    /// `None` is the one Claude Code uses on its own.
    pub fn account_of(&self, owner: &Owner) -> Option<&Account> {
        self.chosen_account(owner)
            .or(self.settings.default_account.as_deref())
            .and_then(|id| self.settings.account(id))
    }

    /// The account that `owner` chose, `None` for the default.
    pub fn chosen_account(&self, owner: &Owner) -> Option<&str> {
        match owner {
            Owner::Project(path) => self
                .projects
                .iter()
                .find(|project| &project.path == path)
                .and_then(|project| project.account.as_deref()),
            Owner::Bot(id) => self.bot(id).and_then(|bot| bot.account.as_deref()),
        }
    }

    /// Makes `owner` use `account`, or the default one.
    pub fn set_account(&mut self, owner: &Owner, account: Option<String>) {
        let account = account.filter(|id| self.settings.account(id).is_some());
        match owner {
            Owner::Project(path) => {
                if let Some(project) = self.projects.iter_mut().find(|p| &p.path == path) {
                    project.account = account;
                }
            }
            Owner::Bot(id) => {
                if let Some(bot) = self.bot_mut(id) {
                    bot.account = account;
                }
            }
        }
    }

    /// Takes new settings; who used a removed account goes back to the default.
    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = settings;
        let settings = &self.settings;
        let gone = |account: &mut Option<String>| {
            if account
                .as_deref()
                .is_some_and(|id| settings.account(id).is_none())
            {
                *account = None;
            }
        };
        self.projects.iter_mut().for_each(|p| gone(&mut p.account));
        self.bots.iter_mut().for_each(|b| gone(&mut b.account));
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn owners_use_their_account_else_the_default() {
        let mut state = AppState::default();
        state.add_project(Path::new("/work/a"));
        state.add_project(Path::new("/work/b"));
        let (a, b) = (
            Owner::Project("/work/a".into()),
            Owner::Project("/work/b".into()),
        );
        assert_eq!(state.account_of(&a), None, "Claude Code's own");

        let mut settings = state.settings.clone();
        let work = settings
            .save_account(None, " Work ", "/cfg/work".into())
            .unwrap();
        let home = settings
            .save_account(None, "Home", "/cfg/home".into())
            .unwrap();
        assert_eq!((work.as_str(), home.as_str()), ("account-1", "account-2"));
        settings.set_default_account(Some(work.clone()));
        state.set_settings(settings);
        state.set_account(&b, Some(home.clone()));
        state.set_account(&a, Some("missing".into()));
        assert_eq!(state.account_of(&a).unwrap().name, "Work");
        assert_eq!(state.account_of(&b).unwrap().folder, Path::new("/cfg/home"));
        assert_eq!(state.chosen_account(&a), None);

        let mut settings = state.settings.clone();
        settings.remove_account(&home);
        state.set_settings(settings.clone());
        assert_eq!(state.chosen_account(&b), None, "back to the default");
        assert_eq!(state.account_of(&b).unwrap().name, "Work");
        settings.remove_account(&work);
        state.set_settings(settings);
        assert_eq!(state.account_of(&b), None);
    }

    #[test]
    fn an_account_needs_a_name_and_a_folder() {
        let mut state = Settings::default();
        assert_eq!(
            state.save_account(None, " ", "/cfg".into()),
            Err(AccountError::NoName)
        );
        assert_eq!(
            state.save_account(None, "Work", PathBuf::new()),
            Err(AccountError::NoFolder)
        );
        let id = state.save_account(None, "Work", "/cfg".into()).unwrap();
        state
            .save_account(Some(&id), "Job", "/cfg2".into())
            .unwrap();
        assert_eq!(state.accounts.len(), 1);
        assert_eq!(state.account(&id).unwrap().name, "Job");
    }
}

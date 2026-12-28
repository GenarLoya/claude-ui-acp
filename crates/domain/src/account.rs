//! Claude accounts: each is a folder of Claude Code's configuration with its
//! own login, which shares the rest with `~/.claude`. Projects and bots
//! choose one.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{
    bot::next_id,
    state::{AppState, Settings},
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
    /// The account that every session uses: the default one. `None` is the
    /// one Claude Code uses on its own.
    pub fn account(&self) -> Option<&Account> {
        (self.settings.default_account.as_deref()).and_then(|id| self.settings.account(id))
    }

    pub fn set_settings(&mut self, settings: Settings) {
        self.settings = settings;
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn every_session_uses_the_default_account() {
        let mut state = AppState::default();
        assert_eq!(state.account(), None, "Claude Code's own");
        let mut settings = state.settings.clone();
        let work = settings
            .save_account(None, " Work ", "/cfg/work".into())
            .unwrap();
        settings.set_default_account(Some(work.clone()));
        state.set_settings(settings.clone());
        assert_eq!(state.account().unwrap().folder, Path::new("/cfg/work"));
        settings.remove_account(&work);
        state.set_settings(settings);
        assert_eq!(state.account(), None);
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

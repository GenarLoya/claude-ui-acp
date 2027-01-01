//! The app's way to Claude Code, which tests replace.

use std::path::PathBuf;

use agent_client_protocol::AcpAgentConfig;
use futures::{FutureExt as _, future::BoxFuture};
use gpui::{App, AppContext as _, Entity};

use crate::{
    adapters::acp::{self, Failure, History, Start, adapter_command},
    session::Session,
};

/// How to run Claude Code for a project or bot.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Launch {
    /// The adapter path in the settings, if any.
    pub adapter: Option<PathBuf>,
    /// The folder of the account's configuration; `None` is the one Claude
    /// Code uses on its own.
    pub account: Option<PathBuf>,
    /// Other folders that the sessions reach besides the one they run in.
    pub folders: Vec<PathBuf>,
    /// Whether Claude may use the app's own tools.
    pub app_tools: bool,
}

/// The variable that points Claude Code at an account's configuration.
const CONFIG_DIR: &str = "CLAUDE_CONFIG_DIR";

pub trait Claude {
    fn open(&self, launch: &Launch, cwd: PathBuf, start: Start, cx: &mut App) -> Entity<Session>;

    fn past_sessions(
        &self,
        launch: &Launch,
        folders: Vec<PathBuf>,
    ) -> BoxFuture<'static, Result<History, Failure>>;

    /// Goes on with a session whose connection broke.
    fn reconnect(&self, launch: &Launch, session: &Entity<Session>, start: Start, cx: &mut App);

    /// Renames a session that does not run here.
    fn rename(
        &self,
        launch: &Launch,
        session_id: String,
        title: String,
    ) -> BoxFuture<'static, Result<(), Failure>>;

    /// Deletes the history of a session that does not run any more.
    fn delete(
        &self,
        launch: &Launch,
        session_id: String,
    ) -> BoxFuture<'static, Result<(), Failure>>;

    /// What to run in a terminal to log in.
    fn login_command(&self, launch: &Launch) -> String {
        // The adapter brings its own Claude Code.
        let login = format!(
            "{} --cli auth login --claudeai",
            acp::command_line(&adapter_config(launch))
        );
        match &launch.account {
            None => login,
            Some(folder) if cfg!(windows) => {
                format!("$env:{CONFIG_DIR} = '{}'; {login}", folder.display())
            }
            Some(folder) => format!("{CONFIG_DIR}='{}' {login}", folder.display()),
        }
    }
}

pub struct AcpClaude;

fn adapter_config(launch: &Launch) -> AcpAgentConfig {
    let config = adapter_command(
        launch.adapter.as_deref(),
        std::env::var_os("PATH").as_deref(),
    );
    match &launch.account {
        Some(folder) => config.env(CONFIG_DIR, folder.display().to_string()),
        None => config,
    }
}

impl Claude for AcpClaude {
    fn open(&self, launch: &Launch, cwd: PathBuf, start: Start, cx: &mut App) -> Entity<Session> {
        let adapter = adapter_config(launch);
        cx.new(|cx| {
            Session::open(
                adapter,
                cwd,
                launch.folders.clone(),
                start,
                launch.app_tools,
                cx,
            )
        })
    }

    fn past_sessions(
        &self,
        launch: &Launch,
        folders: Vec<PathBuf>,
    ) -> BoxFuture<'static, Result<History, Failure>> {
        acp::list_sessions(adapter_config(launch), folders).boxed()
    }

    fn reconnect(&self, launch: &Launch, session: &Entity<Session>, start: Start, cx: &mut App) {
        let adapter = adapter_config(launch);
        let (folders, app_tools) = (launch.folders.clone(), launch.app_tools);
        session.update(cx, |session, cx| {
            session.reconnect(adapter, folders, start, app_tools, cx)
        });
    }

    fn rename(
        &self,
        launch: &Launch,
        session_id: String,
        title: String,
    ) -> BoxFuture<'static, Result<(), Failure>> {
        acp::rename_session(adapter_config(launch), session_id, title).boxed()
    }

    fn delete(
        &self,
        launch: &Launch,
        session_id: String,
    ) -> BoxFuture<'static, Result<(), Failure>> {
        acp::delete_session(adapter_config(launch), session_id).boxed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_runs_claude_code_with_its_configuration() {
        let launch = Launch {
            adapter: Some("/opt/claude-agent-acp".into()),
            account: Some("/cfg/work".into()),
            folders: Vec::new(),
            app_tools: true,
        };
        let config = adapter_config(&launch);
        assert_eq!(
            config.command(),
            std::path::Path::new("/opt/claude-agent-acp")
        );
        let env: Vec<_> = config.environment().iter().collect();
        assert_eq!(env, [(&CONFIG_DIR.to_owned(), &"/cfg/work".to_owned())]);
        let login = AcpClaude.login_command(&launch);
        assert!(login.contains("CLAUDE_CONFIG_DIR") && login.contains("/cfg/work"));
        assert!(login.ends_with("--cli auth login --claudeai"));

        let own = Launch::default();
        assert!(adapter_config(&own).environment().is_empty());
        assert!(!AcpClaude.login_command(&own).contains("CLAUDE_CONFIG_DIR"));
    }
}

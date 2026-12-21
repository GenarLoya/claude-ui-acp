//! The persisted app state: one versioned JSON file.
//!
//! This module does file I/O, in [`AppState::load`] and [`AppState::save`] only.

use std::{
    fs::{self, File},
    io::{self, Write as _},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::account::Account;

/// The schema version this build reads and writes.
pub const VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppState {
    version: u32,
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub bots: Vec<Bot>,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub layout: Layout,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            version: VERSION,
            projects: Vec::new(),
            bots: Vec::new(),
            settings: Settings::default(),
            layout: Layout::default(),
        }
    }
}

/// A registered folder, identified by its path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub path: PathBuf,
    #[serde(default)]
    pub muted: bool,
    /// Sessions that the sidebar shows only on request.
    #[serde(default)]
    pub archived: Vec<String>,
    /// The Claude account its sessions use, by id; `None` is the default one.
    #[serde(default)]
    pub account: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bot {
    pub id: String,
    pub name: String,
    pub folder: PathBuf,
    pub role_prompt: String,
    #[serde(default)]
    pub model: Option<String>,
    /// A color or an emoji.
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub muted: bool,
    /// The session that opening the bot resumes.
    #[serde(default)]
    pub primary_session: Option<String>,
    /// Sessions that "New chat" replaced.
    #[serde(default)]
    pub older_sessions: Vec<String>,
    /// The Claude account its sessions use, by id; `None` is the default one.
    #[serde(default)]
    pub account: Option<String>,
}

/// What a chat belongs to.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Owner {
    /// A project, by folder.
    Project(PathBuf),
    /// A bot, by id.
    Bot(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Overrides the discovery of the ACP adapter.
    pub adapter_path: Option<PathBuf>,
    pub notify_needs_you: bool,
    pub notify_done: bool,
    pub notify_failed: bool,
    pub appearance: Appearance,
    /// The Claude accounts besides the one Claude Code uses on its own.
    pub accounts: Vec<Account>,
    /// The account of projects and bots that name none; `None` is the one
    /// Claude Code uses on its own.
    pub default_account: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            adapter_path: None,
            notify_needs_you: true,
            notify_done: true,
            notify_failed: true,
            appearance: Appearance::default(),
            accounts: Vec::new(),
            default_account: None,
        }
    }
}

/// How the app looks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub theme: ThemeChoice,
    /// The themes for light and dark, by name; `None` is the default one.
    pub light_theme: Option<String>,
    pub dark_theme: Option<String>,
    /// The font of the interface; `None` is the system's.
    pub font: Option<String>,
    pub font_size: f32,
    /// The font of code; `None` is the one the app brings.
    pub mono_font: Option<String>,
    pub mono_font_size: f32,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::Dark,
            light_theme: None,
            dark_theme: None,
            font: None,
            font_size: 16.,
            mono_font: None,
            mono_font_size: 13.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeChoice {
    /// Light or dark, as the system is.
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layout {
    pub left_visible: bool,
    pub right_visible: bool,
    /// Panel widths in logical pixels.
    pub left_width: f32,
    pub right_width: f32,
    pub left_tab: LeftTab,
    pub settings_page: SettingsPage,
    pub right_tab: RightTab,
    pub section: Section,
    /// The project that shows in the Projects section.
    pub project: Option<PathBuf>,
    /// The tabs of the space that shows; see [`Layout::space`].
    pub tabs: Vec<Tab>,
    /// Index into `tabs`.
    pub active_tab: Option<usize>,
    /// The tabs of the other spaces.
    pub hidden: Vec<HiddenTabs>,
    /// Older versions kept the tabs of the other section here.
    #[serde(rename = "hidden_tabs", skip_serializing)]
    legacy_tabs: Vec<Tab>,
    #[serde(rename = "hidden_active_tab", skip_serializing)]
    legacy_active_tab: Option<usize>,
}

/// Whose tabs show together: the bots, or one project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "path", rename_all = "snake_case")]
pub enum Space {
    Bots,
    Project(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HiddenTabs {
    pub space: Space,
    pub tabs: Vec<Tab>,
    pub active_tab: Option<usize>,
}

/// What the center shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Section {
    Bots,
    Projects,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            left_visible: true,
            right_visible: true,
            left_width: 300.0,
            right_width: 380.0,
            left_tab: LeftTab::Projects,
            settings_page: SettingsPage::Notifications,
            right_tab: RightTab::Git,
            section: Section::Projects,
            project: None,
            tabs: Vec::new(),
            active_tab: None,
            hidden: Vec::new(),
            legacy_tabs: Vec::new(),
            legacy_active_tab: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeftTab {
    Bots,
    // The section of reminders, which are gone.
    #[serde(alias = "reminders")]
    Projects,
    /// Takes the place of the tabs in the center.
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingsPage {
    Appearance,
    Notifications,
    ClaudeCode,
    Accounts,
    /// The user's own subagents.
    Subagents,
    /// The settings of the project that shows; see [`Layout::project`].
    Project,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RightTab {
    /// Older versions also had the subagents here; they moved to the settings.
    #[serde(alias = "agents")]
    Git,
    Files,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Tab {
    /// Until the first message, `session_id` is one from [`Layout::unstarted_id`].
    Chat {
        owner: Owner,
        session_id: String,
    },
    File {
        project: PathBuf,
        path: PathBuf,
    },
    /// The changes of one file in the working tree, or the staged ones.
    Diff {
        project: PathBuf,
        path: PathBuf,
        staged: bool,
    },
}

/// Claude Code's own ids are UUIDs.
const UNSTARTED: &str = "new-";

impl Tab {
    /// The space that the tab goes in. A file or a diff opened in the Bots
    /// section stays there, as bots work in folders too.
    pub fn space(&self, section: Section) -> Space {
        match self {
            Self::Chat {
                owner: Owner::Bot(_),
                ..
            } => Space::Bots,
            Self::Chat {
                owner: Owner::Project(path),
                ..
            } => Space::Project(path.clone()),
            Self::File { .. } | Self::Diff { .. } if section == Section::Bots => Space::Bots,
            Self::File { project, .. } | Self::Diff { project, .. } => {
                Space::Project(project.clone())
            }
        }
    }

    /// The section that a chat belongs to. Files and diffs go with any.
    pub fn section(&self) -> Option<Section> {
        match self {
            Self::Chat {
                owner: Owner::Bot(_),
                ..
            } => Some(Section::Bots),
            Self::Chat {
                owner: Owner::Project(_),
                ..
            } => Some(Section::Projects),
            Self::File { .. } | Self::Diff { .. } => None,
        }
    }
}

impl Layout {
    /// The space whose tabs show; none in the Projects section without a project.
    pub fn space(&self) -> Option<Space> {
        match self.section {
            Section::Bots => Some(Space::Bots),
            Section::Projects => self.project.clone().map(Space::Project),
        }
    }

    /// Brings back the tabs of `section`, as they were.
    pub fn show(&mut self, section: Section) {
        match (section, self.project.clone()) {
            (Section::Bots, _) => self.show_space(Space::Bots),
            (Section::Projects, Some(project)) => self.show_space(Space::Project(project)),
            (Section::Projects, None) => {
                self.hide_tabs();
                self.section = Section::Projects;
            }
        }
    }

    /// Brings back the tabs of `space`, as they were.
    pub fn show_space(&mut self, space: Space) {
        if self.space() == Some(space.clone()) {
            return;
        }
        self.hide_tabs();
        match &space {
            Space::Bots => self.section = Section::Bots,
            Space::Project(path) => {
                self.section = Section::Projects;
                self.project = Some(path.clone());
            }
        }
        if let Some(index) = self.hidden.iter().position(|hidden| hidden.space == space) {
            let hidden = self.hidden.remove(index);
            (self.tabs, self.active_tab) = (hidden.tabs, hidden.active_tab);
        }
    }

    /// Moves the tabs that show to the tabs of their space.
    fn hide_tabs(&mut self) {
        let tabs = std::mem::take(&mut self.tabs);
        let active = self.active_tab.take();
        match self.space() {
            Some(space) if !tabs.is_empty() => self.hidden.push(HiddenTabs {
                space,
                tabs,
                active_tab: active,
            }),
            Some(_) => {}
            None => {
                for (index, tab) in tabs.into_iter().enumerate() {
                    let space = tab.space(self.section);
                    self.hide(space, tab, active == Some(index));
                }
            }
        }
    }

    /// Adds `tab` to the tabs of `space`, which does not show.
    fn hide(&mut self, space: Space, tab: Tab, active: bool) {
        let index = match self.hidden.iter().position(|hidden| hidden.space == space) {
            Some(index) => index,
            None => {
                self.hidden.push(HiddenTabs {
                    space,
                    tabs: Vec::new(),
                    active_tab: None,
                });
                self.hidden.len() - 1
            }
        };
        let hidden = &mut self.hidden[index];
        let at = hidden.tabs.iter().position(|open| *open == tab);
        let at = at.unwrap_or_else(|| {
            hidden.tabs.push(tab);
            hidden.tabs.len() - 1
        });
        if active || hidden.active_tab.is_none() {
            hidden.active_tab = Some(at);
        }
    }

    /// The tabs of all spaces.
    pub fn all_tabs(&self) -> impl Iterator<Item = &Tab> {
        let hidden = self.hidden.iter().flat_map(|hidden| &hidden.tabs);
        self.tabs.iter().chain(hidden)
    }

    /// Puts each tab in the space it belongs to. Older versions kept the tabs
    /// of all projects together, and earlier also those of the bots.
    pub fn sort_tabs(&mut self) {
        let other = match self.section {
            Section::Bots => Section::Projects,
            Section::Projects => Section::Bots,
        };
        let active = self.active_tab.take();
        let legacy_active = self.legacy_active_tab.take();
        let tabs = std::mem::take(&mut self.tabs).into_iter().enumerate();
        let tabs = tabs.map(|(index, tab)| (self.section, tab, active == Some(index)));
        let legacy = std::mem::take(&mut self.legacy_tabs)
            .into_iter()
            .enumerate();
        let legacy = legacy.map(|(index, tab)| (other, tab, legacy_active == Some(index)));
        let all: Vec<_> = tabs.chain(legacy).collect();
        // Without a project, the Projects section shows the one of its active tab.
        if self.project.is_none() {
            let projects = all.iter().filter_map(|(section, tab, active)| {
                let Space::Project(path) = tab.space(*section) else {
                    return None;
                };
                (*section == Section::Projects).then_some((path, *active))
            });
            let projects: Vec<_> = projects.collect();
            let shown = projects
                .iter()
                .find(|(_, active)| *active)
                .or(projects.first());
            self.project = shown.map(|(path, _)| path.clone());
        }
        for (section, tab, active) in all {
            let space = tab.space(section);
            self.hide(space, tab, active);
        }
        if let Some(space) = self.space()
            && let Some(index) = self.hidden.iter().position(|hidden| hidden.space == space)
        {
            let hidden = self.hidden.remove(index);
            (self.tabs, self.active_tab) = (hidden.tabs, hidden.active_tab);
        }
    }

    /// Activates `tab` in the tabs of its space, adding it at the end unless
    /// it is already open.
    pub fn open_tab(&mut self, tab: Tab) {
        self.show_space(tab.space(self.section));
        let index = self
            .tabs
            .iter()
            .position(|open| *open == tab)
            .unwrap_or_else(|| {
                self.tabs.push(tab);
                self.tabs.len() - 1
            });
        self.active_tab = Some(index);
    }

    pub fn activate_tab(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.active_tab = Some(index);
        }
    }

    /// Closes a tab. Closing the active one activates the tab that takes its
    /// place, or the new last tab.
    pub fn close_tab(&mut self, index: usize) {
        let mut position = 0..;
        self.retain_tabs(|_| position.next() != Some(index));
    }

    /// Moves a tab to position `to`. The active tab stays active.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() || to >= self.tabs.len() {
            return;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active_tab = self.active_tab.map(|active| {
            if active == from {
                to
            } else if from < active && active <= to {
                active - 1
            } else if to <= active && active < from {
                active + 1
            } else {
                active
            }
        });
    }

    /// Drops the tabs that a restart cannot bring back: files that `exists`
    /// rejects, and chats without a message, which Claude Code does not keep.
    pub fn drop_lost_tabs(&mut self, exists: impl Fn(&Path) -> bool) {
        self.retain_all_tabs(|tab| match tab {
            Tab::File { path, .. } => exists(path),
            Tab::Chat { session_id, .. } => !Self::is_unstarted(session_id),
            Tab::Diff { .. } => true,
        });
    }

    /// The id, in this run of the app, of a chat without a message.
    pub fn unstarted_id(number: usize) -> String {
        format!("{UNSTARTED}{number}")
    }

    pub fn is_unstarted(session_id: &str) -> bool {
        session_id.starts_with(UNSTARTED)
    }

    /// Gives the tab of an unstarted chat its real session id.
    pub fn chat_started(&mut self, unstarted: &str, id: &str) {
        let hidden = self.hidden.iter_mut().flat_map(|hidden| &mut hidden.tabs);
        for tab in self.tabs.iter_mut().chain(hidden) {
            if let Tab::Chat { session_id, .. } = tab
                && session_id == unstarted
            {
                *session_id = id.to_owned();
            }
        }
    }

    /// Closes the tabs of all spaces that `keep` rejects.
    pub fn retain_all_tabs(&mut self, mut keep: impl FnMut(&Tab) -> bool) {
        retain(&mut self.tabs, &mut self.active_tab, &mut keep);
        for hidden in &mut self.hidden {
            retain(&mut hidden.tabs, &mut hidden.active_tab, &mut keep);
        }
        self.hidden.retain(|hidden| !hidden.tabs.is_empty());
    }

    fn retain_tabs(&mut self, keep: impl FnMut(&Tab) -> bool) {
        retain(&mut self.tabs, &mut self.active_tab, keep);
    }
}

/// Keeps the active tab active, or else activates the one that takes its place.
fn retain(tabs: &mut Vec<Tab>, active_tab: &mut Option<usize>, mut keep: impl FnMut(&Tab) -> bool) {
    let active = *active_tab;
    let mut kept_before_active = 0;
    let mut index = 0;
    tabs.retain(|tab| {
        let kept = keep(tab);
        if kept && active.is_some_and(|active| index < active) {
            kept_before_active += 1;
        }
        index += 1;
        kept
    });
    *active_tab = match (active, tabs.len()) {
        (None, _) | (_, 0) => None,
        (Some(_), len) => Some(kept_before_active.min(len - 1)),
    };
}

#[derive(Debug, thiserror::Error)]
pub enum StateError {
    #[error("cannot access {}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error("{} is not a valid state file: {reason}", path.display())]
    Corrupt { path: PathBuf, reason: String },
    #[error(
        "{} has version {found}, but this app only knows up to version {VERSION}; it was left unchanged",
        path.display()
    )]
    FutureVersion { path: PathBuf, found: u32 },
}

impl AppState {
    /// Reads the state file. A missing file is the default state.
    pub fn load(path: &Path) -> Result<Self, StateError> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(io_error(path, error)),
        };
        check_version(path, &bytes)?;
        serde_json::from_slice(&bytes).map_err(|error| corrupt(path, error))
    }

    /// Replaces the state file atomically, creating its folder if needed.
    ///
    /// Refuses to replace a file of a future version. A corrupt file is kept
    /// next to the new one, with the extension `corrupt`.
    pub fn save(&self, path: &Path) -> Result<(), StateError> {
        match Self::load(path) {
            Ok(_) => {}
            Err(StateError::Corrupt { .. }) => {
                fs::rename(path, path.with_extension("corrupt")).map_err(|e| io_error(path, e))?;
            }
            Err(error) => return Err(error),
        }
        self.write(path).map_err(|error| io_error(path, error))
    }

    fn write(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let temp = path.with_extension("tmp");
        let mut file = File::create(&temp)?;
        file.write_all(&serde_json::to_vec_pretty(self)?)?;
        // The data must be on disk before the rename makes it the state file.
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    }
}

/// Reads the version on its own, because a future schema may not parse as ours.
fn check_version(path: &Path, bytes: &[u8]) -> Result<(), StateError> {
    #[derive(Deserialize)]
    struct Header {
        version: u32,
    }
    let Header { version } = serde_json::from_slice(bytes).map_err(|error| corrupt(path, error))?;
    match version {
        VERSION => Ok(()),
        0 => Err(corrupt(path, "version 0 does not exist")),
        found => Err(StateError::FutureVersion {
            path: path.into(),
            found,
        }),
    }
}

fn io_error(path: &Path, source: io::Error) -> StateError {
    StateError::Io {
        path: path.into(),
        source,
    }
}

fn corrupt(path: &Path, reason: impl ToString) -> StateError {
    StateError::Corrupt {
        path: path.into(),
        reason: reason.to_string(),
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    fn sample() -> AppState {
        AppState {
            projects: vec![Project {
                path: "/work/demo".into(),
                muted: true,
                archived: vec!["s9".into()],
                account: None,
            }],
            bots: vec![Bot {
                id: "bot-1".into(),
                name: "Release notes".into(),
                folder: "/work/demo".into(),
                role_prompt: "Write release notes.\nBe brief.".into(),
                model: Some("opus".into()),
                avatar: Some("🦐".into()),
                muted: false,
                primary_session: Some("session-2".into()),
                older_sessions: vec!["session-1".into()],
                account: None,
            }],
            settings: Settings {
                adapter_path: Some("/opt/claude-agent-acp".into()),
                notify_done: false,
                ..Settings::default()
            },
            layout: Layout {
                left_visible: false,
                left_width: 280.5,
                right_tab: RightTab::Files,
                tabs: vec![
                    Tab::Chat {
                        owner: Owner::Bot("bot-1".into()),
                        session_id: "session-2".into(),
                    },
                    Tab::File {
                        project: "/work/demo".into(),
                        path: "/work/demo/src/main.rs".into(),
                    },
                ],
                active_tab: Some(1),
                ..Layout::default()
            },
            ..AppState::default()
        }
    }

    fn state_path(dir: &tempfile::TempDir) -> PathBuf {
        dir.path().join("claude-ui").join("state.json")
    }

    /// Writes `content` as the state file and returns its path.
    fn existing(dir: &tempfile::TempDir, content: &str) -> PathBuf {
        let path = state_path(dir);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, content).unwrap();
        path
    }

    #[test]
    fn missing_file_loads_the_default_state() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            AppState::load(&state_path(&dir)).unwrap(),
            AppState::default()
        );
    }

    #[test]
    fn round_trips_and_replaces_without_leaving_a_temp_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = state_path(&dir);

        AppState::default().save(&path).unwrap();
        sample().save(&path).unwrap();

        assert_eq!(AppState::load(&path).unwrap(), sample());
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn omitted_fields_take_their_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = existing(&dir, r#"{"version":1,"layout":{"left_visible":false}}"#);

        let state = AppState::load(&path).unwrap();

        assert!(!state.layout.left_visible);
        assert!(state.layout.right_visible);
        assert!(state.settings.notify_done);
    }

    #[test]
    fn corrupt_file_is_reported_and_kept_aside_on_save() {
        for content in [
            "{\"version\":1,\"proj",
            "",
            "{}",
            r#"{"version":1,"projects":5}"#,
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = existing(&dir, content);

            assert!(
                matches!(AppState::load(&path), Err(StateError::Corrupt { .. })),
                "{content:?}"
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), content);

            sample().save(&path).unwrap();
            assert_eq!(AppState::load(&path).unwrap(), sample());
            assert_eq!(
                fs::read_to_string(path.with_extension("corrupt")).unwrap(),
                content
            );
        }
    }

    #[test]
    fn future_version_is_neither_loaded_nor_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        // `projects` has a shape this version cannot parse.
        let content = r#"{"version":2,"projects":{"by_id":{}}}"#;
        let path = existing(&dir, content);

        assert!(matches!(
            AppState::load(&path),
            Err(StateError::FutureVersion { found: 2, .. })
        ));
        assert!(matches!(
            sample().save(&path),
            Err(StateError::FutureVersion { found: 2, .. })
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), content);
    }

    fn file(name: &str) -> Tab {
        Tab::File {
            project: "/work".into(),
            path: Path::new("/work").join(name),
        }
    }

    fn chat(session: &str) -> Tab {
        Tab::Chat {
            owner: Owner::Project("/work".into()),
            session_id: session.into(),
        }
    }

    fn layout(tabs: impl Into<Vec<Tab>>, active: usize) -> Layout {
        Layout {
            tabs: tabs.into(),
            active_tab: Some(active),
            ..Layout::default()
        }
    }

    #[test]
    fn opening_a_tab_twice_focuses_the_first() {
        let mut layout = Layout::default();
        layout.open_tab(file("a"));
        layout.open_tab(chat("1"));
        layout.open_tab(file("a"));
        assert_eq!(
            (layout.tabs, layout.active_tab),
            (vec![file("a"), chat("1")], Some(0))
        );
    }

    #[test]
    fn closing_keeps_a_sensible_active_tab() {
        for (active, closed, expected) in [(2, 0, 1), (0, 2, 0), (1, 1, 1), (2, 2, 1)] {
            let mut layout = layout([file("a"), file("b"), file("c")], active);
            layout.close_tab(closed);
            assert_eq!(layout.tabs.len(), 2);
            assert_eq!(
                layout.active_tab,
                Some(expected),
                "closed {closed} with {active} active"
            );
        }
        let mut layout = layout([file("a")], 0);
        layout.close_tab(0);
        assert_eq!(layout.active_tab, None);
    }

    #[test]
    fn moving_a_tab_never_changes_which_tab_is_active() {
        let tabs = [file("a"), file("b"), file("c"), file("d")];
        for active in 0..4 {
            for from in 0..4 {
                for to in 0..4 {
                    let mut layout = layout(tabs.clone(), active);
                    layout.move_tab(from, to);
                    assert_eq!(layout.tabs[to], tabs[from]);
                    assert_eq!(layout.tabs[layout.active_tab.unwrap()], tabs[active]);
                }
            }
        }
    }

    #[test]
    fn restoring_drops_only_the_tabs_of_missing_files() {
        let tabs = [file("gone"), chat("1"), file("kept"), file("gone-too")];
        let exists = |path: &Path| path.ends_with("kept");

        let mut on_chat = layout(tabs.clone(), 1);
        on_chat.drop_lost_tabs(exists);
        assert_eq!(on_chat.tabs, [chat("1"), file("kept")]);
        assert_eq!(on_chat.active_tab, Some(0));

        let mut on_missing = layout(tabs, 3);
        on_missing.drop_lost_tabs(exists);
        assert_eq!(on_missing.active_tab, Some(1));
    }

    #[test]
    fn each_section_has_its_own_tabs() {
        let chat = |owner: &Owner, id: &str| Tab::Chat {
            owner: owner.clone(),
            session_id: id.into(),
        };
        let (bot, project) = (Owner::Bot("b".into()), Owner::Project("/p".into()));
        let file = Tab::File {
            project: "/p".into(),
            path: "/p/a".into(),
        };
        // An older version had them together.
        let mut layout = Layout {
            tabs: vec![chat(&project, "1"), chat(&bot, "2"), file.clone()],
            active_tab: Some(1),
            ..Layout::default()
        };
        layout.sort_tabs();
        assert_eq!(layout.tabs, [chat(&project, "1"), file]);
        // The active tab went to the bots, so the first one is active.
        assert_eq!(layout.active_tab, Some(0));
        let sorted = layout.clone();
        layout.sort_tabs();
        assert_eq!(layout, sorted);

        layout.show(Section::Bots);
        assert_eq!(layout.tabs, [chat(&bot, "2")]);
        layout.close_tab(0);
        layout.show(Section::Projects);
        assert_eq!((layout.tabs.len(), layout.active_tab), (2, Some(0)));
        layout.show(Section::Bots);
        assert_eq!((layout.tabs.len(), layout.active_tab), (0, None));

        layout.chat_started("1", "real");
        assert!(layout.all_tabs().any(|tab| *tab == chat(&project, "real")));
        layout.retain_all_tabs(|tab| tab.section().is_none());
        let hidden = layout.hidden.iter().map(|hidden| hidden.tabs.len());
        assert_eq!(
            (layout.section, hidden.collect::<Vec<_>>()),
            (Section::Bots, vec![1])
        );
    }

    #[test]
    fn each_project_has_its_own_tabs() {
        let chat = |project: &str, id: &str| Tab::Chat {
            owner: Owner::Project(project.into()),
            session_id: id.into(),
        };
        let file = |project: &str| Tab::File {
            project: project.into(),
            path: Path::new(project).join("a"),
        };
        let mut layout = Layout::default();
        layout.open_tab(chat("/a", "1"));
        layout.open_tab(file("/a"));
        assert_eq!(layout.space(), Some(Space::Project("/a".into())));

        // A chat of another project shows that project's tabs.
        layout.open_tab(chat("/b", "2"));
        assert_eq!(layout.space(), Some(Space::Project("/b".into())));
        assert_eq!(layout.tabs, [chat("/b", "2")]);

        layout.open_tab(file("/a"));
        assert_eq!(layout.tabs, [chat("/a", "1"), file("/a")]);
        assert_eq!(layout.active_tab, Some(1));

        // Bots keep the project to come back to.
        layout.show(Section::Bots);
        assert!(layout.tabs.is_empty());
        layout.show(Section::Projects);
        assert_eq!(layout.project.as_deref(), Some(Path::new("/a")));

        layout.show_space(Space::Project("/b".into()));
        assert_eq!(layout.tabs, [chat("/b", "2")]);
        assert_eq!(layout.all_tabs().count(), 3);
    }

    #[test]
    fn the_subagents_tab_of_older_versions_opens_git() {
        let older = r#"{"right_tab":"agents"}"#;
        let layout: Layout = serde_json::from_str(older).unwrap();
        assert_eq!(layout.right_tab, RightTab::Git);
    }

    #[test]
    fn sorts_the_tabs_of_older_versions_into_spaces() {
        let older = r#"{"section":"bots","tabs":[{"kind":"chat","owner":{"bot":"b"},"session_id":"1"}],
            "active_tab":0,"hidden_tabs":[
                {"kind":"chat","owner":{"project":"/a"},"session_id":"2"},
                {"kind":"chat","owner":{"project":"/b"},"session_id":"3"}],
            "hidden_active_tab":1}"#;
        let mut layout: Layout = serde_json::from_str(older).unwrap();
        layout.sort_tabs();
        assert_eq!(layout.tabs.len(), 1);
        assert_eq!(layout.project.as_deref(), Some(Path::new("/b")));
        layout.show(Section::Projects);
        assert!(matches!(&layout.tabs[..], [Tab::Chat { session_id, .. }] if session_id == "3"));
        let saved = serde_json::to_string(&layout).unwrap();
        assert!(!saved.contains("hidden_tabs"), "{saved}");
    }

    #[test]
    fn reads_the_reminders_of_older_versions_as_nothing() {
        let older = r#"{"version":1,"reminders":[{"id":"r","title":"t"}],"layout":{"left_tab":"reminders"}}"#;
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.json");
        fs::write(&path, older).unwrap();
        let state = AppState::load(&path).unwrap();
        assert_eq!(state.layout.left_tab, LeftTab::Projects);
        state.save(&path).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("reminders"));
    }
}

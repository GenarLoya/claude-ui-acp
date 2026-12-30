// A release has no console window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(unix)]
use std::io::IsTerminal as _;
use std::rc::Rc;

use domain::state::{AppState, StateError};
use gpui::{AppContext as _, SharedString, TitlebarOptions};
use gpui_component::{Root, TitleBar};

#[cfg(unix)]
use claude_ui::adapters::shell_path::shell_path;
use claude_ui::{
    adapters::notifier::{APP_ID, DesktopNotifier},
    appearance,
    assets::{self, Assets},
    claude::AcpClaude,
    ui::workspace::{self, Services, Workspace},
};
use futures::channel::mpsc::unbounded;

fn main() {
    // A terminal already gave the app the shell's PATH.
    #[cfg(unix)]
    if !std::io::stdout().is_terminal()
        && let Some(path) = shell_path()
    {
        // SAFETY: no other thread of the app runs yet that reads the environment.
        unsafe { std::env::set_var("PATH", path) };
    }
    let path = dirs::config_dir().map(|dir| dir.join("claude-ui").join("state.json"));
    let (state, notice) = match path.as_deref().map(AppState::load) {
        Some(Ok(state)) => (state, None),
        Some(Err(error)) => (AppState::default(), Some(error)),
        None => (AppState::default(), None),
    };
    // A corrupt file is kept aside on save. Any other unreadable file stays as it is.
    let path = path.filter(|_| matches!(notice, None | Some(StateError::Corrupt { .. })));
    let notice = notice.map(|error| SharedString::from(error.to_string()));

    gpui_platform::application()
        .with_assets(Assets)
        .run(move |cx| {
            cx.set_app_identity(APP_ID, "Claude UI");
            gpui_component::init(cx);
            assets::use_mono_font(cx);
            assets::load_themes(cx);
            appearance::apply(&state.settings.appearance, cx);
            workspace::bind_keys(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            // The app draws its own title bar, in its colors.
            let mut options = TitleBar::window_options();
            options.titlebar = Some(TitlebarOptions {
                title: Some("Claude UI".into()),
                ..TitleBar::title_bar_options()
            });
            // Linux finds the icon by the name of the desktop entry.
            options.app_id = Some("claude-ui".into());
            let window = cx.open_window(options, |window, cx| {
                let (clicks, clicked) = unbounded();
                let services = Services {
                    claude: Rc::new(AcpClaude),
                    notifier: Rc::new(DesktopNotifier { clicks }),
                    state_path: path,
                    home: dirs::home_dir(),
                };
                let workspace = cx.new(|cx| {
                    let mut workspace = Workspace::new(state, services, notice, window, cx);
                    workspace.follow_clicks(clicked, window, cx);
                    workspace
                });
                cx.new(|cx| Root::new(workspace, window, cx))
            });
            cx.spawn(async move |cx| {
                if let Err(error) = window.await {
                    eprintln!("cannot open the main window: {error}");
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
}

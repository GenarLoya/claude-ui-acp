mod agents_panel;
mod avatar;
mod board_tab;
mod bot_form;
pub mod chat;
pub mod command_palette;
mod dialogs;
mod diff_tab;
mod file_tab;
mod file_tree;
mod git_folders;
mod git_panel;
pub mod image_viewer;
mod input_bar;
mod path_row;
mod question;
mod quick_open;
mod rename_form;
mod settings_view;
pub mod terminal_tab;
pub mod workspace;

use gpui::{Pixels, Window, px};

/// The width that macOS draws its window buttons in, over the top left corner
/// of the app. Zero in full screen, which hides them, and on other systems.
fn traffic_lights_width(window: &Window) -> Pixels {
    if cfg!(target_os = "macos") && !window.is_fullscreen() {
        return px(80.);
    }

    return px(0.);
}

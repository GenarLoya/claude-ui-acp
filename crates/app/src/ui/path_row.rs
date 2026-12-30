//! How lists of paths, such as the suggestions after `@`, show each one.

use gpui::{
    App, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _, div,
    prelude::FluentBuilder as _,
};
use gpui_component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex};

/// The name of the folder that holds `path`, and the whole path of that folder
/// when it says more. `root` names the folder that relative paths start from.
fn parent<'a>(path: &'a str, root: &'a str) -> (&'a str, Option<&'a str>) {
    match path.rsplit_once('/') {
        None | Some(("", _)) => (root, None),
        Some((folder, _)) => {
            let name = folder.rsplit('/').next().unwrap_or(folder);
            (name, (name != folder).then_some(folder))
        }
    }
}

/// `path`, with `/`, as its name and a chip with the folder that holds it.
pub fn path_row(path: &str, root: &str, is_folder: bool, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let name = path.rsplit('/').next().unwrap_or(path).to_owned();
    let (folder, whole) = parent(path, root);
    let selector = format!("parent-{folder}-{name}");
    let icon = match is_folder {
        true => IconName::FolderClosed,
        false => IconName::File,
    };
    h_flex()
        .min_w_0()
        .flex_1()
        .gap_2()
        .child(
            Icon::new(icon)
                .xsmall()
                .flex_none()
                .text_color(theme.muted_foreground),
        )
        .child(div().min_w_0().truncate().child(name))
        .when(!folder.is_empty(), |row| {
            row.child(
                h_flex()
                    .debug_selector(move || selector)
                    .flex_none()
                    .max_w(gpui::px(180.))
                    .gap_1()
                    .px_1p5()
                    .rounded_full()
                    .border_1()
                    .border_color(theme.border)
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(Icon::new(IconName::FolderClosed).xsmall().flex_none())
                    .child(div().min_w_0().truncate().child(folder.to_owned())),
            )
        })
        .children(whole.map(|whole| {
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(whole.to_owned())
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_folder_that_holds_a_path() {
        assert_eq!(parent("a.rs", "app"), ("app", None));
        assert_eq!(parent("src/a.rs", "app"), ("src", None));
        assert_eq!(parent("src/ui/a.rs", "app"), ("ui", Some("src/ui")));
        assert_eq!(parent("/work/docs", "app"), ("work", Some("/work")));
    }
}

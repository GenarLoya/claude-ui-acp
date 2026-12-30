//! The pictures of who writes: a bot, with its color, its emoji or a picture
//! made from its name; Claude; and the user.

use std::{path::PathBuf, sync::LazyLock};

use domain::{identicon::Identicon, state::Bot};
use gpui::{
    AnyElement, App, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Styled as _, StyledImage as _, div, img, prelude::FluentBuilder as _, rgb,
};
use gpui_component::{ActiveTheme as _, Icon, h_flex, v_flex};

/// The picture that Linux desktops keep for the user, if there is one.
static USER_PICTURE: LazyLock<Option<PathBuf>> = LazyLock::new(|| {
    let picture = dirs::home_dir()?.join(".face");
    picture.is_file().then_some(picture)
});

/// The first letter of the user's name in the system.
static USER_INITIAL: LazyLock<String> = LazyLock::new(|| {
    let name = std::env::var("USER").or_else(|_| std::env::var("USERNAME"));
    initial(&name.unwrap_or_default())
});

fn initial(name: &str) -> String {
    name.chars().take(1).collect::<String>().to_uppercase()
}

/// The user's picture, or else their initial.
pub fn user_avatar(size: Pixels, cx: &App) -> AnyElement {
    if let Some(picture) = &*USER_PICTURE {
        return img(picture.clone())
            .flex_none()
            .size(size)
            .rounded_full()
            .object_fit(gpui::ObjectFit::Cover)
            .into_any_element();
    }
    circle(size)
        .bg(cx.theme().primary)
        .text_color(cx.theme().primary_foreground)
        .child(USER_INITIAL.clone())
        .into_any_element()
}

/// Claude in the chats of projects, which have no bot.
pub fn claude_avatar(size: Pixels, cx: &App) -> AnyElement {
    circle(size)
        .bg(cx.theme().muted)
        .child(
            Icon::new(gpui_kit_assets::IconName::Sparkles)
                .size(size * 0.55)
                .text_color(cx.theme().primary),
        )
        .into_any_element()
}

fn circle(size: Pixels) -> gpui::Div {
    h_flex()
        .flex_none()
        .size(size)
        .justify_center()
        .rounded_full()
        .text_size(size / 2.)
}

/// `size` wide and high.
pub fn bot_avatar(bot: &Bot, size: Pixels, cx: &App) -> AnyElement {
    let avatar = bot.avatar.as_deref().unwrap_or_default().trim();
    let color = color(avatar);
    if avatar.is_empty() {
        return render_identicon(&Identicon::of(&bot.name), size, cx).into_any_element();
    }
    let text: String = match color {
        None => avatar.chars().take(2).collect(),
        Some(_) => initial(&bot.name),
    };
    circle(size)
        .bg(color.unwrap_or(cx.theme().muted))
        .when(color.is_some(), |avatar| avatar.text_color(gpui::white()))
        .child(text)
        .into_any_element()
}

fn color(text: &str) -> Option<Hsla> {
    let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6)?;
    Some(rgb(u32::from_str_radix(digits, 16).ok()?).into())
}

/// Draws `picture` as GitHub does: filled cells on a light square.
fn render_identicon(picture: &Identicon, size: Pixels, cx: &App) -> impl IntoElement {
    // 5 cells and a cell of margin on each side.
    let cell = size / 7.;
    let fill = gpui::hsla(picture.hue / 360., 0.55, 0.5, 1.);
    v_flex()
        .debug_selector(|| "identicon".into())
        .flex_none()
        .size(size)
        .p(cell)
        .rounded(cx.theme().radius)
        .bg(gpui::hsla(0., 0., 0.94, 1.))
        .children(picture.cells.iter().map(|row| {
            h_flex().children(
                row.iter()
                    .map(|filled| div().size(cell).when(*filled, |cell| cell.bg(fill))),
            )
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_avatar_is_a_color_or_text() {
        assert_eq!(color("#ff0000"), Some(rgb(0xff0000).into()));
        assert_eq!(
            [color("🦀"), color("#zz0000"), color("#fff")],
            [None, None, None]
        );
    }
}

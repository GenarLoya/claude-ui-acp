//! The picture of a bot: its color, its emoji, or a picture made from its name.

use domain::{identicon::Identicon, state::Bot};
use gpui::{
    AnyElement, App, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    Styled as _, div, prelude::FluentBuilder as _, rgb,
};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};

/// `size` wide and high.
pub fn bot_avatar(bot: &Bot, size: Pixels, cx: &App) -> AnyElement {
    let avatar = bot.avatar.as_deref().unwrap_or_default().trim();
    let color = color(avatar);
    if avatar.is_empty() {
        return render_identicon(&Identicon::of(&bot.name), size, cx).into_any_element();
    }
    let text: String = match color {
        None => avatar.chars().take(2).collect(),
        Some(_) => bot.name.chars().take(1).collect::<String>().to_uppercase(),
    };
    h_flex()
        .flex_none()
        .size(size)
        .justify_center()
        .rounded_full()
        .text_size(size / 2.)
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

//! The surfaces that the parts of a chat share. Their look follows gpui-ai
//! (MIT, https://github.com/labcoder/gpui-ai).

use gpui::{
    AnyElement, App, Div, FontWeight, Hsla, IntoElement, ParentElement as _, SharedString,
    Styled as _, div, px, relative,
};
use gpui_component::{ActiveTheme as _, h_flex, v_flex};

use domain::chat::ToolStatus;

use super::running_icon;

/// A card with a thin border, which clips what is in it.
pub(super) fn card(cx: &App) -> Div {
    v_flex()
        .w_full()
        .min_w_0()
        .overflow_hidden()
        .bg(cx.theme().popover)
        .border_1()
        .border_color(cx.theme().border)
        .rounded(cx.theme().radius_lg)
}

/// A quiet panel in a card.
pub(super) fn inset(cx: &App) -> Div {
    div()
        .w_full()
        .min_w_0()
        .px_3()
        .py_2()
        .bg(cx.theme().muted.opacity(0.45))
        .rounded(cx.theme().radius)
}

/// The line between the header and the body of a card.
pub(super) fn hairline(cx: &App) -> Hsla {
    cx.theme().border.opacity(0.6)
}

pub(super) fn title(text: impl Into<SharedString>) -> Div {
    div().font_weight(FontWeight::SEMIBOLD).child(text.into())
}

/// A pill with a dot in `color`, or with the loader in place of the dot.
pub(super) fn badge(
    label: impl Into<SharedString>,
    color: Hsla,
    running: bool,
    cx: &App,
) -> AnyElement {
    let mark = match running {
        true => running_icon(cx),
        false => div()
            .flex_none()
            .size(px(6.))
            .rounded_full()
            .bg(color)
            .into_any_element(),
    };
    h_flex()
        .flex_none()
        .gap_1p5()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(color.opacity(0.12))
        .text_xs()
        .text_color(cx.theme().foreground)
        .child(mark)
        .child(label.into())
        .into_any_element()
}

pub(super) fn status_badge(status: ToolStatus, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let (label, color) = match status {
        ToolStatus::Pending => ("Pending", theme.muted_foreground),
        ToolStatus::Running => ("Running", theme.info),
        ToolStatus::Done => ("Completed", theme.success),
        ToolStatus::Failed => ("Failed", theme.danger),
        ToolStatus::Cancelled => ("Stopped", theme.muted_foreground),
    };
    badge(label, color, !status.is_finished(), cx)
}

/// "+12 −3".
pub(super) fn diff_stats(added: usize, removed: usize, cx: &App) -> impl IntoElement + use<> {
    h_flex()
        .flex_none()
        .gap_1()
        .text_xs()
        .font_family(cx.theme().mono_font_family.clone())
        .child(
            div()
                .text_color(cx.theme().success)
                .child(format!("+{added}")),
        )
        .child(
            div()
                .text_color(cx.theme().danger)
                .child(format!("\u{2212}{removed}")),
        )
}

/// How much of a whole is done.
pub(super) fn progress(fraction: f32, cx: &App) -> impl IntoElement + use<> {
    div()
        .w_full()
        .h(px(2.))
        .rounded_full()
        .bg(cx.theme().muted)
        .child(
            div()
                .h_full()
                .w(relative(fraction))
                .rounded_full()
                .bg(cx.theme().primary),
        )
}

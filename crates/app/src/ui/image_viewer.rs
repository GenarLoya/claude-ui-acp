//! An image above the whole window, fit to it or at its real size, to look
//! at, copy or save.

use std::sync::Arc;

use gpui::{
    App, AppContext as _, ClipboardItem, Context, Entity, FocusHandle, Global, Image,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ObjectFit, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, StyledImage as _, Window,
    deferred, div, img, px,
};
use gpui_component::{
    ActiveTheme as _, Icon, Selectable as _, Sizable as _, TitleBar, WindowExt as _,
    button::{Button, ButtonVariants as _},
    h_flex, v_flex,
};

/// The image shown above the window, if any.
struct Shown(Option<Entity<ImageViewer>>);

impl Global for Shown {}

/// Opens `image`, called `title`, above everything, fit to the window.
pub fn open_image(
    image: Arc<Image>,
    title: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
) {
    let previous = window.focused(cx);
    let viewer = cx.new(|cx| ImageViewer {
        image,
        title: title.into(),
        fit: true,
        focus: cx.focus_handle(),
        previous,
    });
    window.focus(&viewer.read(cx).focus.clone(), cx);
    cx.set_global(Shown(Some(viewer)));
    window.refresh();
}

/// The open image, for the window's root to draw above everything else.
pub fn render_shown_image(cx: &App) -> Option<impl IntoElement + use<>> {
    let viewer = cx.try_global::<Shown>()?.0.clone()?;
    Some(deferred(viewer).with_priority(2))
}

struct ImageViewer {
    image: Arc<Image>,
    title: SharedString,
    fit: bool,
    focus: FocusHandle,
    /// Gets the focus back on close.
    previous: Option<FocusHandle>,
}

impl ImageViewer {
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.set_global(Shown(None));
        if let Some(previous) = self.previous.take() {
            window.focus(&previous, cx);
        }
        window.refresh();
    }

    fn save(&self, window: &mut Window, cx: &mut Context<Self>) {
        let folder = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_default();
        let name = format!("image.{}", self.image.format.extension());
        let path = cx.prompt_for_new_path(&folder, Some(&name));
        let image = self.image.clone();
        cx.spawn_in(window, async move |_, cx| {
            let error = match path.await {
                Ok(Ok(Some(path))) => std::fs::write(path, &image.bytes)
                    .err()
                    .map(|e| e.to_string()),
                Ok(Err(error)) => Some(error.to_string()),
                _ => None,
            };
            if let Some(error) = error {
                let _ = cx.update(|window, cx| {
                    window.push_notification(format!("Cannot save the image: {error}"), cx)
                });
            }
        })
        .detach();
    }
}

impl Render for ImageViewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let viewport = window.viewport_size();
        // Room for the title above and the buttons below.
        let (width, height) = (viewport.width - px(96.), viewport.height - px(160.));
        let picture = img(self.image.clone());
        let picture = if self.fit {
            picture
                .max_w(width)
                .max_h(height)
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        } else {
            div()
                .id("image-scroll")
                .max_w(width)
                .max_h(height)
                .overflow_scroll()
                .child(picture)
                .into_any_element()
        };
        let button = |id: &'static str| Button::new(id).ghost().small();
        let toolbar = h_flex()
            .gap_1()
            .p_1()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .shadow_lg()
            .child(
                button("fit-image")
                    .icon(gpui_component::IconName::Search)
                    .label("Fit")
                    .selected(self.fit)
                    .tooltip("Fit to the window, or show the real size")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.fit = !this.fit;
                        cx.notify();
                    })),
            )
            .child(
                div().debug_selector(|| "copy-image".into()).child(
                    button("copy-image")
                        .icon(gpui_component::IconName::Copy)
                        .tooltip("Copy")
                        .on_click(cx.listener(|this, _, _, cx| {
                            cx.write_to_clipboard(ClipboardItem::new_image(&this.image));
                        })),
                ),
            )
            .child(
                button("save-image")
                    .icon(Icon::new(gpui_kit_assets::IconName::Download))
                    .tooltip("Save")
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            );
        let keep_open =
            |_: &gpui::MouseDownEvent, _: &mut Window, cx: &mut App| cx.stop_propagation();
        div()
            .id("image-viewer")
            .debug_selector(|| "image-viewer".into())
            .track_focus(&self.focus)
            .absolute()
            .inset_0()
            .occlude()
            .bg(gpui::black().opacity(0.85))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.close(window, cx);
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| this.close(window, cx)),
            )
            .child(
                v_flex()
                    .size_full()
                    .child(
                        h_flex()
                            .h(px(36.))
                            .pl(px(16.).max(super::traffic_lights_width(window)))
                            .gap_2()
                            .text_sm()
                            .text_color(gpui::white())
                            .child(div().flex_1().truncate().child(self.title.clone()))
                            .child(
                                div().on_mouse_down(MouseButton::Left, keep_open).child(
                                    button("close-image")
                                        .icon(gpui_component::IconName::Close)
                                        .tooltip("Close")
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.close(window, cx)
                                        })),
                                ),
                            )
                            // The window's own buttons stay at hand.
                            .child(
                                TitleBar::new()
                                    .w_auto()
                                    .pl_0()
                                    .bg(gpui::transparent_black())
                                    .border_0()
                                    .text_color(gpui::white()),
                            ),
                    )
                    .child(
                        v_flex()
                            .flex_1()
                            .min_h_0()
                            .items_center()
                            .justify_center()
                            .gap_4()
                            .child(
                                div()
                                    .on_mouse_down(MouseButton::Left, keep_open)
                                    .rounded(theme.radius)
                                    .overflow_hidden()
                                    .shadow_lg()
                                    .child(picture),
                            )
                            .child(
                                div()
                                    .on_mouse_down(MouseButton::Left, keep_open)
                                    .child(toolbar),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{ClipboardEntry, ImageFormat, Modifiers, TestAppContext};
    use gpui_component::Root;

    use super::*;

    struct Empty;

    impl Render for Empty {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().children(render_shown_image(cx))
        }
    }

    #[gpui::test]
    fn shows_an_image_and_copies_it(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|_| Empty);
            Root::new(view, window, cx)
        });
        let image = Arc::new(Image::from_bytes(ImageFormat::Gif, b"GIF89a".to_vec()));
        cx.update(|window, cx| open_image(image.clone(), "Image #1", window, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("image-viewer").is_some());

        let copy = cx.debug_bounds("copy-image").unwrap().center();
        cx.simulate_click(copy, Modifiers::default());
        let copied = cx.read_from_clipboard().unwrap().into_entries().next();
        assert!(matches!(copied, Some(ClipboardEntry::Image(it)) if it.bytes == image.bytes));

        cx.simulate_keystrokes("escape");
        assert!(cx.debug_bounds("image-viewer").is_none());
    }
}

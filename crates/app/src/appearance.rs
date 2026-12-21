//! Applies the user's appearance settings to the theme.

use domain::state::{Appearance, ThemeChoice};
use gpui::{App, WindowAppearance, px};
use gpui_component::{Theme, ThemeMode};

use crate::assets::MONO_FONT;

/// The system's font, which GPUI resolves on every platform.
const SYSTEM_FONT: &str = ".SystemUIFont";

/// Sets the theme, fonts and sizes of every window. Call it after
/// [`crate::assets::use_mono_font`], and again when the system turns light or
/// dark.
pub fn apply(appearance: &Appearance, cx: &mut App) {
    let mode = match appearance.theme {
        ThemeChoice::Light => ThemeMode::Light,
        ThemeChoice::Dark => ThemeMode::Dark,
        ThemeChoice::System => match cx.window_appearance() {
            WindowAppearance::Light | WindowAppearance::VibrantLight => ThemeMode::Light,
            WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
        },
    };
    Theme::change(mode, None, cx);
    // Through `update`, so the text views and editors follow too.
    Theme::update(cx, |theme| {
        theme.font_family = appearance
            .font
            .as_deref()
            .unwrap_or(SYSTEM_FONT)
            .to_owned()
            .into();
        theme.font_size = px(appearance.font_size);
        theme.mono_font_family = appearance
            .mono_font
            .as_deref()
            .unwrap_or(MONO_FONT)
            .to_owned()
            .into();
        theme.mono_font_size = px(appearance.mono_font_size);
    });
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn applies_the_theme_fonts_and_sizes(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            let mut appearance = Appearance {
                theme: ThemeChoice::Light,
                font: Some("Inter".into()),
                font_size: 14.,
                mono_font: Some("Fira Code".into()),
                mono_font_size: 12.,
            };
            apply(&appearance, cx);
            let theme = Theme::global(cx);
            assert!(!theme.mode.is_dark());
            assert_eq!(theme.font_family, "Inter");
            assert_eq!((theme.font_size, theme.mono_font_size), (px(14.), px(12.)));
            assert_eq!(
                cx.global::<gpui_base::Theme>().tokens.typography.mono,
                "Fira Code"
            );

            // Back to the defaults.
            appearance = Appearance::default();
            apply(&appearance, cx);
            let theme = Theme::global(cx);
            assert!(theme.mode.is_dark());
            assert_eq!(theme.font_family, SYSTEM_FONT);
            assert_eq!(theme.mono_font_family, MONO_FONT);
        });
    }
}

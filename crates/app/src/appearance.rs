//! Applies the user's appearance settings to the theme.

use domain::state::{Appearance, ThemeChoice};
use std::rc::Rc;

use gpui::{App, SharedString, WindowAppearance, px};
use gpui_component::{Theme, ThemeConfig, ThemeMode, ThemeRegistry};

use crate::assets::MONO_FONT;

/// The system's font, which GPUI resolves on every platform.
const SYSTEM_FONT: &str = ".SystemUIFont";

/// Sets the theme, fonts and sizes of every window. Call it after
/// [`crate::assets::use_mono_font`] and [`crate::assets::load_themes`], and
/// again when the system turns light or dark.
pub fn apply(appearance: &Appearance, cx: &mut App) {
    let mode = match appearance.theme {
        ThemeChoice::Light => ThemeMode::Light,
        ThemeChoice::Dark => ThemeMode::Dark,
        ThemeChoice::System => match cx.window_appearance() {
            WindowAppearance::Light | WindowAppearance::VibrantLight => ThemeMode::Light,
            WindowAppearance::Dark | WindowAppearance::VibrantDark => ThemeMode::Dark,
        },
    };
    let light = theme(appearance.light_theme.as_deref(), ThemeMode::Light, cx);
    let dark = theme(appearance.dark_theme.as_deref(), ThemeMode::Dark, cx);
    let current = Theme::global_mut(cx);
    current.light_theme = light;
    current.dark_theme = dark;
    // Loads the theme of the mode, also when the mode stays.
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

/// The registered theme `name` of `mode`, or the default one of `mode`.
fn theme(name: Option<&str>, mode: ThemeMode, cx: &App) -> Rc<ThemeConfig> {
    let registry = ThemeRegistry::global(cx);
    name.and_then(|name| registry.themes().get(name))
        .filter(|theme| theme.mode == mode)
        .unwrap_or(&registry.default_themes()[&mode])
        .clone()
}

/// The names of the registered themes of `mode`, sorted.
pub fn themes(mode: ThemeMode, cx: &App) -> Vec<SharedString> {
    let mut names = ThemeRegistry::global(cx)
        .themes()
        .values()
        .filter(|theme| theme.mode == mode && !theme.is_default)
        .map(|theme| theme.name.clone())
        .collect::<Vec<_>>();
    names.sort_unstable();
    names
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn applies_the_theme_fonts_and_sizes(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::assets::load_themes(cx);
            let mut appearance = Appearance {
                theme: ThemeChoice::Light,
                light_theme: Some("Catppuccin Latte".into()),
                dark_theme: Some("Tokyo Night".into()),
                font: Some("Inter".into()),
                font_size: 14.,
                mono_font: Some("Fira Code".into()),
                mono_font_size: 12.,
            };
            apply(&appearance, cx);
            let theme = Theme::global(cx);
            assert!(!theme.mode.is_dark());
            assert_eq!(theme.theme_name(), "Catppuccin Latte");
            assert_eq!(theme.font_family, "Inter");
            assert_eq!((theme.font_size, theme.mono_font_size), (px(14.), px(12.)));
            assert_eq!(
                cx.global::<gpui_base::Theme>().tokens.typography.mono,
                "Fira Code"
            );

            // The dark one shows in the dark.
            appearance.theme = ThemeChoice::Dark;
            apply(&appearance, cx);
            assert_eq!(Theme::global(cx).theme_name(), "Tokyo Night");
            assert!(themes(ThemeMode::Dark, cx).contains(&"Tokyo Night".into()));
            assert!(!themes(ThemeMode::Light, cx).contains(&"Tokyo Night".into()));

            // Back to the defaults.
            let default_dark = ThemeRegistry::global(cx).default_dark_theme().name.clone();
            appearance = Appearance::default();
            apply(&appearance, cx);
            let theme = Theme::global(cx);
            assert!(theme.mode.is_dark());
            assert_eq!(theme.theme_name(), &default_dark);
            assert_eq!(theme.font_family, SYSTEM_FONT);
            assert_eq!(theme.mono_font_family, MONO_FONT);
        });
    }
}

//! The icons, fonts and themes that the app ships with.

use std::borrow::Cow;

use gpui::{App, AssetSource, Result, SharedString};
use gpui_component::{Theme, ThemeRegistry};

/// JetBrains Mono with the Nerd Font icons, for code.
pub const MONO_FONT: &str = "JetBrainsMono Nerd Font";

/// Makes code show in the embedded [`MONO_FONT`], also where it is not installed.
/// Call it after the theme is set, which picks its own font.
pub fn use_mono_font(cx: &mut App) {
    let fonts = [
        include_bytes!("../assets/fonts/JetBrainsMonoNerdFont-Regular.ttf").as_slice(),
        include_bytes!("../assets/fonts/JetBrainsMonoNerdFont-Bold.ttf").as_slice(),
    ];
    cx.text_system()
        .add_fonts(fonts.map(Cow::Borrowed).to_vec())
        .expect("the embedded fonts are valid");
    board::ui::fonts::register_hand_drawn_fonts(cx);
    // Through `update`, so the text views and editors get the font too.
    Theme::update(cx, |theme| theme.mono_font_family = MONO_FONT.into());
}

/// Registers the themes of gpui-kit, which the appearance settings choose from.
pub fn load_themes(cx: &mut App) {
    let themes = [
        include_str!("../assets/themes/adventure.json"),
        include_str!("../assets/themes/alduin.json"),
        include_str!("../assets/themes/asciinema.json"),
        include_str!("../assets/themes/aurora.json"),
        include_str!("../assets/themes/ayu.json"),
        include_str!("../assets/themes/catppuccin.json"),
        include_str!("../assets/themes/everforest.json"),
        include_str!("../assets/themes/fahrenheit.json"),
        include_str!("../assets/themes/flexoki.json"),
        include_str!("../assets/themes/gruvbox.json"),
        include_str!("../assets/themes/harper.json"),
        include_str!("../assets/themes/hybrid.json"),
        include_str!("../assets/themes/jellybeans.json"),
        include_str!("../assets/themes/kibble.json"),
        include_str!("../assets/themes/macos-classic.json"),
        include_str!("../assets/themes/mellifluous.json"),
        include_str!("../assets/themes/molokai.json"),
        include_str!("../assets/themes/solarized.json"),
        include_str!("../assets/themes/spaceduck.json"),
        include_str!("../assets/themes/tokyonight.json"),
        include_str!("../assets/themes/twilight.json"),
    ];
    let registry = ThemeRegistry::global_mut(cx);
    for theme in themes {
        registry
            .load_themes_from_str(theme)
            .expect("the embedded themes are valid");
    }
}

gpui_kit_assets::icon_assets!(
    ExtraIcons,
    [
        ArrowUpRight,
        Book,
        CornerDownLeft,
        Download,
        FolderBookmark,
        GitBranch,
        GitMerge,
        House,
        KeyRound,
        ListEnd,
        MessageSquare,
        PanelRight,
        Paperclip,
        Pencil,
        Reply,
        Shield,
        Sparkles,
        SquareTerminal,
        Trash,
        Wrench
    ]
);

/// The icons of the UI kit, and the ones that it leaves out.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match ExtraIcons.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => match board::ui::icons::load(path) {
                Some(icon) => Ok(Some(Cow::Borrowed(icon))),
                None => gpui_kit_assets::Assets.load(path),
            },
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = gpui_kit_assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn code_uses_the_embedded_font(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            use_mono_font(cx);
            assert_eq!(Theme::global(cx).mono_font_family, MONO_FONT);
            let base = cx.global::<gpui_base::Theme>();
            assert_eq!(base.tokens.typography.mono, MONO_FONT);
        });
    }
}

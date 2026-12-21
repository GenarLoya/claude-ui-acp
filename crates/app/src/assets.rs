//! The icons and fonts that the app ships with.

use std::borrow::Cow;

use gpui::{App, AssetSource, Result, SharedString};
use gpui_component::Theme;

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
    // Through `update`, so the text views and editors get the font too.
    Theme::update(cx, |theme| theme.mono_font_family = MONO_FONT.into());
}

gpui_kit_assets::icon_assets!(
    ExtraIcons,
    [
        CornerDownLeft,
        FolderBookmark,
        GitBranch,
        GitMerge,
        ListEnd,
        MessageSquare,
        PanelRight,
        Paperclip,
        Pencil,
        Shield,
        Trash
    ]
);

/// The icons of the UI kit, and the ones that it leaves out.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match ExtraIcons.load(path)? {
            Some(icon) => Ok(Some(icon)),
            None => gpui_kit_assets::Assets.load(path),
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

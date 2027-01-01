use crate::kit::*;

include!(concat!(env!("OUT_DIR"), "/icons_generated.rs"));

/// Apart from the icons of the app.
const PREFIX: &str = "board/";

/// The icon at `path`, for the asset source of the app.
pub fn load(path: &str) -> Option<&'static [u8]> {
    let name = path.strip_prefix(PREFIX)?;
    let (_, svg) = ICON_FILES.iter().find(|(file, _)| *file == name)?;
    Some(svg.as_bytes())
}

pub fn icon_path(name: &str) -> SharedString {
    format!("{PREFIX}{name}.svg").into()
}

pub fn has_icon(name: &str) -> bool {
    ICON_FILES
        .iter()
        .any(|(file, _)| *file == format!("{name}.svg"))
}

pub fn icon_names() -> impl Iterator<Item = &'static str> {
    ICON_FILES
        .iter()
        .map(|(file, _)| file.strip_suffix(".svg").unwrap_or(file))
}

pub fn icon_source(name: &str) -> Option<&'static str> {
    ICON_FILES
        .iter()
        .find(|(file, _)| *file == format!("{name}.svg"))
        .map(|(_, svg)| *svg)
}

pub fn icon(name: &str, size: f32, color: Rgba) -> impl IntoElement + use<> {
    debug_assert!(
        has_icon(name),
        "{name} is not in the bundled icon set — check the spelling against assets/icons/"
    );
    svg()
        .path(icon_path(name))
        .flex_shrink_0()
        .size(px(size))
        .text_color(color)
}

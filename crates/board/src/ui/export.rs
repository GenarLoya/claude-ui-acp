use std::collections::HashMap;

use crate::{
    core::{
        element::Element,
        scene::{AppState, BinaryFileData, Scene},
    },
    render::export::SvgExporter,
};

pub type BinaryFiles = HashMap<String, BinaryFileData>;

pub fn export_svg(scene: &Scene, background: &str) -> String {
    SvgExporter::export(scene, background)
}

pub fn export_svg_with_files(scene: &Scene, background: &str, files: &BinaryFiles) -> String {
    SvgExporter::export_with_files(scene, background, files)
}

/// Dark mode is applied by the renderer as the upstream `invert(93%)
/// hue-rotate(180deg)` filter, so it has to travel with the export call.
pub fn export_svg_with_dark_mode(
    scene: &Scene,
    background: &str,
    files: &BinaryFiles,
    dark_mode: bool,
) -> String {
    SvgExporter::export_with_options(scene, background, files, dark_mode)
}

pub fn export_png(scene: &Scene, background: &str, scale: f32) -> Result<Vec<u8>, String> {
    crate::render::export::export_png(scene, background, scale)
}

pub fn export_png_with_files(
    scene: &Scene,
    background: &str,
    scale: f32,
    files: &BinaryFiles,
) -> Result<Vec<u8>, String> {
    crate::render::export::export_png_with_files(scene, background, scale, files)
}

pub fn export_png_with_dark_mode(
    scene: &Scene,
    background: &str,
    scale: f32,
    files: &BinaryFiles,
    dark_mode: bool,
) -> Result<Vec<u8>, String> {
    crate::render::export::export_png_with_options(scene, background, scale, files, dark_mode)
}

pub fn export_selected_png(
    scene: &Scene,
    ids: &[String],
    background: &str,
    scale: f32,
) -> Result<Vec<u8>, String> {
    let mut tmp = Scene::new();
    for e in scene.non_deleted() {
        if ids.iter().any(|id| id == e.id()) {
            tmp.add(e.clone());
        }
    }
    crate::render::export::export_png(&tmp, background, scale)
}

pub fn export_selected_svg(scene: &Scene, ids: &[String], background: &str) -> String {
    let mut tmp = Scene::new();
    for e in scene.non_deleted() {
        if ids.iter().any(|id| id == e.id()) {
            tmp.add(e.clone());
        }
    }
    SvgExporter::export(&tmp, background)
}

pub fn export_element_json(element: &Element) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(element)
}

pub fn import_element_json(json: &str) -> Result<Element, serde_json::Error> {
    serde_json::from_str(json)
}

pub fn json_to_scene(json: &str) -> Result<(Scene, AppState), anyhow::Error> {
    let drawing = crate::core::file::read(json).map_err(anyhow::Error::msg)?;
    let mut app_state = AppState::default();
    if !drawing.background.is_empty() {
        app_state.view_background_color = drawing.background;
    }
    app_state.files = drawing.files;
    Ok((drawing.scene, app_state))
}

pub fn scene_to_json(scene: &Scene, app_state: &AppState) -> Result<String, anyhow::Error> {
    crate::core::file::write(&crate::core::file::Drawing {
        scene: scene.clone(),
        background: app_state.view_background_color.clone(),
        files: app_state.files.clone(),
    })
    .map_err(anyhow::Error::msg)
}

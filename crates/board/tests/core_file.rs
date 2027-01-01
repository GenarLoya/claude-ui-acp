use board::{
    core::{
        Point,
        element::{Element, ElementBase, ElementType},
        file::{Drawing, merge, read, stamp, write},
        types::RoundnessType,
    },
    state::Tool,
    ui::editor::Editor,
};
use gpui::Modifiers;
use serde_json::{Value, json};

/// In the form of excalidraw.com: two boxes, one with a label, and a curved arrow that
/// goes to the left between them.
const SAVED: &str = include_str!("fixtures/excalidraw.com.excalidraw");

fn shape(id: &str, x: f64) -> Element {
    let mut base = ElementBase::new(id.to_string(), ElementType::Rectangle);
    (base.x, base.width, base.height, base.version_nonce) = (x, 10., 10., 7);
    Element::Rectangle { base }
}

fn drawing(elements: Vec<Element>) -> Drawing {
    let mut drawing = Drawing::default();
    drawing.scene.elements = elements;
    drawing
}

fn versioned(id: &str, x: f64, version: i64, nonce: i64) -> Element {
    let mut element = shape(id, x);
    element.base_mut().version = version;
    element.base_mut().version_nonce = nonce;
    element
}

fn look(drawing: &Drawing) -> Vec<(&str, f64)> {
    let elements = drawing.scene.elements.iter();
    elements.map(|it| (it.id(), it.base().x)).collect()
}

fn points(element: &Element) -> Vec<Point> {
    match element {
        Element::Arrow(arrow) => arrow.linear.points.clone(),
        Element::Freedraw(stroke) => stroke.points.clone(),
        other => panic!("{:?} has no points", other.kind()),
    }
}

#[test]
fn a_file_of_excalidraw_opens_and_goes_back_the_same() {
    let drawing = read(SAVED).unwrap();
    assert_eq!(drawing.background, "#f8f9fa");
    let arrow = drawing.scene.get("arrow").unwrap();
    assert_eq!(
        points(arrow),
        [(500., 130.), (400., 100.), (310., 130.)].map(|(x, y)| Point::new(x, y))
    );
    assert_eq!((arrow.base().x, arrow.base().y), (310., 100.));
    let Some(Element::Text(label)) = drawing.scene.get("label") else {
        panic!("the label is gone")
    };
    assert_eq!(label.text, "The first of both boxes");
    assert!(drawing.scene.get("removed").is_none());

    let saved: Value = serde_json::from_str(SAVED).unwrap();
    let written: Value = serde_json::from_str(&write(&drawing).unwrap()).unwrap();
    let by_id = |file: &Value, id: &str| {
        let elements = file["elements"].as_array().unwrap();
        elements.iter().find(|it| it["id"] == id).unwrap().clone()
    };
    for id in ["left", "right", "label", "arrow", "stroke"] {
        let (before, after) = (by_id(&saved, id), by_id(&written, id));
        for (name, value) in before.as_object().unwrap() {
            // Numbers come back as 1.0 instead of 1; the label is wrapped by our widths.
            let number = value.as_f64().map(|it| after[name].as_f64() == Some(it));
            let equal = number.unwrap_or_else(|| after[name] == *value);
            let list = name == "points" || name == "pressures" || name.ends_with("Binding");
            assert!(
                equal || list || (id, name.as_str()) == ("label", "text"),
                "{id}.{name}"
            );
        }
    }
    let arrow = by_id(&written, "arrow");
    assert_eq!(
        arrow["points"],
        json!([[0., 0.], [-100., -30.], [-190., 0.]])
    );
    assert_eq!(arrow["startBinding"]["elementId"], "right");
    assert_eq!(by_id(&written, "stroke")["points"][1], json!([5., 8.]));
}

#[test]
fn older_and_incomplete_files_get_defaults() {
    let drawing = read(
        r##"{ "type": "excalidraw", "version": 1, "elements": [
            { "id": "a", "type": "rectangle", "x": 1, "y": 2, "width": 30, "height": 40,
              "strokeSharpness": "round", "opacity": null, "fillStyle": "new-style" },
            { "id": "b", "type": "text", "x": 0, "y": 0, "width": 50, "height": 25,
              "text": "hi", "font": "28px Virgil" },
            { "id": "c", "type": "draw", "x": 5, "y": 5, "width": 10, "height": 0,
              "points": [[0, 0], [10, 0]] },
            { "id": "d", "type": "arrow", "x": 0, "y": 0, "width": 10, "height": 0,
              "points": [[0, 0], [10, 0]], "endArrowhead": "of-tomorrow",
              "startBinding": { "elementId": "a", "focus": 0.1, "gap": 4 } }
        ] }"##,
    )
    .unwrap();
    let base = drawing.scene.get("a").unwrap().base();
    assert_eq!((base.opacity, base.width), (100., 30.));
    assert_eq!(base.roundness.unwrap().kind, RoundnessType::Legacy);
    let Some(Element::Text(text)) = drawing.scene.get("b") else {
        panic!("no text")
    };
    assert_eq!((text.font_size, text.original_text.as_str()), (28., "hi"));
    assert_eq!(drawing.scene.get("c").unwrap().kind(), ElementType::Line);
    let Some(Element::Arrow(arrow)) = drawing.scene.get("d") else {
        panic!("no arrow")
    };
    assert_eq!(arrow.linear.end_arrowhead, None);
    assert_eq!(arrow.linear.start_binding.as_ref().unwrap().element_id, "a");
    // The shape is told about its arrow, for Excalidraw to move it along.
    let written: Value = serde_json::from_str(&write(&drawing).unwrap()).unwrap();
    assert_eq!(
        written["elements"][0]["boundElements"],
        json!([{ "id": "d", "type": "arrow" }])
    );
}

#[test]
fn what_would_be_lost_is_an_error() {
    assert!(read("not json").is_err());
    assert!(read("{}").is_err());
    assert!(read("[1, 2]").is_err());
    let error = read(r#"{ "elements": [{ "id": "a", "type": "hologram" }] }"#).unwrap_err();
    assert_eq!(error, "element 1 (a): unknown type \"hologram\"");
    let error = read(r#"{ "elements": [{ "id": "a", "type": "line", "points": 3 }] }"#);
    assert!(error.unwrap_err().starts_with("element 1 (a): \"points\""));
    assert_eq!(read(" \n").unwrap(), Drawing::default());
}

#[test]
fn a_merge_takes_what_each_side_changed() {
    let base = drawing(vec![shape("a", 0.), shape("b", 0.), shape("c", 0.)]);
    // We moved `a`, removed `b` and drew `ours`; they moved `c` and drew `theirs`.
    let ours = drawing(vec![shape("a", 5.), shape("ours", 1.), shape("c", 0.)]);
    let theirs = drawing(vec![
        shape("a", 0.),
        shape("b", 0.),
        shape("theirs", 2.),
        shape("c", 9.),
    ]);
    let expected = [("a", 5.), ("ours", 1.), ("theirs", 2.), ("c", 9.)];
    assert_eq!(look(&merge(&base, &ours, &theirs)), expected);
}

#[test]
fn the_newer_version_of_an_element_wins() {
    let base = drawing(vec![versioned("a", 0., 1, 7)]);
    let merged = |ours: Element, theirs: Element| {
        let merged = merge(&base, &drawing(vec![ours]), &drawing(vec![theirs]));
        merged.scene.elements[0].base().x
    };
    assert_eq!(
        merged(versioned("a", 1., 3, 9), versioned("a", 2., 2, 1)),
        1.
    );
    assert_eq!(
        merged(versioned("a", 1., 2, 1), versioned("a", 2., 3, 9)),
        2.
    );
    assert_eq!(
        merged(versioned("a", 1., 2, 1), versioned("a", 2., 2, 9)),
        1.
    );
    assert_eq!(
        merged(versioned("a", 1., 2, 9), versioned("a", 2., 2, 1)),
        2.
    );
    // A file edited by hand keeps its versions, and still counts as a change.
    assert_eq!(
        merged(versioned("a", 0., 1, 7), versioned("a", 2., 1, 7)),
        2.
    );
}

#[test]
fn a_change_wins_over_a_removal() {
    let base = drawing(vec![shape("a", 0.), shape("b", 0.)]);
    let ours = drawing(vec![shape("a", 5.)]);
    let theirs = drawing(vec![shape("b", 6.)]);
    let mut merged = merge(&base, &ours, &theirs);
    merged.scene.elements.sort_by(|a, b| a.id().cmp(b.id()));
    assert_eq!(look(&merged), [("a", 5.), ("b", 6.)]);
    assert!(look(&merge(&base, &drawing(Vec::new()), &base)).is_empty());
    assert!(look(&merge(&base, &base, &drawing(Vec::new()))).is_empty());
}

#[test]
fn a_new_order_is_kept_from_either_side() {
    let all = |ids: [&str; 3]| drawing(ids.map(|id| shape(id, 0.)).to_vec());
    let (base, turned) = (all(["a", "b", "c"]), all(["c", "a", "b"]));
    let ids = |drawing: Drawing| {
        let ids = drawing.scene.elements.iter().map(|it| it.id().to_string());
        ids.collect::<String>()
    };
    assert_eq!(ids(merge(&base, &turned, &base)), "cab");
    assert_eq!(ids(merge(&base, &base, &turned)), "cab");
}

#[test]
fn only_what_changed_gets_a_new_version() {
    let base = drawing(vec![versioned("a", 0., 4, 7), versioned("b", 0., 4, 7)]);
    let mut ours = base.clone();
    ours.scene.elements[0].base_mut().x = 3.;
    stamp(&base.scene, &mut ours.scene);
    let versions = |at: usize| ours.scene.elements[at].base();
    assert_eq!(versions(0).version, 5);
    assert_ne!(versions(0).version_nonce, 7);
    assert_eq!((versions(1).version, versions(1).version_nonce), (4, 7));
}

fn dragging(elements: Vec<Element>) -> (Editor, Drawing) {
    let mut editor = Editor::new();
    editor.open(drawing(elements));
    let base = editor.drawing();
    editor.set_tool(Tool::Selection);
    editor.on_canvas_mouse_down(5., 5., Modifiers::default(), 1);
    editor.on_canvas_mouse_move(25., 5., Modifiers::default());
    (editor, base)
}

fn at(editor: &Editor, id: &str) -> Option<f64> {
    editor.document.scene.get(id).map(|it| it.base().x)
}

#[test]
fn a_change_on_disk_joins_a_drag_and_stays_after_undo() {
    let (mut editor, base) = dragging(vec![shape("a", 0.), shape("b", 100.)]);
    let theirs = drawing(vec![shape("a", 0.), shape("b", 200.), shape("c", 300.)]);
    editor.follow(&base, &theirs);
    editor.on_canvas_mouse_move(35., 5., Modifiers::default());
    editor.on_canvas_mouse_up(35., 5., Modifiers::default());
    assert_eq!(at(&editor, "a"), Some(30.));
    assert_eq!(
        (at(&editor, "b"), at(&editor, "c")),
        (Some(200.), Some(300.))
    );
    editor.on_undo();
    assert_eq!(at(&editor, "a"), Some(0.));
    assert_eq!(
        (at(&editor, "b"), at(&editor, "c")),
        (Some(200.), Some(300.))
    );
}

#[test]
fn a_drawing_of_claude_in_a_drag_is_its_own_step() {
    let (mut editor, _) = dragging(vec![shape("a", 0.)]);
    let add = |scene: &mut board::Scene| {
        scene.elements.push(shape("claude", 50.));
        Ok(())
    };
    editor.draw(add).unwrap();
    editor.on_canvas_mouse_move(35., 5., Modifiers::default());
    editor.on_canvas_mouse_up(35., 5., Modifiers::default());
    assert_eq!(
        (at(&editor, "a"), at(&editor, "claude")),
        (Some(30.), Some(50.))
    );
    editor.on_undo();
    assert_eq!(
        (at(&editor, "a"), at(&editor, "claude")),
        (Some(0.), Some(50.))
    );
    editor.on_undo();
    assert_eq!((at(&editor, "a"), at(&editor, "claude")), (Some(0.), None));
}

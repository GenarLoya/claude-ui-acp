//! Boards in tabs, and what Claude draws on them.

use board::{
    core::{
        element::{Element, ElementType},
        file::{Drawing, read, write},
        types::Theme,
    },
    ui::editor::Editor,
};
use gpui::{MouseButton, Pixels, Point};
use serde_json::json;

use super::{
    agent_tools::{bot, working},
    *,
};

const RECTANGLE: &str = r##"{ "type": "excalidraw", "elements": [
    { "id": "old", "type": "rectangle", "x": 0, "y": 0, "width": 100, "height": 100,
      "backgroundColor": "#a5d8ff" }
] }"##;

impl Fixture<'_> {
    fn open_board(&mut self, project: &Path, path: &Path) {
        let (project, path) = (project.to_owned(), path.to_owned());
        self.update(|this, window, cx| this.open_file(project, path, window, cx));
    }

    fn editor<R>(&mut self, path: &Path, read: impl FnOnce(&mut Editor) -> R) -> R {
        let path = path.to_owned();
        self.update(|this, _, cx| {
            let board = this.boards[&path].view.read(cx);
            let editor = board.editor().expect("a drawing").clone();
            editor.update(cx, |editor, _| read(editor))
        })
    }

    fn kinds(&mut self, path: &Path) -> Vec<ElementType> {
        self.editor(path, |editor| {
            let elements = editor.document.scene.elements.iter();
            elements.map(Element::kind).collect()
        })
    }

    /// A point of the board that shows, from its middle.
    fn on_board(&mut self, x: f32, y: f32) -> Point<Pixels> {
        let bounds = self.cx.debug_bounds("board").expect("a board");
        bounds.center() + point(px(x), px(y))
    }

    fn press(&mut self, x: f32, y: f32) {
        let at = self.on_board(x, y);
        let none = Modifiers::default();
        self.cx.simulate_mouse_move(at, None, none);
        self.cx.simulate_mouse_down(at, MouseButton::Left, none);
        self.settle();
    }

    fn drag_to(&mut self, x: f32, y: f32) {
        let at = self.on_board(x, y);
        let none = Modifiers::default();
        self.cx.simulate_mouse_move(at, MouseButton::Left, none);
        self.settle();
    }

    fn release(&mut self, x: f32, y: f32) {
        let at = self.on_board(x, y);
        let none = Modifiers::default();
        self.cx.simulate_mouse_up(at, MouseButton::Left, none);
        self.settle();
    }

    /// Draws a rectangle by hand, below the middle.
    fn draw_rectangle(&mut self) {
        self.keys("r");
        self.press(-50., 80.);
        self.drag_to(50., 140.);
        self.release(50., 140.);
    }
}

fn drawing(path: &Path) -> Drawing {
    read(&fs::read_to_string(path).unwrap()).unwrap()
}

fn count(path: &Path) -> usize {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| read(&text).ok())
        .map_or(0, |drawing| drawing.scene.elements.len())
}

#[gpui::test]
fn a_board_opens_and_saves_what_is_drawn(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    let path = project.join("flow.excalidraw");
    fs::write(&path, RECTANGLE).unwrap();
    app.click("right-Files");
    app.wait_for("the file in the tree", |app| {
        app.shows("tree-flow.excalidraw")
    });
    app.click("tree-flow.excalidraw");
    assert!(app.shows("board") && !app.shows("editor"));
    assert_eq!(app.kinds(&path), [ElementType::Rectangle]);

    // Looking at it writes nothing, nor does a click or the zoom.
    app.press(-300., 200.);
    app.release(-300., 200.);
    app.keys(secondary!("="));
    app.cx.executor().advance_clock(Duration::from_secs(2));
    app.settle();
    assert_eq!(fs::read_to_string(&path).unwrap(), RECTANGLE);

    app.draw_rectangle();
    assert_eq!(count(&path), 1, "not at once");
    app.cx.executor().advance_clock(Duration::from_millis(600));
    app.settle();
    assert_eq!(count(&path), 2);
    assert!(!app.shows("unsaved-0"));

    // Undo is saved too.
    app.keys(secondary!("z"));
    app.cx.executor().advance_clock(Duration::from_millis(600));
    app.settle();
    assert_eq!(count(&path), 1);

    // Closing does not wait.
    app.draw_rectangle();
    app.keys(secondary!("w"));
    assert!(!app.shows("tab-0"));
    assert_eq!(count(&path), 2);
}

#[gpui::test]
fn a_board_follows_the_theme_and_leaves_the_apps_shortcuts(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    let path = project.join("flow.excalidraw");
    fs::write(&path, RECTANGLE).unwrap();
    app.open_board(&project, &path);
    let theme = |app: &mut Fixture| app.editor(&path, |editor| editor.document.theme);
    for (mode, expected) in [
        (gpui_component::ThemeMode::Dark, Theme::Dark),
        (gpui_component::ThemeMode::Light, Theme::Light),
    ] {
        app.update(|_, window, cx| gpui_component::Theme::change(mode, Some(window), cx));
        assert_eq!(theme(&mut app), expected);
    }
    app.press(-300., 200.);
    app.release(-300., 200.);
    app.keys(secondary!("shift-p"));
    assert!(app.shows("command-palette"));
}

#[gpui::test]
fn a_board_shows_whole_until_the_user_works_on_it(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    let path = project.join("flow.excalidraw");
    fs::write(
        &path,
        RECTANGLE.replace("\"width\": 100", "\"width\": 2000"),
    )
    .unwrap();
    app.open_board(&project, &path);
    // Where the left and right edges of the shape are, and the width of the board.
    let edges = |app: &mut Fixture| {
        let width = app.cx.debug_bounds("board").unwrap().size.width.to_f64();
        app.editor(&path, |editor| {
            let (zoom, left) = (editor.document.zoom, editor.document.scroll.x);
            (left, left + 2000. * zoom, width)
        })
    };
    for size in [900., 1600.] {
        app.cx.simulate_resize(gpui::size(px(size), px(800.)));
        app.settle();
        let (left, right, width) = edges(&mut app);
        assert!(left > 0. && right < width, "{left} {right} {width}");
        assert!((left + right - width).abs() < 1., "{left} {right} {width}");
    }
    app.press(-300., 200.);
    app.release(-300., 200.);
    let before = edges(&mut app);
    app.cx.simulate_resize(gpui::size(px(1000.), px(800.)));
    app.settle();
    let after = edges(&mut app);
    assert_eq!((before.0, before.1), (after.0, after.1));
}

#[gpui::test]
fn boards_come_back_after_a_restart(cx: &mut TestAppContext) {
    let folder = folder();
    let project = folder.path().join("app");
    let path = project.join("flow.excalidraw");
    fs::create_dir_all(&project).unwrap();
    fs::write(&path, RECTANGLE).unwrap();
    let mut app = Fixture::with(
        folder,
        FakeClaude::default(),
        |state, _| {
            state.add_project(&project);
            let path = path.clone();
            let project = project.clone();
            state.layout.open_tab(Tab::File { project, path });
        },
        cx,
    );
    assert!(app.shows("board"));
    assert_eq!(app.kinds(&path), [ElementType::Rectangle]);
    app.draw_rectangle();
    // The tab is in the state that the next start reads.
    app.update(|this, _, cx| this.save(cx));
    let tabs = app.saved().layout.tabs;
    assert!(matches!(&tabs[..], [Tab::File { path: open, .. }] if *open == path));
    // Closing the window keeps the last change.
    assert!(app.update(|this, window, cx| this.may_close_window(window, cx)));
    assert_eq!(count(&path), 2);
}

#[gpui::test]
fn a_board_takes_in_changes_on_disk(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    let path = project.join("flow.excalidraw");
    fs::write(&path, RECTANGLE).unwrap();
    app.open_board(&project, &path);

    // Another program moves the old shape while the user draws one.
    app.draw_rectangle();
    let mut theirs = read(RECTANGLE).unwrap();
    let base = theirs.scene.elements[0].base_mut();
    (base.x, base.version) = (500., 2);
    fs::write(&path, write(&theirs).unwrap()).unwrap();
    app.wait_for("both changes", |app| {
        let x = app.editor(&path, |editor| {
            editor.document.scene.get("old").map(|it| it.base().x)
        });
        x == Some(500.) && count(&path) == 2
    });
    assert_eq!(app.kinds(&path).len(), 2);
    assert_eq!(drawing(&path).scene.get("old").unwrap().base().x, 500.);

    // Something that is not a drawing is never written over.
    fs::write(&path, "<<<<<<< ours").unwrap();
    app.wait_for("the error", |app| app.shows("board-error"));
    app.draw_rectangle();
    app.keys(secondary!("s"));
    assert!(app.shows("board") && app.shows("unsaved-0"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "<<<<<<< ours");
    // Closing asks, as the drawing would be lost.
    app.keys(secondary!("w"));
    assert!(app.shows("tab-0"));
    app.keys("escape");

    fs::write(&path, write(&theirs).unwrap()).unwrap();
    // It has the last shape, but not the one that the other program removed.
    app.wait_for("the end of the error", |app| {
        !app.shows("board-error") && count(&path) == 2
    });
    assert!(!app.shows("unsaved-0"));
}

#[gpui::test]
fn a_picture_that_is_dropped_goes_on_the_board(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    let path = project.join("flow.excalidraw");
    fs::write(&path, "").unwrap();
    let (picture, text) = (project.join("a.png"), project.join("a.txt"));
    image::RgbImage::new(4, 3).save(&picture).unwrap();
    fs::write(&text, "text").unwrap();
    app.open_board(&project, &path);
    let drop = |app: &mut Fixture, file: &Path| {
        let position = app.on_board(0., 0.);
        let paths = gpui::ExternalPaths([file.to_owned()].into_iter().collect());
        app.cx
            .simulate_event(gpui::FileDropEvent::Entered { position, paths });
        app.cx
            .simulate_event(gpui::FileDropEvent::Submit { position });
        app.settle();
    };
    drop(&mut app, &text);
    app.wait_for("the reason", |app| app.shows("board-error"));
    drop(&mut app, &picture);
    app.wait_for("the picture in the file", |_| count(&path) == 1);
    let file = drawing(&path);
    assert_eq!(file.scene.elements[0].kind(), ElementType::Image);
    assert_eq!(file.files.len(), 1);
}

#[gpui::test]
fn a_file_that_is_no_drawing_opens_as_text(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    let path = project.join("notes.excalidraw");
    fs::write(&path, "just notes").unwrap();
    app.open_board(&project, &path);
    assert!(app.shows("board-notice") && !app.shows("board"));
    app.click("open-as-text");
    app.wait_for("the editor", |app| app.shows("editor"));
    app.keys(secondary!("w"));
    assert!(!app.shows("tab-0"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "just notes");
}

#[gpui::test]
fn a_new_board_gets_a_free_name_in_the_folder_that_shows(cx: &mut TestAppContext) {
    let mut app = Fixture::new(cx);
    let project = app.add_project("app");
    let new_board = |app: &mut Fixture| {
        app.keys(secondary!("shift-p"));
        app.cx.simulate_input("new board");
        app.settle();
        assert!(app.shows("command-workspace: new board"));
        app.keys("enter");
        assert!(app.shows("board"));
    };
    new_board(&mut app);
    app.draw_rectangle();
    new_board(&mut app);
    let names: Vec<_> = (app.state().layout.tabs.iter())
        .map(|tab| match tab {
            Tab::File { path, .. } => path.clone(),
            other => panic!("{other:?}"),
        })
        .collect();
    let expected = ["board.excalidraw", "board-2.excalidraw"].map(|name| project.join(name));
    assert_eq!(names, expected);
    assert!(expected[1].is_file());
    assert_eq!(app.kinds(&expected[0]).len(), 1);
    assert!(app.kinds(&expected[1]).is_empty());
}

const BOXES: &str = r##"[
    { "id": "web", "type": "rectangle", "x": 0, "y": 0, "text": "Web", "fill": "#a5d8ff" },
    { "id": "api", "type": "rectangle", "x": 400, "y": 0, "text": "API" },
    { "id": "calls", "type": "arrow", "from": "web", "to": "api" }
]"##;

fn boxes() -> serde_json::Value {
    serde_json::from_str(BOXES).unwrap()
}

#[gpui::test]
fn claude_draws_behind_the_tab_that_shows(cx: &mut TestAppContext) {
    let mut app = working(cx);
    let project = app.folder.path().join("app");
    let path = project.join("docs/flow.excalidraw");
    let call = json!({ "path": "docs/flow.excalidraw", "elements": boxes() });
    let drawn = app.read(0, "draw_on_board", call);
    assert_eq!(drawn["drawn"], json!(["web", "api", "calls"]));

    let layout = app.state().layout;
    assert_eq!((layout.tabs.len(), layout.active_tab), (2, Some(0)));
    assert!(app.focused_input(), "the user goes on typing in the chat");
    let file = drawing(&path);
    let Some(Element::Arrow(arrow)) = file.scene.get("calls") else {
        panic!("no arrow")
    };
    let ends = [&arrow.linear.start_binding, &arrow.linear.end_binding];
    let ends = ends.map(|end| end.as_ref().unwrap().element_id.as_str());
    assert_eq!(ends, ["web", "api"]);

    // The same board again, in the tab that is there. One undo takes back one call.
    let more = json!({ "path": path, "elements": [{ "id": "api", "x": 600 }], "remove": ["web"] });
    app.done(0, "draw_on_board", more);
    app.click("tab-1");
    assert!(app.shows("board"));
    assert_eq!(app.state().layout.tabs.len(), 2);
    let ids = |app: &mut Fixture| {
        app.editor(&path, |editor| {
            let elements = editor.document.scene.elements.iter();
            elements.map(|it| it.id().to_owned()).collect::<Vec<_>>()
        })
    };
    assert_eq!(ids(&mut app), ["api", "api-label", "calls"]);
    app.keys(secondary!("z"));
    let all = ["web", "web-label", "api", "api-label", "calls"];
    assert_eq!(ids(&mut app), all);
    app.keys(secondary!("z"));
    assert!(ids(&mut app).is_empty());
}

#[gpui::test]
fn a_call_that_is_wrong_changes_nothing(cx: &mut TestAppContext) {
    let mut app = working(cx);
    let project = app.folder.path().join("app");
    let path = project.join("flow.excalidraw");
    fs::write(&path, RECTANGLE).unwrap();
    let arrow = json!([
        { "id": "new", "type": "ellipse", "x": 0, "y": 0 },
        { "id": "lost", "type": "arrow", "from": "new", "to": "nowhere" },
    ]);
    for (call, reason) in [
        (
            json!({ "path": "flow.excalidraw", "elements": arrow }),
            "nowhere",
        ),
        (
            json!({ "path": "flow.excalidraw", "mermaid": "not a diagram" }),
            "Mermaid",
        ),
        (
            json!({ "path": "../flow.excalidraw", "elements": boxes() }),
            "not in the folders",
        ),
        (
            json!({ "path": "flow.txt", "elements": boxes() }),
            "ends in .excalidraw",
        ),
        (
            json!({ "path": "new.excalidraw", "remove": ["x"] }),
            "no element",
        ),
    ] {
        let error = app.refused(0, "draw_on_board", call);
        assert!(error.contains(reason), "{error}");
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), RECTANGLE);
    assert!(!project.join("new.excalidraw").exists());
    assert!(!app.folder.path().join("flow.excalidraw").exists());
    assert_eq!(app.state().layout.tabs.len(), 1);

    fs::write(&path, "just notes").unwrap();
    let call = json!({ "path": "flow.excalidraw", "elements": boxes() });
    let error = app.refused(0, "draw_on_board", call);
    assert!(error.contains("not a drawing"), "{error}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "just notes");
}

#[gpui::test]
fn claude_draws_while_the_user_drags(cx: &mut TestAppContext) {
    let mut app = working(cx);
    let project = app.folder.path().join("app");
    let path = project.join("flow.excalidraw");
    fs::write(&path, RECTANGLE).unwrap();
    app.open_board(&project, &path);
    let x = |app: &mut Fixture| {
        app.editor(&path, |editor| {
            editor.document.scene.get("old").unwrap().base().x
        })
    };
    // The shape is in the middle, as the whole drawing shows at first.
    app.press(0., 0.);
    app.drag_to(30., 0.);
    assert_eq!(x(&mut app), 30.);
    let call = json!({ "path": "flow.excalidraw", "elements": boxes() });
    app.done(0, "draw_on_board", call);
    app.drag_to(70., 0.);
    app.release(70., 0.);
    assert_eq!(x(&mut app), 70.);
    assert_eq!(app.kinds(&path).len(), 6);
    app.wait_for("the save", |_| {
        let old = drawing(&path).scene.get("old").map(|it| it.base().x);
        old == Some(70.) && count(&path) == 6
    });
    // The drag is one step, and the drawing of Claude another.
    app.keys(secondary!("z"));
    assert_eq!((x(&mut app), app.kinds(&path).len()), (0., 6));
    app.keys(secondary!("z"));
    assert_eq!((x(&mut app), app.kinds(&path).len()), (0., 1));
}

#[gpui::test]
fn claude_sees_what_the_user_drew(cx: &mut TestAppContext) {
    let mut app = working(cx);
    let project = app.folder.path().join("app");
    let path = project.join("sketch.excalidraw");
    fs::write(&path, "").unwrap();
    app.open_board(&project, &path);
    app.keys("p");
    app.press(-100., 80.);
    for step in 1..20 {
        app.drag_to(-100. + 10. * step as f32, 80. + (step % 5) as f32 * 8.);
    }
    app.release(90., 112.);

    // Also before it is saved.
    let result = app.call(0, "read_board", json!({ "path": "sketch.excalidraw" }));
    assert!(!result.failed, "{}", result.text);
    let list: serde_json::Value = serde_json::from_str(&result.text).unwrap();
    assert_eq!(list["elements"][0]["type"], "freedraw");
    let picture = image::load_from_memory(&result.picture.unwrap()).unwrap();
    let picture = picture.to_luma8();
    assert!(picture.width().max(picture.height()) <= 1600);
    assert!(picture.pixels().filter(|pixel| pixel[0] < 100).count() > 100);

    let error = app.refused(0, "read_board", json!({ "path": "none.excalidraw" }));
    assert!(error.contains("Cannot read"), "{error}");

    // A bot does not reach the project.
    bot(&mut app, "Reviewer");
    app.click("left-Bots");
    app.click("bot-Reviewer");
    app.start(1, "b1", "Look");
    let error = app.refused(1, "read_board", json!({ "path": path }));
    assert!(error.contains("not in the folders"), "{error}");
}

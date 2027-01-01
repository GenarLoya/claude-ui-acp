mod ui;

use board::{
    kit::{
        AppContext, Bounds, Entity, Point, TestAppContext, WindowBounds, WindowOptions, px, size,
    },
    ui::Editor,
};
use gpui::VisualTestContext;
use ui::TestUi;

fn open_editor(cx: &mut TestAppContext) -> (VisualTestContext, Entity<Editor>) {
    open_editor_sized(cx, 800.0, 600.0)
}

fn open_editor_sized(
    cx: &mut TestAppContext,
    width: f32,
    height: f32,
) -> (VisualTestContext, Entity<Editor>) {
    let window = cx.update(|cx| {
        gpui_base::init(cx);
        let bounds = Bounds {
            origin: Point::default(),
            size: size(px(width), px(height)),
        };
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        cx.open_window(options, |window, cx| {
            cx.new(|cx| {
                let mut editor = Editor::new();
                editor.add_demo_scene();
                editor.focus(window, cx);
                editor
            })
        })
    });
    let window = cx
        .foreground_executor()
        .block_test(window)
        .expect("open test window");
    let content = window.root(cx).expect("the editor");
    (VisualTestContext::from_window(window.into(), cx), content)
}

/// The board as it is now.
fn document(content: &Entity<Editor>, cx: &VisualTestContext) -> board::ui::state::Document {
    content.read_with(cx, |editor, _| editor.document.clone())
}

#[gpui::test]
fn editor_renders_toolbar_and_canvas(cx: &mut TestAppContext) {
    let (mut cx, _content) = open_editor(cx);
    let cx = &mut cx;
    {
        cx.render_frame();
    }
}

#[gpui::test]
fn chrome_islands_are_laid_out_and_clickable(cx: &mut TestAppContext) {
    use board::ui::Tool;

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        for id in [
            "tool-lock",
            "tool-handIcon",
            "tool-SelectionIcon",
            "tool-RectangleIcon",
            "tool-DiamondIcon",
            "tool-EllipseIcon",
            "tool-ArrowIcon",
            "tool-LineIcon",
            "tool-FreedrawIcon",
            "tool-TextIcon",
            "tool-stickyNoteToolIcon",
            "tool-EraserIcon",
            "more-tools",
            "zoom-out",
            "zoom-in",
            "undo",
            "redo",
        ] {
            let snapshot = cx.find(id);
            assert!(snapshot.visible(), "{id} is not visible");
            let bounds = snapshot.bounds();
            assert!(
                bounds.size.width >= px(20.0) && bounds.size.height >= px(20.0),
                "{id} is too small to hit: {bounds:?}"
            );
        }

        cx.click("tool-lock");
        content.update(cx, |editor, _| {
            assert!(editor.document.tool_locked, "the lock click never arrived");
        });
        cx.click("tool-lock");
        content.update(cx, |editor, _| {
            assert!(
                !editor.document.tool_locked,
                "the lock click did not toggle"
            );
        });

        let before = content.read_with(cx, |it, _| it.document.scene.len());
        cx.click("tool-RectangleIcon");
        content.update(cx, |editor, _| {
            assert_eq!(editor.document.tool, Tool::Rectangle);
            assert_eq!(
                editor.document.scene.len(),
                before,
                "the canvas reacted to a toolbar click"
            );
        });

        cx.click("more-tools");
        cx.render_frame();
        assert!(
            cx.find("more-bucketFillIcon").visible(),
            "the bucket lives in the extra tools menu, like upstream"
        );
        cx.click("more-laserPointerToolIcon");
        content.update(cx, |editor, _| {
            assert_eq!(editor.document.tool, Tool::Laser);
            assert!(!editor.is_more_tools_open(), "the popover should close");
        });

        cx.click("more-tools");
        cx.render_frame();
        cx.click("more-lassoToolIcon");
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.document.tool,
                Tool::Lasso,
                "the lasso row arms the lasso tool"
            );
            assert!(!editor.is_more_tools_open(), "the popover should close");
        });

        cx.click("tool-EllipseIcon");
        let before = content.read_with(cx, |it, _| it.document.scene.len());
        cx.drag(
            Point::new(px(400.0), px(300.0)),
            Point::new(px(520.0), px(400.0)),
        );
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.document.scene.len(),
                before + 1,
                "dragging on the canvas should add an ellipse"
            );
            assert_eq!(
                editor.document.tool,
                Tool::Selection,
                "an unlocked tool hands back the selection tool"
            );
        });
    }
}

#[gpui::test]
fn the_web_embed_tool_draws_an_embeddable_and_asks_for_its_link(cx: &mut TestAppContext) {
    use board::{core::element::ElementType, ui::Tool};

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();
        cx.click("more-tools");
        cx.render_frame();
        cx.click("more-EmbedIcon");
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.document.tool,
                Tool::Embeddable,
                "the row arms the embeddable tool instead of inserting an element"
            );
            assert!(!editor.is_more_tools_open(), "the popover should close");
        });

        let before = content.read_with(cx, |it, _| it.document.scene.len());
        cx.drag(
            Point::new(px(300.0), px(250.0)),
            Point::new(px(520.0), px(430.0)),
        );
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.document.scene.len(),
                before + 1,
                "dragging on the canvas should add one embeddable"
            );
            let element = editor
                .document
                .scene
                .elements
                .last()
                .expect("the drawn embeddable");
            assert_eq!(element.kind(), ElementType::Embeddable);
            assert!(
                element.base().width > 200.0 && element.base().height > 150.0,
                "the drag, not a fixed default, sizes the frame"
            );
            assert!(
                editor.is_link_dialog_open(),
                "upstream asks for a link right after the frame is drawn"
            );
            assert_eq!(
                editor.document.tool,
                Tool::Selection,
                "an unlocked tool hands back the selection tool"
            );
        });
    }
}

#[gpui::test]
fn the_link_popup_shows_the_summary_and_edits_on_pencil(cx: &mut TestAppContext) {
    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();
        cx.click("more-tools");
        cx.render_frame();
        cx.click("more-EmbedIcon");
        cx.drag(
            Point::new(px(300.0), px(250.0)),
            Point::new(px(520.0), px(430.0)),
        );
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert!(editor.is_link_editing(), "a fresh frame opens the input");
        });

        cx.click("link-confirm");
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert!(
                editor.is_link_dialog_open(),
                "submitting keeps the popup open in summary mode"
            );
            assert!(!editor.is_link_editing());
        });
        assert!(
            cx.try_find("link-input").is_none(),
            "the summary shows the label instead of the input"
        );
        assert!(
            cx.find("link-edit").visible(),
            "the summary popup offers the pencil button"
        );
        assert!(
            cx.find("link-label").visible(),
            "the summary names the missing link"
        );

        cx.click("link-edit");
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert!(editor.is_link_editing(), "the pencil reopens the input");
        });
        assert!(
            cx.find("link-input").visible(),
            "the pencil brings the input back"
        );
    }
}

#[gpui::test]
fn the_laser_trail_outlives_the_pointer_and_decays_from_its_tail(cx: &mut TestAppContext) {
    use board::ui::Tool;

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();
        cx.click("more-tools");
        cx.render_frame();
        cx.click("more-laserPointerToolIcon");
        content.update(cx, |editor, _| {
            assert_eq!(editor.document.tool, Tool::Laser);
        });

        cx.drag(
            Point::new(px(300.0), px(250.0)),
            Point::new(px(520.0), px(430.0)),
        );
        content.update(cx, |editor, _| {
            let trail = editor.laser_trail();
            assert!(
                trail.len() >= 2,
                "releasing must keep the trail instead of clearing it"
            );
            assert!(
                trail.last().expect("newest sample").1 >= trail.first().expect("oldest sample").1,
                "samples decay from the oldest end"
            );
            assert!(
                trail.iter().all(|(_, remaining)| *remaining > 0.0),
                "fresh samples are still visible"
            );
            assert!(!editor.is_interacting(), "the stroke has ended");
        });
    }
}

#[gpui::test]
fn the_bucket_tool_fills_an_enclosed_region(cx: &mut TestAppContext) {
    use board::{
        core::{FillStyle, element::Element},
        ui::Tool,
    };

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        cx.click("tool-RectangleIcon");
        cx.drag(
            Point::new(px(300.0), px(250.0)),
            Point::new(px(520.0), px(430.0)),
        );

        cx.click("more-tools");
        cx.render_frame();
        cx.click("more-bucketFillIcon");
        content.update(cx, |editor, _| {
            assert_eq!(editor.document.tool, Tool::BucketFill);
            assert_eq!(
                editor.document.style.fill_style,
                FillStyle::Solid,
                "upstream defaults the bucket fill style to solid"
            );
        });

        // Upstream's bucket panel is exactly colour, fill style and opacity.
        assert!(cx.find("legend-background").visible());
        assert!(cx.find("legend-fill").visible());
        assert!(cx.find("opacity-slider").visible());
        content.update(cx, |editor, _| {
            assert_ne!(
                editor.i18n.t("labels.background"),
                "labels.background",
                "the background legend is missing its translation"
            );
        });
        cx.click("fill-hachure");
        content.update(cx, |editor, _| {
            assert_eq!(editor.document.style.fill_style, FillStyle::Hachure);
        });

        let click = Point::new(px(400.0), px(330.0));
        let before = content.read_with(cx, |it, _| it.document.scene.len());
        cx.drag(click, click);

        content.update(cx, |editor, _| {
            assert_eq!(
                editor.document.scene.len(),
                before + 1,
                "a click inside the rectangle paints one polygon"
            );
            let fill = editor
                .document
                .scene
                .elements
                .last()
                .expect("the generated fill");
            match fill {
                Element::Line(line) => {
                    assert!(line.polygon, "fills are closed polygons");
                    assert_eq!(line.linear.base.stroke_color, "transparent");
                    assert_eq!(
                        line.linear.base.background_color, "#b2f2bb",
                        "a transparent background falls back to the green swatch"
                    );
                    assert_eq!(
                        line.linear.base.fill_style,
                        FillStyle::Hachure,
                        "the panel's fill style applies to the painted fill"
                    );
                    assert!(
                        line.linear.points.len() >= 4,
                        "the traced outline needs a real polygon"
                    );
                }
                other => panic!("expected a polygon line, got {:?}", other.kind()),
            }
            assert_eq!(
                editor.document.tool,
                Tool::BucketFill,
                "upstream keeps the bucket armed for repeated fills"
            );
            assert!(
                editor.document.selected.is_empty(),
                "painting does not select the generated fill"
            );
            let fill_id = editor
                .document
                .scene
                .elements
                .last()
                .unwrap()
                .id()
                .to_string();
            assert_eq!(
                editor
                    .document
                    .element_at(board::Point::new(400.0, 330.0), 2.0),
                Some(fill_id),
                "the painted interior is selectable afterwards"
            );
        });

        cx.drag(click, click);
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.document.scene.len(),
                before + 1,
                "re-clicking existing paint restyles it instead of stacking a duplicate"
            );
        });
    }
}

#[gpui::test]
fn the_canvas_background_is_picked_by_its_hex_value(cx: &mut TestAppContext) {
    let (mut cx, _) = open_editor_sized(cx, 800.0, 900.0);
    let cx = &mut cx;

    {
        cx.render_frame();
        cx.press("ctrl-/");
        cx.input("canvas background");
        cx.press("enter");
        cx.render_frame();
        assert!(
            cx.try_find("color-hex-field").is_some(),
            "the trigger should open the hex field"
        );
        assert!(
            cx.try_find("color-black").is_none(),
            "the canvas-background popup must not show the palette grid"
        );
        assert!(
            cx.try_find("shade-0").is_none(),
            "the canvas-background popup must not show the shade ramp"
        );
    }
}

#[gpui::test]
fn shape_switch_retypes_a_lone_selected_element(cx: &mut TestAppContext) {
    use board::core::element::ElementType;

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        let (id, center) = {
            let document = document(&content, cx);
            let base = document.scene.elements[2].base();
            (
                base.id.clone(),
                Point::new(
                    px((base.x + base.width / 2.0) as f32),
                    px((base.y + base.height / 2.0) as f32),
                ),
            )
        };
        cx.drag(center, center);
        content.update(cx, |editor, _| {
            assert_eq!(editor.selected_count(), 1, "the canvas click missed");
        });

        cx.render_frame();
        for control in [
            "shape-switch",
            "shape-rectangle",
            "shape-diamond",
            "shape-ellipse",
        ] {
            assert!(cx.find(control).visible(), "{control} did not paint");
        }
        assert!(
            cx.try_find("shape-line").is_none(),
            "a diamond must not be offered a line button"
        );

        let version = document(&content, cx)
            .scene
            .get(&id)
            .unwrap()
            .base()
            .version;
        cx.click("shape-diamond");
        content.update(cx, |editor, _| {
            let element = editor.document.scene.get(&id).unwrap();
            assert_eq!(element.kind(), ElementType::Diamond);
            assert_eq!(element.base().version, version, "a no-op still bumped");
        });

        cx.render_frame();
        cx.click("shape-rectangle");
        content.update(cx, |editor, _| {
            let element = editor.document.scene.get(&id).unwrap();
            assert_eq!(
                element.kind(),
                ElementType::Rectangle,
                "the click missed the button"
            );
            assert!(
                element.base().version > version,
                "the conversion was not recorded"
            );
        });
        cx.press("ctrl-z");
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.document.scene.get(&id).unwrap().kind(),
                ElementType::Diamond,
                "undo did not restore the shape"
            );
        });

        let ids: Vec<String> = document(&content, cx)
            .scene
            .elements
            .iter()
            .map(|e| e.id().to_string())
            .collect();
        content.update(cx, |editor, _| {
            editor.document.select_many(ids[..2].to_vec())
        });
        cx.render_frame();
        assert!(
            cx.try_find("shape-switch").is_none(),
            "multi-select kept the switcher"
        );

        let text_id = document(&content, cx)
            .scene
            .elements
            .iter()
            .find(|e| e.kind() == ElementType::Text)
            .map(|e| e.id().to_string())
            .expect("the demo scene holds a text element");
        content.update(cx, |editor, _| editor.document.select(&text_id));
        cx.render_frame();
        assert!(
            cx.try_find("shape-switch").is_none(),
            "text got a shape switcher"
        );
    }
}

#[gpui::test]
fn canvas_click_on_a_locked_element_offers_an_unlock_bubble(cx: &mut TestAppContext) {
    use board::core::element::{Element, ElementBase, ElementType};

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        let mut base = ElementBase::new("unlock-target".to_string(), ElementType::Rectangle);
        base.x = 300.0;
        base.y = 250.0;
        base.width = 150.0;
        base.height = 100.0;
        content.update(cx, |editor, _| {
            editor.document.scene.add(Element::Rectangle { base });

            let other = editor.document.scene.elements[1].id().to_string();
            editor
                .document
                .select_many(vec!["unlock-target".to_string(), other]);
        });

        cx.render_frame();
        cx.click("arrange-lock");
        content.update(cx, |editor, _| {
            assert!(
                editor
                    .document
                    .scene
                    .get("unlock-target")
                    .unwrap()
                    .base()
                    .locked,
                "the panel's padlock never locked the selection"
            );
        });

        cx.render_frame();
        let centre = Point::new(px(375.0), px(300.0));
        cx.drag(centre, centre);
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.selected_count(),
                0,
                "a locked element should not become the selection directly"
            );
        });

        cx.render_frame();
        let popup = cx.find("unlock-popup").bounds();
        let bottom_edge = popup.origin.y + popup.size.height;
        assert!(
            bottom_edge <= px(250.0) && bottom_edge >= px(230.0),
            "the padlock should sit just above the element's top edge, got {popup:?}"
        );

        cx.click("unlock-popup");
        content.update(cx, |editor, _| {
            assert!(
                !editor
                    .document
                    .scene
                    .get("unlock-target")
                    .unwrap()
                    .base()
                    .locked,
                "the bubble did not unlock the element"
            );
            assert_eq!(editor.selected_count(), 1);
            assert!(editor.document.selected.contains("unlock-target"));
        });
        cx.render_frame();
        assert!(
            cx.try_find("unlock-popup").is_none(),
            "the bubble should clear once it has done its job"
        );
    }
}

#[gpui::test]
fn canvas_buttons_track_a_generated_iframe(cx: &mut TestAppContext) {
    use board::core::element::{Element, ElementBase, ElementType, FrameElement, IframeElement};

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        let mut base = ElementBase::new("gen-iframe".to_string(), ElementType::Iframe);
        base.x = 300.0;
        base.y = 250.0;
        base.width = 200.0;
        base.height = 150.0;
        base.link = Some("https://example.com/embed".to_string());
        base.custom_data = Some(serde_json::json!({ "generationData": { "status": "done" } }));
        content.update(cx, |editor, _| {
            editor
                .document
                .scene
                .add(Element::Iframe(IframeElement { base }));
            editor.document.select("gen-iframe");
        });

        cx.render_frame();
        assert!(
            cx.find("canvas-copyIcon").visible(),
            "a finished generated iframe should offer a copy button"
        );
        assert!(cx.find("canvas-fullscreenIcon").visible());
        let island = cx.find("canvas-buttons").bounds();

        assert!(
            (island.origin.x.to_f64() - 510.0).abs() < 1.0,
            "the island should hang off the right edge, got {island:?}"
        );
        assert!(
            (island.origin.y.to_f64() - 250.0).abs() < 1.0,
            "the island should start at the element's top edge, got {island:?}"
        );

        cx.click("canvas-copyIcon");

        content.update(cx, |editor, _| {
            editor
                .document
                .scene
                .get_mut("gen-iframe")
                .unwrap()
                .base_mut()
                .custom_data =
                Some(serde_json::json!({ "generationData": { "status": "pending" } }));
        });
        cx.render_frame();
        assert!(
            cx.try_find("canvas-buttons").is_none(),
            "an unfinished generation must not get the island"
        );

        content.update(cx, |editor, _| {
            editor.document.scene.remove("gen-iframe");
            let mut base = ElementBase::new("magic".to_string(), ElementType::MagicFrame);
            base.x = 300.0;
            base.y = 250.0;
            base.width = 200.0;
            base.height = 150.0;
            editor
                .document
                .scene
                .add(Element::MagicFrame(FrameElement { base, name: None }));
            editor.document.select("magic");
        });
        cx.render_frame();
        assert!(cx.find("canvas-MagicIcon").visible());
        assert!(
            cx.try_find("canvas-copyIcon").is_none(),
            "a magic frame is not a copy-source element"
        );
    }

    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("https://example.com/embed"));
}

#[gpui::test]
fn a_selected_frame_hides_the_shape_style_controls(cx: &mut TestAppContext) {
    use board::core::element::{Element, ElementBase, ElementType, FrameElement};

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        content.update(cx, |editor, _| {
            let mut base = ElementBase::new("frame-1".to_string(), ElementType::Frame);
            base.x = 100.0;
            base.y = 100.0;
            base.width = 300.0;
            base.height = 200.0;
            editor
                .document
                .scene
                .add(Element::Frame(FrameElement { base, name: None }));
            editor.document.select("frame-1");
        });
        cx.render_frame();

        assert!(
            cx.try_find("opacity-slider").is_some(),
            "frames keep the opacity control"
        );
        assert!(
            cx.try_find("layers-front").is_some(),
            "frames keep the layer controls"
        );
        assert!(
            cx.try_find("single-del").is_some(),
            "frames keep the action controls"
        );
        assert!(
            cx.try_find("width-thin").is_none(),
            "frames must not offer a stroke width"
        );
        assert!(
            cx.try_find("fill-hachure").is_none(),
            "frames must not offer a fill style"
        );
        assert!(
            cx.try_find("edge-sharp").is_none(),
            "frames must not offer a roundness"
        );
    }
}

#[gpui::test]
fn keyboard_shortcuts_survive_goroot_level_dispatch(cx: &mut TestAppContext) {
    use board::ui::Tool;

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        cx.press("r");
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.document.tool,
                Tool::Rectangle,
                "the r shortcut never reached the editor"
            );
        });

        cx.press("e");
        content.update(cx, |editor, _| {
            assert_eq!(editor.document.tool, Tool::Eraser, "the e shortcut is dead");
        });

        cx.press("v");
        content.update(cx, |editor, _| {
            assert_eq!(editor.document.tool, Tool::Selection, "v is dead");
        });
    }
}

#[gpui::test]
fn ctrl_z_undoes_through_the_real_dispatch_path(cx: &mut TestAppContext) {
    use board::ui::Tool;

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();
        let before = content.read_with(cx, |it, _| it.document.scene.len());

        cx.click("tool-RectangleIcon");
        cx.drag(
            Point::new(px(400.0), px(300.0)),
            Point::new(px(500.0), px(380.0)),
        );
        content.update(cx, |editor, _| {
            assert_eq!(editor.document.scene.len(), before + 1);
            assert_eq!(editor.document.tool, Tool::Selection);
        });

        cx.press("ctrl-z");
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.document.scene.len(),
                before,
                "ctrl-z never reached the editor"
            );
        });
    }
}

#[gpui::test]
fn ctrl_slash_filters_and_runs_the_command_palette(cx: &mut TestAppContext) {
    use board::ui::Tool;

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        cx.press("ctrl-/");
        content.update(cx, |editor, _| assert!(editor.is_palette_open()));

        cx.render_frame();
        assert!(
            cx.find("palette-hints").visible(),
            "the palette should show its shortcut hints"
        );
        for category in ["App", "Export", "Editor", "Tools"] {
            let id = board::kit::SharedString::from(format!("palette-section-{category}"));
            assert!(cx.try_find(id.clone()).is_some(), "{id} heading is missing");
        }
        assert!(
            cx.try_find("palette-section-Elements").is_none(),
            "element commands need a selection, so the group must stay hidden"
        );

        let panel = cx.find("palette-panel").bounds();
        let hints = cx.find("palette-hints").bounds();
        let commands = cx.find("palette-commands").bounds();
        assert!(
            panel.size.width >= px(700.0),
            "the dialog should use upstream's 720px width, got {panel:?}"
        );
        assert!(
            hints.origin.y < commands.origin.y,
            "the hint strip sits above the command list"
        );

        cx.input("rect");
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert_eq!(editor.palette_query(), "rect");
        });
        assert!(
            cx.try_find("palette-row-1").is_none(),
            "the filter should collapse the list to a single match"
        );
        assert!(
            cx.try_find("palette-section-Tools").is_some(),
            "the rectangle tool lives in the Tools group"
        );

        cx.press("enter");
        content.update(cx, |editor, _| {
            assert!(
                !editor.is_palette_open(),
                "running a command should dismiss it"
            );
            assert_eq!(editor.document.tool, Tool::Rectangle);
        });
    }
}

#[gpui::test]
fn palette_rows_are_clickable_over_the_backdrop(cx: &mut TestAppContext) {
    use board::ui::Tool;

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();
        cx.click("tool-RectangleIcon");
        content.update(cx, |editor, _| {
            assert_eq!(editor.document.tool, Tool::Rectangle)
        });

        cx.press("ctrl-/");
        content.update(cx, |editor, _| assert!(editor.is_palette_open()));

        cx.render_frame();
        cx.input("rect");
        cx.render_frame();
        cx.click("palette-row-0");
        content.update(cx, |editor, _| {
            assert!(
                !editor.is_palette_open(),
                "the click should land on the row, not the backdrop"
            );
            assert_eq!(editor.document.tool, Tool::Rectangle);
        });
    }
}

#[gpui::test]
fn palette_escape_dismisses_without_running(cx: &mut TestAppContext) {
    use board::ui::Tool;

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();
        cx.press("ctrl-/");
        content.update(cx, |editor, _| assert!(editor.is_palette_open()));

        cx.press("escape");
        content.update(cx, |editor, _| {
            assert!(!editor.is_palette_open());
            assert_eq!(
                editor.document.tool,
                Tool::Selection,
                "escape ran a command"
            );
        });
    }
}

#[gpui::test]
fn palette_lists_only_what_works(cx: &mut TestAppContext) {
    let _ = cx;

    let labels = Editor::palette_labels();

    for expected in [
        "search.title",
        "labels.copyAsPng",
        "labels.copyAsSvg",
        "toolBar.lock",
    ] {
        assert!(labels.contains(&expected), "palette is missing {expected}");
    }

    assert!(!labels.contains(&"labels.toggleTheme"), "the app sets it");
}

#[gpui::test]
fn ctrl_f_finds_and_cycles_text_matches(cx: &mut TestAppContext) {
    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();
        cx.press("ctrl-f");
        content.update(cx, |editor, _| assert!(editor.is_find_open()));

        cx.input("e");
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert_eq!(editor.find_query(), "e");
            assert_eq!(editor.find_match_count(), 2);
            assert_eq!(editor.find_index(), 0);
        });

        cx.press("enter");
        content.update(cx, |editor, _| {
            assert_eq!(editor.find_index(), 1, "enter did not step")
        });

        cx.press("enter");
        content.update(cx, |editor, _| {
            assert_eq!(editor.find_index(), 0, "the stepper should wrap");
        });

        cx.press("escape");
        content.update(cx, |editor, _| assert!(!editor.is_find_open()));
    }
}

#[gpui::test]
fn help_dialog_opens_on_question_mark(cx: &mut TestAppContext) {
    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();
        cx.press("shift-/");
        content.update(cx, |editor, _| assert!(editor.is_help_open()));

        cx.render_frame();
        assert!(
            cx.find("help-close").visible(),
            "the help dialog did not paint"
        );

        // Upstream splits the shortcuts into a left column (tools, view) and a
        // right column (editor) spanning both rows.
        let left = cx.find("help-col-left").bounds();
        let right = cx.find("help-col-right").bounds();
        assert!(
            left.origin.x < right.origin.x,
            "tools/view and editor must sit in separate columns"
        );
        assert!(
            left.size.width > px(100.0) && right.size.width > px(100.0),
            "both island columns should be laid out with real width"
        );

        cx.press("escape");
        content.update(cx, |editor, _| assert!(!editor.is_help_open()));
    }
}

#[gpui::test]
fn png_export_from_the_editor_is_a_real_png(cx: &mut TestAppContext) {
    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        let bytes = content
            .update(cx, |editor, _| editor.export_png_bytes(2.0))
            .expect("export should succeed");
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "not a PNG signature");
    }
}

#[gpui::test]
fn eye_dropper_picks_the_colour_under_the_pointer(cx: &mut TestAppContext) {
    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        let target = content.read_with(cx, |it, _| it.document.scene.elements[0].id().to_string());
        content.update(cx, |editor, _| editor.document.select(&target));
        cx.render_frame();

        let before = document(&content, cx)
            .scene
            .get(&target)
            .unwrap()
            .base()
            .stroke_color
            .clone();
        let expected = content.read_with(cx, |it, _| it.export_background().to_ascii_lowercase());

        cx.click("color-trigger-stroke");
        cx.render_frame();
        cx.click("eye-dropper-stroke");
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert!(
                editor.is_eye_dropper_active(),
                "the trigger never armed the picker"
            );
        });
        assert!(
            cx.find("eye-dropper").visible(),
            "the backdrop did not paint"
        );

        cx.click_at("eye-dropper", Point::new(px(400.0), px(275.0)));
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert!(
                !editor.is_eye_dropper_active(),
                "clicking should end the pick"
            );
            let stroke = &editor
                .document
                .scene
                .get(&target)
                .unwrap()
                .base()
                .stroke_color;
            assert_ne!(stroke, &before, "the picked colour never landed");
            assert_eq!(
                stroke.to_ascii_lowercase(),
                expected,
                "the pick should have sampled the canvas background"
            );
        });
    }
}

#[gpui::test]
fn escape_abandons_an_eye_dropper_pick(cx: &mut TestAppContext) {
    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        let target = content.read_with(cx, |it, _| it.document.scene.elements[0].id().to_string());
        content.update(cx, |editor, _| editor.document.select(&target));
        cx.render_frame();
        let before = document(&content, cx)
            .scene
            .get(&target)
            .unwrap()
            .base()
            .stroke_color
            .clone();

        cx.click("color-trigger-stroke");
        cx.render_frame();
        cx.click("eye-dropper-stroke");
        content.update(cx, |editor, _| assert!(editor.is_eye_dropper_active()));

        cx.press("escape");
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert!(
                !editor.is_eye_dropper_active(),
                "escape should cancel the pick"
            );
            assert_eq!(
                editor
                    .document
                    .scene
                    .get(&target)
                    .unwrap()
                    .base()
                    .stroke_color,
                before,
                "a cancelled pick must not write a colour"
            );
        });
        assert!(
            cx.try_find("eye-dropper").is_none(),
            "the backdrop should be torn down"
        );
    }
}

#[gpui::test]
fn arrow_shortcut_shows_a_hint_beside_the_pointer(cx: &mut TestAppContext) {
    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        cx.drag(
            Point::new(px(400.0), px(300.0)),
            Point::new(px(400.0), px(300.0)),
        );

        cx.press("a");
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.cursor_hint_icon(),
                Some("sharpArrowIcon"),
                "the letter shortcut should hint the arrow tool"
            );
        });
        assert!(cx.find("cursor-hint").visible(), "the hint did not paint");

        cx.drag(
            Point::new(px(420.0), px(320.0)),
            Point::new(px(420.0), px(320.0)),
        );
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.cursor_hint_icon(),
                None,
                "a press should hide the hint"
            );
        });

        cx.press("5");
        content.update(cx, |editor, _| {
            assert_eq!(editor.cursor_hint_icon(), Some("sharpArrowIcon"));
        });
    }

    cx.executor()
        .advance_clock(std::time::Duration::from_millis(900));
    cx.run_until_parked();
    let icon = content.read_with(cx, |it, _| it.cursor_hint_icon());
    assert_eq!(icon, None, "the hint should auto-hide");
}

#[gpui::test]
fn colour_picker_popup_writes_the_clicked_swatch(cx: &mut TestAppContext) {
    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        let target = content.read_with(cx, |it, _| it.document.scene.elements[0].id().to_string());
        content.update(cx, |editor, _| editor.document.select(&target));
        cx.render_frame();

        assert!(
            cx.try_find("color-red").is_none(),
            "the palette should not be painted before the trigger is clicked"
        );

        cx.click("color-trigger-stroke");
        cx.render_frame();
        assert!(
            cx.find("color-red").visible(),
            "the trigger never opened the palette"
        );
        assert!(
            cx.find("color-hex-field").visible(),
            "the hex row is missing"
        );
        assert!(
            cx.find("shade-0").visible(),
            "a ramped colour should offer its ramp"
        );

        cx.click("color-red");
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert_eq!(
                editor
                    .document
                    .scene
                    .get(&target)
                    .unwrap()
                    .base()
                    .stroke_color,
                "#e03131",
                "clicking a swatch should write that colour"
            );
        });

        cx.click("shade-0");
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert_eq!(
                editor
                    .document
                    .scene
                    .get(&target)
                    .unwrap()
                    .base()
                    .stroke_color,
                "#fff5f5",
                "stepping the ramp should move the whole grid to that shade"
            );
        });

        cx.click("color-trigger-stroke");
        cx.render_frame();
        assert!(
            cx.try_find("color-red").is_none(),
            "clicking the trigger again should close the popup"
        );
    }
}

#[gpui::test]
fn font_picker_popup_searches_and_selects(cx: &mut TestAppContext) {
    use board::core::element::Element;

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        let text_id = document(&content, cx)
            .scene
            .elements
            .iter()
            .find_map(|element| match element {
                Element::Text(_) => Some(element.id().to_string()),
                _ => None,
            })
            .expect("the demo scene has a text element");
        content.update(cx, |editor, _| editor.document.select(&text_id));
        cx.render_frame();

        assert!(
            cx.try_find("font-search").is_none(),
            "the list starts closed"
        );
        cx.click("font-trigger");
        cx.render_frame();
        assert!(
            cx.find("font-search").visible(),
            "the trigger did not open the list"
        );
        assert!(
            cx.find("font-item-Comic Shanns").visible(),
            "every family should be listed"
        );

        cx.input("comic");
        cx.render_frame();
        assert!(cx.find("font-item-Comic Shanns").visible());
        assert!(
            cx.try_find("font-item-Nunito").is_none(),
            "a needle should hide the families it does not match"
        );

        cx.click("font-item-Comic Shanns");
        cx.render_frame();
        content.update(cx, |editor, _| {
            let family = match editor.document.scene.get(&text_id).unwrap() {
                Element::Text(text) => text.font_family,
                _ => panic!("the text element changed type"),
            };
            assert_eq!(
                family,
                board::core::types::FontFamily::ComicShanns,
                "clicking a row should set the family"
            );
        });
    }
}

#[gpui::test]
fn element_link_dialog_writes_and_clears_the_link(cx: &mut TestAppContext) {
    // The action row sits below the fold of a 600px window once the panel
    // grows its per-row legends, so this test uses a taller one.
    let (mut cx, content) = open_editor_sized(cx, 800.0, 1100.0);
    let cx = &mut cx;

    {
        cx.render_frame();

        let target = content.read_with(cx, |it, _| it.document.scene.elements[0].id().to_string());
        content.update(cx, |editor, _| editor.document.select(&target));
        cx.render_frame();

        assert!(
            cx.try_find("link-input").is_none(),
            "the dialog starts closed"
        );
        cx.click("single-link");
        cx.render_frame();
        assert!(
            cx.find("link-input").visible(),
            "the control did not open the dialog"
        );

        assert!(cx.try_find("link-remove").is_none());

        cx.input("example.com");
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.link_input(),
                "example.com",
                "typing should reach the field"
            );
        });

        cx.click("link-confirm");
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert_eq!(editor.selected_link().as_deref(), Some("example.com"));
        });
        assert!(
            cx.try_find("link-input").is_none(),
            "confirming should dismiss the dialog"
        );

        cx.click("single-link");
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.link_input(),
                "example.com",
                "the field should be seeded"
            );
        });
        cx.click("link-remove");
        cx.render_frame();
        cx.click("link-confirm");
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.selected_link(),
                None,
                "confirming an empty field clears the link"
            );
        });
    }
}

#[gpui::test]
fn ctrl_v_pastes_clipboard_text_as_text_elements(cx: &mut TestAppContext) {
    use board::core::element::Element;

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    cx.update(|_, cx| {
        cx.write_to_clipboard(board::kit::ClipboardItem::new_string(
            "first\n\nsecond".to_string(),
        ));
    });

    {
        cx.render_frame();
        cx.press("ctrl-v");
        cx.render_frame();

        content.update(cx, |editor, _| {
            let bodies: Vec<String> = editor
                .document
                .selected_elements()
                .iter()
                .filter_map(|element| match element {
                    Element::Text(text) => Some(text.text.clone()),
                    _ => None,
                })
                .collect();
            assert_eq!(
                bodies,
                vec!["first".to_string(), "second".to_string()],
                "the paste should make one text element per non-blank line"
            );
        });
    }
}

#[gpui::test]
fn ctrl_v_while_editing_pastes_into_the_text_element(cx: &mut TestAppContext) {
    use board::{core::element::Element, ui::Tool};

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    cx.update(|_, cx| {
        cx.write_to_clipboard(board::kit::ClipboardItem::new_string("pasteme".to_string()));
    });

    {
        cx.render_frame();

        let id = content.update(cx, |editor, _| {
            editor.set_tool(Tool::Text);
            editor.on_canvas_mouse_down(400.0, 300.0, board::kit::Modifiers::default(), 1);
            editor.editing_text_id().map(str::to_string)
        });
        let id = id.expect("the text tool should open a new element for editing");

        cx.press("ctrl-v");
        cx.render_frame();

        content.update(cx, |editor, _| {
            let element = editor
                .document
                .scene
                .get(&id)
                .expect("the text element vanished");
            match element {
                Element::Text(text) => assert_eq!(text.text, "pasteme"),
                _ => panic!("the paste changed the element type"),
            }
        });
    }
}

#[gpui::test]
fn the_opacity_row_is_a_0_to_100_slider(cx: &mut TestAppContext) {
    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        let target = content.read_with(cx, |it, _| it.document.scene.elements[0].id().to_string());
        content.update(cx, |editor, _| editor.document.select(&target));
        cx.render_frame();

        assert!(
            cx.try_find("opacity-100").is_none(),
            "opacity must not be a row of preset buttons anymore"
        );

        let slider = cx.find("opacity-slider").bounds();
        let y = px(18.0);
        let track_end = slider.size.width - px(9.0);

        cx.click("opacity-slider");
        cx.click_at("opacity-slider", Point::new(px(8.0), y));
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.document.selected_elements()[0].base().opacity,
                0.0,
                "the left end of the track should be 0%"
            );
        });

        cx.click_at("opacity-slider", Point::new(track_end, y));
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.document.selected_elements()[0].base().opacity,
                100.0,
                "the right end of the track should be 100%"
            );
        });

        // Dragging, not just clicking, has to move the value and stay on the
        // track once the pointer travels past it. One drag also collapses into
        // a single undo step, so a single undo returns the pre-drag value.
        cx.drag(
            slider.origin + Point::new(slider.size.width / 2.0, y),
            slider.origin + Point::new(px(8.0), y),
        );
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert_eq!(
                editor.document.selected_elements()[0].base().opacity,
                0.0,
                "dragging across the track should read the final pointer position"
            );
        });
        cx.press("ctrl-z");
        content.update(cx, |editor, _| {
            // Undoing drops the selection, so the value is read back from the
            // element itself.
            let restored = editor
                .document
                .scene
                .elements
                .iter()
                .find(|element| element.id() == target.as_str())
                .expect("undo removed the dragged element");
            assert_eq!(
                restored.base().opacity,
                100.0,
                "the whole drag should have been a single undo step"
            );
        });
    }
}

#[gpui::test]
fn the_panel_labels_its_groups_and_orders_the_actions(cx: &mut TestAppContext) {
    use board::core::element::Element;

    let (mut cx, content) = open_editor(cx);
    let cx = &mut cx;

    {
        cx.render_frame();

        let target = content.read_with(cx, |it, _| it.document.scene.elements[0].id().to_string());
        content.update(cx, |editor, _| editor.document.select(&target));
        cx.render_frame();

        for id in [
            "legend-fill",
            "legend-stroke-width",
            "legend-stroke-style",
            "legend-sloppiness",
            "legend-edges",
            "legend-opacity",
            "legend-layers",
            "legend-actions",
        ] {
            assert!(cx.try_find(id).is_some(), "{id} is missing");
        }

        let duplicate = cx.find("single-dup").bounds();
        let delete = cx.find("single-del").bounds();
        let link = cx.find("single-link").bounds();
        assert!(
            duplicate.origin.x < delete.origin.x && delete.origin.x < link.origin.x,
            "the action row should read duplicate, delete, link: {duplicate:?} {delete:?} {link:?}"
        );
        assert!(
            cx.try_find("single-lock").is_none(),
            "upstream does not put lock in this row"
        );

        let linear = document(&content, cx)
            .scene
            .elements
            .iter()
            .find_map(|element| {
                matches!(element, Element::Arrow(_) | Element::Line(_))
                    .then(|| element.id().to_string())
            });
        let linear = linear.expect("the demo scene has an arrow");
        content.update(cx, |editor, _| editor.document.select(&linear));
        cx.render_frame();
        assert!(
            cx.try_find("legend-arrowheads").is_some(),
            "linear elements label their arrowheads"
        );
    }
}

#[gpui::test]
fn clearing_the_canvas_asks_before_it_wipes(cx: &mut TestAppContext) {
    let (mut cx, content) = open_editor_sized(cx, 1000.0, 800.0);
    let cx = &mut cx;

    {
        cx.render_frame();
        let before = content.read_with(cx, |it, _| it.document.scene.len());
        assert!(before > 0, "the demo scene should have elements");

        cx.press("ctrl-delete");
        cx.render_frame();

        assert!(
            cx.try_find("clear-dialog-confirm").is_some(),
            "the reset row should ask before clearing"
        );
        assert_eq!(
            content.read_with(cx, |it, _| it.document.scene.len()),
            before,
            "opening the dialog must not clear anything"
        );

        cx.click("clear-dialog-cancel");
        cx.render_frame();
        assert!(
            cx.try_find("clear-dialog-confirm").is_none(),
            "cancelling should close the dialog"
        );
        assert_eq!(
            content.read_with(cx, |it, _| it.document.scene.len()),
            before,
            "cancelling must keep the scene"
        );

        cx.press("ctrl-delete");
        cx.render_frame();
        cx.click("clear-dialog-confirm");
        cx.render_frame();

        assert!(
            cx.try_find("clear-dialog-confirm").is_none(),
            "confirming should close the dialog"
        );
        assert_eq!(
            content.read_with(cx, |it, _| it.document.scene.len()),
            0,
            "confirming should clear the canvas"
        );
    }
}

#[gpui::test]
fn mermaid_dialog_opens_previews_and_inserts(cx: &mut TestAppContext) {
    let (mut cx, content) = open_editor_sized(cx, 1000.0, 800.0);
    let cx = &mut cx;

    {
        cx.render_frame();
        cx.click("more-tools");
        cx.render_frame();
        cx.click("more-mermaidIcon");
        cx.render_frame();

        content.update(cx, |editor, _| {
            assert!(
                editor.is_mermaid_dialog_open(),
                "the Mermaid row should raise the dialog"
            );
            assert!(
                !editor.mermaid_preview_elements().is_empty(),
                "the seeded example should already render a preview"
            );
        });
        assert!(cx.find("mermaid-input").visible());
        assert!(cx.find("mermaid-preview").visible());

        let before = content.read_with(cx, |it, _| it.document.scene.len());
        cx.click("mermaid-insert");
        cx.render_frame();

        content.update(cx, |editor, _| {
            assert!(
                !editor.is_mermaid_dialog_open(),
                "inserting should close the dialog"
            );
            assert!(
                editor.document.scene.len() > before,
                "inserting should add the generated elements"
            );
            assert!(
                !editor.document.selected.is_empty(),
                "the inserted diagram should be selected"
            );
        });
    }
}

#[gpui::test]
fn mermaid_ctrl_enter_inserts_like_the_shortcut_hint(cx: &mut TestAppContext) {
    let (mut cx, content) = open_editor_sized(cx, 1000.0, 800.0);
    let cx = &mut cx;

    {
        cx.render_frame();
        cx.click("more-tools");
        cx.render_frame();
        cx.click("more-mermaidIcon");
        cx.render_frame();

        let before = content.read_with(cx, |it, _| it.document.scene.len());
        cx.press("ctrl-enter");
        cx.render_frame();

        content.update(cx, |editor, _| {
            assert!(
                !editor.is_mermaid_dialog_open(),
                "Ctrl+Enter should close the dialog"
            );
            assert!(
                editor.document.scene.len() > before,
                "Ctrl+Enter should insert the diagram"
            );
        });
    }
}

#[gpui::test]
fn mermaid_editor_edits_the_source_and_closes_on_escape(cx: &mut TestAppContext) {
    let (mut cx, content) = open_editor_sized(cx, 1000.0, 800.0);
    let cx = &mut cx;

    {
        cx.render_frame();
        cx.click("more-tools");
        cx.render_frame();
        cx.click("more-mermaidIcon");
        cx.render_frame();

        cx.press("ctrl-a");
        cx.input("graph LR");
        cx.press("enter");
        cx.input("A[One] --> B[Two]");
        cx.render_frame();

        content.update(cx, |editor, _| {
            assert!(
                editor.mermaid_source().starts_with("graph LR"),
                "typing should replace the selected source"
            );
            assert!(
                !editor.mermaid_preview_elements().is_empty(),
                "the edited source should be re-parsed"
            );
        });

        cx.press("escape");
        cx.render_frame();
        content.update(cx, |editor, _| {
            assert!(
                !editor.is_mermaid_dialog_open(),
                "escape should dismiss the Mermaid dialog"
            );
        });
    }
}

/// The board as a tab of an app: below and right of other parts.
struct Host {
    editor: Entity<Editor>,
    ran: usize,
}

board::kit::actions!(host, [Run]);

impl board::kit::Render for Host {
    fn render(
        &mut self,
        _: &mut board::kit::Window,
        cx: &mut board::kit::Context<Self>,
    ) -> impl board::kit::IntoElement {
        use board::kit::{InteractiveElement as _, ParentElement as _, Styled as _, div};
        div()
            .size_full()
            .key_context("Host")
            .on_action(cx.listener(|this, _: &Run, _, _| this.ran += 1))
            .pl(px(200.0))
            .pt(px(100.0))
            .child(div().size_full().child(self.editor.clone()))
    }
}

#[gpui::test]
fn works_inside_a_part_of_the_window(cx: &mut TestAppContext) {
    use std::{cell::RefCell, path::PathBuf, rc::Rc};

    use board::{
        kit::{ExternalPaths, FileDropEvent, KeyBinding, Modifiers, PlatformInput},
        ui::{BoardEvent, Tool},
    };

    cx.update(|cx| {
        gpui_base::init(cx);
        cx.bind_keys([KeyBinding::new("ctrl-shift-p", Run, Some("Host"))]);
    });
    let (host, cx) = cx.add_window_view(|_, cx| Host {
        editor: cx.new(|_| Editor::new()),
        ran: 0,
    });
    cx.simulate_resize(size(px(1000.0), px(800.0)));
    let editor = host.read_with(cx, |host, _| host.editor.clone());
    let events = Rc::new(RefCell::new(Vec::new()));
    let _following = cx.update(|_, cx| {
        let events = events.clone();
        cx.subscribe(&editor, move |_, event: &BoardEvent, _| {
            events.borrow_mut().push(event.clone());
        })
    });
    cx.run_until_parked();
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        assert!(
            !editor.read(cx).is_focused(window),
            "drawing must not take the focus"
        );
        editor.update(cx, |editor, cx| {
            editor.focus(window, cx);
            editor.set_tool(Tool::Rectangle);
        });
        window.draw(cx).clear(cx);
    });

    let at = |x: f32, y: f32| board::kit::point(px(x), px(y));
    let left = board::kit::MouseButton::Left;
    cx.simulate_mouse_down(at(500.0, 400.0), left, Modifiers::default());
    cx.simulate_mouse_move(at(600.0, 450.0), left, Modifiers::default());
    cx.simulate_mouse_up(at(600.0, 450.0), left, Modifiers::default());
    editor.read_with(cx, |editor, _| {
        let drawn = editor.document.scene.elements[0].base();
        assert_eq!((drawn.x, drawn.y), (300.0, 300.0));
        assert_eq!((drawn.width, drawn.height), (100.0, 50.0));
    });
    assert!(events.borrow().contains(&BoardEvent::Touched));

    // A shortcut that is not the board's reaches the app.
    cx.simulate_keystrokes("ctrl-shift-p");
    assert_eq!(host.read_with(cx, |host, _| host.ran), 1);

    // The app reads dropped files and picks pictures.
    let path = PathBuf::from("/pictures/a.png");
    let position = at(900.0, 600.0);
    // Nothing is under the pointer after a key.
    cx.simulate_mouse_move(position, None, Modifiers::default());
    let paths = ExternalPaths([path.clone()].into_iter().collect());
    cx.update(|window, cx| {
        for event in [
            FileDropEvent::Entered { position, paths },
            FileDropEvent::Submit { position },
        ] {
            window.dispatch_event(PlatformInput::FileDrop(event), cx);
            window.draw(cx).clear(cx);
        }
        editor.update(cx, |editor, cx| {
            editor.set_tool(Tool::Image);
            cx.notify();
        });
        window.draw(cx).clear(cx);
    });
    let events = events.borrow();
    assert!(
        events.contains(&BoardEvent::Dropped(vec![path])),
        "{events:?}"
    );
    assert!(events.contains(&BoardEvent::PickImage));
}

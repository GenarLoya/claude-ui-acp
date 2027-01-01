//! Claude's drawing on a board: a call as changes of elements, and the elements as
//! Claude reads them.

use std::collections::HashSet;

use board::{
    core::{
        arrowhead::Arrowhead,
        binding::{focus_point, make_binding, refresh_derived},
        bounds::{Bounds, common_bounds, element_bounds},
        element::{BoundElement, BoundElementType, Element, FixedPointBinding, LinearElement},
        factory::*,
        file::Drawing,
        geometry::Point,
        mermaid::mermaid_elements,
        scene::Scene,
        text::{text_height, text_width, wrap_text},
        transform::translate_element,
        types::{FillStyle, Roundness, RoundnessType, TextAlign, VerticalAlign},
    },
    render::export::{DEFAULT_EXPORT_PADDING, export_png_with_files},
};
use domain::app_tool::{Shape, ShapeKind};
use serde_json::{Value, json};

/// The largest side of the picture that Claude gets, in pixels.
const MAX_SIDE: f64 = 1600.;

/// Coordinates and sizes stay below this.
const LIMIT: f64 = 1_000_000.;

/// The space around and between the lines of a label and its shape.
const LABEL_SPACE: f64 = 16.;

/// The most elements that Claude reads.
const MAX_ELEMENTS: usize = 1000;

/// The most points of a freehand stroke that Claude reads; the picture has them all.
const STROKE_POINTS: usize = 12;

/// What one call draws, with the ids that new elements get.
#[derive(Clone, Debug)]
pub struct Sketch {
    shapes: Vec<Shape>,
    remove: Vec<String>,
    diagram: Vec<Element>,
}

impl Sketch {
    /// Reads a call for the board `scene`, and tries it there.
    pub fn new(
        scene: &Scene,
        mut shapes: Vec<Shape>,
        remove: Vec<String>,
        mermaid: Option<&str>,
    ) -> Result<Self, String> {
        if shapes.is_empty() && remove.is_empty() && mermaid.is_none() {
            return Err("There is nothing to draw: give elements, remove or mermaid".into());
        }
        for shape in &mut shapes {
            shape.id.get_or_insert_with(new_id);
        }
        let mut sketch = Self {
            shapes,
            remove,
            diagram: Vec::new(),
        };
        let mut after = scene.clone();
        sketch.apply(&mut after)?;
        if let Some(mermaid) = mermaid {
            let mut diagram =
                mermaid_elements(mermaid).map_err(|error| format!("The Mermaid text: {error}"))?;
            let rest: Vec<_> = after.non_deleted().collect();
            if let Some(rest) = common_bounds(&rest) {
                for element in &mut diagram {
                    translate_element(element, rest.min_x, rest.max_y + 80.);
                }
            }
            sketch.diagram = diagram;
        }
        Ok(sketch)
    }

    /// The ids of what was drawn, without the labels.
    pub fn ids(&self) -> Vec<&str> {
        let diagram = self.diagram.iter().filter(|it| container(it).is_none());
        let shapes = self.shapes.iter().filter_map(|shape| shape.id.as_deref());
        shapes.chain(diagram.map(Element::id)).collect()
    }

    /// Draws on `scene`, which is only whole again if there is no error.
    pub fn apply(&self, scene: &mut Scene) -> Result<(), String> {
        for id in &self.remove {
            if scene.get(id).is_none() {
                return Err(format!("There is no element \"{id}\" to remove"));
            }
            remove(scene, id);
        }
        // The lines last, as they may name shapes that come after them.
        for lines in [false, true] {
            for (index, shape) in self.shapes.iter().enumerate() {
                let id = shape.id.as_deref().unwrap_or_default();
                let is_line = match scene.get(id) {
                    Some(element) => element.is_linear(),
                    None => matches!(shape.kind, Some(ShapeKind::Arrow | ShapeKind::Line)),
                };
                if is_line == lines {
                    draw(scene, id, shape)
                        .map_err(|error| format!("Element {} ({id}): {error}", index + 1))?;
                }
            }
        }
        scene.elements.extend(self.diagram.iter().cloned());
        refresh_derived(scene);
        Ok(())
    }
}

fn container(element: &Element) -> Option<&str> {
    match element {
        Element::Text(text) => text.container_id.as_deref(),
        _ => None,
    }
}

fn remove(scene: &mut Scene, id: &str) {
    scene
        .elements
        .retain(|it| it.id() != id && container(it) != Some(id));
    for element in &mut scene.elements {
        if let Some(bound) = &mut element.base_mut().bound_elements {
            bound.retain(|bound| bound.id != id);
        }
        if let Some(line) = linear_mut(element) {
            for end in [&mut line.start_binding, &mut line.end_binding] {
                end.take_if(|end| end.element_id == id);
            }
        }
    }
}

fn linear_mut(element: &mut Element) -> Option<&mut LinearElement> {
    match element {
        Element::Line(line) => Some(&mut line.linear),
        Element::Arrow(arrow) => Some(&mut arrow.linear),
        _ => None,
    }
}

fn linear(element: &Element) -> Option<&LinearElement> {
    match element {
        Element::Line(line) => Some(&line.linear),
        Element::Arrow(arrow) => Some(&arrow.linear),
        _ => None,
    }
}

fn kind_name(element: &Element) -> &'static str {
    match element {
        Element::Rectangle { .. } => "rectangle",
        Element::Diamond { .. } => "diamond",
        Element::Ellipse { .. } => "ellipse",
        Element::Text(_) => "text",
        Element::Arrow(_) => "arrow",
        Element::Line(_) => "line",
        Element::Freedraw(_) => "freedraw",
        Element::Image(_) => "image",
        Element::Frame(_) | Element::MagicFrame(_) => "frame",
        Element::StickyNote(_) => "sticky note",
        Element::Embeddable(_) | Element::Iframe(_) => "web page",
        Element::Selection { .. } => "selection",
    }
}

fn name(kind: ShapeKind) -> &'static str {
    match kind {
        ShapeKind::Rectangle => "rectangle",
        ShapeKind::Diamond => "diamond",
        ShapeKind::Ellipse => "ellipse",
        ShapeKind::Text => "text",
        ShapeKind::Arrow => "arrow",
        ShapeKind::Line => "line",
        ShapeKind::Freedraw => "freedraw",
    }
}

/// Adds `shape` to the scene, or changes the element with its id.
fn draw(scene: &mut Scene, id: &str, shape: &Shape) -> Result<(), String> {
    if id.trim().is_empty() {
        return Err("its id is empty".into());
    }
    check_numbers(shape)?;
    let stroke = shape.stroke.as_deref().map(color).transpose()?;
    let fill = shape.fill.as_deref().map(color).transpose()?;

    let old = scene.get(id).cloned();
    let mut element = match (&old, shape.kind) {
        (Some(old), Some(kind)) if kind_name(old) != name(kind) => {
            return Err(format!(
                "it is a {} already; remove it first to make it a {}",
                kind_name(old),
                name(kind)
            ));
        }
        (Some(old), _) => old.clone(),
        (None, Some(kind)) => new(kind, id, shape)?,
        (None, None) => {
            return Err("no element has this id, and a new one needs a type".into());
        }
    };
    let is_new = old.is_none();

    if let Some(stroke) = &stroke {
        element.base_mut().stroke_color.clone_from(stroke);
    }
    if let Some(fill) = fill {
        let base = element.base_mut();
        base.background_color = fill;
        base.fill_style = FillStyle::Solid;
    }
    let is_freedraw = matches!(element, Element::Freedraw(_));
    if element.is_linear() {
        join(scene, &mut element, shape, is_new)?;
    } else if shape.from.is_some() || shape.to.is_some() {
        return Err("only an arrow or line has from and to".into());
    } else if is_freedraw {
        if let Some(points) = &shape.points {
            set_points(&mut element, to_points(points)?);
        }
    } else if shape.points.is_some() {
        return Err("only an arrow, line or freedraw has points".into());
    }

    if element.is_linear() || is_freedraw {
        if !is_new && (shape.width.is_some() || shape.height.is_some()) {
            return Err("give points instead of a size".into());
        }
        if !is_new && shape.points.is_none() {
            let base = element.base();
            let dx = shape.x.map_or(0., |x| x - base.x);
            let dy = shape.y.map_or(0., |y| y - base.y);
            translate_element(&mut element, dx, dy);
        }
    } else {
        let base = element.base_mut();
        base.x = shape.x.unwrap_or(base.x);
        base.y = shape.y.unwrap_or(base.y);
        base.width = shape.width.unwrap_or(base.width);
        base.height = shape.height.unwrap_or(base.height);
        if let Element::StickyNote(note) = &mut element {
            note.base_height = note.base.height;
        }
    }

    if let Element::Text(text) = &mut element {
        if shape.text.as_ref().is_some_and(|it| it.trim().is_empty()) {
            return Err("its text is empty; use remove to delete it".into());
        }
        if let Some(new) = &shape.text {
            text.text.clone_from(new);
        }
        text.font_size = shape.font_size.unwrap_or(text.font_size);
        if let Some(width) = shape.width {
            text.text = wrap_text(&text.text, width, text.font_size);
        }
        text.base.width = text_width(&text.text, text.font_size);
        text.base.height = text_height(&text.text, text.font_size, text.line_height);
        place(scene, element);
        return Ok(());
    }
    if is_freedraw && shape.text.is_some() {
        return Err("a freedraw has no text; add a text element".into());
    }
    set_label(scene, element, shape, stroke.as_deref());
    Ok(())
}

fn place(scene: &mut Scene, element: Element) {
    match scene.get_mut(element.id()) {
        Some(old) => *old = element,
        None => scene.elements.push(element),
    }
}

fn check_numbers(shape: &Shape) -> Result<(), String> {
    let points = shape.points.iter().flatten().flatten().copied();
    let numbers = [shape.x, shape.y, shape.width, shape.height];
    let mut numbers = numbers.into_iter().flatten().chain(points);
    if numbers.any(|number| !number.is_finite() || number.abs() > LIMIT) {
        return Err(format!("its numbers must be between -{LIMIT} and {LIMIT}"));
    }
    let is_line = matches!(shape.kind, Some(ShapeKind::Arrow | ShapeKind::Line));
    let mut sizes = [shape.width, shape.height].into_iter().flatten();
    if !is_line && sizes.any(|size| size < 1.) {
        return Err("its width and height must be at least 1".into());
    }
    if shape
        .font_size
        .is_some_and(|it| !(4. ..=400.).contains(&it))
    {
        return Err("its font_size must be between 4 and 400".into());
    }
    Ok(())
}

/// The color as `#rrggbb`, which is what boards know.
fn color(color: &str) -> Result<String, String> {
    if color == "transparent" {
        return Ok(color.into());
    }
    let digits = color.strip_prefix('#').unwrap_or_default();
    let is_hex = digits.bytes().all(|it| it.is_ascii_hexdigit());
    match digits.len() {
        6 if is_hex => Ok(color.to_lowercase()),
        3 if is_hex => {
            let doubled = digits.chars().flat_map(|digit| [digit, digit]);
            Ok(format!("#{}", doubled.collect::<String>().to_lowercase()))
        }
        _ => Err(format!(
            "\"{color}\" is not a color such as #1971c2, or transparent"
        )),
    }
}

fn new(kind: ShapeKind, id: &str, shape: &Shape) -> Result<Element, String> {
    let options = &ElementOptions::default();
    let place = || {
        let place = shape.x.zip(shape.y);
        place.ok_or_else(|| format!("a new {} needs x and y", name(kind)))
    };
    // Room for the label, if no size is given.
    let label = shape.text.as_deref().unwrap_or_default();
    let font_size = shape.font_size.unwrap_or(20.);
    let width = (shape.width)
        .unwrap_or_else(|| (text_width(label, font_size) + LABEL_SPACE * 3.).clamp(160., 480.));
    let height = shape.height.unwrap_or(80.);
    let mut element = match kind {
        ShapeKind::Rectangle => {
            let (x, y) = place()?;
            let mut element = new_rectangle(x, y, width, height, options);
            element.base_mut().roundness = Some(Roundness {
                kind: RoundnessType::AdaptiveRadius,
                value: None,
            });
            element
        }
        ShapeKind::Diamond => {
            let (x, y) = place()?;
            new_diamond(x, y, width, height, options)
        }
        ShapeKind::Ellipse => {
            let (x, y) = place()?;
            new_ellipse(x, y, width, height, options)
        }
        ShapeKind::Text => {
            let (x, y) = place()?;
            let text = shape.text.as_deref().ok_or("a new text needs its text")?;
            new_text(x, y, text, font_size, options)
        }
        ShapeKind::Arrow => new_arrow(Vec::new(), None, Some(Arrowhead::Arrow), options),
        ShapeKind::Line => new_line(Vec::new(), options),
        ShapeKind::Freedraw => {
            let points = shape.points.as_deref();
            new_freedraw(
                to_points(points.ok_or("a freedraw needs points")?)?,
                options,
            )
        }
    };
    element.base_mut().id = id.to_owned();
    Ok(element)
}

fn to_points(points: &[[f64; 2]]) -> Result<Vec<Point>, String> {
    if points.len() < 2 {
        return Err("it needs at least two points".into());
    }
    Ok(points.iter().map(|[x, y]| Point::new(*x, *y)).collect())
}

fn set_points(element: &mut Element, points: Vec<Point>) {
    let bounds = Bounds::from_points(&points);
    match element {
        Element::Freedraw(stroke) => {
            stroke.pressures = vec![0.5; points.len()];
            stroke.points = points;
        }
        _ => {
            if let Some(line) = linear_mut(element) {
                line.points = points;
            }
        }
    }
    let base = element.base_mut();
    (base.x, base.y) = (bounds.min_x, bounds.min_y);
    (base.width, base.height) = (bounds.width(), bounds.height());
}

/// Gives a line its way: through its points, and to the shapes that it names.
fn join(scene: &Scene, element: &mut Element, shape: &Shape, is_new: bool) -> Result<(), String> {
    let find = |id: &Option<String>, end: &str| -> Result<Option<Element>, String> {
        let Some(id) = id else {
            return Ok(None);
        };
        let target = scene.get(id).filter(|it| it.is_bindable());
        match target {
            Some(target) if target.id() != element.id() => Ok(Some(target.clone())),
            _ => Err(format!("there is no shape \"{id}\" to go {end}")),
        }
    };
    let (from, to) = (find(&shape.from, "from")?, find(&shape.to, "to")?);
    let old = linear(element).map(|line| line.points.clone());
    let mut points = match &shape.points {
        Some(points) => to_points(points)?,
        None if !is_new => old.unwrap_or_default(),
        None => match (&from, &to, shape.x.zip(shape.y)) {
            (Some(from), Some(to), _) => {
                vec![element_bounds(from).center(), element_bounds(to).center()]
            }
            (_, _, Some((x, y))) => {
                let (width, height) = (shape.width, shape.height);
                if width.is_none() && height.is_none() {
                    return Err("it needs points, or from and to".into());
                }
                let end = Point::new(x + width.unwrap_or(0.), y + height.unwrap_or(0.));
                vec![Point::new(x, y), end]
            }
            _ => return Err("it needs points, or from and to".into()),
        },
    };
    if points.len() < 2 {
        return Err("it needs at least two points".into());
    }
    let last = points.len() - 1;
    // Both ends look at the next point, which may be the other end.
    let straight = last == 1;
    let bind = |target: &Option<Element>, other: &Option<Element>, next: Point| {
        let target = target.as_ref()?;
        let other = other.as_ref().filter(|_| straight);
        let next = other.map_or(next, |other| element_bounds(other).center());
        Some((focus_point(target, next), make_binding(target, next)))
    };
    let start = bind(&from, &to, points[1]);
    let end = bind(&to, &from, points[last - 1]);
    let Some(line) = linear_mut(element) else {
        return Ok(());
    };
    let attach = |at: &mut Point,
                  binding: &mut Option<FixedPointBinding>,
                  new: Option<(Point, FixedPointBinding)>| {
        if let Some((point, new)) = new {
            *at = point;
            *binding = Some(new);
        } else if shape.points.is_some() {
            // Its new way goes elsewhere.
            *binding = None;
        }
    };
    attach(&mut points[0], &mut line.start_binding, start);
    attach(&mut points[last], &mut line.end_binding, end);
    set_points(element, points);
    Ok(())
}

/// Puts `element` in the scene with the label that `shape` gives it, if any.
fn set_label(scene: &mut Scene, mut element: Element, shape: &Shape, stroke: Option<&str>) {
    let id = element.id().to_owned();
    let old = (scene.elements.iter()).find(|it| container(it) == Some(&id));
    let mut label = match old {
        Some(Element::Text(label)) => Some(label.clone()),
        _ => None,
    };
    let clears = shape.text.as_ref().is_some_and(|it| it.trim().is_empty());
    if clears && let Some(label) = label.take() {
        remove(scene, &label.base.id);
        if let Some(bound) = &mut element.base_mut().bound_elements {
            bound.retain(|bound| bound.id != label.base.id);
        }
    }
    if label.is_none()
        && !clears
        && let Some(text) = &shape.text
        && let Element::Text(mut new) = new_text(0., 0., text, 20., &ElementOptions::default())
    {
        new.base.id = format!("{id}-label");
        new.base
            .stroke_color
            .clone_from(&element.base().stroke_color);
        new.container_id = Some(id);
        new.text_align = TextAlign::Center;
        new.vertical_align = VerticalAlign::Middle;
        let bound = &mut element.base_mut().bound_elements;
        bound.get_or_insert_default().push(BoundElement {
            id: new.base.id.clone(),
            kind: BoundElementType::Text,
        });
        label = Some(new);
    }
    if let Some(label) = &mut label {
        if let Some(text) = &shape.text {
            label.text.clone_from(text);
        }
        if let Some(stroke) = stroke {
            label.base.stroke_color = stroke.to_owned();
        }
        label.font_size = shape.font_size.unwrap_or(label.font_size);
        if !element.is_linear() {
            // The shape grows for a label that is too long.
            let base = element.base_mut();
            let width = (base.width - LABEL_SPACE).max(label.font_size);
            let text = wrap_text(&label.text, width, label.font_size);
            let height = text_height(&text, label.font_size, label.line_height);
            base.height = base.height.max(height + LABEL_SPACE);
        }
    }
    place(scene, element);
    if let Some(label) = label {
        place(scene, Element::Text(label));
    }
}

/// The elements in the form in which Claude draws them, labels with their shape.
pub fn describe(drawing: &Drawing) -> Value {
    let scene = &drawing.scene;
    let labels = |id: &str| {
        scene.non_deleted().find_map(|it| match it {
            Element::Text(text) if text.container_id.as_deref() == Some(id) => Some(text),
            _ => None,
        })
    };
    let ids: HashSet<_> = scene.non_deleted().map(Element::id).collect();
    let shown: Vec<_> = scene
        .non_deleted()
        .filter(|it| container(it).is_none_or(|id| !ids.contains(id)))
        .collect();
    let round = |number: f64| {
        let rounded = (number * 10.).round() / 10.;
        // Whole numbers without a decimal are shorter.
        if rounded.fract() == 0. {
            json!(rounded as i64)
        } else {
            json!(rounded)
        }
    };
    let elements = shown.iter().take(MAX_ELEMENTS).map(|element| {
        let base = element.base();
        let mut value = json!({
            "id": base.id,
            "type": kind_name(element),
            "x": round(base.x),
            "y": round(base.y),
            "width": round(base.width),
            "height": round(base.height),
            "stroke": base.stroke_color,
        });
        if base.background_color != "transparent" {
            value["fill"] = json!(base.background_color);
        }
        let label = match element {
            Element::Text(text) => Some(text),
            _ => labels(&base.id),
        };
        if let Some(label) = label {
            value["text"] = json!(label.text);
            value["font_size"] = round(label.font_size);
        }
        if let Element::Frame(frame) | Element::MagicFrame(frame) = element
            && let Some(name) = &frame.name
        {
            value["text"] = json!(name);
        }
        let mut points = Vec::new();
        if let Some(line) = linear(element) {
            points = line.points.iter().collect();
            for (key, end) in [("from", &line.start_binding), ("to", &line.end_binding)] {
                if let Some(end) = end {
                    value[key] = json!(end.element_id);
                }
            }
        } else if let Element::Freedraw(stroke) = element {
            let step = stroke.points.len().div_ceil(STROKE_POINTS).max(1);
            points = stroke.points.iter().step_by(step).collect();
        }
        if !points.is_empty() {
            let points = points.iter().map(|it| [round(it.x), round(it.y)]);
            value["points"] = points.collect::<Vec<_>>().into();
        }
        value
    });
    let mut value = json!({ "elements": elements.collect::<Vec<_>>() });
    if shown.len() > MAX_ELEMENTS {
        value["left_out"] = json!(shown.len() - MAX_ELEMENTS);
    }
    value
}

/// A PNG of the whole drawing. `None` when it is empty.
pub fn picture(drawing: &Drawing) -> Option<Result<Vec<u8>, String>> {
    let elements: Vec<_> = drawing.scene.non_deleted().collect();
    let bounds = common_bounds(&elements)?;
    let side = bounds.width().max(bounds.height()) + DEFAULT_EXPORT_PADDING * 2.;
    // Sizes are rounded up.
    let scale = ((MAX_SIDE - 1.) / side).min(2.);
    let background = match drawing.background.as_str() {
        "" | "transparent" => "#ffffff",
        background => background,
    };
    Some(export_png_with_files(
        &drawing.scene,
        background,
        scale as f32,
        &drawing.files,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shapes(value: Value) -> Vec<Shape> {
        serde_json::from_value(value).unwrap()
    }

    fn draw_on(scene: &mut Scene, value: Value) -> Result<(), String> {
        Sketch::new(scene, shapes(value), Vec::new(), None)?.apply(scene)
    }

    fn listed(scene: &Scene) -> Vec<Value> {
        let drawing = Drawing {
            scene: scene.clone(),
            ..Default::default()
        };
        describe(&drawing)["elements"].as_array().unwrap().clone()
    }

    fn boxes() -> Scene {
        let mut scene = Scene::new();
        let value = json!([
            { "id": "a-b", "type": "arrow", "from": "a", "to": "b", "text": "calls" },
            { "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 200, "height": 100,
              "text": "Web", "stroke": "#19C", "fill": "#a5d8ff" },
            { "id": "b", "type": "ellipse", "x": 400, "y": 0, "width": 200, "height": 100 },
        ]);
        draw_on(&mut scene, value).unwrap();
        scene
    }

    #[test]
    fn an_arrow_joins_the_shapes_that_it_names_and_follows_them() {
        let mut scene = boxes();
        let list = listed(&scene);
        assert_eq!(list.len(), 3, "labels are part of their shape: {list:?}");
        let find =
            |list: &[Value], id: &str| list.iter().find(|it| it["id"] == id).unwrap().clone();
        let arrow = find(&list, "a-b");
        assert_eq!(arrow["points"], json!([[200, 50], [400, 50]]));
        assert_eq!((&arrow["from"], &arrow["to"]), (&json!("a"), &json!("b")));
        assert_eq!(arrow["text"], "calls");
        let web = find(&list, "a");
        assert_eq!(
            (&web["text"], &web["stroke"]),
            (&json!("Web"), &json!("#1199cc"))
        );

        // Only what is given changes.
        draw_on(&mut scene, json!([{ "id": "b", "y": 200, "text": "API" }])).unwrap();
        let list = listed(&scene);
        let api = find(&list, "b");
        assert_eq!((&api["x"], &api["y"]), (&json!(400), &json!(200)));
        assert_eq!(api["text"], "API");
        let end = &find(&list, "a-b")["points"][1];
        assert!(end[1].as_f64().unwrap() > 150., "{end}");
    }

    #[test]
    fn a_wrong_element_is_named_with_the_reason() {
        let scene = boxes();
        let wrong = |value| draw_on(&mut scene.clone(), value).unwrap_err();
        let missing = wrong(json!([
            { "id": "c", "type": "text", "x": 0, "y": 0, "text": "ok" },
            { "id": "c-d", "type": "arrow", "from": "c", "to": "nowhere" },
        ]));
        assert_eq!(
            missing,
            "Element 2 (c-d): there is no shape \"nowhere\" to go to"
        );
        for (value, reason) in [
            (json!({ "id": "x", "x": 1 }), "needs a type"),
            (
                json!({ "id": "a", "type": "ellipse" }),
                "is a rectangle already",
            ),
            (
                json!({ "id": "x", "type": "rectangle", "x": 1 }),
                "needs x and y",
            ),
            (
                json!({ "id": "x", "type": "arrow", "from": "a" }),
                "needs points",
            ),
            (json!({ "id": "x", "type": "freedraw" }), "needs points"),
            (json!({ "id": "a", "stroke": "red" }), "is not a color"),
            (json!({ "id": "a", "width": 0 }), "at least 1"),
            (json!({ "id": "a", "x": 1e9 }), "between"),
            (json!({ "id": "a", "from": "b" }), "only an arrow"),
            (json!({ "id": "a-b", "to": "a-b" }), "no shape"),
        ] {
            let error = wrong(json!([value]));
            assert!(error.contains(reason), "{error}");
        }
        let nothing = Sketch::new(&scene, Vec::new(), Vec::new(), None).unwrap_err();
        assert!(nothing.contains("nothing to draw"));
        let gone = Sketch::new(&scene, Vec::new(), vec!["z".into()], None).unwrap_err();
        assert!(gone.contains("\"z\""));
    }

    #[test]
    fn removing_a_shape_takes_its_label_and_frees_its_arrow() {
        let mut scene = boxes();
        let sketch = Sketch::new(&scene, Vec::new(), vec!["a".into()], None).unwrap();
        sketch.apply(&mut scene).unwrap();
        let ids: Vec<_> = scene.elements.iter().map(Element::id).collect();
        assert_eq!(ids, ["b", "a-b", "a-b-label"]);
        let arrow = linear(scene.get("a-b").unwrap()).unwrap();
        assert!(arrow.start_binding.is_none() && arrow.end_binding.is_some());
    }

    #[test]
    fn a_long_label_makes_its_shape_grow() {
        let mut scene = Scene::new();
        let text = "a label with many words ".repeat(8);
        let value = json!([{ "id": "a", "type": "rectangle", "x": 0, "y": 0, "width": 120,
            "height": 40, "text": text }]);
        draw_on(&mut scene, value).unwrap();
        let shape = element_bounds(scene.get("a").unwrap());
        let label = element_bounds(scene.get("a-label").unwrap());
        assert!(shape.height() > 200. && label.height() <= shape.height());
    }

    #[test]
    fn mermaid_goes_below_what_is_there() {
        let mut scene = boxes();
        let before = scene.len();
        let mermaid = "flowchart LR\n  A[One] --> B[Two]";
        let sketch = Sketch::new(&scene, Vec::new(), Vec::new(), Some(mermaid)).unwrap();
        assert_eq!(sketch.ids().len(), 3);
        sketch.apply(&mut scene).unwrap();
        let added = &scene.elements[before..];
        assert!(added.iter().all(|it| it.base().y >= 100.));

        let error = Sketch::new(&scene, Vec::new(), Vec::new(), Some("pie\n\"a\" : 3"));
        assert!(error.unwrap_err().starts_with("The Mermaid text: "));
    }

    #[test]
    fn the_picture_is_small_enough_and_shows_a_stroke() {
        let mut scene = Scene::new();
        let points: Vec<_> = (0..300).map(|i| [f64::from(i) * 20., 100.]).collect();
        let value = json!([{ "type": "freedraw", "stroke": "#e03131", "points": points }]);
        draw_on(&mut scene, value).unwrap();
        let mut drawing = Drawing {
            scene,
            ..Default::default()
        };
        let png = picture(&drawing).unwrap().unwrap();
        let png = image::load_from_memory(&png).unwrap().to_rgb8();
        assert!(png.width() <= 1600 && png.width() > 1500 && png.height() <= 1600);
        let is_red = |pixel: &image::Rgb<u8>| pixel[0] > 150 && pixel[1] < 120;
        assert!(png.pixels().filter(|pixel| is_red(pixel)).count() > 300);
        let list = describe(&drawing);
        let read = list["elements"][0]["points"].as_array().unwrap().len();
        assert!(read <= STROKE_POINTS);

        drawing.scene = Scene::new();
        assert!(picture(&drawing).is_none());
    }
}

//! The `.excalidraw` format, and the merge of two versions of a drawing.
//!
//! In a file the points of a line are relative to the first one, which is at `x` and
//! `y`. Here they are points of the board, and `x` and `y` are the corner of their box.

use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::{
    bounds::Bounds,
    element::{BoundElement, BoundElementType, Element},
    factory::*,
    geometry::Point,
    scene::{BinaryFileData, Scene},
    text::wrap_text,
};

/// What a file keeps of a board.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub scene: Scene,
    /// The color behind the elements; empty for the default.
    pub background: String,
    pub files: HashMap<String, BinaryFileData>,
}

/// Reads a drawing. What older files lack gets a default; what cannot be read is an
/// error, as saving the drawing would lose it.
pub fn read(text: &str) -> Result<Drawing, String> {
    if text.trim().is_empty() {
        return Ok(Drawing::default());
    }
    let file: Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let elements = match file.get("elements") {
        Some(Value::Array(elements)) => elements.as_slice(),
        None | Some(Value::Null) if file["type"] == "excalidraw" => &[],
        _ => return Err("it has no list of elements".to_string()),
    };
    let mut scene = Scene::new();
    for (index, value) in elements.iter().enumerate() {
        if value["isDeleted"] == true || value["type"] == "selection" {
            continue;
        }
        let element = read_element(value).map_err(|error| {
            let id = value["id"].as_str().unwrap_or("without id");
            format!("element {} ({id}): {error}", index + 1)
        })?;
        scene.elements.push(element);
    }
    let files = match file.get("files") {
        None | Some(Value::Null) => HashMap::new(),
        Some(files) => {
            serde_json::from_value(files.clone()).map_err(|error| format!("pictures: {error}"))?
        }
    };
    let background = file["appState"]["viewBackgroundColor"].as_str();
    Ok(Drawing {
        scene,
        background: background.unwrap_or_default().to_string(),
        files,
    })
}

/// The element of each type with the values that a file may lack.
fn blank(kind: &str) -> Option<Element> {
    let options = &ElementOptions::default();
    let mut element = match kind {
        "rectangle" => new_rectangle(0., 0., 0., 0., options),
        "diamond" => new_diamond(0., 0., 0., 0., options),
        "ellipse" => new_ellipse(0., 0., 0., 0., options),
        "line" | "draw" => new_line(Vec::new(), options),
        "arrow" => new_arrow(Vec::new(), None, None, options),
        "freedraw" => new_freedraw(Vec::new(), options),
        "text" => new_text(0., 0., "", 20., options),
        "image" => new_image(0., 0., 0., 0., None, options),
        "frame" | "magicframe" => new_frame(0., 0., 0., 0., None, options),
        "iframe" | "embeddable" => new_embeddable(0., 0., 0., 0., options),
        "stickynote" => new_sticky_note(0., 0., 0., 0., options),
        _ => return None,
    };
    let base = element.base_mut();
    (base.x, base.y, base.width, base.height) = (0., 0., 0., 0.);
    base.roundness = None;
    Some(element)
}

/// The parts of a drawing that no default can stand in for.
const NEEDED: [&str; 8] = ["id", "x", "y", "width", "height", "angle", "points", "text"];

fn read_element(value: &Value) -> Result<Element, String> {
    let given = value.as_object().ok_or("it is not an object")?;
    let kind = given.get("type").and_then(Value::as_str).unwrap_or("");
    let blank = blank(kind).ok_or_else(|| format!("unknown type \"{kind}\""))?;
    let Ok(Value::Object(mut fields)) = serde_json::to_value(&blank) else {
        return Err("it cannot be read".to_string());
    };
    if kind != "draw" {
        fields.insert("type".to_string(), json!(kind));
    }
    older_fields(given, &mut fields);

    let parse = |fields: &Map<String, Value>| {
        serde_json::from_value::<Element>(Value::Object(fields.clone()))
    };
    let known = given
        .iter()
        .filter(|(name, value)| *name != "type" && !value.is_null());
    let mut all = fields.clone();
    all.extend(
        known
            .clone()
            .map(|(name, value)| (name.clone(), value.clone())),
    );
    let mut element = match parse(&all) {
        Ok(element) => element,
        // Something is of another form: leave out only that.
        Err(_) => {
            for (name, value) in known {
                let before = fields.insert(name.clone(), value.clone());
                let Err(error) = parse(&fields) else {
                    continue;
                };
                if NEEDED.contains(&name.as_str()) {
                    return Err(format!("\"{name}\": {error}"));
                }
                match before {
                    Some(before) => fields.insert(name.clone(), before),
                    None => fields.remove(name),
                };
            }
            parse(&fields).map_err(|error| error.to_string())?
        }
    };

    if let Some(points) = points_mut(&mut element) {
        let origin = points.1;
        points.0.iter_mut().for_each(|point| *point += origin);
        fit_to_points(&mut element);
    }
    if let Element::Text(text) = &mut element {
        if text.original_text.is_empty() {
            text.original_text = text.text.clone();
        } else if text.container_id.is_some() {
            // The label is wrapped again for its shape.
            text.text = text.original_text.clone();
        }
    }
    Ok(element)
}

/// Fields of before 2023 under the names of today.
fn older_fields(given: &Map<String, Value>, fields: &mut Map<String, Value>) {
    if given.get("strokeSharpness").and_then(Value::as_str) == Some("round") {
        fields.insert("roundness".to_string(), json!({ "type": 1 }));
    }
    if let Some((size, _)) = given
        .get("font")
        .and_then(Value::as_str)
        .and_then(|font| font.split_once("px"))
        && let Ok(size) = size.trim().parse::<f64>()
    {
        fields.insert("fontSize".to_string(), json!(size));
    }
}

/// The points of a line or stroke, and where its element is.
fn points_mut(element: &mut Element) -> Option<(&mut Vec<Point>, Point)> {
    let (points, base) = match element {
        Element::Line(line) => (&mut line.linear.points, &line.linear.base),
        Element::Arrow(arrow) => (&mut arrow.linear.points, &arrow.linear.base),
        Element::Freedraw(stroke) => (&mut stroke.points, &stroke.base),
        _ => return None,
    };
    Some((points, Point::new(base.x, base.y)))
}

fn fit_to_points(element: &mut Element) {
    let Some((points, _)) = points_mut(element) else {
        return;
    };
    if points.is_empty() {
        return;
    }
    let bounds = Bounds::from_points(points);
    let base = element.base_mut();
    (base.x, base.y) = (bounds.min_x, bounds.min_y);
    (base.width, base.height) = (bounds.width(), bounds.height());
}

/// The text of a file with `drawing`, which Excalidraw opens too.
pub fn write(drawing: &Drawing) -> Result<String, String> {
    let kept = kept(&drawing.scene);
    let mut elements: Vec<Element> = kept.iter().map(|element| (*element).clone()).collect();
    bind_both_ways(&mut elements);
    for element in &mut elements {
        if let Some((points, _)) = points_mut(element)
            && let Some(first) = points.first().copied()
        {
            points.iter_mut().for_each(|point| *point -= first);
            let base = element.base_mut();
            (base.x, base.y) = (first.x, first.y);
        }
        if let Element::Text(text) = element {
            let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
            if text.container_id.is_some() {
                text.original_text = text.text.clone();
                text.text = wrap_text(&text.text, text.base.width, text.font_size);
            } else if words(&text.original_text) != words(&text.text) {
                text.original_text = text.text.clone();
            }
        }
    }
    let background = match drawing.background.as_str() {
        "" => "#ffffff",
        background => background,
    };
    serde_json::to_string_pretty(&json!({
        "type": "excalidraw",
        "version": 2,
        "source": "claude-ui",
        "elements": elements,
        "appState": { "gridSize": null, "viewBackgroundColor": background },
        "files": drawing.files,
    }))
    .map_err(|error| error.to_string())
}

/// The elements that go to a file: not a text that is still empty, as Excalidraw drops
/// those too.
fn kept(scene: &Scene) -> Vec<&Element> {
    let empty = |element: &Element| {
        matches!(element, Element::Text(text) if text.text.trim().is_empty())
            || element.kind() == crate::element::ElementType::Selection
    };
    scene.non_deleted().filter(|it| !empty(it)).collect()
}

/// Names each arrow in the shapes that it is attached to, which Excalidraw needs to
/// move it with them, and removes the names of elements that are gone.
fn bind_both_ways(elements: &mut [Element]) {
    let ids: HashSet<String> = elements.iter().map(|it| it.id().to_string()).collect();
    let mut arrows: HashMap<String, Vec<String>> = HashMap::new();
    for element in elements.iter() {
        if let Element::Arrow(arrow) = element {
            let ends = [&arrow.linear.start_binding, &arrow.linear.end_binding];
            for end in ends.into_iter().flatten() {
                let arrows = arrows.entry(end.element_id.clone()).or_default();
                if !arrows.contains(&arrow.linear.base.id) {
                    arrows.push(arrow.linear.base.id.clone());
                }
            }
        }
    }
    for element in elements {
        let attached = arrows.remove(element.id()).unwrap_or_default();
        let base = element.base_mut();
        let mut bound = base.bound_elements.take().unwrap_or_default();
        bound.retain(|it| match it.kind {
            BoundElementType::Text => ids.contains(&it.id),
            BoundElementType::Arrow => attached.contains(&it.id),
        });
        for id in attached {
            if !bound.iter().any(|it| it.id == id) {
                let kind = BoundElementType::Arrow;
                bound.push(BoundElement { id, kind });
            }
        }
        base.bound_elements = (!bound.is_empty()).then_some(bound);
    }
}

/// Whether both elements look the same, whatever their versions.
fn same(a: &Element, b: &Element) -> bool {
    if a.id() != b.id() || a.kind() != b.kind() {
        return false;
    }
    let mut a = a.clone();
    let (base, other) = (a.base_mut(), b.base());
    base.version = other.version;
    base.version_nonce = other.version_nonce;
    base.updated = other.updated;
    base.index = other.index.clone();
    a == *b
}

impl Drawing {
    /// Whether a file of both would show the same.
    pub fn same(&self, other: &Self) -> bool {
        let (a, b) = (kept(&self.scene), kept(&other.scene));
        self.background == other.background
            && a.len() == b.len()
            && a.iter().zip(&b).all(|(a, b)| same(a, b))
            && self.files.len() == other.files.len()
            && self.files.keys().all(|id| other.files.contains_key(id))
    }
}

/// Raises the version of the elements of `scene` that changed since `base`.
pub fn stamp(base: &Scene, scene: &mut Scene) {
    let before = by_id(&base.elements);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| time.as_millis() as i64);
    for element in &mut scene.elements {
        let Some(before) = before.get(element.id()) else {
            let base = element.base_mut();
            if base.version_nonce == 0 {
                base.version_nonce = nonce();
                base.updated = now;
            }
            continue;
        };
        if same(element, before) {
            continue;
        }
        let version = before.base().version;
        let base = element.base_mut();
        if base.version <= version {
            base.version = version + 1;
            base.version_nonce = nonce();
            base.updated = now;
        }
    }
}

fn nonce() -> i64 {
    // As in Excalidraw, a positive number of 31 bits.
    (uuid::Uuid::new_v4().as_u128() as i64) & 0x7fff_ffff
}

fn by_id(elements: &[Element]) -> HashMap<&str, &Element> {
    elements.iter().map(|it| (it.id(), it)).collect()
}

/// Joins two drawings that both come from `base`. What only one side changed is taken
/// from it. Of an element that both changed, the higher version wins, then the lower
/// nonce, as in Excalidraw; a change wins over a removal.
pub fn merge(base: &Drawing, ours: &Drawing, theirs: &Drawing) -> Drawing {
    let elements = merge_elements(
        &base.scene.elements,
        &ours.scene.elements,
        &theirs.scene.elements,
    );
    let background = if ours.background == base.background {
        &theirs.background
    } else {
        &ours.background
    };
    let mut files = theirs.files.clone();
    files.extend(ours.files.clone());
    Drawing {
        scene: Scene { elements },
        background: background.clone(),
        files,
    }
}

pub(crate) fn merge_elements(
    base: &[Element],
    ours: &[Element],
    theirs: &[Element],
) -> Vec<Element> {
    let (before, our, their) = (by_id(base), by_id(ours), by_id(theirs));
    let pick = |id: &str| -> Option<&Element> {
        match (before.get(id), our.get(id), their.get(id)) {
            (Some(before), Some(our), Some(their)) if same(our, before) => Some(their),
            (Some(before), Some(our), Some(their)) if same(their, before) => Some(our),
            (_, Some(our), Some(their)) => {
                let (a, b) = (our.base(), their.base());
                let theirs_wins = (b.version, a.version_nonce) > (a.version, b.version_nonce);
                Some(if theirs_wins { their } else { our })
            }
            (Some(before), Some(left), None) | (Some(before), None, Some(left)) => {
                (!same(left, before)).then_some(*left)
            }
            (None, our, their) => our.or(their).copied(),
            (Some(_), None, None) => None,
        }
    };

    // The order of the side that changed it, with the new ones of the other side after
    // the element that they follow there.
    let order = |side: &[Element]| -> Vec<String> {
        side.iter()
            .map(|it| it.id().to_string())
            .filter(|id| {
                let id = id.as_str();
                before.contains_key(id) && our.contains_key(id) && their.contains_key(id)
            })
            .collect()
    };
    let (main, other) = if order(ours) == order(base) {
        (theirs, ours)
    } else {
        (ours, theirs)
    };
    let mut seen: HashSet<&str> = HashSet::new();
    let mut ids: Vec<&str> = main.iter().map(Element::id).collect();
    ids.retain(|id| seen.insert(id));
    let mut at = 0;
    for element in other {
        let id = element.id();
        if seen.insert(id) {
            ids.insert(at, id);
            at += 1;
        } else if let Some(index) = ids.iter().position(|it| *it == id) {
            at = index + 1;
        }
    }
    ids.into_iter().filter_map(pick).cloned().collect()
}

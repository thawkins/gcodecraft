//! The design as it is written in a project file: the `design` block (spec 5.2).
//!
//! Finished shapes are worked out again when a file is opened. Only meshes that nothing
//! else describes are stored, each once however many bodies use it.

use super::array::Pattern;
use super::body::{Body, BodyKind, Origin};
use super::bundle::Bundle;
use super::cut::Stretch;
use super::exact::Kept;
use super::feature::Feature;
use super::group::{Group, GroupOp, Surface};
use super::marks::{Mark, MarkKind};
use super::notes::{Anchor, Note};
use super::paint::Paint;
use super::parts::{Field, Part, Values, What, SORTS};
use super::primitive::Primitive;
use super::relief::{self, Dither, Relief};
use super::sketch_file;
use super::underlay::Picture;
use super::workplane::Workplane;
use super::{Design, Plate};
use crate::codec::{base64, base64_decode};
use crate::geometry::Vec3;
use crate::model::Mesh;
use crate::overrides::Overrides;
use crate::project::{mesh_bytes, mesh_from_bytes};
use serde_json::{json, Value};
use std::sync::Arc;

/// The version of the block, apart from the project file's own.
const VERSION: u64 = 1;

/// What bodies share, each stored once.
#[derive(Default)]
struct Shared<'a> {
    meshes: Vec<&'a Surface>,
    pictures: Vec<&'a Arc<Picture>>,
}

/// The place of a thing among those shared, where it is put if it is new.
fn place_in<'a, T: PartialEq>(all: &mut Vec<&'a T>, one: &'a T) -> usize {
    let known = all.iter().position(|s| *s == one);
    known.unwrap_or_else(|| {
        all.push(one);
        all.len() - 1
    })
}

/// The same, as read, by the names they have in the file.
struct Read<'a> {
    meshes: Vec<(&'a str, Surface)>,
    pictures: Vec<(&'a str, Arc<Picture>)>,
}

/// The design block.
pub fn to_json(design: &Design) -> Value {
    let mut shared = Shared::default();
    let bodies: Vec<Value> = design
        .bodies
        .iter()
        .map(|b| body_json(b, &mut shared))
        .collect();
    let plates = design.plates.iter();
    let mut v = json!({
        "version": VERSION,
        "name": design.name,
        "units": "mm",
        "active_plate": design.active_plate.to_string(),
        "plates": plates
            .map(|p| json!({ "id": p.id.to_string(), "name": p.name }))
            .collect::<Vec<Value>>(),
        "bodies": bodies,
        "meshes": shared.meshes
            .iter()
            .enumerate()
            .map(|(i, s)| surface_json(i, s))
            .collect::<Vec<Value>>(),
    });
    if !shared.pictures.is_empty() {
        let pictures = shared.pictures.iter().enumerate();
        v["pictures"] = pictures
            .map(|(i, p)| json!({ "id": picture_id(i), "png": base64(p.png()) }))
            .collect();
    }
    if !design.filaments.is_empty() {
        let filaments = design.filaments.iter();
        v["filaments"] = filaments
            .map(|(colour, n)| json!({ "colour": colour_text(*colour), "number": n }))
            .collect();
    }
    if let Some(plane) = &design.workplane {
        v["workplane"] = json!({
            "base": vec3_json(plane.base),
            "offset": plane.offset,
            "rotation": vec3_json(plane.rotation),
        });
    }
    if !design.bundles.is_empty() {
        let bundles = design.bundles.iter();
        v["bundles"] = bundles
            .map(|b| json!({ "id": b.id.to_string(), "name": b.name }))
            .collect();
    }
    if !design.sketches.is_empty() {
        v["sketches"] = design.sketches.iter().map(sketch_file::to_json).collect();
    }
    if !design.notes.is_empty() {
        v["notes"] = design.notes.iter().map(note_json).collect();
    }
    if !design.marks.is_empty() {
        v["guides"] = design.marks.iter().map(mark_json).collect();
    }
    v
}

fn note_json(note: &Note) -> Value {
    let mut v = json!({ "id": note.id.to_string(), "text": note.text });
    match note.anchor {
        Anchor::Place { plate, at } => {
            v["plate"] = json!(plate.to_string());
            v["at"] = vec3_json(at);
        }
        Anchor::Body { id, at } => {
            v["body"] = json!(id.to_string());
            v["at"] = vec3_json(at);
        }
    }
    v
}

fn note_from(v: &Value) -> Result<Note, String> {
    let at = vec3_from(v, "at", 0.0);
    let anchor = match v.get("body") {
        Some(_) => Anchor::Body {
            id: text(v, "body")?.parse()?,
            at,
        },
        None => Anchor::Place {
            plate: text(v, "plate")?.parse()?,
            at,
        },
    };
    Ok(Note {
        id: text(v, "id")?.parse()?,
        anchor,
        text: text(v, "text")?.into(),
    })
}

fn mark_json(mark: &Mark) -> Value {
    let mut v = json!({ "id": mark.id.to_string(), "plate": mark.plate.to_string() });
    match mark.kind {
        MarkKind::Point(at) => {
            v["kind"] = json!("point");
            v["at"] = vec3_json(at);
        }
        MarkKind::Line {
            edge,
            across,
            offset,
        } => {
            v["kind"] = json!("line");
            v["from"] = vec3_json(edge[0]);
            v["to"] = vec3_json(edge[1]);
            v["across"] = vec3_json(across);
            v["offset"] = json!(offset);
        }
    }
    v
}

fn mark_from(v: &Value) -> Result<Mark, String> {
    let mut kind = match text(v, "kind")? {
        "point" => MarkKind::Point(vec3_from(v, "at", 0.0)),
        "line" => MarkKind::Line {
            edge: [vec3_from(v, "from", 0.0), vec3_from(v, "to", 0.0)],
            across: vec3_from(v, "across", 0.0),
            offset: number(v, "offset"),
        },
        other => return Err(format!("\"{other}\" is not a known kind of guide.")),
    };
    kind.clamp();
    Ok(Mark {
        id: text(v, "id")?.parse()?,
        plate: text(v, "plate")?.parse()?,
        kind,
    })
}

/// A number, or 0 when it is missing.
pub(super) fn number(v: &Value, key: &str) -> f32 {
    v.get(key).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn mesh_id(index: usize) -> String {
    format!("m{}", index + 1)
}

fn picture_id(index: usize) -> String {
    format!("p{}", index + 1)
}

fn vec3_json(v: Vec3) -> Value {
    json!([v.x, v.y, v.z])
}

fn colour_text([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// One mesh, with its exact shape if it has one.
fn surface_json(index: usize, surface: &Surface) -> Value {
    let mut v = json!({
        "id": mesh_id(index),
        "mesh": base64(&mesh_bytes(surface.mesh().triangles())),
    });
    if let Some(exact) = surface.exact() {
        v["exact"] = json!({
            "brep": base64(&exact.data),
            "scale": exact.scale,
            "mirrored": exact.mirrored,
        });
    }
    v
}

/// One body; the meshes and pictures it needs are added to `shared`.
fn body_json<'a>(body: &'a Body, shared: &mut Shared<'a>) -> Value {
    let mut v = json!({
        "id": body.id.to_string(),
        "name": body.name,
        "plate": body.plate.to_string(),
        "position": vec3_json(body.position),
        "rotation": vec3_json(body.rotation),
        "colour": colour_text(body.colour),
        "hole": body.hole,
        "visible": body.visible,
        "locked": body.locked,
    });
    if body.pivot != Vec3::default() {
        v["pivot"] = vec3_json(body.pivot);
    }
    if !body.features.is_empty() {
        v["features"] = body.features.iter().map(feature_json).collect();
    }
    if !body.paint.is_empty() {
        let paint = body.paint.iter().map(|p| {
            json!({
                "at": vec3_json(p.at),
                "normal": vec3_json(p.normal),
                "flat": p.flat,
                "colour": colour_text(p.colour),
            })
        });
        v["paint"] = paint.collect();
    }
    if !body.print.is_empty() {
        v["print"] = body.print.to_json();
    }
    if let Some(bundle) = body.bundle {
        v["bundle"] = json!(bundle.to_string());
    }
    if !body.origins.is_empty() {
        let origins = body.origins.iter();
        v["origins"] = origins
            .map(|o| json!({"body": o.body.to_string(), "by": vec3_json(o.by)}))
            .collect();
    }
    match &body.kind {
        BodyKind::Primitive(shape) => {
            v["kind"] = json!("primitive");
            v["shape"] = json!(shape.label().to_lowercase());
            v["params"] = params_json(*shape);
        }
        BodyKind::Mesh(surface) => {
            v["kind"] = json!("mesh");
            v["mesh"] = json!(mesh_id(place_in(&mut shared.meshes, surface)));
        }
        BodyKind::Relief(relief) => {
            let s = relief.settings();
            v["kind"] = json!("relief");
            v["picture"] = json!(picture_id(place_in(&mut shared.pictures, relief.picture())));
            v["params"] = json!({
                "width": s.x,
                "low": s.low,
                "high": s.high,
                "resolution": s.ppi,
                "invert": s.invert,
                "dither": s.dither.key(),
                "threshold": s.threshold,
            });
            if relief.is_mirrored() {
                v["mirrored"] = json!(true);
            }
        }
        BodyKind::Sketch(solid) => {
            v["kind"] = json!("sketch");
            v["solid"] = sketch_file::solid_to_json(solid);
        }
        BodyKind::Part(part) => {
            let fields = part.values().fields();
            let value = |(field, value): (&Field, f64)| {
                let value = match field.what {
                    What::Length(..) | What::Count(..) | What::Angle(..) => json!(value),
                    What::Choice(names) => json!(names.get(value as usize)),
                    What::Text(_) => json!(part.values().text()),
                    What::Family => json!(part.values().family()),
                };
                (field.key.to_string(), value)
            };
            v["kind"] = json!("part");
            v["part"] = json!(part.values().sort().id);
            v["params"] = Value::Object(fields.map(value).collect());
            if part.is_mirrored() {
                v["mirrored"] = json!(true);
            }
        }
        BodyKind::Group(group) => {
            let members = group.members().iter();
            v["kind"] = json!("group");
            v["op"] = json!(match group.op {
                GroupOp::Join => "join",
                GroupOp::Intersect => "intersect",
                GroupOp::Array(_) => "array",
                GroupOp::Hull => "hull",
                GroupOp::Adapter => "adapter",
                GroupOp::Simplify(_) => "simplify",
                GroupOp::Offset(_) => "offset",
                GroupOp::Stretch(_) => "stretch",
            });
            match group.op {
                GroupOp::Array(pattern) => v["pattern"] = pattern_json(pattern),
                GroupOp::Offset(by) | GroupOp::Simplify(by) => v["by"] = json!(by),
                GroupOp::Stretch(stretch) => {
                    v["by"] = json!(stretch.by);
                    v["through"] = vec3_json(stretch.through);
                    v["along"] = vec3_json(stretch.along);
                }
                GroupOp::Join | GroupOp::Intersect | GroupOp::Hull | GroupOp::Adapter => {}
            }
            v["scale"] = vec3_json(group.scale());
            v["members"] = members.map(|m| body_json(m, shared)).collect();
        }
    }
    v
}

fn feature_json(feature: &Feature) -> Value {
    let (size, picks) = feature.parts();
    json!({
        "kind": feature.label().to_lowercase(),
        "size": size,
        "at": picks.iter().copied().map(vec3_json).collect::<Vec<Value>>(),
    })
}

fn feature_from(v: &Value) -> Result<Feature, String> {
    let size = number(v, "size");
    let picks = list(v, "at").map(|p| vec3_or(p, 0.0)).collect();
    Ok(match text(v, "kind")? {
        "fillet" => Feature::Fillet {
            radius: size,
            edges: picks,
        },
        "chamfer" => Feature::Chamfer {
            distance: size,
            edges: picks,
        },
        "hollow" => Feature::Shell {
            wall: size,
            open: picks,
        },
        "delete" => Feature::Delete { faces: picks },
        other => return Err(format!("\"{other}\" is not a known kind of feature.")),
    })
}

fn pattern_json(pattern: Pattern) -> Value {
    let mut v = match pattern {
        Pattern::Line { count, step } => json!({ "count": count, "step": vec3_json(step) }),
        Pattern::Grid { counts, steps } => json!({ "counts": counts, "steps": steps }),
        Pattern::Circle {
            count,
            radius,
            angle,
        } => json!({ "count": count, "radius": radius, "angle": angle }),
    };
    v["kind"] = json!(pattern.label().to_lowercase());
    v
}

/// Reads how an array's copies are set out.
fn pattern_from(v: &Value) -> Result<Pattern, String> {
    let whole = |v: Option<&Value>| {
        let n = v.and_then(Value::as_u64).unwrap_or(1);
        u32::try_from(n).unwrap_or(u32::MAX)
    };
    let pair = |key: &str, i: usize| v.get(key).and_then(|a| a.get(i));
    let step = |i| pair("steps", i).and_then(Value::as_f64).unwrap_or(0.0) as f32;
    let count = whole(v.get("count"));
    let pattern = match text(v, "kind")? {
        "line" => Pattern::Line {
            count,
            step: vec3_from(v, "step", 0.0),
        },
        "grid" => Pattern::Grid {
            counts: [whole(pair("counts", 0)), whole(pair("counts", 1))],
            steps: [step(0), step(1)],
        },
        "circle" => Pattern::Circle {
            count,
            radius: number(v, "radius"),
            angle: number(v, "angle"),
        },
        other => return Err(format!("\"{other}\" is not a known kind of array.")),
    };
    Ok(pattern.clamped())
}

fn params_json(shape: Primitive) -> Value {
    match shape {
        Primitive::Box { x, y, z } | Primitive::Wedge { x, y, z } => {
            json!({ "x": x, "y": y, "z": z })
        }
        Primitive::Cylinder {
            radius,
            height,
            sides,
        }
        | Primitive::Prism {
            radius,
            sides,
            height,
        }
        | Primitive::Pyramid {
            radius,
            sides,
            height,
        } => json!({ "radius": radius, "sides": sides, "height": height }),
        Primitive::Cone {
            bottom,
            top,
            height,
        } => json!({ "bottom": bottom, "top": top, "height": height }),
        Primitive::Sphere { radius } => json!({ "radius": radius }),
        Primitive::Tube {
            outer,
            inner,
            height,
        } => json!({ "outer": outer, "inner": inner, "height": height }),
        Primitive::Torus { outer, tube } => json!({ "outer": outer, "tube": tube }),
    }
}

/// Reads a design block. Values that are missing keep their defaults and numbers are
/// brought into range, but a body that can't be made out refuses the whole design.
pub fn from_json(v: &Value) -> Result<Design, String> {
    let version = v.get("version").and_then(Value::as_u64).unwrap_or(VERSION);
    if version > VERSION {
        return Err("It was made by a newer version of GcodeCraft.".into());
    }
    let mut meshes = Vec::new();
    for m in list(v, "meshes") {
        meshes.push((text(m, "id")?, surface_from(m)?));
    }
    let mut pictures = Vec::new();
    for p in list(v, "pictures") {
        let png = base64_decode(text(p, "png")?).ok_or("A picture in it is damaged.")?;
        pictures.push((text(p, "id")?, Arc::new(Picture::from_png(png)?)));
    }
    let read = Read { meshes, pictures };
    let mut design = Design::default();
    if let Some(name) = v.get("name").and_then(Value::as_str) {
        design.name = name.into();
    }
    design.plates = list(v, "plates")
        .map(|p| {
            Ok(Plate {
                id: text(p, "id")?.parse()?,
                name: text(p, "name")?.into(),
            })
        })
        .collect::<Result<_, String>>()?;
    design.active_plate = text(v, "active_plate")?.parse()?;
    design.bodies = list(v, "bodies")
        .map(|b| body_from(b, &read))
        .collect::<Result<_, String>>()?;
    design.bundles = list(v, "bundles")
        .map(|b| {
            Ok(Bundle {
                id: text(b, "id")?.parse()?,
                name: text(b, "name")?.into(),
            })
        })
        .collect::<Result<_, String>>()?;
    design.workplane = v.get("workplane").map(|w| {
        let mut plane = Workplane {
            base: vec3_from(w, "base", 0.0),
            offset: number(w, "offset"),
            rotation: vec3_from(w, "rotation", 0.0),
        };
        plane.clamp();
        plane
    });
    design.marks = list(v, "guides")
        .map(mark_from)
        .collect::<Result<_, String>>()?;
    design.notes = list(v, "notes")
        .map(note_from)
        .collect::<Result<_, String>>()?;
    design.sketches = list(v, "sketches")
        .map(sketch_file::from_json)
        .collect::<Result<_, String>>()?;
    for f in list(v, "filaments") {
        let colour = f
            .get("colour")
            .and_then(Value::as_str)
            .and_then(colour_from);
        let number = f.get("number").and_then(Value::as_u64);
        if let (Some(colour), Some(number)) = (colour, number) {
            design.set_filament(colour, u8::try_from(number).unwrap_or(u8::MAX));
        }
    }
    design.validate().map_err(|e| e.to_string())?;
    let mut last = design.plates.iter().map(|p| p.id.0).max().unwrap_or(0);
    for body in &design.bodies {
        body.each(0, &mut |b, _| {
            let gone = b.origins.iter().map(|o| o.body.0);
            last = gone.fold(last.max(b.id.0), u32::max);
        });
    }
    last = design.marks.iter().fold(last, |last, m| last.max(m.id.0));
    last = design.notes.iter().fold(last, |last, n| last.max(n.id.0));
    last = design.bundles.iter().fold(last, |last, b| last.max(b.id.0));
    last = design
        .sketches
        .iter()
        .fold(last, |last, s| last.max(s.id.0));
    design.next_id = last.saturating_add(1);
    Ok(design)
}

pub(super) fn list<'a>(v: &'a Value, key: &str) -> impl Iterator<Item = &'a Value> {
    v.get(key).and_then(Value::as_array).into_iter().flatten()
}

pub(super) fn text<'a>(v: &'a Value, key: &str) -> Result<&'a str, String> {
    let found = v.get(key).and_then(Value::as_str);
    found.ok_or_else(|| format!("Something in it has no \"{key}\"."))
}

pub(super) fn vec3_from(v: &Value, key: &str, default: f32) -> Vec3 {
    v.get(key)
        .map_or(Vec3::new(default, default, default), |a| {
            vec3_or(a, default)
        })
}

fn vec3_or(v: &Value, default: f32) -> Vec3 {
    let at = |i: usize| {
        let n = v.get(i).and_then(Value::as_f64);
        n.map_or(default, |n| n as f32)
    };
    Vec3::new(at(0), at(1), at(2))
}

fn colour_from(text: &str) -> Option<[u8; 3]> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6)?;
    let [_, r, g, b] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
    Some([r, g, b])
}

fn surface_from(m: &Value) -> Result<Surface, String> {
    let bytes = base64_decode(text(m, "mesh")?);
    let triangles = bytes.and_then(|b| mesh_from_bytes(&b)).unwrap_or_default();
    let (surface, _) = Surface::checked(Mesh::new(triangles))?;
    let exact = m.get("exact").and_then(|e| {
        let scale = e.get("scale").and_then(Value::as_f64);
        let mirrored = |axis| e.pointer(axis).and_then(Value::as_bool).unwrap_or(false);
        Some(Kept {
            data: base64_decode(e.get("brep")?.as_str()?)?.into(),
            scale: scale.filter(|s| s.is_finite() && *s > 0.0)?,
            mirrored: ["/mirrored/0", "/mirrored/1"].map(mirrored),
        })
    });
    Ok(match exact {
        Some(exact) => surface.with_exact(exact),
        None => surface,
    })
}

fn part_from(v: &Value) -> Result<Part, String> {
    let id = text(v, "part")?;
    let sort = SORTS.iter().find(|s| s.id == id);
    let sort = sort.ok_or_else(|| format!("\"{id}\" is not a known part."))?;
    let mut values = Values::new(sort);
    let (mut typed, mut family) = (None, None);
    for (field, value) in values.fields_mut() {
        let saved = v.get("params").and_then(|p| p.get(field.key));
        let number = saved.and_then(|saved| match field.what {
            What::Length(..) | What::Count(..) | What::Angle(..) => saved.as_f64(),
            What::Choice(names) => {
                let choice = names.iter().position(|n| Some(*n) == saved.as_str());
                choice.map(|i| i as f64)
            }
            What::Text(_) => {
                typed = saved.as_str();
                None
            }
            What::Family => {
                family = saved.as_str();
                None
            }
        });
        *value = number.unwrap_or(*value);
    }
    if let Some(text) = typed {
        values.set_text(text);
    }
    values.set_family(family.unwrap_or_default());
    let mirrored = v.get("mirrored").and_then(Value::as_bool);
    Part::of(values, mirrored.unwrap_or(false))
}

fn relief_from(v: &Value, read: &Read) -> Result<Relief, String> {
    let id = text(v, "picture")?;
    let found = read.pictures.iter().find(|(name, _)| *name == id);
    let (_, picture) = found.ok_or_else(|| format!("The picture {id} is missing."))?;
    let new = relief::Settings::default();
    let params = &v["params"];
    let number = |key: &str, new: f64| params[key].as_f64().unwrap_or(new);
    let dither = |d: &Dither| params["dither"] == d.key();
    let threshold = params["threshold"].as_u64();
    let settings = relief::Settings {
        x: number("width", new.x),
        low: number("low", new.low),
        high: number("high", new.high),
        ppi: number("resolution", new.ppi),
        invert: params["invert"] == true,
        dither: Dither::ALL.into_iter().find(dither).unwrap_or(new.dither),
        threshold: threshold.map_or(new.threshold, |t| t.min(255) as u8),
    };
    let relief = Relief::of(picture.clone(), settings);
    Ok(match v["mirrored"] == true {
        true => relief.mirrored(),
        false => relief,
    })
}

fn body_from(v: &Value, read: &Read) -> Result<Body, String> {
    let id = text(v, "id")?.parse()?;
    let kind = match text(v, "kind")? {
        "primitive" => BodyKind::Primitive(shape_from(v)?),
        "mesh" => {
            let id = text(v, "mesh")?;
            let found = read.meshes.iter().find(|(name, _)| *name == id);
            let (_, surface) = found.ok_or_else(|| format!("The mesh {id} is missing."))?;
            BodyKind::Mesh(surface.clone())
        }
        "part" => BodyKind::Part(part_from(v)?),
        "relief" => BodyKind::Relief(relief_from(v, read)?),
        "sketch" => BodyKind::Sketch(sketch_file::solid_from(&v["solid"])?),
        "group" => {
            let op = match text(v, "op")? {
                "join" => GroupOp::Join,
                "intersect" => GroupOp::Intersect,
                "array" => GroupOp::Array(pattern_from(&v["pattern"])?),
                "hull" => GroupOp::Hull,
                "adapter" => GroupOp::Adapter,
                "simplify" => GroupOp::Simplify(number(v, "by").max(0.0)),
                "offset" => GroupOp::Offset(number(v, "by")),
                "stretch" => {
                    let stretch = Stretch {
                        through: vec3_from(v, "through", 0.0),
                        along: vec3_from(v, "along", 0.0),
                        by: number(v, "by"),
                    };
                    GroupOp::Stretch(stretch.clamped())
                }
                other => return Err(format!("\"{other}\" is not a known kind of group.")),
            };
            let members = list(v, "members")
                .map(|m| body_from(m, read))
                .collect::<Result<_, String>>()?;
            BodyKind::Group(Group::of(op, members, vec3_from(v, "scale", 1.0))?)
        }
        other => return Err(format!("\"{other}\" is not a known kind of object.")),
    };
    let flag = |key: &str, default| v.get(key).and_then(Value::as_bool).unwrap_or(default);
    let colour = v.get("colour").and_then(Value::as_str);
    let mut body = Body {
        id,
        name: v
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .into(),
        plate: text(v, "plate")?.parse()?,
        kind,
        features: list(v, "features")
            .map(feature_from)
            .collect::<Result<_, String>>()?,
        position: vec3_from(v, "position", 0.0),
        rotation: vec3_from(v, "rotation", 0.0),
        pivot: vec3_from(v, "pivot", 0.0),
        colour: colour
            .and_then(colour_from)
            .unwrap_or(super::body::NEW_BODY_COLOUR),
        paint: list(v, "paint")
            .filter_map(|p| {
                Some(Paint {
                    at: vec3_from(p, "at", 0.0),
                    normal: vec3_from(p, "normal", 0.0),
                    flat: p.get("flat").and_then(Value::as_bool).unwrap_or(false),
                    colour: colour_from(p.get("colour")?.as_str()?)?,
                })
            })
            .collect(),
        hole: flag("hole", false),
        visible: flag("visible", true),
        locked: flag("locked", false),
        print: v.get("print").map(Overrides::from_json).unwrap_or_default(),
        bundle: match v.get("bundle") {
            Some(_) => Some(text(v, "bundle")?.parse()?),
            None => None,
        },
        origins: list(v, "origins")
            .map(|o| {
                Ok(Origin {
                    body: text(o, "body")?.parse()?,
                    by: vec3_from(o, "by", 0.0),
                })
            })
            .collect::<Result<_, String>>()?,
    };
    body.clamp();
    Ok(body)
}

fn shape_from(v: &Value) -> Result<Primitive, String> {
    let name = text(v, "shape")?;
    let mut shape = Primitive::DEFAULTS
        .into_iter()
        .find(|s| s.label().to_lowercase() == name)
        .ok_or_else(|| format!("\"{name}\" is not a known shape."))?;
    let param = |key: &str| v.get("params").and_then(|p| p.get(key));
    let set = |to: &mut f32, key: &str| {
        if let Some(n) = param(key).and_then(Value::as_f64) {
            *to = n as f32;
        }
    };
    match &mut shape {
        Primitive::Box { x, y, z } | Primitive::Wedge { x, y, z } => {
            set(x, "x");
            set(y, "y");
            set(z, "z");
        }
        Primitive::Cylinder {
            radius,
            height,
            sides,
        }
        | Primitive::Prism {
            radius,
            sides,
            height,
        }
        | Primitive::Pyramid {
            radius,
            sides,
            height,
        } => {
            set(radius, "radius");
            set(height, "height");
            if let Some(n) = param("sides").and_then(Value::as_u64) {
                *sides = u32::try_from(n).unwrap_or(u32::MAX);
            }
        }
        Primitive::Cone {
            bottom,
            top,
            height,
        } => {
            set(bottom, "bottom");
            set(top, "top");
            set(height, "height");
        }
        Primitive::Sphere { radius } => set(radius, "radius"),
        Primitive::Tube {
            outer,
            inner,
            height,
        } => {
            set(outer, "outer");
            set(inner, "inner");
            set(height, "height");
        }
        Primitive::Torus { outer, tube } => {
            set(outer, "outer");
            set(tube, "tube");
        }
    }
    Ok(shape)
}

#[cfg(test)]
mod tests {
    use super::super::group::combine;
    use super::super::primitive::MIN_SIZE_MM;
    use super::super::scene::Scene;
    use super::super::{BodyId, DesignDoc};
    use super::*;

    /// One of each shape, a drilled and stretched group in a group, and a mesh used by
    /// two bodies.
    fn sample() -> Design {
        let mut d = Design {
            name: "Bracket".into(),
            ..Design::default()
        };
        for (i, shape) in Primitive::DEFAULTS.into_iter().enumerate() {
            let id = d.add_primitive(shape);
            let body = d.body_mut(id).expect("just added");
            body.position.x = 40.0 * i as f32;
            body.rotation.z = 12.5;
        }
        d.bodies[0].colour = [1, 2, 250];
        (d.bodies[2].visible, d.bodies[3].locked) = (false, true);
        let group = |d: &mut Design, ids: &[BodyId]| {
            let bodies: Vec<Body> = ids.iter().filter_map(|id| d.body(*id)).cloned().collect();
            let made = combine(GroupOp::Join, &bodies).expect("a shape");
            d.group(ids, made).expect("a group")
        };
        let block = d.add_primitive(Primitive::DEFAULTS[0]);
        let drill = d.add_primitive(Primitive::DEFAULTS[4]);
        d.body_mut(drill).expect("the drill").hole = true;
        let inner = group(&mut d, &[block, drill]);
        let kind = &mut d.body_mut(inner).expect("the group").kind;
        *kind = kind.with_size(Vec3::new(30.0, 20.0, 10.0));
        let ball = d.add_primitive(Primitive::DEFAULTS[3]);
        let outer = group(&mut d, &[inner, ball]);
        let baked = d.duplicate(&[outer])[0];
        d.bake(baked);
        d.duplicate(&[baked]);
        d.add_mark(MarkKind::Point(Vec3::new(1.5, -2.0, 30.0)));
        d.add_mark(MarkKind::Line {
            edge: [Vec3::new(0.0, 1.0, 2.0), Vec3::new(9.0, 1.0, 2.0)],
            across: Vec3::new(0.0, 1.0, 0.0),
            offset: 7.5,
        });
        let slope = Vec3::new(0.3, -0.5, 0.8);
        d.workplane = Some(Workplane {
            offset: 2.5,
            ..Workplane::facing(Vec3::new(3.0, 4.0, 5.0), slope)
        });
        d
    }

    fn volumes(design: Design) -> Vec<f64> {
        let mut doc = DesignDoc::default();
        doc.edit(|d| *d = design).expect("valid");
        let mut scene = Scene::default();
        scene.settle(&doc);
        let bodies = doc.design().bodies.iter();
        bodies
            .map(|b| scene.body(b.id).expect("a finished shape").volume)
            .collect()
    }

    #[test]
    fn test_a_design_comes_back_as_it_was() {
        let design = sample();
        let text = to_json(&design).to_string();
        let v: Value = serde_json::from_str(&text).expect("valid JSON");
        assert_eq!(v["meshes"].as_array().map(Vec::len), Some(1));
        let mut back = from_json(&v).expect("a design");
        assert_eq!(to_json(&back), to_json(&design));
        assert_eq!(back.next_id, design.next_id);
        for (now, was) in volumes(back.clone()).iter().zip(volumes(design)) {
            assert!((now - was).abs() < 1e-3 * was, "{now} instead of {was}");
        }
        back.add_primitive(Primitive::DEFAULTS[0]);
        assert_eq!(back.validate(), Ok(()));
    }

    #[test]
    fn test_print_settings_come_back_and_none_are_not_written() {
        use crate::settings_registry::Value as Setting;
        let mut design = sample();
        assert!(!to_json(&design).to_string().contains("\"print\""));
        design.bodies[0].print.set("walls", Setting::Count(5));
        let v = to_json(&design);
        assert_eq!(v["bodies"][0]["print"], json!({"walls": 5}));
        let back = from_json(&v).expect("a design");
        assert_eq!(back.bodies[0].print, design.bodies[0].print);
        assert!(back.bodies[1].print.is_empty());
    }

    #[test]
    fn test_arrays_and_pivots_come_back() {
        let step = Vec3::new(25.0, 0.0, 1.0);
        let patterns = [
            Pattern::Line { count: 4, step },
            Pattern::Grid {
                counts: [2, 3],
                steps: [30.0, 40.0],
            },
            Pattern::Circle {
                count: 5,
                radius: 50.0,
                angle: 180.0,
            },
        ];
        let mut design = Design::default();
        for pattern in patterns {
            let id = design.add_primitive(Primitive::DEFAULTS[0]);
            let id = design.repeat(id, pattern).expect("an array");
            let body = design.body_mut(id).expect("the array");
            body.pivot = Vec3::new(1.0, 0.0, -1.0);
        }
        let back = from_json(&to_json(&design)).expect("a design");
        assert_eq!(to_json(&back), to_json(&design));
        let read: Vec<_> = back.bodies.iter().filter_map(Body::pattern).collect();
        assert_eq!(read, patterns);
        assert_eq!(back.bodies[1].pivot, Vec3::new(1.0, 0.0, -1.0));
        let far = |d: &Design| d.bodies[2].bounds().max;
        assert!((far(&back) - far(&design)).length() < 1e-3);
    }

    #[test]
    fn test_features_come_back() {
        let mut design = Design::default();
        design.add_primitive(Primitive::DEFAULTS[0]);
        let (edges, open) = (vec![Vec3::new(1.0, -1.0, 0.0)], vec![]);
        design.bodies[0].features = vec![
            Feature::Fillet {
                radius: 2.5,
                edges: edges.clone(),
            },
            Feature::Chamfer {
                distance: 1.0,
                edges,
            },
            Feature::Shell { wall: 0.8, open },
        ];
        assert_eq!(from_json(&to_json(&design)), Ok(design.clone()));
        let mut v = to_json(&design);
        v["bodies"][0]["features"][0]["kind"] = json!("wobble");
        assert!(from_json(&v).is_err_and(|e| e.contains("wobble")));
    }

    #[test]
    fn test_bundles_come_back() {
        let mut design = Design::default();
        let ids = [0, 1, 2].map(|i| design.add_primitive(Primitive::DEFAULTS[i]));
        let bundle = design.bundle(&ids[1..]).expect("a bundle");
        design.bundles[0].name = "Pair".into();
        let mut back = from_json(&to_json(&design)).expect("a design");
        assert_eq!(back, design);
        assert_eq!(back.bundled(bundle), ids[1..]);
        assert_ne!(back.bundle(&ids), Some(bundle), "a new id");
        // A bundle that is not there is refused.
        let mut v = to_json(&design);
        v["bundles"] = json!([]);
        assert!(from_json(&v).is_err());
    }

    #[test]
    fn test_missing_values_keep_defaults_and_numbers_are_clamped() {
        let v = json!({
            "active_plate": "p1",
            "plates": [{ "id": "p1", "name": "Plate 1" }],
            "bodies": [{
                "id": "b2", "plate": "p1", "kind": "primitive", "shape": "cylinder",
                "params": { "radius": -4, "sides": 99999 }, "position": [1e30, 2],
            }],
        });
        let d = from_json(&v).expect("a design");
        let body = &d.bodies[0];
        assert_eq!(body.kind.size().x, 2.0 * MIN_SIZE_MM);
        assert_eq!(body.kind.size().z, 20.0);
        assert_eq!(body.position.y, 2.0);
        assert!(body.position.x < 1e6 && body.visible && !body.hole);
    }

    #[test]
    fn test_damaged_designs_are_refused() {
        let good = to_json(&sample());
        let damage: [(&str, Value); 8] = [
            ("/version", json!(2)),
            ("/active_plate", json!("p99")),
            ("/bodies/0/shape", json!("teapot")),
            ("/bodies/0/kind", json!("sketch")),
            ("/bodies/0/id", json!("b3")),
            ("/bodies/0/plate", json!(7)),
            ("/meshes/0/id", json!("m7")),
            ("/meshes/0/mesh", json!("====")),
        ];
        assert!(from_json(&good).is_ok());
        for (at, value) in damage {
            let mut v = good.clone();
            *v.pointer_mut(at).expect("there") = value;
            assert!(from_json(&v).is_err(), "{at}");
        }
        assert!(from_json(&json!([])).is_err());
    }

    #[test]
    fn test_a_relief_comes_back_from_the_file() {
        use super::super::relief::{tests::picture, Dither, Relief, Settings};
        let slope = std::sync::Arc::new(picture(60, 40, |x, y| (x * 4 + y) as u8));
        let settings = Settings {
            x: 55.5,
            low: 0.6,
            high: 4.2,
            ppi: 40.0,
            invert: true,
            dither: Dither::Atkinson,
            threshold: 99,
        };
        let mut d = Design::default();
        let first = d.add_relief("Slope".into(), Relief::of(slope, settings).mirrored());
        d.duplicate(&[first]);
        let saved = to_json(&d);
        assert_eq!(saved["pictures"].as_array().map(Vec::len), Some(1));
        let back = from_json(&saved).expect("a design");
        assert_eq!(back.bodies, d.bodies);
        assert_eq!(to_json(&back), saved);
        // Without its picture, or with a damaged one, the design is refused.
        let mut without = saved.clone();
        without["pictures"] = json!([]);
        assert!(from_json(&without).is_err_and(|e| e.contains("picture")));
        let mut damaged = saved;
        damaged["pictures"][0]["png"] = json!("iVBORw0KGgo=");
        assert!(from_json(&damaged).is_err_and(|e| e.contains("picture")));
        // Older files have none.
        assert!(to_json(&Design::default()).get("pictures").is_none());
    }
}

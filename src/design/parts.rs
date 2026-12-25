//! Ready-made parts: threads, screws, holes for bought parts and the like. Each sort of
//! part is one table entry: its measurements, sizes to pick from, and how it is built.

mod boxes;
mod brackets;
mod decor;
mod fasteners;
mod gears;
mod gridfinity;
mod hinges;
mod plates;
mod pockets;
mod profiles;
mod pulleys;
mod shaping;
mod thread;
mod writing;

use super::body::{Body, BodyKind};
use super::check_triangles;
use super::group::{Surface, ALIKE};
use super::kernel::{is_watertight, Kernel, RustManifold};
use super::sketch::Vec2;
use super::{BodyId, Design};
use crate::geometry::{Bounds, Vec3};
use crate::model::Mesh;

/// What kind of number a measurement is, with the least and most it can be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    /// In mm.
    Length(f64, f64),
    Count(u32, u32),
    /// In degrees.
    Angle(f64, f64),
    /// The number of one of these names.
    Choice(&'static [&'static str]),
    /// Something typed, kept as the values' text: a sort can have one of these. This is
    /// what a new part has.
    Text(&'static str),
    /// The name of an installed font family, kept as the values' family; empty for none. A
    /// sort can have one of these.
    Family,
}

/// One measurement of a part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Field {
    /// What it is called in a project file.
    pub key: &'static str,
    pub label: &'static str,
    pub what: What,
    /// What a new part has.
    pub new: f64,
}

/// Shorthand for a field that is a length in mm.
const fn mm(key: &'static str, label: &'static str, least: f64, most: f64, new: f64) -> Field {
    Field {
        key,
        label,
        what: What::Length(least, most),
        new,
    }
}

/// Shorthand for a field that is a number of things.
const fn count(key: &'static str, label: &'static str, least: u32, most: u32, new: f64) -> Field {
    Field {
        key,
        label,
        what: What::Count(least, most),
        new,
    }
}

/// A size that can be bought.
#[derive(Clone, Copy, Debug)]
pub struct Preset {
    pub name: &'static str,
    /// The values of the sort's `preset_keys`.
    values: &'static [f64],
}

const fn preset(name: &'static str, values: &'static [f64]) -> Preset {
    Preset { name, values }
}

/// One sort of part.
#[derive(Debug)]
pub struct Sort {
    /// What it is called in a project file.
    pub id: &'static str,
    pub label: &'static str,
    /// The heading it stands under in the window.
    pub family: &'static str,
    /// Whether it is there to be cut out of other shapes.
    pub hole: bool,
    pub fields: &'static [Field],
    preset_keys: &'static [&'static str],
    pub presets: &'static [Preset],
    /// The field that changes with the height of the part.
    tall: Option<&'static str>,
    /// Builds it around the Z axis, standing at Z = 0.
    build: fn(&Values) -> Result<Mesh, String>,
}

impl PartialEq for Sort {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

/// Every sort of part, in the order of the window.
pub static SORTS: &[&Sort] = &[
    &profiles::RECTANGLE,
    &profiles::CIRCLE,
    &profiles::ELLIPSE,
    &profiles::LINE,
    &profiles::TRIANGLE,
    &profiles::POLYGON,
    &fasteners::STUD,
    &fasteners::TAPPED_HOLE,
    &fasteners::HEX_SCREW,
    &fasteners::SOCKET_SCREW,
    &fasteners::COUNTERSUNK_SCREW,
    &fasteners::NUT,
    &pockets::INSERT_HOLE,
    &pockets::MAGNET_HOLE,
    &boxes::BOX,
    &boxes::LID,
    &hinges::HINGE,
    &hinges::CHAIN,
    &gridfinity::BIN,
    &gridfinity::BASEPLATE,
    &gears::SPUR,
    &gears::WORM,
    &gears::WHEEL,
    &gears::SPROCKET,
    &pulleys::BELT,
    &pulleys::TIMING,
    &pulleys::V_GROOVE,
    &pulleys::ROPE,
    &plates::PATTERN_PLATE,
    &plates::HOLE_GRID,
    &plates::HOLE_RING,
    &plates::FAN_GRILLE,
    &plates::FAN_DUCT,
    &brackets::ANGLE,
    &brackets::CHANNEL,
    &writing::TEXT,
    &writing::NAME_TAG,
    &decor::SPRING,
    &decor::VASE,
    &decor::CUTTER,
];

/// The flat shapes, which can be dragged out on the plate.
pub fn flat_sorts() -> impl Iterator<Item = &'static Sort> {
    let flat = |s: &&Sort| s.family == profiles::FAMILY;
    SORTS.iter().copied().filter(flat)
}

/// The measurements of one part, in the order of its sort's fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Values {
    sort: &'static Sort,
    numbers: Vec<f64>,
    text: String,
    family: String,
}

impl Values {
    pub fn new(sort: &'static Sort) -> Self {
        let numbers = sort.fields.iter().map(|f| f.new).collect();
        let typed = |f: &Field| match f.what {
            What::Text(new) => Some(new),
            What::Length(..) | What::Count(..) | What::Angle(..) => None,
            What::Choice(_) | What::Family => None,
        };
        let text = sort.fields.iter().find_map(typed).unwrap_or_default();
        Self {
            sort,
            numbers,
            text: text.into(),
            family: String::new(),
        }
    }

    pub fn sort(&self) -> &'static Sort {
        self.sort
    }

    /// What was typed, for a sort that has text.
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn set_text(&mut self, text: &str) {
        self.text = text.into();
    }

    /// The installed font family that was picked, which another computer may not have.
    /// Empty for the program's own fonts.
    pub fn family(&self) -> &str {
        &self.family
    }

    /// What is wrong with the font of a text, if anything is.
    pub fn font_problem(&self) -> Option<String> {
        let has_font = self.sort.fields.iter().any(|f| f.what == What::Family);
        has_font.then(|| writing::font_problem(self))?
    }

    pub fn set_family(&mut self, family: &str) {
        self.family = family.into();
    }

    /// The fields with their numbers, to change.
    pub fn fields_mut(&mut self) -> impl Iterator<Item = (&'static Field, &mut f64)> {
        self.sort.fields.iter().zip(&mut self.numbers)
    }

    pub fn fields(&self) -> impl Iterator<Item = (&'static Field, f64)> + '_ {
        self.sort.fields.iter().zip(self.numbers.iter().copied())
    }

    /// The number of a field; 0 for one that the sort does not have.
    fn get(&self, key: &str) -> f64 {
        let found = self.fields().find(|(f, _)| f.key == key);
        debug_assert!(found.is_some(), "{} has no {key}", self.sort.id);
        found.map_or(0.0, |(_, v)| v)
    }

    pub fn set(&mut self, key: &str, value: f64) {
        let field = self.fields_mut().find(|(f, _)| f.key == key);
        if let Some((_, now)) = field {
            *now = value;
        }
    }

    /// The outline of a flat shape, around the middle of its numbers.
    pub fn outline(&self) -> Result<Vec<Vec<Vec2>>, String> {
        let mesh = (self.sort.build)(self)?;
        let middle = f64::from(mesh.bounds().center().z);
        Ok(RustManifold::from_mesh(&mesh)?.section(middle).outlines())
    }

    /// Takes over a size that can be bought.
    pub fn take(&mut self, preset: &Preset) {
        let keys = self.sort.preset_keys;
        for (key, value) in keys.iter().zip(preset.values) {
            self.set(key, *value);
        }
    }

    /// The size that can be bought with these measurements, if there is one.
    pub fn preset(&self) -> Option<&'static Preset> {
        let same = |key: &str, value: f64| (self.get(key) - value).abs() < 1e-6;
        self.sort.presets.iter().find(|p| {
            let mut pairs = self.sort.preset_keys.iter().zip(p.values);
            pairs.all(|(key, value)| same(key, *value))
        })
    }

    /// Brings the numbers into their allowed ranges.
    fn clamp(&mut self) {
        for (field, value) in self.fields_mut() {
            let v = if value.is_finite() { *value } else { field.new };
            *value = match field.what {
                What::Length(least, most) | What::Angle(least, most) => v.clamp(least, most),
                What::Count(least, most) => v.round().clamp(least.into(), most.into()),
                What::Text(_) | What::Family => 0.0,
                What::Choice(names) => v.round().clamp(0.0, names.len() as f64 - 1.0),
            };
        }
    }
}

/// A part, built.
#[derive(Clone, Debug)]
pub struct Part {
    values: Values,
    /// Whether it is the mirror image, left to right, of what its numbers say.
    mirrored: bool,
    result: Surface,
    /// The middle of the result, seen from where the part's axis meets its foot.
    middle: Vec3,
}

impl PartialEq for Part {
    /// The numbers say it all: built again, a part can have its triangles in another order.
    fn eq(&self, other: &Self) -> bool {
        self.values == other.values && self.mirrored == other.mirrored
    }
}

impl Part {
    /// Builds a part.
    pub fn of(mut values: Values, mirrored: bool) -> Result<Self, String> {
        values.clamp();
        let mesh = (values.sort.build)(&values)?;
        check_triangles(mesh.triangles().len()).map_err(|e| e.to_string())?;
        let (result, middle) = Surface::checked(mesh)?;
        if !is_watertight(result.mesh()) {
            return Err("The part does not stay closed with these measurements.".into());
        }
        let part = Self {
            values,
            mirrored: false,
            result,
            middle,
        };
        Ok(if mirrored { part.mirrored() } else { part })
    }

    /// A flat rectangle of this size, or the reason why it can't have it.
    pub fn rectangle(size: Vec3) -> Result<Self, String> {
        let mut values = Values::new(&profiles::RECTANGLE);
        for (key, mm) in [("x", size.x), ("y", size.y), ("height", size.z)] {
            values.set(key, mm.into());
        }
        let part = Self::of(values, false)?;
        // A side at its limit can be a rounding error past it.
        let off = part.size() - size;
        match [off.x, off.y, off.z].iter().all(|v| v.abs() < 1e-3) {
            true => Ok(part),
            false => Err("A flat rectangle can be 0.01 to 1000 mm on each side.".into()),
        }
    }

    pub fn values(&self) -> &Values {
        &self.values
    }

    pub fn is_mirrored(&self) -> bool {
        self.mirrored
    }

    pub fn size(&self) -> Vec3 {
        self.result.size()
    }

    pub fn mesh(&self) -> Mesh {
        self.result.mesh().clone()
    }

    /// The box around it once it is turned.
    pub(super) fn bounds(&self, rotation: Vec3) -> Bounds {
        self.result.bounds_when(ALIKE, rotation)
    }

    /// The same as high as this, when it has a length to change, and for a flat shape as
    /// wide and deep. Other measurements stay: a stretched thread would fit nothing.
    pub fn with_size(&self, size: Vec3) -> Self {
        let Some(key) = self.values.sort.tall else {
            return self.clone();
        };
        let mut values = self.values.clone();
        profiles::sized(&mut values, self.size(), size);
        let more = f64::from(size.z - self.size().z);
        values.set(key, values.get(key) + more);
        Self::of(values, self.mirrored).unwrap_or_else(|_| self.clone())
    }

    /// The mirror image, left to right.
    pub fn mirrored(&self) -> Self {
        Self {
            values: self.values.clone(),
            mirrored: !self.mirrored,
            result: self.result.mirrored(0),
            middle: Vec3::new(-self.middle.x, self.middle.y, self.middle.z),
        }
    }
}

impl Body {
    /// Builds the part anew with other measurements; its foot stays where it is. Gives the
    /// reason when it can't be.
    pub fn set_part(&mut self, values: Values) -> Result<(), String> {
        let BodyKind::Part(part) = &self.kind else {
            return Ok(());
        };
        let new = Part::of(values, part.mirrored)?;
        self.position = self.position + (new.middle - part.middle).turned(self.rotation);
        self.kind = BodyKind::Part(new);
        Ok(())
    }
}

impl Design {
    /// Adds a part with its foot at this place on the workplane, or on the plate when there
    /// is none, turned by so many degrees there.
    pub fn add_part_at(
        &mut self,
        values: Values,
        foot: Vec3,
        degrees: f32,
        hole: bool,
    ) -> Result<BodyId, String> {
        let part = Part::of(values, false)?;
        let rotation = Vec3::new(0.0, 0.0, degrees);
        let middle = foot + part.middle.turned(rotation);
        let label = part.values.sort.label;
        let id = self.add_body(label.into(), BodyKind::Part(part), middle);
        let plane = self.workplane;
        if let Some(body) = self.body_mut(id) {
            body.rotation = rotation;
            body.hole = hole;
            if let Some(plane) = plane {
                plane.place(body);
            }
        }
        Ok(id)
    }

    /// Adds a new part standing on the workplane, or at the middle of the active plate.
    pub fn add_part(&mut self, sort: &'static Sort) -> Result<BodyId, String> {
        let part = Part::of(Values::new(sort), false)?;
        let middle = part.middle;
        let id = self.add_body(sort.label.into(), BodyKind::Part(part), middle);
        let plane = self.workplane;
        if let Some(body) = self.body_mut(id) {
            body.hole = sort.hole;
            if let Some(plane) = plane {
                plane.place(body);
                if sort.hole {
                    // Its mouth is on the workplane, a hair above it so that nothing is
                    // left over there.
                    const OVER: f32 = 0.01;
                    let deep = body.kind.size().z - OVER;
                    body.position = body.position - plane.normal() * deep;
                }
            }
        }
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{file, DesignDoc};
    use super::*;

    /// The volume of a part with some of its measurements changed.
    pub fn volume(sort: &'static Sort, changes: &[(&str, f64)]) -> f64 {
        solid(sort, changes).volume()
    }

    pub fn solid(sort: &'static Sort, changes: &[(&str, f64)]) -> RustManifold {
        let mut values = Values::new(sort);
        changes.iter().for_each(|(key, v)| values.set(key, *v));
        let mesh = (sort.build)(&values).expect("a part");
        RustManifold::from_mesh(&mesh).expect("a closed solid")
    }

    #[test]
    fn test_every_part_is_closed_in_every_size_and_comes_back_from_the_file() {
        let mut design = Design::default();
        let ids: std::collections::HashSet<&str> = SORTS.iter().map(|s| s.id).collect();
        assert_eq!(ids.len(), SORTS.len());
        for sort in SORTS {
            let id = design.add_part(sort).expect("a part");
            let body = design.body_mut(id).expect("a body");
            assert!(body.bounds().min.z.abs() < 1e-3, "{}", sort.id);
            assert_eq!(body.hole, sort.hole);
            for preset in sort.presets {
                assert_eq!(preset.values.len(), sort.preset_keys.len(), "{}", sort.id);
                let mut values = Values::new(sort);
                values.take(preset);
                if sort.preset_keys.contains(&"pitch") && sort.id != fasteners::NUT.id {
                    // Short ones, to be done sooner.
                    values.set("length", 4.0 * values.get("pitch"));
                }
                assert_eq!(values.preset().map(|p| p.name), Some(preset.name));
                body.set_part(values).expect("a part");
                let mesh = body.kind.mesh();
                assert!(is_watertight(&mesh), "{} {}", sort.id, preset.name);
                assert!(RustManifold::from_mesh(&mesh).is_ok_and(|s| s.volume() > 0.0));
                assert!(body.bounds().min.z.abs() < 1e-3, "{}", sort.id);
            }
        }
        design.bodies[0].mirror(1, 0.0);
        let text = file::to_json(&design).to_string();
        let mut v = serde_json::from_str(&text).expect("valid JSON");
        let back = file::from_json(&v).expect("a design");
        assert_eq!(back.bodies, design.bodies);
        for (now, was) in back.bodies.iter().zip(&design.bodies) {
            assert!((now.kind.size() - was.kind.size()).length() < 1e-3);
        }
        assert!(DesignDoc::new(design).is_ok());
        v["bodies"][0]["part"] = "cog".into();
        assert!(file::from_json(&v).is_err_and(|e| e.contains("cog")));
    }

    #[test]
    fn test_the_family_name_survives_saving_and_older_texts_open_unchanged() {
        let mut design = Design::default();
        let id = design.add_part(&writing::TEXT).expect("a text");
        let plain = file::to_json(&design);
        let mut older = plain.clone();
        let params = older["bodies"][0]["params"].as_object_mut();
        let params = params.expect("the measurements");
        for key in ["family", "bold", "italic"] {
            assert!(params.remove(key).is_some(), "{key}");
        }
        let back = file::from_json(&older).expect("a design");
        assert_eq!(back.bodies, design.bodies);
        assert_eq!(back.bodies[0].kind.size(), design.bodies[0].kind.size());

        let body = design.body_mut(id).expect("a body");
        let BodyKind::Part(part) = &body.kind else {
            panic!("a part");
        };
        let mut values = part.values().clone();
        values.set_family("No Such Font");
        // With a letter that only the missing font has.
        values.set_text("two\nlines \u{e01}");
        body.set_part(values).expect("a text");
        let back = file::from_json(&file::to_json(&design)).expect("a design");
        assert_eq!(back.bodies, design.bodies);
        let BodyKind::Part(part) = &back.bodies[0].kind else {
            panic!("a part");
        };
        assert_eq!(part.values().family(), "No Such Font");
        assert_eq!(part.values().text(), "two\nlines \u{e01}");
    }

    #[test]
    fn test_a_part_only_changes_its_length_when_it_is_sized() {
        let mut design = Design::default();
        let id = design.add_part(&fasteners::STUD).expect("a part");
        let body = design.body_mut(id).expect("a body");
        let was = body.kind.size();
        body.resize(Vec3::new(50.0, 50.0, was.z + 7.0));
        let now = body.kind.size();
        assert!((now.x - was.x).abs() < 0.05 && (now.z - was.z - 7.0).abs() < 1e-3);
        assert!(body.bounds().min.z.abs() < 1e-3);
    }
}

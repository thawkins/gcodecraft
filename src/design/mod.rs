//! The Design tab's document: plates and bodies, with the rules that keep them
//! consistent. Only `view`, `tools` and `shape_icon` know about windows and drawing.
//!
//! A `DesignDoc` can only be changed through `DesignDoc::edit`, which tidies the numbers,
//! checks the result and refuses the whole edit when it breaks a rule.

pub mod adapter;
pub mod array;
pub mod body;
pub mod bundle;
pub mod check;
pub mod clipboard;
pub mod cut;
pub mod draw;
pub mod drawing;
mod dxf;
pub mod exact;
pub mod feature;
pub mod file;
pub mod fixture;
pub mod flat;
pub mod fonts;
pub mod group;
pub mod handoff;
pub mod hatch;
pub mod io;
pub mod kernel;
pub mod library;
pub mod lineart;
pub mod marks;
pub mod measure;
pub mod mold;
pub mod notes;
pub mod outline;
pub mod paint;
pub mod parts;
pub mod picture_file;
pub mod pieces;
pub mod place;
pub mod plates;
pub mod primitive;
pub mod relief;
pub mod rib;
pub mod scene;
pub mod section;
pub mod settings;
pub mod shape_icon;
pub mod sheet;
pub mod shortcut;
pub mod sketch;
mod sketch_file;
pub mod snap;
pub mod solid;
pub mod solver;
pub mod steps;
mod svg;
pub mod tools;
pub mod underlay;
pub mod units;
pub mod view;
pub mod workplane;

use crate::geometry::Vec3;
use body::{Body, BodyKind};
use bundle::Bundle;
use marks::{Mark, MarkKind};
use notes::Note;
use sketch::Sketch;
use std::collections::HashSet;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use workplane::{BasePlane, Workplane};

/// The most bodies a design may hold, counting those in groups.
pub const MAX_BODIES: usize = 2000;
/// The most groups a body may sit inside, one within another.
pub const MAX_GROUP_DEPTH: usize = 32;
/// The most triangles one finished body may have.
pub const MAX_TRIANGLES: usize = 2_000_000;

/// Defines an id type, shown as a letter and a number ("b12").
macro_rules! id_type {
    ($name:ident, $letter:literal, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $name(u32);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($letter, "{}"), self.0)
            }
        }

        impl std::str::FromStr for $name {
            type Err = String;

            fn from_str(id: &str) -> Result<Self, String> {
                let number = id.strip_prefix($letter).and_then(|n| n.parse().ok());
                // Leaves room for new ids.
                number
                    .filter(|n| *n < u32::MAX / 2)
                    .map(Self)
                    .ok_or_else(|| format!("\"{id}\" is not a valid id."))
            }
        }
    };
}

id_type!(PlateId, "p", "Names one design plate.");
id_type!(BodyId, "b", "Names one body.");
id_type!(BundleId, "u", "Names one bundle.");
id_type!(SketchId, "s", "Names one sketch.");
id_type!(NoteId, "n", "Names one note.");
id_type!(MarkId, "g", "Names one reference point or guide line.");

/// A design plate: bodies belong to the plate they stand on.
#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    pub id: PlateId,
    pub name: String,
}

/// Why a design was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesignError {
    /// Two items share this id.
    DuplicateId(String),
    /// `item` names `missing`, which is not in the design.
    Missing { item: String, missing: String },
    /// More than `MAX_BODIES` bodies.
    TooManyBodies(usize),
    /// This group is more than `MAX_GROUP_DEPTH` groups deep.
    GroupsTooDeep(BodyId),
    /// A shape came out with this many triangles, more than `MAX_TRIANGLES`.
    TooManyTriangles(usize),
    /// An earlier state is being looked at, which is not to be changed.
    LookingBack,
    /// The project has a design that could not be read, which a new one would replace.
    Unread,
}

impl fmt::Display for DesignError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateId(id) => write!(f, "Two items in the design share the id {id}."),
            Self::Missing { item, missing } => {
                write!(f, "{item} refers to {missing}, which is not in the design.")
            }
            Self::TooManyBodies(n) => write!(
                f,
                "The design would have {n} bodies; the most allowed is {MAX_BODIES}."
            ),
            Self::GroupsTooDeep(id) => write!(
                f,
                "Group {id} is nested too deeply; the most allowed is {MAX_GROUP_DEPTH} groups."
            ),
            Self::LookingBack => {
                write!(f, "This is an earlier state. Go on from here to change it.")
            }
            Self::Unread => write!(f, "Start a new design first: this one could not be read."),
            Self::TooManyTriangles(count) => write!(
                f,
                "The shape has {count} triangles; the most allowed is {MAX_TRIANGLES}."
            ),
        }
    }
}

impl std::error::Error for DesignError {}

/// Checks a finished body's triangle count against `MAX_TRIANGLES`.
pub fn check_triangles(count: usize) -> Result<(), DesignError> {
    if count > MAX_TRIANGLES {
        return Err(DesignError::TooManyTriangles(count));
    }
    Ok(())
}

/// What a design holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Design {
    pub name: String,
    pub active_plate: PlateId,
    pub plates: Vec<Plate>,
    /// Those in a group are held by the group.
    pub bodies: Vec<Body>,
    /// Bodies that belong together without being joined. Each keeps its bodies in a row.
    pub bundles: Vec<Bundle>,
    /// Where new shapes go; on the plate when there is none.
    pub workplane: Option<Workplane>,
    /// Reference points and guide lines.
    pub marks: Vec<Mark>,
    pub notes: Vec<Note>,
    pub sketches: Vec<Sketch>,
    /// The filaments chosen for colours; other colours are numbered as they come up.
    filaments: Vec<(paint::Colour, u8)>,
    /// The number for the next id. It only goes up, so a deleted item's id never comes
    /// back as something else.
    next_id: u32,
}

impl Default for Design {
    /// An empty design with one plate.
    fn default() -> Self {
        let first = PlateId(1);
        Self {
            name: "Design".into(),
            active_plate: first,
            plates: vec![Plate {
                id: first,
                name: "Plate 1".into(),
            }],
            bodies: Vec::new(),
            bundles: Vec::new(),
            workplane: None,
            marks: Vec::new(),
            notes: Vec::new(),
            sketches: Vec::new(),
            filaments: Vec::new(),
            next_id: 2,
        }
    }
}

impl Design {
    fn take_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Adds a body of this shape at the middle of the workplane, or else of the active
    /// plate, standing on it, and returns its id.
    pub fn add_primitive(&mut self, shape: primitive::Primitive) -> BodyId {
        let id = BodyId(self.take_id());
        let mut body = Body::new(id, self.active_plate, shape);
        if let Some(plane) = &self.workplane {
            plane.place(&mut body);
        }
        self.bodies.push(body);
        id
    }

    /// Adds a solid body with its middle at `position` on the active plate, and returns its
    /// id.
    fn add_body(&mut self, name: String, kind: BodyKind, position: Vec3) -> BodyId {
        let id = BodyId(self.take_id());
        let shape = primitive::Primitive::DEFAULTS[0];
        self.bodies.push(Body {
            name,
            kind,
            position,
            ..Body::new(id, self.active_plate, shape)
        });
        id
    }

    /// The workplane, or the plate when there is none.
    pub fn sheet(&self) -> Workplane {
        self.workplane.unwrap_or(BasePlane::Plate.into())
    }

    /// An empty sketch on the workplane, or on the plate when there is none. It is not in the
    /// design until it is put there.
    pub fn blank_sketch(&self) -> Sketch {
        let mut sketch = Sketch::new(SketchId(self.next_id), self.active_plate, self.sheet());
        sketch.name = format!("Sketch {}", self.sketches.len() + 1);
        sketch
    }

    /// Puts a sketch in the design, in place of how it was before.
    pub fn put_sketch(&mut self, sketch: Sketch) {
        match self.sketches.iter_mut().find(|s| s.id == sketch.id) {
            Some(was) => *was = sketch,
            None => {
                self.next_id = self.next_id.max(sketch.id.0.saturating_add(1));
                self.sketches.push(sketch);
            }
        }
    }

    /// Adds a reference point or guide line on the active plate.
    pub fn add_mark(&mut self, kind: MarkKind) {
        let id = MarkId(self.take_id());
        self.marks.push(Mark {
            id,
            plate: self.active_plate,
            kind,
        });
    }

    /// Whether there is nothing in it to save.
    pub fn is_empty(&self) -> bool {
        self.plates.len() == 1
            && self.bodies.is_empty()
            && self.marks.is_empty()
            && self.notes.is_empty()
            && self.sketches.is_empty()
            && self.workplane.is_none()
    }

    /// The body with this id, unless it is in a group.
    pub fn body(&self, id: BodyId) -> Option<&Body> {
        self.bodies.iter().find(|b| b.id == id)
    }

    /// The body with this id, to change, unless it is in a group.
    pub fn body_mut(&mut self, id: BodyId) -> Option<&mut Body> {
        self.bodies.iter_mut().find(|b| b.id == id)
    }

    /// Checks that ids are unique, that everything named exists, and that the size limits
    /// are kept. Gives the first problem found.
    pub fn validate(&self) -> Result<(), DesignError> {
        let mut bodies = Vec::new();
        for body in &self.bodies {
            body.each(1, &mut |b, depth| bodies.push((b, depth)));
        }
        if bodies.len() > MAX_BODIES {
            return Err(DesignError::TooManyBodies(bodies.len()));
        }
        let plates = unique(self.plates.iter().map(|p| p.id))?;
        unique(bodies.iter().map(|(b, _)| b.id))?;
        let bundles = unique(self.bundles.iter().map(|b| b.id))?;
        unique(self.marks.iter().map(|m| m.id))?;
        unique(self.notes.iter().map(|n| n.id))?;
        unique(self.sketches.iter().map(|s| s.id))?;
        require(&plates, self.active_plate, || "The design".into())?;
        for mark in &self.marks {
            require(&plates, mark.plate, || format!("Guide {}", mark.id))?;
        }
        let own: HashSet<BodyId> = self.bodies.iter().map(|b| b.id).collect();
        for note in &self.notes {
            let item = || format!("Note {}", note.id);
            match note.anchor {
                notes::Anchor::Place { plate, .. } => require(&plates, plate, item)?,
                notes::Anchor::Body { id, .. } => require(&own, id, item)?,
            }
        }
        for sketch in &self.sketches {
            require(&plates, sketch.plate, || format!("Sketch {}", sketch.id))?;
        }
        for (b, depth) in bodies {
            require(&plates, b.plate, || format!("Body {}", b.id))?;
            if let Some(bundle) = b.bundle {
                require(&bundles, bundle, || format!("Body {}", b.id))?;
            }
            if depth > MAX_GROUP_DEPTH && matches!(b.kind, BodyKind::Group(_)) {
                return Err(DesignError::GroupsTooDeep(b.id));
            }
        }
        Ok(())
    }
}

/// The set of these ids, or an error naming the first one that comes twice.
fn unique<T: Copy + Eq + std::hash::Hash + fmt::Display>(
    ids: impl Iterator<Item = T>,
) -> Result<HashSet<T>, DesignError> {
    let mut seen = HashSet::new();
    for id in ids {
        if !seen.insert(id) {
            return Err(DesignError::DuplicateId(id.to_string()));
        }
    }
    Ok(seen)
}

/// Checks that `id`, named by `item`, is one of `known`.
fn require<T: Eq + std::hash::Hash + fmt::Display>(
    known: &HashSet<T>,
    id: T,
    item: impl Fn() -> String,
) -> Result<(), DesignError> {
    if known.contains(&id) {
        return Ok(());
    }
    Err(DesignError::Missing {
        item: item(),
        missing: id.to_string(),
    })
}

/// A design that always follows the rules, with a number telling its versions apart.
#[derive(Clone, Debug)]
pub struct DesignDoc {
    design: Design,
    revision: u64,
}

impl Default for DesignDoc {
    /// An empty design with one plate.
    fn default() -> Self {
        Self {
            design: Design::default(),
            revision: next_revision(),
        }
    }
}

/// A number no document has had before while the program runs. Going back to an earlier
/// copy (undo) brings back its number, and a new edit after that never repeats one.
fn next_revision() -> u64 {
    static LAST: AtomicU64 = AtomicU64::new(0);
    LAST.fetch_add(1, Ordering::Relaxed) + 1
}

impl DesignDoc {
    /// A document holding this design, or why it breaks a rule.
    pub fn new(design: Design) -> Result<Self, DesignError> {
        design.validate()?;
        Ok(Self {
            design,
            revision: next_revision(),
        })
    }

    /// What the document holds.
    pub fn design(&self) -> &Design {
        &self.design
    }

    /// Changes with every edit; two documents with the same number hold the same design.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Makes a change and returns what `change` returned. Sizes, positions and turns are
    /// brought into their allowed ranges. When the result breaks a rule, the document
    /// stays as it was and the reason is returned.
    pub fn edit<T>(&mut self, change: impl FnOnce(&mut Design) -> T) -> Result<T, DesignError> {
        let mut design = self.design.clone();
        let answer = change(&mut design);
        design.bodies.iter_mut().for_each(Body::clamp);
        design.tidy_bundles();
        design.tidy_notes(&self.design);
        design.workplane.iter_mut().for_each(Workplane::clamp);
        design.marks.iter_mut().for_each(|m| m.kind.clamp());
        design.sketches.iter_mut().for_each(Sketch::clamp);
        design.validate()?;
        self.design = design;
        self.revision = next_revision();
        Ok(answer)
    }
}

/// The selected bodies, in the order they were picked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection(Vec<BodyId>);

impl Selection {
    /// The selected ids.
    pub fn ids(&self) -> &[BodyId] {
        &self.0
    }

    /// Whether this body is selected.
    pub fn contains(&self, id: BodyId) -> bool {
        self.0.contains(&id)
    }

    /// Selects just this body, or nothing.
    pub fn set(&mut self, id: Option<BodyId>) {
        self.0 = id.into_iter().collect();
    }

    /// Adds the body, or takes it out when it is already selected.
    pub fn toggle(&mut self, id: BodyId) {
        if self.contains(id) {
            self.0.retain(|x| *x != id);
        } else {
            self.0.push(id);
        }
    }

    /// Drops bodies that are no longer in the design, or not on the active plate.
    pub fn keep_existing(&mut self, design: &Design) {
        let here = |b: &Body| b.plate == design.active_plate;
        self.0.retain(|id| design.body(*id).is_some_and(here));
    }
}

#[cfg(test)]
mod tests {
    use super::primitive::Primitive;
    use super::*;

    fn cube() -> Primitive {
        Primitive::Box {
            x: 20.0,
            y: 20.0,
            z: 10.0,
        }
    }

    fn one_body() -> (DesignDoc, BodyId) {
        let mut doc = DesignDoc::default();
        let body = doc.edit(|d| d.add_primitive(cube())).expect("valid");
        (doc, body)
    }

    /// Puts these bodies in a group.
    fn grouped(d: &mut Design, ids: &[BodyId]) -> BodyId {
        let bodies: Vec<Body> = ids.iter().filter_map(|id| d.body(*id)).cloned().collect();
        let made = group::combine(group::GroupOp::Join, &bodies).expect("a shape");
        d.group(ids, made).expect("a group")
    }

    #[test]
    fn test_valid_documents_are_accepted() {
        assert_eq!(Design::default().validate(), Ok(()));
        let (mut doc, body) = one_body();
        let outer = doc.edit(|d| grouped(d, &[body])).expect("valid");
        assert!(doc.design().body(outer).is_some() && doc.design().body(body).is_none());
    }

    #[test]
    fn test_duplicate_ids_are_rejected() {
        let (doc, body) = one_body();
        let mut d = doc.design().clone();
        let copy = d.bodies[0].clone();
        // Also when one of the two is in a group.
        grouped(&mut d, &[body]);
        d.bodies.push(copy);
        assert_eq!(
            d.validate(),
            Err(DesignError::DuplicateId(body.to_string()))
        );
        let mut d = doc.design().clone();
        d.plates.push(d.plates[0].clone());
        assert_eq!(d.validate(), Err(DesignError::DuplicateId("p1".into())));
    }

    #[test]
    fn test_a_copied_group_gets_new_ids_all_through() {
        let (mut doc, body) = one_body();
        let copy = doc.edit(|d| {
            let id = grouped(d, &[body]);
            d.duplicate(&[id])[0]
        });
        assert!(copy.is_ok());
        assert_eq!(doc.design().bodies.len(), 2);
    }

    #[test]
    fn test_references_to_missing_items_are_rejected() {
        let (doc, body) = one_body();
        let missing = |d: &Design| match d.validate() {
            Err(DesignError::Missing { item, missing }) => (item, missing),
            other => panic!("expected a missing item, got {other:?}"),
        };
        let mut d = doc.design().clone();
        d.bodies[0].plate = PlateId(99);
        grouped(&mut d, &[body]);
        d.bodies[0].plate = PlateId(1);
        assert_eq!(missing(&d), (format!("Body {body}"), "p99".into()));
        let mut d = doc.design().clone();
        d.active_plate = PlateId(99);
        assert_eq!(missing(&d), ("The design".into(), "p99".into()));
    }

    #[test]
    fn test_limits_give_errors_and_leave_the_document_alone() {
        let mut doc = DesignDoc::default();
        let fill = |n: usize| {
            move |d: &mut Design| {
                for _ in 0..n {
                    d.add_primitive(cube());
                }
            }
        };
        assert_eq!(doc.edit(fill(MAX_BODIES)), Ok(()));
        let before = doc.revision();
        assert_eq!(
            doc.edit(fill(1)),
            Err(DesignError::TooManyBodies(MAX_BODIES + 1))
        );
        assert_eq!(doc.design().bodies.len(), MAX_BODIES);
        assert_eq!(doc.revision(), before);

        let (doc, mut last) = one_body();
        let mut d = doc.design().clone();
        for _ in 0..MAX_GROUP_DEPTH {
            last = grouped(&mut d, &[last]);
        }
        assert_eq!(d.validate(), Ok(()));
        let innermost = BodyId(3);
        grouped(&mut d, &[last]);
        assert_eq!(d.validate(), Err(DesignError::GroupsTooDeep(innermost)));

        assert_eq!(check_triangles(MAX_TRIANGLES), Ok(()));
        let count = MAX_TRIANGLES + 1;
        assert_eq!(
            check_triangles(count),
            Err(DesignError::TooManyTriangles(count))
        );
    }

    #[test]
    fn test_edits_clamp_numbers_and_give_a_new_revision() {
        let (mut doc, body) = one_body();
        let before = doc.clone();
        doc.edit(|d| {
            let b = d.body_mut(body).expect("the body");
            b.position.x = f32::NAN;
            b.rotation.z = 450.0;
        })
        .expect("a valid edit");
        let b = doc.design().body(body).expect("the body");
        assert_eq!((b.position.x, b.rotation.z), (0.0, 90.0));
        assert_ne!(doc.revision(), before.revision());
        // Back to the earlier copy, then a different edit: its number is new as well.
        let mut undone = before.clone();
        assert_eq!(undone.revision(), before.revision());
        undone.edit(|_| ()).expect("a valid edit");
        assert_ne!(undone.revision(), doc.revision());
    }

    #[test]
    fn test_a_deleted_bodys_id_is_not_used_again() {
        let (mut doc, body) = one_body();
        let new = doc
            .edit(|d| {
                d.bodies.clear();
                d.add_primitive(cube())
            })
            .expect("a valid edit");
        assert_ne!(new, body);
    }

    #[test]
    fn test_selection() {
        let (mut doc, a) = one_body();
        let b = doc.edit(|d| d.add_primitive(cube())).expect("valid");
        let mut s = Selection::default();
        s.toggle(a);
        s.toggle(b);
        assert_eq!(s.ids(), [a, b]);
        s.toggle(a);
        assert!(!s.contains(a) && s.contains(b));
        s.set(Some(a));
        assert_eq!(s.ids(), [a]);
        doc.edit(|d| d.bodies.retain(|x| x.id != a)).expect("valid");
        s.keep_existing(doc.design());
        assert!(s.ids().is_empty());
    }
}

//! The Design tab's document: plates, bodies and groups, with the rules that keep them
//! consistent. Only `view`, `tools` and `shape_icon` know about windows and drawing.
//!
//! A `DesignDoc` can only be changed through `DesignDoc::edit`, which tidies the numbers,
//! checks the result and refuses the whole edit when it breaks a rule.
//!
#![cfg_attr(
    not(test),
    expect(dead_code, reason = "used by the shapes and groups of milestone M1")
)]

pub mod body;
pub mod fixture;
pub mod kernel;
pub mod outline;
pub mod primitive;
pub mod scene;
pub mod shape_icon;
pub mod tools;
pub mod view;

use body::Body;
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

/// The most bodies a design may hold.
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
    };
}

id_type!(PlateId, "p", "Names one design plate.");
id_type!(BodyId, "b", "Names one body.");
id_type!(GroupId, "g", "Names one group.");

/// A design plate: bodies belong to the plate they stand on.
#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    pub id: PlateId,
    pub name: String,
}

/// A set of bodies and other groups. Members name their group, so nothing can be in two.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub id: GroupId,
    pub name: String,
    /// The group this one is inside, if any.
    pub parent: Option<GroupId>,
}

/// Why a design was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DesignError {
    /// Two items share this id.
    DuplicateId(String),
    /// `item` names `missing`, which is not in the design.
    Missing { item: String, missing: String },
    /// This group is inside itself, directly or through other groups.
    GroupCycle(GroupId),
    /// More than `MAX_BODIES` bodies.
    TooManyBodies(usize),
    /// This group is more than `MAX_GROUP_DEPTH` groups deep.
    GroupsTooDeep(GroupId),
    /// A body came out with more than `MAX_TRIANGLES` triangles.
    TooManyTriangles { body: BodyId, count: usize },
}

impl fmt::Display for DesignError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateId(id) => write!(f, "Two items in the design share the id {id}."),
            Self::Missing { item, missing } => {
                write!(f, "{item} refers to {missing}, which is not in the design.")
            }
            Self::GroupCycle(id) => write!(f, "Group {id} is inside itself."),
            Self::TooManyBodies(n) => write!(
                f,
                "The design would have {n} bodies; the most allowed is {MAX_BODIES}."
            ),
            Self::GroupsTooDeep(id) => write!(
                f,
                "Group {id} is nested too deeply; the most allowed is {MAX_GROUP_DEPTH} groups."
            ),
            Self::TooManyTriangles { body, count } => write!(
                f,
                "Body {body} has {count} triangles; the most allowed is {MAX_TRIANGLES}."
            ),
        }
    }
}

impl std::error::Error for DesignError {}

/// Checks a finished body's triangle count against `MAX_TRIANGLES`.
pub fn check_triangles(body: BodyId, count: usize) -> Result<(), DesignError> {
    if count > MAX_TRIANGLES {
        return Err(DesignError::TooManyTriangles { body, count });
    }
    Ok(())
}

/// What a design holds.
#[derive(Clone, Debug, PartialEq)]
pub struct Design {
    pub name: String,
    pub active_plate: PlateId,
    pub plates: Vec<Plate>,
    pub bodies: Vec<Body>,
    pub groups: Vec<Group>,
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
            groups: Vec::new(),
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

    /// Adds a body of this shape at the middle of the active plate, standing on it, and
    /// returns its id.
    pub fn add_primitive(&mut self, shape: primitive::Primitive) -> BodyId {
        let id = BodyId(self.take_id());
        self.bodies.push(Body::new(id, self.active_plate, shape));
        id
    }

    /// Adds a copy of a body in the same place and returns its id; `None` when there is no
    /// such body.
    pub fn duplicate(&mut self, id: BodyId) -> Option<BodyId> {
        let mut copy = self.body(id)?.clone();
        copy.id = BodyId(self.take_id());
        let id = copy.id;
        self.bodies.push(copy);
        Some(id)
    }

    /// Adds an empty group inside `parent` (or at the top) and returns its id.
    pub fn add_group(&mut self, name: impl Into<String>, parent: Option<GroupId>) -> GroupId {
        let id = GroupId(self.take_id());
        self.groups.push(Group {
            id,
            name: name.into(),
            parent,
        });
        id
    }

    /// The body with this id.
    pub fn body(&self, id: BodyId) -> Option<&Body> {
        self.bodies.iter().find(|b| b.id == id)
    }

    /// The body with this id, to change.
    pub fn body_mut(&mut self, id: BodyId) -> Option<&mut Body> {
        self.bodies.iter_mut().find(|b| b.id == id)
    }

    /// Checks that ids are unique, that everything named exists, that no group is inside
    /// itself, and that the size limits are kept. Gives the first problem found.
    pub fn validate(&self) -> Result<(), DesignError> {
        if self.bodies.len() > MAX_BODIES {
            return Err(DesignError::TooManyBodies(self.bodies.len()));
        }
        let plates = unique(self.plates.iter().map(|p| p.id))?;
        unique(self.bodies.iter().map(|b| b.id))?;
        let groups = unique(self.groups.iter().map(|g| g.id))?;
        require(&plates, self.active_plate, || "The design".into())?;
        for b in &self.bodies {
            let item = || format!("Body {}", b.id);
            require(&plates, b.plate, item)?;
            if let Some(g) = b.group {
                require(&groups, g, item)?;
            }
        }
        for g in &self.groups {
            if let Some(parent) = g.parent {
                require(&groups, parent, || format!("Group {}", g.id))?;
            }
        }
        self.check_nesting()
    }

    /// Checks that following each group's parents ends, and within the depth limit.
    fn check_nesting(&self) -> Result<(), DesignError> {
        let parents: HashMap<GroupId, Option<GroupId>> =
            self.groups.iter().map(|g| (g.id, g.parent)).collect();
        for g in &self.groups {
            let mut depth = 1;
            let mut at = g.parent;
            while let Some(parent) = at {
                depth += 1;
                // A loop that `g` only leads into is reported for a group on the loop.
                if parent == g.id {
                    return Err(DesignError::GroupCycle(g.id));
                }
                if depth > self.groups.len() {
                    break;
                }
                at = parents.get(&parent).copied().flatten();
            }
            if at.is_none() && depth > MAX_GROUP_DEPTH {
                return Err(DesignError::GroupsTooDeep(g.id));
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

    /// Drops bodies that are no longer in the design.
    pub fn keep_existing(&mut self, design: &Design) {
        self.0.retain(|id| design.body(*id).is_some());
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

    /// A document with a body in a group that is inside another group.
    fn nested() -> (DesignDoc, BodyId, GroupId, GroupId) {
        let mut doc = DesignDoc::default();
        let (body, outer, inner) = doc
            .edit(|d| {
                let body = d.add_primitive(cube());
                let outer = d.add_group("Outer", None);
                let inner = d.add_group("Inner", Some(outer));
                d.body_mut(body).expect("just added").group = Some(inner);
                (body, outer, inner)
            })
            .expect("a valid design");
        (doc, body, outer, inner)
    }

    #[test]
    fn test_valid_documents_are_accepted() {
        assert_eq!(Design::default().validate(), Ok(()));
        let (doc, body, ..) = nested();
        assert_eq!(doc.design().validate(), Ok(()));
        assert_eq!(doc.design().body(body).map(|b| b.id), Some(body));
    }

    #[test]
    fn test_duplicate_ids_are_rejected() {
        let (doc, body, outer, _) = nested();
        let mut d = doc.design().clone();
        d.bodies.push(d.bodies[0].clone());
        assert_eq!(
            d.validate(),
            Err(DesignError::DuplicateId(body.to_string()))
        );
        let mut d = doc.design().clone();
        d.groups.push(d.groups[0].clone());
        assert_eq!(
            d.validate(),
            Err(DesignError::DuplicateId(outer.to_string()))
        );
        let mut d = doc.design().clone();
        d.plates.push(d.plates[0].clone());
        assert_eq!(d.validate(), Err(DesignError::DuplicateId("p1".into())));
    }

    #[test]
    fn test_references_to_missing_items_are_rejected() {
        let (doc, body, outer, inner) = nested();
        let missing = |d: &Design| match d.validate() {
            Err(DesignError::Missing { item, missing }) => (item, missing),
            other => panic!("expected a missing item, got {other:?}"),
        };
        // The inner group is gone: its body points at nothing.
        let mut d = doc.design().clone();
        d.groups.retain(|g| g.id != inner);
        assert_eq!(missing(&d), (format!("Body {body}"), inner.to_string()));
        // The outer group is gone: the inner one points at nothing.
        let mut d = doc.design().clone();
        d.groups.retain(|g| g.id != outer);
        assert_eq!(missing(&d), (format!("Group {inner}"), outer.to_string()));
        let mut d = doc.design().clone();
        d.bodies[0].plate = PlateId(99);
        assert_eq!(missing(&d), (format!("Body {body}"), "p99".into()));
        let mut d = doc.design().clone();
        d.active_plate = PlateId(99);
        assert_eq!(missing(&d), ("The design".into(), "p99".into()));
    }

    #[test]
    fn test_group_cycles_are_rejected() {
        let (doc, _, outer, inner) = nested();
        let mut d = doc.design().clone();
        d.groups[0].parent = Some(inner);
        assert_eq!(d.validate(), Err(DesignError::GroupCycle(outer)));
        d.groups[0].parent = Some(outer);
        assert_eq!(d.validate(), Err(DesignError::GroupCycle(outer)));
        // A group that leads into a loop, listed before it, does not hang the check.
        let lead = d.add_group("Lead", Some(outer));
        d.groups.rotate_right(1);
        assert_eq!(d.groups[0].id, lead);
        assert_eq!(d.validate(), Err(DesignError::GroupCycle(outer)));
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

        let mut d = Design::default();
        let mut last = None;
        for _ in 0..MAX_GROUP_DEPTH {
            last = Some(d.add_group("Group", last));
        }
        assert_eq!(d.validate(), Ok(()));
        let deepest = d.add_group("Group", last);
        assert_eq!(d.validate(), Err(DesignError::GroupsTooDeep(deepest)));

        let body = BodyId(7);
        assert_eq!(check_triangles(body, MAX_TRIANGLES), Ok(()));
        let count = MAX_TRIANGLES + 1;
        assert_eq!(
            check_triangles(body, count),
            Err(DesignError::TooManyTriangles { body, count })
        );
    }

    #[test]
    fn test_edits_clamp_numbers_and_give_a_new_revision() {
        let (mut doc, body, ..) = nested();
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
        let (mut doc, body, ..) = nested();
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
        let (mut doc, a, ..) = nested();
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

//! Groups: bodies joined, cut and intersected into one, and taken apart again.
//!
//! A group is itself a body, and holds the bodies it was made from together with their
//! finished shape. A group inside another is finished already when the outer one is made,
//! so nested groups always work out from the inside.

use super::adapter;
use super::array::Pattern;
use super::body::{Body, BodyKind, Origin};
use super::cut::Stretch;
use super::exact;
use super::exact::Kept;
use super::handoff::{foot, origins, sent_again};
use super::kernel::{has_no_surface, is_watertight, Kernel, RustManifold};
use super::notes::Anchor;
use super::primitive::{within, MAX_SIZE_MM, MIN_SIZE_MM};
use super::{check_triangles, BodyId, Design};
use crate::geometry::{Bounds, Vec3};
use crate::model::{self, Mesh, Triangle};
use crate::overrides::Overrides;
use std::collections::VecDeque;
use std::sync::Arc;

/// A finished surface with the middle of the box around it at the origin. Copies share
/// the triangles, and only such copies count as equal.
#[derive(Clone, Debug)]
pub struct Surface {
    mesh: Arc<Mesh>,
    size: Vec3,
    /// Its true shape, if it is known.
    exact: Option<Kept>,
}

impl PartialEq for Surface {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.mesh, &other.mesh)
    }
}

impl Surface {
    /// Takes in a mesh, and gives the point that was the middle of the box around it.
    pub(super) fn centred(mut mesh: Mesh) -> (Self, Vec3) {
        let bounds = mesh.bounds();
        let middle = bounds.center();
        mesh = mesh.moved(middle * -1.0);
        // Points that were very near each other can fall together by this.
        if mesh.triangles().iter().any(has_no_surface) {
            let mut triangles = mesh.into_triangles();
            triangles.retain(|t| !has_no_surface(t));
            mesh = Mesh::new(triangles);
        }
        let surface = Self {
            mesh: Arc::new(mesh),
            size: bounds.size(),
            exact: None,
        };
        (surface, middle)
    }

    /// Takes in a mesh from a file, as `centred` does, if it can be used.
    pub(super) fn checked(mesh: Mesh) -> Result<(Self, Vec3), String> {
        if !mesh.is_finite() || mesh.triangles().is_empty() {
            return Err("The mesh is damaged.".into());
        }
        check_triangles(mesh.triangles().len()).map_err(|e| e.to_string())?;
        let (surface, middle) = Self::centred(mesh);
        let size = surface.size;
        if size.x.min(size.y).min(size.z) < MIN_SIZE_MM {
            return Err("The mesh is flat.".into());
        }
        if size.x.max(size.y).max(size.z) > MAX_SIZE_MM {
            return Err("The mesh is too large.".into());
        }
        Ok((surface, middle))
    }

    /// The same, with its true shape.
    pub(super) fn with_exact(mut self, exact: Kept) -> Self {
        self.exact = Some(exact);
        self
    }

    /// Its true shape, if it is known.
    pub fn exact(&self) -> Option<&Kept> {
        self.exact.as_ref()
    }

    /// The triangles.
    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    /// Width, depth and height.
    pub fn size(&self) -> Vec3 {
        self.size
    }

    /// The box around it when it is stretched by these factors and then turned.
    pub(super) fn bounds_when(&self, by: Vec3, turned: Vec3) -> Bounds {
        self.mesh.bounds_when(by, turned)
    }

    /// The triangles, stretched by these factors. Negative ones mirror it.
    pub fn stretched(&self, by: Vec3) -> Mesh {
        Mesh::clone(&self.mesh).stretched(by)
    }

    /// The surface made this size. It keeps its true shape when all of it grows alike.
    pub fn with_size(&self, size: Vec3) -> Self {
        let by = factors(self.size, size);
        let mut made = Self::centred(self.stretched(by)).0;
        let alike = [by.y, by.z].iter().all(|n| (n / by.x - 1.0).abs() < 1e-4);
        made.exact = self.exact.clone().filter(|_| alike).map(|e| Kept {
            scale: e.scale * f64::from(by.x),
            ..e
        });
        made
    }

    /// The mirror image, left to right (axis 0) or front to back (axis 1).
    pub(super) fn mirrored(&self, axis: usize) -> Self {
        let mut made = Self::centred(self.stretched(flip(axis))).0;
        made.exact = self.exact.clone().map(|mut e| {
            e.mirrored[axis] = !e.mirrored[axis];
            e
        });
        made
    }
}

/// What each direction is multiplied by to get from one size to another, which is kept in
/// the range sizes are allowed in.
pub(super) fn factors(from: Vec3, to: Vec3) -> Vec3 {
    let by = |from: f32, to: f32| within(to, MIN_SIZE_MM, MAX_SIZE_MM, MIN_SIZE_MM) / from;
    Vec3::new(by(from.x, to.x), by(from.y, to.y), by(from.z, to.z))
}

pub(super) fn scaled(v: Vec3, by: Vec3) -> Vec3 {
    v.stretched(by)
}

/// The factors that change nothing.
pub(super) const ALIKE: Vec3 = Vec3 {
    x: 1.0,
    y: 1.0,
    z: 1.0,
};

/// The factors that mirror one direction.
fn flip(axis: usize) -> Vec3 {
    let sign = |i| if i == axis { -1.0 } else { 1.0 };
    Vec3::new(sign(0), sign(1), sign(2))
}

/// How a group's solids make one shape. Its holes are cut out of that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GroupOp {
    /// All of them together.
    Join,
    /// Only the space they all share.
    Intersect,
    /// Copies of the one body in it, set out like this.
    Array(Pattern),
    /// Wrapped in the smallest shape without hollows. Holes are cut out of that.
    Hull,
    /// Two shapes, one above the other, with a piece that leads from one to the other.
    Adapter,
    /// Together, with fewer triangles, nowhere further off than this many mm.
    Simplify(f32),
    /// Together, and grown by this much on every side, or shrunk when it is negative.
    Offset(f32),
    /// Together, with one end pulled out.
    Stretch(Stretch),
}

/// Bodies made into one.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub op: GroupOp,
    /// The bodies it was made from, placed from the middle of the group.
    members: Vec<Body>,
    result: Surface,
    /// How much the result was stretched since.
    scale: Vec3,
}

impl Group {
    /// Puts a group together again from what `members` and `scale` gave, working out its
    /// shape.
    pub fn of(op: GroupOp, members: Vec<Body>, scale: Vec3) -> Result<Self, String> {
        let result = combine(op, &members)?.result;
        let group = Self {
            op,
            members,
            result,
            scale: Vec3::new(1.0, 1.0, 1.0),
        };
        let size = scaled(group.size(), scale);
        Ok(group.with_size(size))
    }

    /// The bodies it was made from, placed from the middle of the group.
    pub fn members(&self) -> &[Body] {
        &self.members
    }

    /// How much it was stretched since it was made.
    pub fn scale(&self) -> Vec3 {
        self.scale
    }

    /// Width, depth and height.
    pub fn size(&self) -> Vec3 {
        scaled(self.result.size(), self.scale)
    }

    /// The finished shape.
    pub fn mesh(&self) -> Mesh {
        self.result.stretched(self.scale)
    }

    /// The box around the finished shape once it is turned.
    pub(super) fn bounds(&self, rotation: Vec3) -> Bounds {
        self.result.bounds_when(self.scale, rotation)
    }

    /// The group stretched to this size.
    pub fn with_size(&self, size: Vec3) -> Self {
        Self {
            scale: factors(self.result.size(), size),
            ..self.clone()
        }
    }

    /// The mirror image, left to right (axis 0) or front to back (axis 1).
    pub fn mirrored(&self, axis: usize) -> Self {
        let mut members = self.members.clone();
        members.iter_mut().for_each(|m| m.mirror(axis, 0.0));
        let op = match self.op {
            GroupOp::Array(pattern) => GroupOp::Array(pattern.mirrored(axis)),
            GroupOp::Stretch(stretch) => GroupOp::Stretch(stretch.mirrored(axis)),
            GroupOp::Join
            | GroupOp::Intersect
            | GroupOp::Hull
            | GroupOp::Adapter
            | GroupOp::Simplify(_)
            | GroupOp::Offset(_) => self.op,
        };
        Self {
            op,
            members,
            result: self.result.mirrored(axis),
            ..self.clone()
        }
    }

    /// The bodies to see in it: its members, or every copy in an array.
    pub(super) fn parts(&self) -> Vec<Body> {
        let (GroupOp::Array(pattern), [original]) = (self.op, &self.members[..]) else {
            return self.members.clone();
        };
        let places = pattern.placements(original.position).into_iter();
        places
            .map(|place| Body {
                position: place.of(original.position),
                rotation: model::rotation_inside(place.turn, original.rotation),
                ..original.clone()
            })
            .collect()
    }
}

/// The copies of a body, one after the other.
fn copies(pattern: Pattern, original: &Body) -> Result<Mesh, String> {
    let one = original.finished_mesh()?.into_triangles();
    check_triangles(one.len() * pattern.count()).map_err(|e| e.to_string())?;
    let places = pattern.placements(original.position);
    let copy = |t: &Triangle, i: usize| t.map(|p| places[i].of(p));
    let triangles = (0..places.len()).flat_map(|i| one.iter().map(move |t| copy(t, i)));
    Ok(Mesh::new(triangles.collect()))
}

/// Makes one solid of a mesh that holds this many copies of a shape one after the other,
/// which may overlap.
fn joined(mesh: &Mesh, copies: usize) -> Result<RustManifold, String> {
    let each = mesh.triangles().len() / copies.max(1);
    if copies < 2 || each == 0 {
        return RustManifold::from_mesh(mesh);
    }
    let parts: Vec<&[Triangle]> = mesh.triangles().chunks(each).collect();
    let boxes: Vec<Bounds> = parts
        .iter()
        .map(|p| Bounds::of(p.iter().flatten().copied()))
        .collect();
    let meet = |a: &Bounds, b: &Bounds| {
        let apart = |low: Vec3, high: Vec3| low.x > high.x || low.y > high.y || low.z > high.z;
        !apart(a.min, b.max) && !apart(b.min, a.max)
    };
    let any_meet = (1..boxes.len()).any(|i| boxes[..i].iter().any(|b| meet(b, &boxes[i])));
    if !any_meet {
        return RustManifold::from_mesh(mesh);
    }
    let solid = |part: &&[Triangle]| RustManifold::from_mesh(&Mesh::new(part.to_vec()));
    let mut solids = parts
        .iter()
        .map(solid)
        .collect::<Result<VecDeque<_>, _>>()?;
    // The smallest ones first, so that no solid is joined more often than needed.
    while let (Some(a), Some(b)) = (solids.pop_front(), solids.pop_front()) {
        let both = a.union(&b);
        if solids.is_empty() {
            return Ok(both);
        }
        solids.push_back(both);
    }
    Err("The array has no copies.".into())
}

/// The outcome of combining bodies, ready to go into the design.
#[derive(Clone, Debug)]
pub struct Combined {
    op: GroupOp,
    result: Surface,
    middle: Vec3,
}

/// Joins or intersects the solids among `bodies` and cuts the holes out. When all of them
/// are holes, they are combined as if they were solids, into one hole. It can take a
/// while with large meshes.
pub fn combine(op: GroupOp, bodies: &[Body]) -> Result<Combined, String> {
    if let GroupOp::Array(pattern) = op {
        let [original] = bodies else {
            return Err("An array repeats one object.".into());
        };
        let (result, middle) = Surface::centred(copies(pattern, original)?);
        if longest(result.size) > MAX_SIZE_MM {
            return Err("The array would be too large.".into());
        }
        return Ok(Combined { op, result, middle });
    }
    let mesh = match op {
        GroupOp::Offset(_) => exact::group_mesh(op, bodies)?,
        GroupOp::Stretch(stretch) => {
            let from = bodies.first().ok_or("Nothing is selected.")?.position;
            stretch.of(&together(op, bodies)?, from)
        }
        GroupOp::Simplify(within) => {
            let solid = RustManifold::from_mesh(&together(op, bodies)?)?;
            solid.simplified(within.into()).to_mesh()
        }
        GroupOp::Join
        | GroupOp::Array(_)
        | GroupOp::Intersect
        | GroupOp::Hull
        | GroupOp::Adapter => together(op, bodies)?,
    };
    check_triangles(mesh.triangles().len()).map_err(|e| e.to_string())?;
    if !is_watertight(&mesh) {
        return Err("The combined shape does not stay closed.".into());
    }
    let (result, middle) = Surface::centred(mesh);
    if longest(result.size) > MAX_SIZE_MM {
        return Err("The shape would be too large.".into());
    }
    Ok(Combined { op, result, middle })
}

fn longest(size: Vec3) -> f32 {
    size.x.max(size.y).max(size.z)
}

/// The solids as one with the holes cut out, not yet offset or stretched.
fn together(op: GroupOp, bodies: &[Body]) -> Result<Mesh, String> {
    let only_holes = bodies.iter().all(|b| b.hole);
    let (holes, solids): (Vec<&Body>, Vec<&Body>) =
        bodies.iter().partition(|b| b.hole && !only_holes);
    let solid = |b: &&Body| b.solid();
    let parts = solids;
    let mut solids = parts.iter().map(solid);
    let mut made = solids.next().ok_or("Nothing is selected.")??;
    for next in solids {
        made = match op {
            GroupOp::Join
            | GroupOp::Array(_)
            | GroupOp::Hull
            | GroupOp::Adapter
            | GroupOp::Simplify(_)
            | GroupOp::Offset(_)
            | GroupOp::Stretch(_) => made.union(&next?),
            GroupOp::Intersect => made.intersection(&next?),
        };
    }
    if op == GroupOp::Hull {
        let points: Vec<Vec3> = made
            .to_mesh()
            .into_triangles()
            .into_iter()
            .flatten()
            .collect();
        made = RustManifold::hull_of(&points);
    }
    if op == GroupOp::Adapter {
        let [a, b] = parts[..] else {
            return Err("An adapter joins two shapes.".into());
        };
        let piece: RustManifold = adapter::between(&a.finished_mesh()?, &b.finished_mesh()?)?;
        made = made.union(&piece);
    }
    for hole in holes.iter().map(solid) {
        made = made.difference(&hole?);
    }
    let mesh = made.to_mesh();
    if mesh.triangles().is_empty() {
        return Err(match op {
            GroupOp::Intersect => "The shapes have no space in common.".into(),
            GroupOp::Join
            | GroupOp::Array(_)
            | GroupOp::Hull
            | GroupOp::Adapter
            | GroupOp::Simplify(_)
            | GroupOp::Offset(_)
            | GroupOp::Stretch(_) => "The holes would cut everything away.".into(),
        });
    }
    Ok(mesh)
}

/// The print settings for one body in the place of these: those all the solids have.
pub(super) fn shared_print<'a>(bodies: impl Iterator<Item = &'a Body>) -> Overrides {
    let mut solids = bodies.filter(|b| !b.hole).map(|b| &b.print);
    let first = solids.next().cloned().unwrap_or_default();
    match solids.all(|print| *print == first) {
        true => first,
        false => Overrides::default(),
    }
}

/// One body of a group that is taken apart, put where it was seen. A shape that was
/// stretched into something it can't be, such as an oval cylinder, becomes a plain mesh.
pub(super) fn released(member: &Body, group: &Body, scale: Vec3) -> Body {
    let mut body = member.clone();
    let even = scale.x == scale.y && scale.y == scale.z;
    let stretched = member.kind.stretched(scale, member.rotation);
    if let Some(kind) = stretched.filter(|_| even || member.features.is_empty()) {
        body.kind = kind;
        body.features.iter_mut().for_each(|f| f.scale(scale.x));
        body.position = scaled(member.position, scale);
    } else {
        let mesh = member
            .finished_mesh()
            .unwrap_or_else(|_| member.placed_mesh());
        body.features.clear();
        let (surface, middle) = Surface::centred(mesh.stretched(scale));
        body.kind = BodyKind::Mesh(surface);
        body.position = middle;
        body.rotation = Vec3::default();
    }
    body.position = body.position.turned(group.rotation) + group.position;
    body.rotation = model::rotation_inside(group.rotation, body.rotation);
    body
}

impl Combined {
    #[cfg(test)]
    pub(super) fn size(&self) -> Vec3 {
        self.result.size
    }
}

impl Design {
    /// Puts these bodies into a group with the shape worked out from them, and returns its
    /// id; `None` when none of them is in the design.
    pub fn group(&mut self, ids: &[BodyId], made: Combined) -> Option<BodyId> {
        let at = self.bodies.iter().position(|b| ids.contains(&b.id))?;
        let (mut members, rest): (Vec<Body>, Vec<Body>) = std::mem::take(&mut self.bodies)
            .into_iter()
            .partition(|b| ids.contains(&b.id));
        self.bodies = rest;
        let first = members.iter().find(|b| !b.hole).unwrap_or(&members[0]);
        let mut group = Body {
            id: BodyId(self.next_id),
            print: shared_print(members.iter()),
            name: String::new(),
            position: made.middle,
            rotation: Vec3::default(),
            pivot: Vec3::default(),
            features: Vec::new(),
            paint: Vec::new(),
            origins: Vec::new(),
            visible: true,
            bundle: first
                .bundle
                .filter(|_| members.iter().all(|m| m.bundle == first.bundle)),
            ..first.clone()
        };
        self.next_id += 1;
        for m in &mut members {
            m.position = m.position - made.middle;
            m.bundle = None;
        }
        group.kind = BodyKind::Group(Group {
            op: made.op,
            members,
            result: made.result,
            scale: Vec3::new(1.0, 1.0, 1.0),
        });
        group.name = group.kind.label().into();
        let id = group.id;
        self.bodies.insert(at, group);
        Some(id)
    }

    /// Gives a new group the id of one of its members, so that what is known about that body
    /// elsewhere, as in Prepare, is known about the group. The member gets the group's.
    pub(super) fn take_place_of(&mut self, group: BodyId, member: BodyId) {
        let Some(body) = self.body_mut(group) else {
            return;
        };
        let BodyKind::Group(made) = &mut body.kind else {
            return;
        };
        if let Some(inside) = made.members.iter_mut().find(|m| m.id == member) {
            (inside.id, body.id) = (group, member);
            let open = self.sketches.iter_mut();
            open.filter(|s| s.solid == Some(member))
                .for_each(|s| s.solid = Some(group));
        }
    }

    /// Puts one more body into a group that only joins and was not stretched. Everything
    /// else about the group stays as it is.
    pub(super) fn take_in(&mut self, group: BodyId, more: BodyId) -> Result<(), String> {
        const GONE: &str = "The group is gone.";
        let body = self.body(group).ok_or(GONE)?;
        let BodyKind::Group(old) = &body.kind else {
            return Err(GONE.into());
        };
        let mut member = self.body(more).ok_or(GONE)?.clone();
        let back = model::rotation_undone(body.rotation, Vec3::default());
        member.position = (member.position - body.position).turned(back);
        member.rotation = model::rotation_undone(body.rotation, member.rotation);
        member.bundle = None;
        let mut members = old.members.clone();
        members.push(member);
        let made = combine(old.op, &members)?;
        for m in &mut members {
            m.position = m.position - made.middle;
        }
        // Places on it are kept as shares of its size, which may be another one now.
        let (from, to) = (old.size() * 0.5, made.result.size * 0.5);
        let shares = |p: Vec3| {
            let p = scaled(p, from) - made.middle;
            Vec3::new(p.x / to.x, p.y / to.y, p.z / to.z)
        };
        let kind = BodyKind::Group(Group {
            op: made.op,
            members,
            result: made.result,
            scale: Vec3::new(1.0, 1.0, 1.0),
        });
        for note in &mut self.notes {
            if let Anchor::Body { id, at } = &mut note.anchor {
                if *id == group {
                    *at = shares(*at);
                }
            }
        }
        self.bodies.retain(|b| b.id != more);
        let body = self.body_mut(group).ok_or(GONE)?;
        body.kind = kind;
        body.position = body.position + made.middle.turned(body.rotation);
        body.pivot = shares(body.pivot);
        body.paint.iter_mut().for_each(|p| p.at = shares(p.at));
        Ok(())
    }

    /// Takes a group apart and returns the ids of the bodies that were in it; `None` when
    /// this is not a group.
    pub fn ungroup(&mut self, id: BodyId) -> Option<Vec<BodyId>> {
        let at = self.bodies.iter().position(|b| b.id == id)?;
        let body = &self.bodies[at];
        let BodyKind::Group(group) = &body.kind else {
            return None;
        };
        let mut members: Vec<Body> = group
            .parts()
            .iter()
            .map(|m| released(m, body, group.scale))
            .collect();
        if matches!(group.op, GroupOp::Array(_)) {
            // The copies are bodies of their own now.
            for copy in members.iter_mut().skip(1) {
                copy.each_mut(&mut |b| b.id = BodyId(self.take_id()));
            }
        }
        let (bundle, print) = (self.bodies[at].bundle, &self.bodies[at].print);
        // What was changed on the group since it was made goes on for its solids.
        let at_first = shared_print(members.iter());
        let whole = foot(self.bodies[at].bounds());
        for m in &mut members {
            m.bundle = bundle;
            if !m.hole {
                let by = whole - foot(m.bounds());
                m.origins.push(Origin { body: id, by });
                m.print = sent_again(&m.print, &at_first, print);
            }
        }
        let ids = members.iter().map(|m| m.id).collect();
        self.bodies.splice(at..=at, members);
        Some(ids)
    }

    /// Makes a body into an array of copies of it and returns the array's id; `None` when
    /// there is no such body or the array would be too large.
    pub fn repeat(&mut self, id: BodyId, pattern: Pattern) -> Option<BodyId> {
        let original = std::slice::from_ref(self.body(id)?);
        let made = combine(GroupOp::Array(pattern.clamped()), original).ok()?;
        self.group(&[id], made)
    }

    /// Gives a mesh, a ready-made part or a hatch an exact shape with flat faces, so that it can be
    /// rounded and hollowed. Does nothing to other bodies. It can take a moment.
    pub fn make_exact(&mut self, id: BodyId) -> Result<(), String> {
        let Some(body) = self.body_mut(id).filter(|b| b.kind.is_inexact()) else {
            return Ok(());
        };
        let (surface, middle) = exact::from_mesh(&body.kind.mesh())?;
        body.kind = BodyKind::Mesh(surface);
        body.position = body.position + middle.turned(body.rotation);
        Ok(())
    }

    /// Keeps a group's finished shape and drops the bodies it was made from. Does nothing
    /// to other bodies.
    pub fn bake(&mut self, id: BodyId) {
        let Some(body) = self.body_mut(id) else {
            return;
        };
        if let BodyKind::Group(group) = &body.kind {
            let made_from = origins(body);
            let mesh = body.own_mesh().unwrap_or_else(|_| group.mesh());
            let whole = joined(&mesh, body.copies()).map(|solid| solid.to_mesh());
            body.kind = BodyKind::Mesh(Surface::centred(whole.unwrap_or(mesh)).0);
            body.features.clear();
            body.origins = made_from;
        }
    }
}

impl Body {
    /// Shows `visit` this body and, for a group, every body in it, with how many groups
    /// deep it is, counting from `depth`.
    pub fn each<'a>(&'a self, depth: usize, visit: &mut impl FnMut(&'a Self, usize)) {
        visit(self, depth);
        if let BodyKind::Group(group) = &self.kind {
            group.members.iter().for_each(|m| m.each(depth + 1, visit));
        }
    }

    /// Changes this body and, for a group, every body in it.
    pub fn each_mut(&mut self, change: &mut impl FnMut(&mut Self)) {
        change(self);
        if let BodyKind::Group(group) = &mut self.kind {
            group.members.iter_mut().for_each(|m| m.each_mut(change));
        }
    }

    /// How an array's copies are set out, as seen; `None` when this is not an array.
    pub fn pattern(&self) -> Option<Pattern> {
        match &self.kind {
            BodyKind::Group(group) => match group.op {
                GroupOp::Array(pattern) => Some(pattern.stretched(group.scale)),
                GroupOp::Join
                | GroupOp::Intersect
                | GroupOp::Hull
                | GroupOp::Adapter
                | GroupOp::Simplify(_)
                | GroupOp::Offset(_)
                | GroupOp::Stretch(_) => None,
            },
            BodyKind::Primitive(_)
            | BodyKind::Mesh(_)
            | BodyKind::Sketch(_)
            | BodyKind::Part(_)
            | BodyKind::Relief(_) => None,
        }
    }

    /// Sets an array's copies out anew; the first one stays where it is. Gives the reason
    /// when it can't be.
    pub fn set_pattern(&mut self, pattern: Pattern) -> Result<(), String> {
        let BodyKind::Group(group) = &self.kind else {
            return Ok(());
        };
        let by = group.scale;
        let pattern = pattern.stretched(Vec3::new(1.0 / by.x, 1.0 / by.y, 1.0 / by.z));
        self.set_op(GroupOp::Array(pattern.clamped()))
    }

    /// How far a body is offset, stretched or simplified, as seen; `None` when it is none
    /// of these.
    pub fn amount(&self) -> Option<f32> {
        match &self.kind {
            BodyKind::Group(group) => match group.op {
                GroupOp::Offset(by) => Some(by * group.scale.x),
                GroupOp::Stretch(s) => Some(s.by * scaled(s.along, group.scale).length()),
                GroupOp::Simplify(within) => Some(within * group.scale.x),
                GroupOp::Join
                | GroupOp::Intersect
                | GroupOp::Array(_)
                | GroupOp::Hull
                | GroupOp::Adapter => None,
            },
            BodyKind::Primitive(_)
            | BodyKind::Mesh(_)
            | BodyKind::Sketch(_)
            | BodyKind::Part(_)
            | BodyKind::Relief(_) => None,
        }
    }

    /// Offsets, stretches or simplifies it by another amount; its underside stays where it is. Gives
    /// the reason when it can't be.
    pub fn set_amount(&mut self, amount: f32) -> Result<(), String> {
        let (BodyKind::Group(group), Some(now)) = (&self.kind, self.amount()) else {
            return Ok(());
        };
        let low = self.bounds().min.z;
        self.set_op(match group.op {
            GroupOp::Offset(_) => GroupOp::Offset(amount / group.scale.x),
            GroupOp::Stretch(s) => {
                let by = s.by * amount / now;
                GroupOp::Stretch(Stretch { by, ..s }.clamped())
            }
            GroupOp::Simplify(_) => GroupOp::Simplify(amount / group.scale.x),
            op @ (GroupOp::Join
            | GroupOp::Intersect
            | GroupOp::Array(_)
            | GroupOp::Hull
            | GroupOp::Adapter) => op,
        })?;
        self.position.z += low - self.bounds().min.z;
        Ok(())
    }

    /// Works a group out anew with other numbers; its members stay where they are.
    fn set_op(&mut self, op: GroupOp) -> Result<(), String> {
        let BodyKind::Group(group) = &mut self.kind else {
            return Ok(());
        };
        let by = group.scale;
        let made = combine(op, &group.members)?;
        (group.op, group.result) = (made.op, made.result);
        for m in &mut group.members {
            m.position = m.position - made.middle;
        }
        self.position = self.position + scaled(made.middle, by).turned(self.rotation);
        Ok(())
    }

    /// Turns the body into its mirror image across the plane at `at` along a direction
    /// (0 = X, 1 = Y, 2 = Z).
    pub fn mirror(&mut self, axis: usize, at: f32) {
        let own = self.kind.mirror();
        self.rotation = model::rotation_mirrored(self.rotation, axis, own);
        let across = match axis {
            0 => &mut self.position.x,
            1 => &mut self.position.y,
            _ => &mut self.position.z,
        };
        *across = 2.0 * at - *across;
        let pivot = [&mut self.pivot.x, &mut self.pivot.y, &mut self.pivot.z];
        *pivot[own] = -*pivot[own];
        self.features.iter_mut().for_each(|f| f.mirror(own));
        self.paint.iter_mut().for_each(|p| p.mirror(own));
    }

    /// The surface where the body stands, before its features are worked in.
    pub fn placed_mesh(&self) -> Mesh {
        self.place(self.kind.mesh())
    }

    /// The box that stands in for the outline of a shape with these bounds when that has too
    /// many lines. A relief's is turned with it.
    pub(super) fn frame(&self, bounds: Bounds) -> Mesh {
        let block = |size: Vec3| {
            let (x, y, z) = (size.x, size.y, size.z);
            super::primitive::Primitive::Box { x, y, z }.mesh()
        };
        if let BodyKind::Relief(relief) = &self.kind {
            return self.place(block(relief.size()));
        }
        block(bounds.size()).moved(bounds.center())
    }

    fn place(&self, mesh: Mesh) -> Mesh {
        mesh.turned(self.rotation).moved(self.position)
    }

    /// The surface with its features, with its middle at the origin.
    fn own_mesh(&self) -> Result<Mesh, String> {
        if self.features.is_empty() {
            return Ok(self.kind.mesh());
        }
        exact::mesh(self)
    }

    /// The surface with its features, where the body stands. Like `solid`, it can take a
    /// moment.
    fn finished_mesh(&self) -> Result<Mesh, String> {
        self.own_mesh().map(|mesh| self.place(mesh))
    }

    /// The finished solid where the body stands.
    pub(super) fn solid(&self) -> Result<RustManifold, String> {
        joined(&self.finished_mesh()?, self.copies())
    }

    /// How many copies of a shape, one after the other, its surface is made of.
    fn copies(&self) -> usize {
        // Features are worked into all copies as one.
        match &self.kind {
            BodyKind::Group(group) if self.features.is_empty() => match group.op {
                GroupOp::Array(pattern) => {
                    pattern.count() * group.members.iter().map(Self::copies).product::<usize>()
                }
                GroupOp::Join
                | GroupOp::Intersect
                | GroupOp::Hull
                | GroupOp::Adapter
                | GroupOp::Simplify(_)
                | GroupOp::Offset(_)
                | GroupOp::Stretch(_) => 1,
            },
            BodyKind::Primitive(_)
            | BodyKind::Mesh(_)
            | BodyKind::Sketch(_)
            | BodyKind::Part(_)
            | BodyKind::Relief(_)
            | BodyKind::Group(_) => 1,
        }
    }

    /// The box around the body where it stands.
    pub fn bounds(&self) -> Bounds {
        self.kind.bounds(self.rotation).moved(self.position)
    }
}

impl BodyKind {
    /// Mirrors the shape in place, in whichever of its own directions is simplest, and
    /// returns that direction.
    fn mirror(&mut self) -> usize {
        match self {
            // Every basic shape is its own mirror image one way.
            Self::Primitive(shape) => return shape.mirror_axis(),
            Self::Mesh(surface) => *surface = surface.mirrored(0),
            Self::Group(group) => *group = group.mirrored(0),
            Self::Sketch(solid) => *solid = solid.mirrored(),
            Self::Part(part) => *part = part.mirrored(),
            Self::Relief(relief) => *relief = relief.mirrored(),
        }
        0
    }

    /// The shape, turned by `rotation`, stretched by these factors along the directions it
    /// was turned from; `None` when it can't be that and stay what it is.
    fn stretched(&self, by: Vec3, rotation: Vec3) -> Option<Self> {
        let even = by.x == by.y && by.y == by.z;
        let square_on = rotation == Vec3::default();
        if let Self::Part(_) = self {
            // It keeps its measurements, or it would fit nothing any more.
            return (even && by.x == 1.0).then(|| self.clone());
        }
        let fits = even
            || square_on
                && match self {
                    Self::Primitive(shape) => shape.can_stretch(by),
                    Self::Mesh(_) | Self::Group(_) | Self::Sketch(_) => true,
                    Self::Relief(_) => by.x == by.y,
                    Self::Part(_) => false,
                };
        if let Self::Relief(relief) = self {
            return relief.stretched(by).filter(|_| fits).map(Self::Relief);
        }
        fits.then(|| self.with_size(scaled(self.size(), by)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::primitive::Primitive;
    use super::super::scene::Scene;
    use super::super::DesignDoc;
    use super::*;

    const EVEN: Vec3 = Vec3::new(1.0, 1.0, 1.0);

    fn cube(side: f32) -> Primitive {
        Primitive::Box {
            x: side,
            y: side,
            z: side,
        }
    }

    fn drill(radius: f32) -> Primitive {
        Primitive::Cylinder {
            radius,
            height: 60.0,
            sides: 64,
        }
    }

    /// The area of the 64-sided circle standing in for a round one.
    fn disc(radius: f64) -> f64 {
        32.0 * radius * radius * (std::f64::consts::TAU / 64.0).sin()
    }

    fn add(doc: &mut DesignDoc, shape: Primitive, at: [f32; 3], hole: bool) -> BodyId {
        doc.edit(|d| {
            let id = d.add_primitive(shape);
            let body = d.body_mut(id).expect("just added");
            body.position = Vec3::new(at[0], at[1], at[2]);
            body.hole = hole;
            id
        })
        .expect("valid")
    }

    fn group(doc: &mut DesignDoc, op: GroupOp, ids: &[BodyId]) -> Result<BodyId, String> {
        let bodies: Vec<Body> = ids
            .iter()
            .map(|id| doc.design().body(*id).expect("the body").clone())
            .collect();
        let made = combine(op, &bodies)?;
        Ok(doc
            .edit(|d| d.group(ids, made))
            .expect("valid")
            .expect("a group"))
    }

    /// Checks the body's finished shape is closed, and gives its volume and box.
    fn finished(doc: &DesignDoc, id: BodyId) -> (f64, Bounds) {
        let mut scene = Scene::default();
        scene.settle(doc);
        assert_eq!(scene.error(id), None);
        let done = scene.body(id).expect("a finished shape");
        assert!(is_watertight(&done.mesh));
        (done.volume, done.bounds)
    }

    fn assert_near(got: f64, want: f64) {
        assert!((got - want).abs() < 1e-3 * want, "{got} instead of {want}");
    }

    fn assert_at(got: Vec3, want: Vec3) {
        assert!((got - want).length() < 1e-3, "{got:?} instead of {want:?}");
    }

    /// A 20 mm cube with a hole of radius 5 through it, away from the plate's middle.
    fn drilled() -> (DesignDoc, BodyId, [BodyId; 2]) {
        let mut doc = DesignDoc::default();
        let a = add(&mut doc, cube(20.0), [30.0, 10.0, 10.0], false);
        let b = add(&mut doc, drill(5.0), [30.0, 10.0, 10.0], true);
        let id = group(&mut doc, GroupOp::Join, &[a, b]).expect("a shape");
        (doc, id, [a, b])
    }

    #[test]
    fn test_a_hole_cuts_its_groups_solids() {
        let (doc, id, _) = drilled();
        assert_eq!(doc.design().bodies.len(), 1);
        let (volume, bounds) = finished(&doc, id);
        assert_near(volume, 8000.0 - 20.0 * disc(5.0));
        assert_at(bounds.center(), Vec3::new(30.0, 10.0, 10.0));
        assert_at(bounds.size(), Vec3::new(20.0, 20.0, 20.0));
    }

    #[test]
    fn test_a_group_in_a_group_is_finished_first() {
        let (mut doc, inner, _) = drilled();
        // Fills half of the inner group's hole again, which only works when the hole was
        // cut before.
        let plug = add(&mut doc, drill(5.0), [30.0, 10.0, 40.0], false);
        let outer = group(&mut doc, GroupOp::Join, &[inner, plug]).expect("a shape");
        assert_near(
            finished(&doc, outer).0,
            8000.0 - 20.0 * disc(5.0) + 60.0 * disc(5.0),
        );
        assert_eq!(doc.design().bodies.len(), 1);
    }

    #[test]
    fn test_shapes_that_share_a_face_join_into_one() {
        let mut doc = DesignDoc::default();
        let a = add(&mut doc, cube(20.0), [0.0, 0.0, 10.0], false);
        let b = add(&mut doc, cube(20.0), [20.0, 0.0, 10.0], false);
        let id = group(&mut doc, GroupOp::Join, &[a, b]).expect("a shape");
        assert_near(finished(&doc, id).0, 16000.0);
    }

    #[test]
    fn test_intersect_keeps_the_shared_space() {
        let mut doc = DesignDoc::default();
        let a = add(&mut doc, cube(20.0), [0.0, 0.0, 10.0], false);
        let b = add(&mut doc, cube(20.0), [5.0, 0.0, 10.0], false);
        let far = add(&mut doc, cube(20.0), [90.0, 0.0, 10.0], false);
        let before = doc.revision();
        assert!(group(&mut doc, GroupOp::Intersect, &[a, far]).is_err());
        assert_eq!(doc.revision(), before);
        let id = group(&mut doc, GroupOp::Intersect, &[a, b]).expect("a shape");
        assert_near(finished(&doc, id).0, 15.0 * 400.0);
    }

    #[test]
    fn test_nothing_left_is_an_error_and_holes_alone_make_a_hole() {
        let mut doc = DesignDoc::default();
        let a = add(&mut doc, cube(10.0), [0.0, 0.0, 10.0], false);
        let b = add(&mut doc, cube(20.0), [0.0, 0.0, 10.0], true);
        let c = add(&mut doc, cube(20.0), [20.0, 0.0, 10.0], true);
        assert!(group(&mut doc, GroupOp::Join, &[a, b]).is_err());
        let id = group(&mut doc, GroupOp::Join, &[b, c]).expect("a shape");
        assert!(doc.design().body(id).expect("the group").hole);
        assert_near(finished(&doc, id).0, 16000.0);
    }

    #[test]
    fn test_ungroup_gives_the_bodies_back_where_they_were_seen() {
        let (mut doc, id, parts) = drilled();
        doc.edit(|d| {
            let g = d.body_mut(id).expect("the group");
            g.rotation = Vec3::new(0.0, 90.0, 0.0);
            g.position = Vec3::new(0.0, 0.0, 50.0);
            g.kind = g.kind.with_size(Vec3::new(40.0, 40.0, 40.0));
        })
        .expect("valid");
        let ids = doc.edit(|d| d.ungroup(id)).expect("valid");
        assert_eq!(ids.as_deref(), Some(&parts[..]));
        let bodies = &doc.design().bodies;
        assert!(bodies
            .iter()
            .all(|b| matches!(b.kind, BodyKind::Primitive(_))));
        assert_eq!([bodies[0].hole, bodies[1].hole], [false, true]);
        assert_at(bodies[0].bounds().min, Vec3::new(-20.0, -20.0, 30.0));
        // The drill now lies along X.
        assert_at(bodies[1].bounds().size(), Vec3::new(120.0, 20.0, 20.0));
    }

    #[test]
    fn test_ungroup_keeps_a_stretched_shape_it_cannot_describe_as_a_mesh() {
        let (mut doc, id, parts) = drilled();
        doc.edit(|d| {
            let g = d.body_mut(id).expect("the group");
            g.kind = g.kind.with_size(Vec3::new(40.0, 20.0, 20.0));
            d.ungroup(id);
        })
        .expect("valid");
        let [cube, drill] = parts.map(|id| doc.design().body(id).expect("a part"));
        assert!(matches!(cube.kind, BodyKind::Primitive(_)));
        assert!(matches!(drill.kind, BodyKind::Mesh(_)));
        assert_at(cube.bounds().size(), Vec3::new(40.0, 20.0, 20.0));
        assert_at(drill.bounds().size(), Vec3::new(20.0, 10.0, 60.0));
        assert_at(drill.bounds().center(), Vec3::new(30.0, 10.0, 10.0));
    }

    #[test]
    fn test_baking_keeps_the_shape_as_one_body() {
        let (mut doc, id, _) = drilled();
        doc.edit(|d| {
            let g = d.body_mut(id).expect("the group");
            g.kind = g.kind.with_size(Vec3::new(20.0, 20.0, 10.0));
        })
        .expect("valid");
        let before = finished(&doc, id);
        doc.edit(|d| d.bake(id)).expect("valid");
        assert_eq!(doc.design().bodies.len(), 1);
        assert!(matches!(doc.design().bodies[0].kind, BodyKind::Mesh(_)));
        let after = finished(&doc, id);
        assert_near(after.0, before.0);
        assert_at(after.1.min, before.1.min);
    }

    #[test]
    fn test_mirroring_matches_the_mirrored_surface() {
        let mut shapes: Vec<BodyKind> = Primitive::DEFAULTS.map(BodyKind::Primitive).into();
        // An odd number of sides has fewer ways to be mirrored.
        shapes.push(BodyKind::Primitive(Primitive::Prism {
            radius: 10.0,
            sides: 5,
            height: 8.0,
        }));
        let mut doc = DesignDoc::default();
        let a = add(&mut doc, Primitive::DEFAULTS[6], [0.0, 0.0, 10.0], false);
        let b = add(&mut doc, cube(8.0), [12.0, 7.0, 4.0], false);
        let id = group(&mut doc, GroupOp::Join, &[a, b]).expect("a shape");
        shapes.push(doc.design().body(id).expect("the group").kind.clone());
        doc.edit(|d| d.bake(id)).expect("valid");
        shapes.push(doc.design().body(id).expect("the mesh").kind.clone());
        for kind in shapes {
            for axis in 0..3 {
                let mut body = doc.design().bodies[0].clone();
                body.kind = kind.clone();
                body.rotation = Vec3::new(20.0, -35.0, 70.0);
                let was = body.placed_mesh();
                body.mirror(axis, 0.0);
                let now = body.placed_mesh();
                // The point farthest out in any direction is where its mirror image was.
                for dir in [
                    Vec3::new(1.0, 0.3, 0.2),
                    Vec3::new(-0.4, 1.0, 0.1),
                    Vec3::new(0.2, -0.3, -1.0),
                    Vec3::new(-1.0, -0.7, 0.6),
                ] {
                    let reach = |mesh: &Mesh, dir: Vec3| {
                        let points = mesh.triangles().iter().flatten();
                        points.map(|v| v.dot(dir)).fold(f32::MIN, f32::max)
                    };
                    let (now, was) = (reach(&now, dir), reach(&was, scaled(dir, flip(axis))));
                    assert!((now - was).abs() < 1e-3, "{kind:?} axis {axis}");
                }
                assert!(RustManifold::from_mesh(&now).is_ok_and(|s| s.volume() > 0.0));
            }
        }
    }

    #[test]
    fn test_a_mirrored_group_comes_apart_mirrored() {
        let mut doc = DesignDoc::default();
        let a = add(&mut doc, Primitive::DEFAULTS[6], [0.0, 0.0, 10.0], false);
        let b = add(&mut doc, cube(8.0), [12.0, 7.0, 4.0], false);
        let id = group(&mut doc, GroupOp::Join, &[a, b]).expect("a shape");
        doc.edit(|d| {
            d.body_mut(id).expect("the group").mirror(0, 0.0);
            d.ungroup(id);
        })
        .expect("valid");
        let small = doc.design().body(b).expect("the small box").bounds();
        assert_at(small.center(), Vec3::new(-12.0, 7.0, 4.0));
        let slope = doc.design().body(a).expect("the wedge").placed_mesh();
        let highest = slope.triangles().iter().flatten().filter(|v| v.z > 19.9);
        assert!(highest.clone().count() > 0 && highest.into_iter().all(|v| v.y > 9.9));
    }

    #[test]
    fn test_a_bodys_bounds_are_those_of_its_mesh() {
        let (doc, id, _) = drilled();
        let mut design = doc.design().clone();
        let part = design
            .add_part(super::super::parts::SORTS[0])
            .expect("a part");
        let round = design.add_primitive(drill(7.0));
        let bodies = [id, part, round].map(|id| design.body(id).expect("a body").clone());
        let mut solid = bodies[0].clone();
        solid.kind = BodyKind::Mesh(Surface::centred(solid.kind.mesh()).0);
        for mut body in bodies.into_iter().chain([solid]) {
            body.position = Vec3::new(12.7, -3.1, 40.3);
            for turn in [Vec3::default(), Vec3::new(20.0, -35.0, 110.0)] {
                body.rotation = turn;
                for _ in 0..2 {
                    assert_eq!(body.bounds(), body.placed_mesh().bounds(), "{}", body.name);
                }
                // Stretched, it has another box, not the one from before.
                body.resize(scaled(body.kind.size(), Vec3::new(1.5, 1.5, 0.8)));
                assert_eq!(body.bounds(), body.placed_mesh().bounds(), "{}", body.name);
            }
        }
    }

    #[test]
    fn test_factors_keep_sizes_in_range() {
        assert_eq!(factors(EVEN, Vec3::new(-5.0, f32::NAN, 2.0)).z, 2.0);
        assert_eq!(factors(EVEN, Vec3::new(-5.0, f32::NAN, 2.0)).x, MIN_SIZE_MM);
        assert_eq!(factors(EVEN, Vec3::new(-5.0, f32::NAN, 2.0)).y, MIN_SIZE_MM);
    }

    #[test]
    fn test_a_group_takes_the_print_settings_its_solids_share() {
        use crate::settings_registry::Value;
        let mut design = Design::default();
        let ids = [0, 3, 1].map(|n| design.add_primitive(Primitive::DEFAULTS[n]));
        design.bodies[2].hole = true;
        design.bodies[0].print.set("walls", Value::Count(5));
        let own = design.bodies[0].print.clone();
        // The hole has none, and does not count.
        for (with, want) in [
            (vec![ids[0]], own.clone()),
            (vec![ids[0], ids[2]], own.clone()),
            (vec![ids[0], ids[1]], Default::default()),
        ] {
            let mut design = design.clone();
            let bodies: Vec<Body> = with
                .iter()
                .filter_map(|id| design.body(*id).cloned())
                .collect();
            let made = combine(GroupOp::Join, &bodies).expect("a shape");
            let group = design.group(&with, made).expect("a group");
            assert_eq!(design.body(group).expect("it").print, want);
            design.ungroup(group);
            assert_eq!(design.body(ids[0]).expect("back").print, own);
        }
        let array = Pattern::Line {
            count: 3,
            step: Vec3::new(30.0, 0.0, 0.0),
        };
        let array = design.repeat(ids[0], array).expect("an array");
        assert_eq!(design.body(array).expect("it").print, own);
    }

    #[test]
    fn test_ungrouping_hands_over_the_print_settings_of_the_group() {
        use crate::settings_registry::Value;
        let own = |settings: &[(&str, u32)]| {
            let mut own = Overrides::default();
            for (key, v) in settings {
                assert!(own.set(key, Value::Count(*v)));
            }
            own
        };
        let walls = |v| own(&[("walls", v)]);
        let (none, top) = (own(&[]), own(&[("top_layers", 9)]));
        // What the two solids have, what the group is given, and what they have then.
        for (had, given, want) in [
            ([&none, &none], walls(6), [walls(6), walls(6)]),
            ([&walls(5), &walls(5)], walls(6), [walls(6), walls(6)]),
            // One removed on the group is gone.
            (
                [&walls(5), &walls(5)],
                none.clone(),
                [none.clone(), none.clone()],
            ),
            // Those that differ stay when nothing was set on the group.
            ([&walls(5), &top], none.clone(), [walls(5), top.clone()]),
            (
                [&walls(5), &top],
                walls(6),
                [walls(6), own(&[("walls", 6), ("top_layers", 9)])],
            ),
        ] {
            let mut design = Design::default();
            let ids = [0, 3, 1].map(|n| design.add_primitive(Primitive::DEFAULTS[n]));
            design.bodies[2].hole = true;
            for (body, had) in design.bodies.iter_mut().zip(had) {
                body.print = had.clone();
            }
            let made = combine(GroupOp::Join, &design.bodies).expect("a shape");
            let group = design.group(&ids, made).expect("a group");
            design.body_mut(group).expect("it").print = given;
            design.ungroup(group);
            let now = |i: usize| design.body(ids[i]).expect("back").print.clone();
            assert_eq!([now(0), now(1)], want);
            assert_eq!(now(2), none, "a hole is not printed");
        }
        let mut design = Design::default();
        let id = design.add_primitive(Primitive::DEFAULTS[0]);
        let line = Pattern::Line {
            count: 3,
            step: Vec3::new(30.0, 0.0, 0.0),
        };
        let array = design.repeat(id, line).expect("an array");
        design.body_mut(array).expect("it").print = walls(6);
        design.ungroup(array);
        assert_eq!(design.bodies.len(), 3);
        assert!(design.bodies.iter().all(|b| b.print == walls(6)));
    }
}

//! Cutting a body in two at a plane, stretching the part beyond a plane, and growing or
//! shrinking a body. Each makes a group that holds the body as it was, so the numbers can
//! still be adjusted and taking the group apart brings the body back.

use super::body::Body;
use super::group::{combine, GroupOp};
use super::primitive::{within, Primitive, MAX_SIZE_MM, MIN_SIZE_MM};
use super::workplane::Workplane;
use super::{BodyId, Design};
use crate::geometry::{Bounds, Vec3};
use crate::model::{Mesh, Triangle};

/// How near a plane, in mm, a point counts as on it.
const ON_PLANE_MM: f32 = 1e-4;

/// Pulls the part of a shape beyond a plane away from it, and fills the gap with the
/// shape's section there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    /// A point on the plane, from the middle of the group's first body.
    pub through: Vec3,
    /// The direction the part goes, square to the plane; its length is 1.
    pub along: Vec3,
    /// How far, in mm.
    pub by: f32,
}

impl Stretch {
    /// Brings its numbers into their allowed ranges.
    pub fn clamped(self) -> Self {
        let place = |v: f32| within(v, -MAX_SIZE_MM, MAX_SIZE_MM, 0.0);
        let (p, along) = (self.through, self.along);
        let usable = along.length().is_finite() && along.length() > 1e-3;
        Self {
            through: Vec3::new(place(p.x), place(p.y), place(p.z)),
            along: if usable {
                along.normalized()
            } else {
                Vec3::new(0.0, 0.0, 1.0)
            },
            by: within(self.by, MIN_SIZE_MM, MAX_SIZE_MM, MIN_SIZE_MM),
        }
    }

    /// The mirror image, along X (0), Y (1) or Z (2).
    pub fn mirrored(mut self, axis: usize) -> Self {
        for v in [&mut self.through, &mut self.along] {
            *[&mut v.x, &mut v.y, &mut v.z][axis] *= -1.0;
        }
        self
    }

    /// A closed surface stretched; `from` is the middle of the group's first body.
    pub fn of(&self, mesh: &Mesh, from: Vec3) -> Mesh {
        let (base, moved) = (from + self.through, self.along * self.by);
        let height = |p: Vec3| (p - base).dot(self.along);
        let beyond = |p: Vec3| height(p) > ON_PLANE_MM;
        let mut triangles: Vec<Triangle> = Vec::with_capacity(mesh.triangles().len());
        let mut add = |t: Triangle| {
            if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] {
                triangles.push(t);
            }
        };
        for t in mesh.triangles() {
            // What the plane leaves of the triangle on both sides, and where its outline
            // goes through the plane: first up, then down.
            let (mut low, mut high) = (Vec::with_capacity(4), Vec::with_capacity(4));
            let (mut up, mut down) = (None, None);
            for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                if beyond(a) {
                    high.push(a + moved);
                } else {
                    low.push(a);
                }
                if beyond(a) == beyond(b) {
                    continue;
                }
                // Always from the low end, so both triangles at an edge get the same point.
                let (from, to) = if beyond(a) { (b, a) } else { (a, b) };
                let (under, over) = ((-height(from)).max(0.0), height(to));
                let p = from + (to - from) * (under / (under + over));
                low.push(p);
                high.push(p + moved);
                *(if beyond(a) { &mut down } else { &mut up }) = Some(p);
            }
            for part in [low, high] {
                for i in 2..part.len() {
                    add([part[0], part[i - 1], part[i]]);
                }
            }
            if let (Some(p), Some(q)) = (up, down) {
                add([q, p, p + moved]);
                add([q, p + moved, q + moved]);
            }
        }
        Mesh::new(triangles)
    }
}

/// Which side of a cut stays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Keep {
    Both,
    /// The side that the plane faces.
    Beyond,
    Before,
}

impl Design {
    /// Cuts a body at a plane and returns what is kept, set down on the plate. `around` is
    /// the box around the body, and `gap` how far the two sides are put apart.
    pub fn split(
        &mut self,
        id: BodyId,
        plane: &Workplane,
        keep: Keep,
        around: &Bounds,
        gap: f32,
    ) -> Result<Vec<BodyId>, String> {
        // On a copy, so that nothing is left half done.
        let mut design = self.clone();
        let facing = plane.normal();
        let sides: &[(BodyId, Vec3)] = match keep {
            Keep::Both => {
                let copy = design.duplicate(&[id]).pop();
                let copy = copy.ok_or("There is nothing to cut.")?;
                &[(id, facing * -1.0), (copy, facing)]
            }
            Keep::Beyond => &[(id, facing)],
            Keep::Before => &[(id, facing * -1.0)],
        };
        let base = plane.point(Vec3::default());
        let mut kept = Vec::new();
        for (id, facing) in sides {
            kept.push(design.keep_side(*id, base, *facing, around)?);
        }
        if let [first, second] = kept[..] {
            // Lying sides would land on each other, so the upper one goes to the right.
            let first = design.body(first).map(Body::bounds);
            if let (Some(first), Some(b)) = (first, design.body_mut(second)) {
                b.position = b.position
                    + if facing.z.abs() > 0.5 {
                        Vec3::new(first.max.x + gap - b.bounds().min.x, 0.0, 0.0)
                    } else {
                        Vec3::new(facing.x, facing.y, 0.0).normalized() * gap
                    };
            }
        }
        *self = design;
        Ok(kept)
    }

    /// Cuts away what is behind the plane through `base` that faces `facing`.
    fn keep_side(
        &mut self,
        id: BodyId,
        base: Vec3,
        facing: Vec3,
        around: &Bounds,
    ) -> Result<BodyId, String> {
        let body = self.body_mut(id).ok_or("There is nothing to cut.")?;
        let hole = std::mem::replace(&mut body.hole, false);
        let (title, plate, bundle) = (body.title().to_owned(), body.plate, body.bundle);
        // A block that covers everything behind the plane.
        let long = around.size().length() * 2.0 + 10.0;
        let off = (around.center() - base).dot(facing);
        let side = Workplane::facing(around.center() - facing * (off + long / 2.0), facing);
        let shape = Primitive::Box {
            x: long,
            y: long,
            z: long,
        };
        let mut block = Body::new(BodyId(self.take_id()), plate, shape);
        block.name = "Cut".into();
        block.position = side.base;
        block.rotation = side.rotation;
        block.hole = true;
        block.bundle = bundle;
        let ids = [id, block.id];
        self.bodies.push(block);
        let bodies: Vec<Body> = ids
            .iter()
            .filter_map(|id| self.body(*id).cloned())
            .collect();
        let made = combine(GroupOp::Join, &bodies)
            .map_err(|_| "The plane does not go through the shape.")?;
        let group = self.group(&ids, made).ok_or("There is nothing to cut.")?;
        if let Some(b) = self.body_mut(group) {
            b.name = title;
            b.hole = hole;
            b.position.z -= b.bounds().min.z;
        }
        Ok(group)
    }

    /// Makes a body into a group of its own that is offset or stretched, and returns the
    /// group's id. Its underside stays at the height it had.
    pub fn rework(&mut self, id: BodyId, op: GroupOp) -> Result<BodyId, String> {
        let body = self.body(id).ok_or("There is nothing to change.")?;
        let (title, low) = (body.title().to_owned(), body.bounds().min.z);
        let made = combine(op, std::slice::from_ref(body))?;
        let group = self
            .group(&[id], made)
            .ok_or("There is nothing to change.")?;
        if let Some(b) = self.body_mut(group) {
            b.name = title;
            b.position.z += low - b.bounds().min.z;
        }
        Ok(group)
    }

    /// Cuts shapes right through another one, and returns the id of the group this makes.
    /// Each goes through with the section it has at its middle, square to `along`.
    pub fn punch(
        &mut self,
        target: BodyId,
        punches: &[BodyId],
        along: Vec3,
    ) -> Result<BodyId, String> {
        let mut design = self.clone();
        let mut ids = vec![target];
        ids.extend(punches);
        let bodies = ids.iter().filter_map(|id| self.body(*id));
        let corners = bodies.map(Body::bounds).flat_map(|b| [b.min, b.max]);
        // Long enough from anywhere in the box around all of them.
        let by = Bounds::of(corners).size().length() * 2.0;
        for id in &mut ids[1..] {
            let middle = design.body(*id).map(|b| b.bounds().center());
            let stretch = Stretch {
                through: Vec3::default(),
                along,
                by,
            };
            *id = design.rework(*id, GroupOp::Stretch(stretch))?;
            if let (Some(punch), Some(middle)) = (design.body_mut(*id), middle) {
                punch.position = middle;
                punch.hole = true;
            }
        }
        let bodies: Vec<Body> = ids
            .iter()
            .filter_map(|id| design.body(*id).cloned())
            .collect();
        let made = combine(GroupOp::Join, &bodies)?;
        let group = design.group(&ids, made).ok_or("There is nothing to cut.")?;
        *self = design;
        Ok(group)
    }
}

#[cfg(test)]
mod tests {
    use super::super::body::BodyKind;
    use super::super::kernel::{is_watertight, Kernel, RustManifold};
    use super::super::place::Part;
    use super::*;

    fn at(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }

    fn volume(body: &Body) -> f64 {
        let solid = body.solid().expect("a solid");
        assert!(is_watertight(&solid.to_mesh()));
        solid.volume()
    }

    fn with(shape: Primitive) -> (Design, BodyId) {
        let mut design = Design::default();
        let id = design.add_primitive(shape);
        (design, id)
    }

    fn split(design: &mut Design, id: BodyId, plane: &Workplane, keep: Keep) -> Vec<BodyId> {
        let around = design.body(id).expect("a body").bounds();
        let made = design.split(id, plane, keep, &around, 5.0);
        made.expect("both sides")
    }

    #[test]
    fn test_a_split_cube_gives_two_closed_halves() {
        for normal in [at(0.0, 0.0, 1.0), at(1.0, 0.0, 0.0), at(0.0, -1.0, 0.0)] {
            let (mut design, id) = with(Primitive::DEFAULTS[0]);
            let plane = Workplane::facing(at(0.0, 0.0, 10.0), normal);
            let kept = split(&mut design, id, &plane, Keep::Both);
            assert_eq!(design.bodies.len(), 2);
            let halves: Vec<&Body> = kept.iter().filter_map(|id| design.body(*id)).collect();
            for half in &halves {
                assert!((volume(half) - 4000.0).abs() < 0.5, "{normal:?}");
                assert!(half.bounds().min.z.abs() < 1e-3);
                assert_eq!(half.name, "Box");
            }
            // They lie clear of each other.
            let (a, b) = (halves[0].bounds(), halves[1].bounds());
            let apart = |a: Bounds, b: Bounds| {
                (b.min.x - a.max.x)
                    .max(b.min.y - a.max.y)
                    .max(b.min.z - a.max.z)
            };
            assert!((apart(a, b).max(apart(b, a)) - 5.0).abs() < 1e-3);
            // The whole box is still in there.
            let parts = design.ungroup(kept[0]).expect("a group");
            assert!((volume(design.body(parts[0]).expect("the box")) - 8000.0).abs() < 0.5);
        }
    }

    #[test]
    fn test_a_slanted_cut_of_a_mesh_keeps_the_side_asked_for() {
        let (mut design, id) = with(Primitive::DEFAULTS[1]);
        let whole = volume(&design.bodies[0]);
        let id = design.rework(id, GroupOp::Join).expect("a group");
        design.bake(id);
        assert!(matches!(design.bodies[0].kind, BodyKind::Mesh(_)));
        design.bodies[0].rotation = at(0.0, 30.0, 10.0);
        let plane = Workplane::facing(at(3.0, 2.0, 12.0), at(1.0, 2.0, 2.0).normalized());
        let mut other = design.clone();
        let upper = split(&mut design, id, &plane, Keep::Beyond);
        let lower = split(&mut other, id, &plane, Keep::Before);
        let upper = volume(design.body(upper[0]).expect("a side"));
        let lower = volume(other.body(lower[0]).expect("a side"));
        assert!(upper < lower && upper > 100.0);
        assert!((upper + lower - whole).abs() < 0.5);
    }

    #[test]
    fn test_a_cut_beside_the_shape_changes_nothing() {
        let (mut design, id) = with(Primitive::DEFAULTS[0]);
        let before = design.clone();
        let around = design.bodies[0].bounds();
        let plane = Workplane::facing(at(0.0, 0.0, 30.0), at(0.0, 0.0, 1.0));
        let made = design.split(id, &plane, Keep::Both, &around, 5.0);
        assert!(made.is_err_and(|e| e.contains("go through")));
        assert!(design == before);
    }

    #[test]
    fn test_stretching_moves_one_end() {
        // A tube, so that the section has a hole in it.
        let tube = Primitive::Tube {
            outer: 10.0,
            inner: 5.0,
            height: 20.0,
        };
        for shape in [Primitive::DEFAULTS[0], tube, Primitive::DEFAULTS[3]] {
            let (mut design, id) = with(shape);
            let before = design.bodies[0].bounds();
            let whole = volume(&design.bodies[0]);
            let stretch = Stretch {
                through: at(0.0, 0.0, 2.0),
                along: at(0.0, 0.0, 1.0),
                by: 7.0,
            };
            let id = design
                .rework(id, GroupOp::Stretch(stretch))
                .expect("a shape");
            let body = design.body_mut(id).expect("the group");
            let after = body.bounds();
            assert!((after.min - before.min).length() < 1e-3);
            assert!((after.max - before.max - at(0.0, 0.0, 7.0)).length() < 1e-3);
            let section = (volume(body) - whole) / 7.0;
            body.set_amount(14.0).expect("a shape");
            assert!((volume(body) - whole - section * 14.0).abs() < 0.5);
            assert!((body.bounds().min - before.min).length() < 1e-3);
            assert_eq!(body.amount(), Some(14.0));
            body.mirror(2, 0.0);
            assert!((body.bounds().size().z - before.size().z - 14.0).abs() < 1e-3);
            body.set_amount(1.0).expect("a shape");
            assert!((body.bounds().size().z - before.size().z - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn test_offsetting_changes_every_side() {
        let (design, id) = with(Primitive::DEFAULTS[0]);
        for (by, long) in [(2.0, 24.0), (-3.0, 14.0)] {
            let mut design = design.clone();
            let id = design.rework(id, GroupOp::Offset(by)).expect("a shape");
            let body = design.body(id).expect("the group");
            assert!((body.bounds().size() - at(long, long, long)).length() < 1e-2);
            assert!(body.bounds().min.z.abs() < 1e-3);
            assert!(volume(body) > 0.9 * f64::from(long).powi(3));
        }
        // Too much, and a mesh.
        for by in [-10.0, -14.0] {
            let made = design.clone().rework(id, GroupOp::Offset(by));
            assert!(made.is_err(), "{by}");
        }
        let mut mesh = design.clone();
        let id = mesh.rework(id, GroupOp::Join).expect("a group");
        mesh.bake(id);
        assert!(mesh.rework(id, GroupOp::Offset(1.0)).is_err());
    }

    #[test]
    fn test_a_hull_wraps_what_is_selected() {
        let (mut design, _) = with(Primitive::DEFAULTS[0]);
        design.add_primitive(Primitive::DEFAULTS[0]);
        design.bodies[1].position.x = 60.0;
        let ids: Vec<BodyId> = design.bodies.iter().map(|b| b.id).collect();
        let made = combine(GroupOp::Hull, &design.bodies).expect("a hull");
        let id = design.group(&ids, made).expect("a group");
        let body = design.body(id).expect("the group");
        assert!((volume(body) - 80.0 * 400.0).abs() < 0.5);
        assert_eq!(body.bounds().size(), at(80.0, 20.0, 20.0));
        // Parts are lined up by their sides as before.
        let to = Bounds::of([at(0.0, 0.0, 0.0), at(1.0, 1.0, 1.0)]);
        let by =
            super::super::place::align(&body.bounds(), &to, super::super::snap::Axis::X, Part::Low);
        assert!((by.x - 10.0).abs() < 1e-3);
    }

    #[test]
    fn test_a_punch_goes_right_through() {
        let (mut design, target) = with(Primitive::DEFAULTS[0]);
        let punch = design.add_primitive(Primitive::Box {
            x: 4.0,
            y: 5.0,
            z: 1.0,
        });
        design.bodies[1].position = at(3.0, 2.0, 25.0);
        let id = design.punch(target, &[punch], at(0.0, 0.0, 1.0));
        let id = id.expect("a shape");
        let body = design.body(id).expect("the group");
        assert!((volume(body) - (8000.0 - 4.0 * 5.0 * 20.0)).abs() < 0.5);
        assert_eq!(body.bounds().size(), at(20.0, 20.0, 20.0));
    }

    #[test]
    fn test_an_adapter_leads_from_one_pipe_to_another() {
        let tube = |outer: f32, inner: f32| Primitive::Tube {
            outer,
            inner,
            height: 10.0,
        };
        let (mut design, _) = with(tube(20.0, 18.0));
        design.add_primitive(tube(10.0, 8.0));
        let apart = combine(GroupOp::Adapter, &design.bodies);
        assert!(apart.is_err_and(|e| e.contains("above the other")));
        design.bodies[1].position = at(0.0, 0.0, 35.0);
        let pipes: f64 = design.bodies.iter().map(volume).sum();
        let made = combine(GroupOp::Adapter, &design.bodies).expect("an adapter");
        let ids: Vec<BodyId> = design.bodies.iter().map(|b| b.id).collect();
        let id = design.group(&ids, made).expect("a group");
        let body = design.body(id).expect("the group");
        // Two cut-off cones, 20 mm high.
        let cone = |a: f64, b: f64| std::f64::consts::PI / 3.0 * 20.0 * (a * a + a * b + b * b);
        let piece = cone(20.0, 10.0) - cone(18.0, 8.0);
        assert!((volume(body) - pipes - piece).abs() < piece * 0.01);
        // A box on a cylinder has no passage.
        let (mut design, _) = with(Primitive::DEFAULTS[1]);
        design.add_primitive(Primitive::DEFAULTS[0]);
        design.bodies[1].position.z = 40.0;
        let made = combine(GroupOp::Adapter, &design.bodies).expect("an adapter");
        assert_eq!(made.size().z, 50.0);
        design.bodies[1] = Body::new(
            design.bodies[1].id,
            design.bodies[1].plate,
            Primitive::Sphere { radius: 5.0 },
        );
        design.bodies[1].position.z = 40.0;
        let made = combine(GroupOp::Adapter, &design.bodies);
        assert!(made.is_err_and(|e| e.contains("flat face")));
    }

    #[test]
    fn test_simplifying_keeps_the_size_and_the_rims() {
        let (mut design, id) = with(Primitive::DEFAULTS[4]);
        let before = design.bodies[0].solid().expect("a tube").to_mesh();
        let id = design.rework(id, GroupOp::Simplify(0.1)).expect("a shape");
        let body = design.body(id).expect("the group");
        let after = body.solid().expect("a solid").to_mesh();
        assert!(is_watertight(&after));
        assert!(after.triangles().len() * 2 < before.triangles().len());
        // Every point there was is still near an edge of the new shape.
        let edges = || {
            let of = |t: &Triangle| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])];
            after.triangles().iter().flat_map(of)
        };
        let off = |p: &Vec3| {
            let to = |(a, b): (Vec3, Vec3)| {
                let share = (*p - a).dot(b - a) / (b - a).dot(b - a);
                (a + (b - a) * share.clamp(0.0, 1.0) - *p).length()
            };
            edges().map(to).fold(f32::MAX, f32::min)
        };
        let most = before
            .triangles()
            .iter()
            .flatten()
            .map(off)
            .fold(0.0, f32::max);
        assert!(most < 0.1, "{most}");
        // With no room, only what lies flat is simplified.
        let mut body = body.clone();
        body.set_amount(0.0).expect("a shape");
        assert_eq!(body.amount(), Some(0.0));
    }

    /// Exact shapes agree, so that edges of the result can be picked.
    #[test]
    fn test_the_exact_shape_is_the_same() {
        let stretch = Stretch {
            through: at(2.0, 0.0, 0.0),
            along: at(1.0, 0.0, 0.0),
            by: 6.0,
        };
        let ops = [GroupOp::Stretch(stretch), GroupOp::Offset(1.5)];
        for shape in [Primitive::DEFAULTS[0], Primitive::DEFAULTS[4]] {
            for op in ops {
                let (mut design, id) = with(shape);
                let id = design.rework(id, op).expect("a shape");
                let body = design.body(id).expect("the group");
                let exact = super::super::exact::mesh(body).expect("an exact shape");
                let exact = RustManifold::from_mesh(&exact).expect("closed").volume();
                assert!(
                    (exact / volume(body) - 1.0).abs() < 2e-3,
                    "{shape:?} {op:?}"
                );
            }
        }
    }
}

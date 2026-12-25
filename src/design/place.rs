//! Puts bodies in place: against a face, on the plate, or in line with each other.

use super::body::Body;
use super::snap::Axis;
use super::workplane::Face;
use crate::geometry::{Bounds, Vec3};
use crate::model::{rotation_towards, Triangle};

/// A face that slopes more steeply than this (the upward part of its direction) is a wall:
/// a body is put beside it rather than on top.
const WALL: f32 = 0.1;

/// How far to move shapes so that they rest on a face without being turned. The middle of
/// the box around them goes over `point`, and they touch the face from outside; with
/// `sink`, they go into it until their far side is level with it. `None` without shapes.
pub fn set_down(shapes: &[&[Triangle]], point: Vec3, normal: Vec3, sink: bool) -> Option<Vec3> {
    let points = || shapes.iter().flat_map(|s| s.iter().flatten());
    let bounds = Bounds::of(points().copied());
    if !bounds.is_valid() {
        return None;
    }
    let to_middle = point - bounds.center();
    let past = |p: &Vec3| (*p + to_middle - point).dot(normal);
    let past = if sink {
        points().map(past).fold(f32::MIN, f32::max)
    } else {
        points().map(past).fold(f32::MAX, f32::min)
    };
    // On a slope the body goes straight up or down, so that it stays over the point.
    let back = if normal.z > WALL {
        Vec3::new(0.0, 0.0, -past / normal.z)
    } else {
        normal * -past
    };
    Some(to_middle + back)
}

/// Turns a body so that its side facing `normal` faces down, and stands it on the plate.
pub fn lay_down(body: &mut Body, normal: Vec3) {
    body.rotation = rotation_towards(body.rotation, normal, Vec3::new(0.0, 0.0, -1.0));
    body.position.z -= body.bounds().min.z;
}

/// Which part of the boxes around bodies is brought in line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// The left, front or bottom side.
    Low,
    Middle,
    /// The right, back or top side.
    High,
}

/// How far to move what is in the box `from` along `axis` to bring it in line with `to`.
pub fn align(from: &Bounds, to: &Bounds, axis: Axis, part: Part) -> Vec3 {
    let at = |b: &Bounds| match part {
        Part::Low => axis.of(b.min),
        Part::Middle => axis.of(b.center()),
        Part::High => axis.of(b.max),
    };
    axis.unit() * (at(to) - at(from))
}

/// Turns and moves a body so that its face lies against `target`, `gap` mm away from it.
/// With `centred`, the middles of the two faces also meet.
pub fn face_to_face(body: &mut Body, face: &Face, target: &Face, gap: f32, centred: bool) {
    let against = target.normal * -1.0;
    let turn = rotation_towards(Vec3::default(), face.normal, against);
    body.rotation = rotation_towards(body.rotation, face.normal, against);
    let middle = body.position + (face.middle - body.position).turned(turn);
    let to_middle = target.middle - middle;
    let straight = target.normal * to_middle.dot(target.normal);
    let by = if centred { to_middle } else { straight };
    body.position = body.position + by + target.normal * gap;
}

#[cfg(test)]
mod tests {
    use super::super::primitive::Primitive;
    use super::super::Design;
    use super::*;

    fn block(x: f32, y: f32, z: f32) -> Body {
        let mut design = Design::default();
        let id = design.add_primitive(Primitive::Box { x, y, z });
        design.body(id).expect("the body").clone()
    }

    fn turned_box() -> Body {
        let mut body = block(30.0, 20.0, 10.0);
        body.rotation = Vec3::new(30.0, 40.0, 10.0);
        body.position = Vec3::new(5.0, -8.0, 40.0);
        body
    }

    /// The nearest and farthest a body reaches in front of a face.
    fn reach(body: &Body, face: &Face) -> (f32, f32) {
        let mesh = body.placed_mesh();
        let past = mesh.triangles().iter().flatten();
        let past = past.map(|p| (*p - face.middle).dot(face.normal));
        past.fold((f32::MAX, f32::MIN), |(low, high), d| {
            (low.min(d), high.max(d))
        })
    }

    #[test]
    fn test_a_body_touches_each_face_it_is_set_down_on() {
        let target = turned_box().placed_mesh();
        for i in 0..target.triangles().len() {
            let face = Face::of(target.triangles(), i).expect("a face");
            for sink in [false, true] {
                let mut body = block(8.0, 6.0, 12.0);
                let mesh = body.placed_mesh();
                let by = set_down(&[mesh.triangles()], face.middle, face.normal, sink);
                body.position = body.position + by.expect("a move");
                let (near, far) = reach(&body, &face);
                let touching = if sink { far } else { near };
                assert!(touching.abs() < 1e-3, "face {i}, {sink}: {near} {far}");
                assert_eq!(body.rotation, Vec3::default());
            }
        }
    }

    #[test]
    fn test_boxes_are_brought_in_line_by_each_part() {
        let (still, moving) = (turned_box(), block(8.0, 6.0, 12.0));
        let to = still.bounds();
        for axis in Axis::ALL {
            for part in [Part::Low, Part::Middle, Part::High] {
                let mut body = moving.clone();
                let by = align(&body.bounds(), &to, axis, part);
                body.position = body.position + by;
                let b = body.bounds();
                let off = match part {
                    Part::Low => b.min - to.min,
                    Part::Middle => b.center() - to.center(),
                    Part::High => b.max - to.max,
                };
                assert!(axis.of(off).abs() < 1e-3, "{axis:?} {part:?}: {off:?}");
                assert_eq!(by, axis.unit() * axis.of(by));
            }
        }
    }

    #[test]
    fn test_any_two_faces_can_be_put_against_each_other() {
        let still = turned_box().placed_mesh();
        let mut start = block(12.0, 9.0, 7.0);
        start.rotation = Vec3::new(-20.0, 15.0, 80.0);
        let mesh = start.placed_mesh();
        for i in 0..still.triangles().len() {
            let target = Face::of(still.triangles(), i).expect("a face");
            for j in 0..mesh.triangles().len() {
                let face = Face::of(mesh.triangles(), j).expect("a face");
                for centred in [false, true] {
                    let mut body = start.clone();
                    face_to_face(&mut body, &face, &target, 0.4, centred);
                    let now = Face::of(body.placed_mesh().triangles(), j).expect("a face");
                    let (near, _) = reach(&body, &target);
                    assert!((near - 0.4).abs() < 5e-3, "{i} {j}: {near}");
                    assert!(now.normal.dot(target.normal) < -0.999_99);
                    let apart = (now.middle - target.middle).length();
                    assert!(!centred || (apart - 0.4).abs() < 5e-3, "{apart}");
                }
            }
        }
    }

    #[test]
    fn test_sinking_puts_the_top_level_with_the_face() {
        let body = block(8.0, 6.0, 12.0);
        let mesh = body.placed_mesh();
        let point = Vec3::new(3.0, 4.0, 20.0);
        let up = Vec3::new(0.0, 0.0, 1.0);
        let by = |sink| set_down(&[mesh.triangles()], point, up, sink).expect("a move");
        assert!((by(false) - Vec3::new(3.0, 4.0, 20.0)).length() < 1e-4);
        assert!((by(true) - Vec3::new(3.0, 4.0, 8.0)).length() < 1e-4);
        assert!(set_down(&[], point, up, false).is_none());
    }

    #[test]
    fn test_each_face_of_a_turned_box_can_be_laid_on_the_plate() {
        let faces = turned_box().placed_mesh().triangles().len();
        for i in 0..faces {
            let mut body = turned_box();
            let face = Face::of(body.placed_mesh().triangles(), i).expect("a face");
            lay_down(&mut body, face.normal);
            let laid = body.placed_mesh().triangles()[i];
            assert!(laid.iter().all(|p| p.z.abs() < 5e-3), "face {i}: {laid:?}");
            assert_eq!((body.position.x, body.position.y), (5.0, -8.0));
        }
    }
}

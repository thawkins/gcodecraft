//! The Design view's handles: which ones a tool offers, and what dragging one, or the body
//! itself, does to a body. It works on copies; the caller puts the result in the design.

use super::body::{Body, BodyKind};
use crate::geometry::{Bounds, Vec3};
use crate::gizmo::{self, Frame, Handle, Tool};
use crate::view3d::Camera;
use eframe::egui::{Modifiers, Pos2, Rect};

/// The tools the Design view has so far.
pub const TOOLS: [Tool; 3] = [Tool::Move, Tool::Scale, Tool::Rotate];
/// A ring turns a body in steps of this many degrees.
const TURN_STEP: f32 = 15.0;
/// Moves and sizes change in steps of this many mm.
const LENGTH_STEP: f32 = 0.1;

/// The handles a tool offers for a body: Prepare's, with an upright arrow and a handle on
/// each side added.
pub fn handles(tool: Tool) -> Vec<Handle> {
    let mut handles = gizmo::handles(tool);
    match tool {
        Tool::Move => handles.push(Handle::MoveZ),
        Tool::Scale => handles.extend((0..6).map(Handle::ScaleSide)),
        Tool::Rotate | Tool::Face => {}
    }
    handles
}

/// Where a tool's handles sit: around the finished shape, or, for sizes, turned with the
/// body so that they line up with its own measurements.
pub fn frame(tool: Tool, body: &Body, bounds: &Bounds) -> Frame {
    match tool {
        Tool::Scale => own_frame(body),
        Tool::Move | Tool::Rotate | Tool::Face => Frame::from(bounds),
    }
}

fn own_frame(body: &Body) -> Frame {
    let BodyKind::Primitive(shape) = &body.kind;
    Frame {
        center: body.position,
        size: shape.size(),
        rotation: body.rotation,
    }
}

/// What the mouse took hold of.
#[derive(Clone, Copy, Debug)]
pub enum Grip {
    /// The body itself, at this height above the plate: it slides level.
    Body { height: f32 },
    /// A handle of the box shown around the body.
    Handle(Handle, Frame),
}

impl Grip {
    /// Whether dragging it moves the body without changing its size or turn.
    pub fn moves(&self) -> bool {
        matches!(
            self,
            Self::Body { .. } | Self::Handle(Handle::MoveX | Handle::MoveY | Handle::MoveZ, _)
        )
    }
}

/// A body being dragged. Every step starts again from the body as it was, so nothing
/// builds up along the way.
#[derive(Clone, Debug)]
pub struct Drag {
    pub body: Body,
    pub grip: Grip,
    /// Where the mouse button went down.
    pub from: Pos2,
}

impl Drag {
    /// The body with the mouse now at `at`; `None` when that says nothing useful, such as
    /// a point above the horizon. Shift keeps a move or size to one direction. Ctrl swaps
    /// between sizing evenly and one direction at a time, and lets a turn stop anywhere.
    /// Alt leaves out the steps.
    pub fn to(&self, cam: &Camera, rect: Rect, at: Pos2, keys: Modifiers) -> Option<Body> {
        let step = |v: f32| match keys.alt {
            true => v,
            false => (v / LENGTH_STEP).round() * LENGTH_STEP,
        };
        // How far the mouse went along a line through `origin`.
        let along = |origin: Vec3, dir: Vec3| {
            let travel = |p: Pos2| gizmo::along_line(cam, rect, origin, dir, p);
            Some(step(travel(at)? - travel(self.from)?))
        };
        let mut body = self.body.clone();
        let (handle, frame) = match self.grip {
            Grip::Body { height } => {
                let on_level = |p: Pos2| cam.level_point(p, rect, height);
                let mut by = on_level(at)? - on_level(self.from)?;
                if keys.shift {
                    keep_larger(&mut by.x, &mut by.y);
                }
                body.position = body.position + Vec3::new(step(by.x), step(by.y), 0.0);
                return Some(body);
            }
            Grip::Handle(handle, frame) => (handle, frame),
        };
        match handle {
            Handle::MoveX | Handle::MoveY | Handle::MoveZ => {
                let dir = handle.direction();
                body.position = body.position + dir * along(frame.center, dir)?;
            }
            Handle::RotateX | Handle::RotateY | Handle::RotateZ => {
                let (center, _) = cam.project(frame.center, rect)?;
                let angle = |p: Pos2| gizmo::screen_angle(center, p);
                let mut turn = gizmo::ring_turn(cam, handle, angle(self.from), angle(at));
                if !keys.command && !keys.alt {
                    turn = (turn / TURN_STEP).round() * TURN_STEP;
                }
                body.rotation = gizmo::turned_by(body.rotation, handle, turn);
            }
            Handle::ScaleCorner(_) if !keys.command && !keys.shift => {
                let (center, _) = cam.project(frame.center, rect)?;
                resize_evenly(&mut body, gizmo::scale_ratio(center, self.from, at));
            }
            Handle::ScaleCorner(_) => {
                let side = handle.direction();
                let corner = frame.point(side);
                let (x, y) = (frame.axis(0) * side.x, frame.axis(1) * side.y);
                let up = x.cross(y);
                let on_face = |p: Pos2| gizmo::plane_point(cam, rect, corner, up, p);
                let by = on_face(at)? - on_face(self.from)?;
                let (mut dx, mut dy) = (step(by.dot(x)), step(by.dot(y)));
                if keys.shift {
                    keep_larger(&mut dx, &mut dy);
                }
                resize(&mut body, frame.size + Vec3::new(dx, dy, 0.0), side);
            }
            Handle::ScaleSide(_) => {
                let side = handle.direction();
                let grown = along(frame.point(side), side.turned(frame.rotation))?;
                let length = frame.size.dot(side).abs();
                if keys.command {
                    resize_evenly(&mut body, (length + grown) / length);
                } else {
                    let by = Vec3::new(side.x.abs(), side.y.abs(), side.z.abs()) * grown;
                    resize(&mut body, frame.size + by, side);
                }
            }
        }
        body.clamp();
        Some(body)
    }
}

/// Sets the smaller of two distances to 0.
fn keep_larger(a: &mut f32, b: &mut f32) {
    if a.abs() >= b.abs() {
        *b = 0.0;
    } else {
        *a = 0.0;
    }
}

/// Gives the body this size, growing towards `side` (-1, 0 or 1 in each of its own
/// directions) so that its other side stays where it is.
fn resize(body: &mut Body, size: Vec3, side: Vec3) {
    let BodyKind::Primitive(shape) = &mut body.kind;
    let before = shape.size();
    *shape = shape.with_size(size);
    let grown = shape.size() - before;
    let shift = Vec3::new(grown.x * side.x, grown.y * side.y, grown.z * side.z) * 0.5;
    body.position = body.position + shift.turned(body.rotation);
}

/// Makes the body `ratio` times its size in every direction about its middle, then sets
/// it back to the height its underside had, so that it stays on what it stands on.
fn resize_evenly(body: &mut Body, ratio: f32) {
    let BodyKind::Primitive(shape) = &mut body.kind;
    let before = shape.mesh();
    *shape = shape.with_size(shape.size() * ratio);
    let lowest = |mesh: crate::model::Mesh| {
        let heights = mesh.triangles.into_iter().flatten();
        heights
            .map(|v| v.turned(body.rotation).z)
            .fold(f32::INFINITY, f32::min)
    };
    body.position.z += lowest(before) - lowest(shape.mesh());
}

#[cfg(test)]
mod tests {
    use super::super::primitive::Primitive;
    use super::super::{Design, DesignDoc};
    use super::*;
    use eframe::egui::vec2;

    fn view() -> (Camera, Rect) {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
        (Camera::for_plate(220.0, 220.0), rect)
    }

    fn body(shape: Primitive) -> Body {
        let mut design = Design::default();
        let id = design.add_primitive(shape);
        design.body(id).expect("the body").clone()
    }

    fn block() -> Body {
        body(Primitive::DEFAULTS[0])
    }

    fn size(body: &Body) -> Vec3 {
        let BodyKind::Primitive(shape) = &body.kind;
        shape.size()
    }

    /// Drags `handle` so that the point `from` under the mouse goes to `to`.
    fn drag(body: &Body, handle: Handle, from: Vec3, to: Vec3, keys: Modifiers) -> Body {
        let (cam, rect) = view();
        let at = |p: Vec3| cam.project(p, rect).expect("in view").0;
        let drag = Drag {
            body: body.clone(),
            grip: Grip::Handle(handle, own_frame(body)),
            from: at(from),
        };
        drag.to(&cam, rect, at(to), keys).expect("a result")
    }

    fn near(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 0.06
    }

    #[test]
    fn test_arrows_move_along_one_direction() {
        let b = block();
        let c = b.position;
        for handle in [Handle::MoveX, Handle::MoveY, Handle::MoveZ] {
            let dir = handle.direction();
            let moved = drag(&b, handle, c + dir * 20.0, c + dir * 45.0, Modifiers::NONE);
            assert!(near(moved.position, c + dir * 25.0), "{handle:?}");
        }
    }

    #[test]
    fn test_a_dragged_body_slides_level_and_shift_keeps_it_to_one_direction() {
        let (cam, rect) = view();
        let at = |p: Vec3| cam.project(p, rect).expect("in view").0;
        let start = Vec3::new(3.0, -10.0, 15.0);
        let drag = Drag {
            body: block(),
            grip: Grip::Body { height: 15.0 },
            from: at(start),
        };
        let to = |keys| {
            let moved = drag.to(&cam, rect, at(start + Vec3::new(30.0, 12.0, 0.0)), keys);
            moved.expect("a result").position
        };
        assert!(near(to(Modifiers::NONE), Vec3::new(30.0, 12.0, 10.0)));
        assert!(near(to(Modifiers::SHIFT), Vec3::new(30.0, 0.0, 10.0)));
    }

    #[test]
    fn test_a_side_handle_sizes_one_direction_and_leaves_the_other_side() {
        let b = block();
        let side = Vec3::new(10.0, 0.0, 10.0);
        let to = side + Vec3::new(8.0, 0.0, 0.0);
        let wider = drag(&b, Handle::ScaleSide(1), side, to, Modifiers::NONE);
        assert!(near(size(&wider), Vec3::new(28.0, 20.0, 20.0)));
        assert!(near(wider.position, Vec3::new(4.0, 0.0, 10.0)));
        // With Ctrl it sizes evenly, and the box still stands on the plate.
        let even = drag(&b, Handle::ScaleSide(1), side, to, Modifiers::COMMAND);
        assert!(near(size(&even), Vec3::new(28.0, 28.0, 28.0)));
        assert!(near(even.position, Vec3::new(0.0, 0.0, 14.0)));
    }

    #[test]
    fn test_a_side_handle_of_a_turned_body_follows_the_body() {
        let mut b = block();
        b.rotation = Vec3::new(0.0, 0.0, 90.0);
        // Its own X now points to the back of the plate.
        let side = Vec3::new(0.0, 10.0, 10.0);
        let to = side + Vec3::new(0.0, 6.0, 0.0);
        let longer = drag(&b, Handle::ScaleSide(1), side, to, Modifiers::NONE);
        assert!(near(size(&longer), Vec3::new(26.0, 20.0, 20.0)));
        assert!(near(longer.position, Vec3::new(0.0, 3.0, 10.0)));
    }

    #[test]
    fn test_a_corner_sizes_evenly_and_ctrl_sizes_two_directions_apart() {
        let b = block();
        let corner = Vec3::new(10.0, -10.0, 20.0);
        let handle = Handle::ScaleCorner(5);
        let to = corner + Vec3::new(9.0, -4.0, 0.0);
        let even = drag(&b, handle, corner, to, Modifiers::NONE);
        let s = size(&even);
        assert!(s.x > 21.0 && near(s, Vec3::new(s.x, s.x, s.x)), "{s:?}");
        assert!((even.position.z - s.z / 2.0).abs() < 1e-3);
        let apart = drag(&b, handle, corner, to, Modifiers::COMMAND);
        assert!(near(size(&apart), Vec3::new(29.0, 24.0, 20.0)));
        assert!(near(apart.position, Vec3::new(4.5, -2.0, 10.0)));
        let locked = drag(&b, handle, corner, to, Modifiers::SHIFT);
        assert!(near(size(&locked), Vec3::new(29.0, 20.0, 20.0)));
    }

    #[test]
    fn test_round_shapes_stay_round() {
        let b = body(Primitive::DEFAULTS[1]);
        let side = Vec3::new(10.0, 0.0, 10.0);
        let to = side + Vec3::new(5.0, 0.0, 0.0);
        let wider = drag(&b, Handle::ScaleSide(1), side, to, Modifiers::NONE);
        assert!(near(size(&wider), Vec3::new(25.0, 25.0, 20.0)));
    }

    #[test]
    fn test_sizes_never_reach_zero() {
        let side = Vec3::new(10.0, 0.0, 10.0);
        let to = Vec3::new(-60.0, 0.0, 10.0);
        for keys in [Modifiers::NONE, Modifiers::COMMAND] {
            let b = drag(&block(), Handle::ScaleSide(1), side, to, keys);
            assert!(size(&b).x > 0.0 && b.position.x.is_finite(), "{b:?}");
        }
    }

    #[test]
    fn test_rings_turn_in_steps_unless_ctrl_is_held() {
        let b = block();
        let on_ring = |degrees: f32| {
            b.position + Vec3::new(30.0, 0.0, 0.0).turned(Vec3::new(0.0, 0.0, degrees))
        };
        let turn = |keys| drag(&b, Handle::RotateZ, on_ring(-60.0), on_ring(-10.0), keys);
        let stepped = turn(Modifiers::NONE).rotation.z;
        assert!((stepped / TURN_STEP).fract().abs() < 1e-3 && stepped > 0.0);
        let free = turn(Modifiers::COMMAND).rotation.z;
        assert!((free - stepped).abs() < 8.0 && (free / TURN_STEP).fract().abs() > 1e-3);
    }

    #[test]
    fn test_a_copy_keeps_everything_but_the_id() {
        let mut doc = DesignDoc::default();
        let (a, copy) = doc
            .edit(|d| {
                let a = d.add_primitive(Primitive::DEFAULTS[2]);
                (a, d.duplicate(a).expect("the body"))
            })
            .expect("valid");
        assert_ne!(a, copy);
        let [first, second] = [a, copy].map(|id| doc.design().body(id).expect("a body").clone());
        assert_eq!(Body { id: a, ..second }, first);
    }
}

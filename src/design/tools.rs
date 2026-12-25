//! The Design view's handles: which ones a tool offers, and what dragging one, or the body
//! itself, does to a body. It works on copies; the caller puts the result in the design.

use super::body::{Body, BodyKind};
use super::primitive::Primitive;
use super::snap::{Axis, Guide, Targets};
use super::workplane::Workplane;
use crate::geometry::{Bounds, Vec3};
use crate::gizmo::{self, Frame, Handle, Tool};
use crate::model;
use crate::view3d::Camera;
use eframe::egui::{Modifiers, Pos2, Rect};

/// The tools the Design view has so far.
pub const TOOLS: [Tool; 11] = [
    Tool::Move,
    Tool::Scale,
    Tool::Rotate,
    Tool::Face,
    Tool::Workplane,
    Tool::Align,
    Tool::Measure,
    Tool::Edges,
    Tool::Draw,
    Tool::Sketch,
    Tool::Paint,
];
/// A ring turns a body in steps of this many degrees.
const TURN_STEP: f32 = 15.0;

/// The handles a tool offers for one body or for several together: Prepare's, with an
/// upright arrow added and, for one body, a handle on each side.
pub fn handles(tool: Tool, several: bool) -> Vec<Handle> {
    let mut handles = gizmo::handles(tool);
    match tool {
        Tool::Move => handles.push(Handle::MoveZ),
        Tool::Scale if !several => handles.extend((0..6).map(Handle::ScaleSide)),
        Tool::Scale
        | Tool::Rotate
        | Tool::Face
        | Tool::Workplane
        | Tool::Align
        | Tool::Measure
        | Tool::Edges
        | Tool::Sketch
        | Tool::Paint
        | Tool::Draw => {}
    }
    handles
}

/// Where a tool's handles sit: around the finished shape, or, for sizes, turned with the
/// body so that they line up with its own measurements. With `own_axes`, the handles that
/// move and turn it are along the body's own directions too.
pub fn frame(tool: Tool, body: &Body, bounds: &Bounds, own_axes: bool) -> Frame {
    match tool {
        Tool::Move | Tool::Rotate if own_axes => own_frame(body),
        Tool::Scale => own_frame(body),
        Tool::Rotate => Frame {
            pivot: body.pivot_point(),
            ..Frame::from(bounds)
        },
        Tool::Move
        | Tool::Face
        | Tool::Workplane
        | Tool::Align
        | Tool::Measure
        | Tool::Edges
        | Tool::Sketch
        | Tool::Paint
        | Tool::Draw => Frame::from(bounds),
    }
}

fn own_frame(body: &Body) -> Frame {
    Frame {
        center: body.position,
        size: body.kind.size(),
        rotation: body.rotation,
        pivot: body.pivot_point(),
    }
}

/// A box standing in for several bodies dragged together, which fills `bounds`.
pub fn stand_in(bodies: &[Body], bounds: &Bounds) -> Option<Body> {
    let size = bounds.size();
    Some(Body {
        position: bounds.center(),
        rotation: Vec3::default(),
        pivot: Vec3::default(),
        features: Vec::new(),
        paint: Vec::new(),
        kind: BodyKind::Primitive(Primitive::Box {
            x: size.x,
            y: size.y,
            z: size.z,
        }),
        ..bodies.first()?.clone()
    })
}

/// The body after it went along with the box it is in, which was `from` and is now `to`.
fn carried(body: &Body, from: &Body, to: &Body) -> Body {
    let mut body = body.clone();
    let by = to.kind.size().x / from.kind.size().x;
    let mut lift = Vec3::default();
    if by != 1.0 {
        let wanted = body.kind.size() * by;
        body.kind = body.kind.with_size(wanted);
        if let BodyKind::Relief(_) = body.kind {
            // It gets lighter or darker with its size, and has a least height.
            let taller = body.kind.size().z - wanted.z;
            lift = Vec3::new(0.0, 0.0, taller / 2.0 * standing(&body)).turned(body.rotation);
        }
    }
    let from_middle = (body.position - from.position) * by + lift;
    body.position = to.position + from_middle.turned(to.rotation);
    if to.rotation != Vec3::default() {
        body.rotation = model::rotation_inside(to.rotation, body.rotation);
    }
    body.clamp();
    body
}

/// What the mouse took hold of.
#[derive(Clone, Copy, Debug)]
pub enum Grip {
    /// The body itself, at this point of it. It slides in these two directions, which are
    /// square to each other.
    Body { at: Vec3, along: [Vec3; 2] },
    /// A handle of the box shown around the body.
    Handle(Handle, Frame),
}

impl Grip {
    /// The body itself, sliding along the workplane or the plate, whose upper side faces
    /// `up`.
    pub fn on_plane(at: Vec3, up: Vec3) -> Self {
        let plane = Workplane::facing(at, up);
        Self::Body {
            at,
            along: [plane.axis(0), plane.axis(1)],
        }
    }

    /// The body itself, sliding along its own X and Y.
    pub fn on_own_axes(at: Vec3, body: &Body) -> Self {
        let frame = own_frame(body);
        Self::Body {
            at,
            along: [frame.axis(0), frame.axis(1)],
        }
    }

    /// Whether dragging it moves the body without changing its size or turn.
    pub fn moves(&self) -> bool {
        matches!(
            self,
            Self::Body { .. } | Self::Handle(Handle::MoveX | Handle::MoveY | Handle::MoveZ, _)
        )
    }
}

/// Bodies being dragged. Every step starts again from the bodies as they were, so nothing
/// builds up along the way.
#[derive(Clone, Debug)]
pub struct Drag {
    /// The body, or the box standing in for several.
    pub body: Body,
    /// The bodies in that box; none when there is one body.
    pub several: Vec<Body>,
    pub grip: Grip,
    /// Where the mouse button went down.
    pub from: Pos2,
    /// The box around the finished shapes.
    pub bounds: Bounds,
    /// What they can snap to.
    pub targets: Targets,
}

/// What a drag comes to: the bodies as they would be, and lines through what it snapped to.
#[derive(Clone, Debug)]
pub struct Dragged {
    pub bodies: Vec<Body>,
    pub guides: Vec<Guide>,
}

impl Drag {
    /// The bodies with the mouse now at `at`; `None` when that says nothing useful, such as
    /// a point above the horizon. Shift keeps a move or size to one direction. Ctrl swaps
    /// between sizing evenly and one direction at a time, and lets a turn stop anywhere.
    /// Alt leaves out the steps and the snapping. Several bodies are always sized evenly.
    pub fn to(&self, cam: &Camera, rect: Rect, at: Pos2, keys: Modifiers) -> Option<Dragged> {
        let (body, guides) = self.body_to(cam, rect, at, keys)?;
        let bodies = match self.several.is_empty() {
            true => vec![body],
            false => {
                let carried = |b| carried(b, &self.body, &body);
                self.several.iter().map(carried).collect()
            }
        };
        Some(Dragged { bodies, guides })
    }

    /// The one body, or the box around several, with the mouse at `at`.
    fn body_to(
        &self,
        cam: &Camera,
        rect: Rect,
        at: Pos2,
        keys: Modifiers,
    ) -> Option<(Body, Vec<Guide>)> {
        let fine = self.targets.fine_step();
        let step = |v: f32| match keys.alt {
            true => v,
            false => (v / fine).round() * fine,
        };
        // How far the mouse went along a line through `origin`.
        let along = |origin: Vec3, dir: Vec3| {
            let travel = |p: Pos2| gizmo::along_line(cam, rect, origin, dir, p);
            Some(travel(at)? - travel(self.from)?)
        };
        let scale = cam.world_per_pixel(self.bounds.center(), rect);
        let snapped = |by: Vec3| match keys.alt {
            true => (by, Vec::new()),
            false => self.targets.shift(&self.bounds, by, scale),
        };
        let mut guides = Vec::new();
        // How far a side at `from` goes when pulled by `by` in the direction `dir`.
        let mut pulled = |from: Vec3, dir: Vec3, by: f32| match Axis::along(dir) {
            Some(axis) if !keys.alt => {
                let (start, way) = (axis.of(from), axis.of(dir).signum());
                let (end, guide) = self
                    .targets
                    .side(&self.bounds, axis, start + by * way, scale);
                guides.extend(guide);
                (end - start) * way
            }
            _ => step(by),
        };
        let mut body = self.body.clone();
        let (handle, frame) = match self.grip {
            Grip::Body {
                at: held,
                along: [x, y],
            } => {
                let up = x.cross(y);
                let on_plane = |p: Pos2| gizmo::plane_point(cam, rect, held, up, p);
                let by = on_plane(at)? - on_plane(self.from)?;
                let (mut across, mut along) = (by.dot(x), by.dot(y));
                if keys.shift {
                    keep_larger(&mut across, &mut along);
                }
                // On a slope, lining up with something level would leave the slope.
                let level = Axis::along(up).filter(|_| !keys.shift || Axis::along(x).is_some());
                let (by, guides) = match level {
                    Some(_) => snapped(x * across + y * along),
                    None => (x * step(across) + y * step(along), Vec::new()),
                };
                body.position = body.position + by;
                return Some((body, guides));
            }
            Grip::Handle(handle, frame) => (handle, frame),
        };
        match handle {
            Handle::MoveX | Handle::MoveY | Handle::MoveZ => {
                let dir = handle.direction().turned(frame.rotation);
                let far = along(frame.center, dir)?;
                // Lining up with something would leave a slanted direction.
                let (by, hits) = match Axis::along(dir) {
                    Some(_) => snapped(dir * far),
                    None => (dir * step(far), Vec::new()),
                };
                body.position = body.position + by;
                guides = hits;
            }
            Handle::RotateX | Handle::RotateY | Handle::RotateZ => {
                let (center, _) = cam.project(frame.pivot, rect)?;
                let angle = |p: Pos2| gizmo::screen_angle(center, p);
                let axis = handle.direction().turned(frame.rotation);
                let mut turn = gizmo::ring_turn(cam, axis, angle(self.from), angle(at));
                if !keys.command && !keys.alt {
                    turn = (turn / TURN_STEP).round() * TURN_STEP;
                }
                let turned = if frame.rotation == Vec3::default() {
                    gizmo::turned_by(body.rotation, handle, turn)
                } else {
                    model::rotation_inside(body.rotation, handle.direction() * turn)
                };
                body.turn_to(turned);
            }
            Handle::ScaleCorner(_)
                if !self.several.is_empty() || (!keys.command && !keys.shift) =>
            {
                let (center, _) = cam.project(frame.center, rect)?;
                body.resize(frame.size * gizmo::scale_ratio(center, self.from, at));
            }
            Handle::ScaleCorner(_) => {
                let side = handle.direction();
                let corner = frame.point(side);
                let (x, y) = (frame.axis(0) * side.x, frame.axis(1) * side.y);
                let up = x.cross(y);
                let on_face = |p: Pos2| gizmo::plane_point(cam, rect, corner, up, p);
                let by = on_face(at)? - on_face(self.from)?;
                let (mut dx, mut dy) = (by.dot(x), by.dot(y));
                if keys.shift {
                    keep_larger(&mut dx, &mut dy);
                }
                let mut side_by = |dir, by: f32| match by {
                    0.0 => 0.0,
                    by => pulled(corner, dir, by),
                };
                let (dx, dy) = (side_by(x, dx), side_by(y, dy));
                resize(&mut body, frame.size + Vec3::new(dx, dy, 0.0), side);
            }
            Handle::ScaleSide(_) => {
                let side = handle.direction();
                let (from, dir) = (frame.point(side), side.turned(frame.rotation));
                let grown = along(from, dir)?;
                let length = frame.size.dot(side).abs();
                if keys.command {
                    body.resize(frame.size * ((length + step(grown)) / length));
                } else {
                    let grown = pulled(from, dir, grown);
                    let by = Vec3::new(side.x.abs(), side.y.abs(), side.z.abs()) * grown;
                    resize(&mut body, frame.size + by, side);
                }
            }
        }
        body.clamp();
        Some((body, guides))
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

/// Which of its own sides a body stands on: 1 for its bottom, -1 when it is upside down.
fn standing(body: &Body) -> f32 {
    let up = Vec3::new(0.0, 0.0, 1.0).turned(body.rotation);
    if up.z < 0.0 {
        -1.0
    } else {
        1.0
    }
}

/// Gives the body this size, growing towards `side` (-1, 0 or 1 in each of its own
/// directions) so that its other side stays where it is.
pub(super) fn resize(body: &mut Body, size: Vec3, side: Vec3) {
    let before = body.kind.size();
    body.kind = body.kind.with_size(size);
    let grown = body.kind.size() - before;
    let up = match body.kind {
        // It gets lighter or darker with its width, and stays on what it stands on.
        BodyKind::Relief(_) if size.z == before.z => standing(body),
        BodyKind::Relief(_)
        | BodyKind::Primitive(_)
        | BodyKind::Mesh(_)
        | BodyKind::Group(_)
        | BodyKind::Sketch(_)
        | BodyKind::Part(_) => side.z,
    };
    let shift = Vec3::new(grown.x * side.x, grown.y * side.y, grown.z * up) * 0.5;
    body.position = body.position + shift.turned(body.rotation);
}

#[cfg(test)]
mod tests {
    use super::super::scene::Scene;
    use super::super::{Design, DesignDoc};
    use super::*;
    use eframe::egui::vec2;

    const UP: Vec3 = Vec3::new(0.0, 0.0, 1.0);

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
        body.kind.size()
    }

    /// Drags `handle` so that the point `from` under the mouse goes to `to`.
    fn drag(body: &Body, handle: Handle, from: Vec3, to: Vec3, keys: Modifiers) -> Body {
        let (cam, rect) = view();
        let at = |p: Vec3| cam.project(p, rect).expect("in view").0;
        let drag = Drag {
            body: body.clone(),
            several: Vec::new(),
            grip: Grip::Handle(handle, own_frame(body)),
            from: at(from),
            bounds: body.bounds(),
            targets: Targets::default(),
        };
        drag.to(&cam, rect, at(to), keys)
            .expect("a result")
            .bodies
            .remove(0)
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
            several: Vec::new(),
            grip: Grip::on_plane(start, UP),
            from: at(start),
            bounds: block().bounds(),
            targets: Targets::default(),
        };
        let to = |keys| {
            let moved = drag.to(&cam, rect, at(start + Vec3::new(30.0, 12.0, 0.0)), keys);
            moved.expect("a result").bodies[0].position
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

    /// Drags a box's handle, or its top when there is none, by `by` beside another box
    /// whose sides are at 30 and 50 mm along X and Y.
    fn drag_beside(handle: Option<Handle>, by: Vec3, keys: Modifiers) -> Dragged {
        let mut doc = DesignDoc::default();
        let (still, moving) = doc
            .edit(|d| {
                let still = d.add_primitive(Primitive::DEFAULTS[0]);
                (still, d.add_primitive(Primitive::DEFAULTS[0]))
            })
            .expect("valid");
        doc.edit(|d| {
            let body = d.body_mut(still).expect("the box");
            body.position = Vec3::new(40.0, 40.0, 10.0);
        })
        .expect("valid");
        let mut scene = Scene::default();
        scene.settle(&doc);
        let (cam, rect) = view();
        let at = |p: Vec3| cam.project(p, rect).expect("in view").0;
        let body = doc.design().body(moving).expect("the box").clone();
        let frame = own_frame(&body);
        let (grip, start) = match handle {
            Some(handle) => (Grip::Handle(handle, frame), frame.point(handle.direction())),
            None => {
                let top = Vec3::new(0.0, 0.0, 20.0);
                (Grip::on_plane(top, UP), top)
            }
        };
        let drag = Drag {
            several: Vec::new(),
            bounds: body.bounds(),
            body,
            grip,
            from: at(start),
            targets: Targets::around(doc.design(), &scene, &[moving], None),
        };
        drag.to(&cam, rect, at(start + by), keys).expect("a result")
    }

    #[test]
    fn test_a_dragged_body_snaps_and_alt_and_shift_change_that() {
        let by = Vec3::new(20.7, 2.7, 0.0);
        let snapped = drag_beside(None, by, Modifiers::NONE);
        assert!(near(snapped.bodies[0].position, Vec3::new(20.0, 3.0, 10.0)));
        assert_eq!(snapped.guides.len(), 1);
        let free = drag_beside(None, by, Modifiers::ALT);
        assert!(near(free.bodies[0].position, Vec3::new(20.7, 2.7, 10.0)));
        assert!(free.guides.is_empty());
        let locked = drag_beside(None, by, Modifiers::SHIFT);
        assert!(near(locked.bodies[0].position, Vec3::new(20.0, 0.0, 10.0)));
    }

    #[test]
    fn test_a_dragged_body_slides_along_the_workplane() {
        let (cam, rect) = view();
        let at = |p: Vec3| cam.project(p, rect).expect("in view").0;
        let start = Vec3::new(0.0, -10.0, 10.0);
        // An upright plane facing the front, and one that slopes up to the back.
        for (up, by) in [
            (Vec3::new(0.0, -1.0, 0.0), Vec3::new(12.0, 0.0, 8.0)),
            (Vec3::new(0.0, -0.6, 0.8), Vec3::new(5.0, 8.0, 6.0)),
        ] {
            let drag = Drag {
                body: block(),
                several: Vec::new(),
                grip: Grip::on_plane(start, up),
                from: at(start),
                bounds: block().bounds(),
                targets: Targets::default(),
            };
            let moved = drag.to(&cam, rect, at(start + by), Modifiers::NONE);
            let moved = moved.expect("a result").bodies[0].position - block().position;
            assert!(near(moved, by), "{moved:?}");
        }
    }

    #[test]
    fn test_a_turned_body_moves_and_turns_along_its_own_axes() {
        let (cam, rect) = view();
        let at = |p: Vec3| cam.project(p, rect).expect("in view").0;
        let mut body = block();
        body.rotation = Vec3::new(0.0, 0.0, 90.0);
        let bounds = body.bounds();
        let middle = body.position;
        let by_arrow = |own, by: Vec3| {
            let frame = frame(Tool::Move, &body, &bounds, own);
            let grip = Grip::Handle(Handle::MoveX, frame);
            drag_of(&body, grip, at(middle), at(middle + by)).position - middle
        };
        // Its own X is the plate's Y.
        let along_y = Vec3::new(0.0, 15.0, 0.0);
        assert!(near(by_arrow(true, along_y), along_y));
        let along_x = Vec3::new(15.0, 0.0, 0.0);
        assert!(near(by_arrow(false, along_x), along_x));
        // Tilted by 30 degrees, it slides up its own X when it is taken hold of itself.
        body.rotation = Vec3::new(0.0, -30.0, 0.0);
        let by = Vec3::new(1.0, 0.0, 0.0).turned(body.rotation) * 20.0;
        assert!(by.z > 9.9);
        let grip = Grip::on_own_axes(middle, &body);
        let moved = drag_of(&body, grip, at(middle), at(middle + by)).position - middle;
        assert!(near(moved, by), "{moved:?}");
        // Its Z ring turns it about its own upright.
        let grip = Grip::Handle(Handle::RotateZ, frame(Tool::Rotate, &body, &bounds, true));
        let (x, y) = (own_frame(&body).axis(0), own_frame(&body).axis(1));
        let turned = drag_of(&body, grip, at(middle + x * 30.0), at(middle + y * 30.0));
        let (now, before) = (own_frame(&turned), own_frame(&body));
        assert!((now.axis(2) - before.axis(2)).length() < 1e-2, "{turned:?}");
        assert!(now.axis(0).dot(before.axis(0)) < 0.9, "it did turn");
    }

    /// The body after a drag between these places on the screen.
    fn drag_of(body: &Body, grip: Grip, from: Pos2, to: Pos2) -> Body {
        let (cam, rect) = view();
        let drag = Drag {
            body: body.clone(),
            several: Vec::new(),
            grip,
            from,
            bounds: body.bounds(),
            targets: Targets::default(),
        };
        let dragged = drag.to(&cam, rect, to, Modifiers::NONE);
        dragged.expect("a result").bodies[0].clone()
    }

    #[test]
    fn test_a_corner_snaps_both_its_sides() {
        let corner = Some(Handle::ScaleCorner(6));
        let by = Vec3::new(20.6, 39.5, 0.0);
        let snapped = drag_beside(corner, by, Modifiers::COMMAND);
        assert!(near(size(&snapped.bodies[0]), Vec3::new(40.0, 60.0, 20.0)));
        assert_eq!(snapped.guides.len(), 2);
        let free = drag_beside(corner, by, Modifiers::COMMAND | Modifiers::ALT);
        assert!(near(size(&free.bodies[0]), Vec3::new(40.6, 59.5, 20.0)));
    }

    #[test]
    fn test_a_copy_keeps_everything_but_the_id() {
        let mut doc = DesignDoc::default();
        let (a, copy) = doc
            .edit(|d| {
                let a = d.add_primitive(Primitive::DEFAULTS[2]);
                (a, d.duplicate(&[a])[0])
            })
            .expect("valid");
        assert_ne!(a, copy);
        let [first, second] = [a, copy].map(|id| doc.design().body(id).expect("a body").clone());
        assert_eq!(Body { id: a, ..second }, first);
    }

    #[test]
    fn test_several_bodies_move_turn_and_size_together() {
        let (mut left, mut right) = (block(), block());
        left.position.x = -30.0;
        right.position = Vec3::new(30.0, 0.0, 20.0);
        right.rotation.x = 90.0;
        let bodies = vec![left, right];
        let boxes = bodies.iter().map(Body::bounds);
        let bounds = Bounds::of(boxes.flat_map(|b| [b.min, b.max]));
        let lead = stand_in(&bodies, &bounds).expect("a box");
        let (cam, rect) = view();
        let at = |p: Vec3| cam.project(p, rect).expect("in view").0;
        let c = bounds.center();
        let drag = |tool, handle, from: Vec3, to: Vec3| {
            let drag = Drag {
                grip: Grip::Handle(handle, frame(tool, &lead, &bounds, false)),
                body: lead.clone(),
                several: bodies.clone(),
                from: at(from),
                bounds,
                targets: Targets::default(),
            };
            let done = drag.to(&cam, rect, at(to), Modifiers::NONE);
            done.expect("a result").bodies
        };
        let (from, to) = (c + Vec3::new(20.0, 0.0, 0.0), c + Vec3::new(35.0, 0.0, 0.0));
        let moved = drag(Tool::Move, Handle::MoveX, from, to);
        assert!(near(moved[0].position, Vec3::new(-15.0, 0.0, 10.0)));
        assert!(near(moved[1].position, Vec3::new(45.0, 0.0, 20.0)));
        // A quarter turn about their common middle.
        let (from, to) = (c + Vec3::new(50.0, 0.0, 0.0), c + Vec3::new(0.0, 50.0, 0.0));
        let turned = drag(Tool::Rotate, Handle::RotateZ, from, to);
        let way = turned[1].position.y.signum();
        assert!(near(turned[0].position, Vec3::new(0.0, -30.0 * way, 10.0)));
        assert!(near(turned[1].position, Vec3::new(0.0, 30.0 * way, 20.0)));
        assert!(near(turned[0].rotation, Vec3::new(0.0, 0.0, 90.0 * way)));
        // Twice the size: twice as far apart, and still standing on the plate.
        let corner = Vec3::new(1.0, -1.0, 1.0);
        let centre = at(c);
        let from = lead.position + Vec3::new(40.0 * corner.x, 10.0 * corner.y, 15.0);
        let twice = Drag {
            grip: Grip::Handle(
                Handle::ScaleCorner(5),
                frame(Tool::Scale, &lead, &bounds, false),
            ),
            body: lead.clone(),
            several: bodies.clone(),
            from: at(from),
            bounds,
            targets: Targets::default(),
        };
        let to = centre + (at(from) - centre) * 2.0;
        let sized = twice.to(&cam, rect, to, Modifiers::NONE).expect("a result");
        let [a, b] = &sized.bodies[..] else {
            panic!("two bodies");
        };
        assert!(near(size(a), Vec3::new(40.0, 40.0, 40.0)));
        assert!((b.position.x - a.position.x - 120.0).abs() < 0.1);
        assert!(a.bounds().min.z.abs() < 0.01);
    }
}

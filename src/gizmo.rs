//! Selection marks and handles for the selected object, in the style of the screenshots
//! the person shared (reference/picture-4..6): an outline box with corner brackets and,
//! depending on the tool, X/Y move arrows (red/green), orange corner handles for scaling,
//! or red/green/blue rings for rotating. Drawn over the 3D view; the mouse picks a handle
//! when it is within a few pixels of it.

use crate::geometry::{Bounds, Vec3};
use crate::model::rotation_turned_about;
use crate::view3d::Camera;
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tool {
    #[default]
    Move,
    Scale,
    Rotate,
    /// Lay the part flat on the face clicked; on the Design page, also put it down on
    /// another shape's face (no handles).
    Face,
    /// Put the Design view's workplane on the face clicked (no handles).
    Workplane,
    /// Put one face against another in the Design view (no handles).
    Align,
    /// Measure between points in the Design view (no handles).
    Measure,
    /// Pick edges and faces to round, bevel and hollow in the Design view (no handles).
    Edges,
    /// Draw sketches in the Design view (no handles).
    Sketch,
    /// Colour faces in the Design view (no handles).
    Paint,
    /// Drag out flat shapes in the Design view (no handles).
    Draw,
}

impl Tool {
    /// The tools Prepare has.
    pub const PREPARE: [Tool; 4] = [Self::Move, Self::Scale, Self::Rotate, Self::Face];

    pub fn label(self) -> &'static str {
        match self {
            Self::Move => "Move",
            Self::Scale => "Scale",
            Self::Rotate => "Rotate",
            Self::Face => "Face",
            Self::Workplane => "Workplane",
            Self::Align => "Align faces",
            Self::Measure => "Measure",
            Self::Edges => "Edges",
            Self::Sketch => "Sketch",
            Self::Paint => "Paint",
            Self::Draw => "Draw",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Move => "M",
            Self::Scale => "S",
            Self::Rotate => "R",
            Self::Face => "F",
            Self::Workplane => "W",
            Self::Align => "A",
            Self::Measure => "T",
            Self::Edges => "E",
            Self::Sketch => "K",
            Self::Paint => "P",
            Self::Draw => "D",
        }
    }
}

/// One grabbable part of the marks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Handle {
    MoveX,
    MoveY,
    MoveZ,
    /// One of the 8 corners of the outline box (uniform scale).
    ScaleCorner(usize),
    /// The middle of one of the box's 6 sides: left, right, front, back, bottom, top.
    ScaleSide(usize),
    RotateX,
    RotateY,
    RotateZ,
}

impl Handle {
    /// Which way the handle points from the middle of the box: 1, 0 or -1 in each
    /// direction. For a ring, the line it turns about.
    pub fn direction(self) -> Vec3 {
        match self {
            Self::MoveX | Self::RotateX => Vec3::new(1.0, 0.0, 0.0),
            Self::MoveY | Self::RotateY => Vec3::new(0.0, 1.0, 0.0),
            Self::MoveZ | Self::RotateZ => Vec3::new(0.0, 0.0, 1.0),
            Self::ScaleSide(i) => {
                let way = if i % 2 == 0 { -1.0 } else { 1.0 };
                match i / 2 {
                    0 => Vec3::new(way, 0.0, 0.0),
                    1 => Vec3::new(0.0, way, 0.0),
                    _ => Vec3::new(0.0, 0.0, way),
                }
            }
            Self::ScaleCorner(i) => CORNERS[i],
        }
    }
}

/// The corners of a box, bottom four first, as directions from its middle.
const CORNERS: [Vec3; 8] = [
    Vec3::new(-1.0, -1.0, -1.0),
    Vec3::new(1.0, -1.0, -1.0),
    Vec3::new(1.0, 1.0, -1.0),
    Vec3::new(-1.0, 1.0, -1.0),
    Vec3::new(-1.0, -1.0, 1.0),
    Vec3::new(1.0, -1.0, 1.0),
    Vec3::new(1.0, 1.0, 1.0),
    Vec3::new(-1.0, 1.0, 1.0),
];

/// The box the marks are drawn around, which may be turned.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub center: Vec3,
    pub size: Vec3,
    /// Degrees about X, then Y, then Z.
    pub rotation: Vec3,
    /// What the rings go around.
    pub pivot: Vec3,
}

impl From<&Bounds> for Frame {
    fn from(b: &Bounds) -> Self {
        Self {
            center: b.center(),
            size: b.size(),
            rotation: Vec3::default(),
            pivot: b.center(),
        }
    }
}

impl Frame {
    /// The point on the box in a direction as `Handle::direction` gives it.
    pub fn point(&self, side: Vec3) -> Vec3 {
        let half = self.size * 0.5;
        let p = Vec3::new(half.x * side.x, half.y * side.y, half.z * side.z);
        self.center + p.turned(self.rotation)
    }

    /// The box's own X (0), Y (1) or Z (2) direction on the plate.
    pub fn axis(&self, i: usize) -> Vec3 {
        let axis = [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        ];
        axis[i].turned(self.rotation)
    }
}

pub const RED: Color32 = Color32::from_rgb(220, 60, 60);
pub const GREEN: Color32 = Color32::from_rgb(70, 190, 80);
pub const BLUE: Color32 = Color32::from_rgb(60, 110, 235);
pub const ORANGE: Color32 = Color32::from_rgb(240, 140, 60);
const OUTLINE: Color32 = Color32::from_rgb(225, 230, 235);
/// How close (pixels) the mouse must be to grab a handle.
const GRAB_PX: f32 = 9.0;
const RING_SAMPLES: usize = 96;

fn color_of(h: Handle) -> Color32 {
    match h {
        Handle::MoveX | Handle::RotateX => RED,
        Handle::MoveY | Handle::RotateY => GREEN,
        Handle::MoveZ | Handle::RotateZ => BLUE,
        Handle::ScaleCorner(_) => ORANGE,
        Handle::ScaleSide(i) => [RED, GREEN, BLUE][i / 2],
    }
}

/// Handles never shrink below these sizes on screen, however small the model or far away.
const MIN_ARROW_PX: f32 = 90.0;
const MIN_RING_PX: f32 = 75.0;

/// Move arrows start at the box centre and reach a little past the box. `px` is how many
/// millimetres one pixel spans there (`Camera::world_per_pixel`).
pub fn arrow_length(b: &Frame, px: f32) -> f32 {
    let s = b.size;
    (s.x.max(s.y).max(s.z) * 0.5 + 12.0).max(MIN_ARROW_PX * px)
}

/// Rings enclose the whole box.
pub fn ring_radius(b: &Frame, px: f32) -> f32 {
    (b.size.length() * 0.5 + (b.pivot - b.center).length() + 6.0).max(MIN_RING_PX * px)
}

fn arrow_tip(b: &Frame, h: Handle, px: f32) -> Vec3 {
    b.center + h.direction().turned(b.rotation) * arrow_length(b, px)
}

/// Points around a rotation ring, in plate coordinates.
pub fn ring_points(b: &Frame, h: Handle, px: f32) -> Vec<Vec3> {
    let c = b.pivot;
    let r = ring_radius(b, px);
    (0..=RING_SAMPLES)
        .map(|i| {
            let a = i as f32 / RING_SAMPLES as f32 * std::f32::consts::TAU;
            let (s, co) = a.sin_cos();
            let around = match h {
                Handle::RotateX => Vec3::new(0.0, co * r, s * r),
                Handle::RotateY => Vec3::new(co * r, 0.0, s * r),
                _ => Vec3::new(co * r, s * r, 0.0),
            };
            c + around.turned(b.rotation)
        })
        .collect()
}

/// The handles a tool offers.
pub fn handles(tool: Tool) -> Vec<Handle> {
    match tool {
        Tool::Move => vec![Handle::MoveX, Handle::MoveY],
        Tool::Scale => (0..8).map(Handle::ScaleCorner).collect(),
        Tool::Rotate => vec![Handle::RotateX, Handle::RotateY, Handle::RotateZ],
        Tool::Face
        | Tool::Workplane
        | Tool::Align
        | Tool::Measure
        | Tool::Edges
        | Tool::Sketch
        | Tool::Paint
        | Tool::Draw => Vec::new(),
    }
}

/// How far `p` is from the line between `a` and `b` on the screen.
pub fn dist_to_segment(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
    (a + ab * t).distance(p)
}

fn project(cam: &Camera, rect: Rect, p: Vec3) -> Option<Pos2> {
    cam.project(p, rect).map(|q| q.0)
}

/// Share of an arrow, from the centre, that is not part of its grab area.
const SHAFT_START: f32 = 0.3;

/// The on-screen pieces of a 3D polyline: points behind the camera split it, so the gap
/// is never bridged by a straight line across the view.
fn visible_runs(cam: &Camera, rect: Rect, points: Vec<Vec3>) -> Vec<Vec<Pos2>> {
    let mut runs = vec![Vec::new()];
    for p in points {
        match project(cam, rect, p) {
            Some(q) => runs.last_mut().expect("never empty").push(q),
            None if runs.last().is_some_and(|r| !r.is_empty()) => runs.push(Vec::new()),
            None => {}
        }
    }
    runs.retain(|r| r.len() > 1);
    runs
}

/// The one of these handles that is under the mouse, nearest first.
pub fn pick(cam: &Camera, rect: Rect, b: &Frame, handles: &[Handle], at: Pos2) -> Option<Handle> {
    let c = project(cam, rect, b.center)?;
    let px = cam.world_per_pixel(b.center, rect);
    let mut best: Option<(f32, Handle)> = None;
    let mut consider = |d: f32, h: Handle| {
        if d <= GRAB_PX && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, h));
        }
    };
    for &h in handles {
        match h {
            Handle::MoveX | Handle::MoveY | Handle::MoveZ => {
                let tip = project(cam, rect, arrow_tip(b, h, px));
                if let Some(t) = tip.filter(|t| !end_on(h, c, *t)) {
                    // Along the shaft, or a little more generous at the head. The shaft
                    // starts clear of the centre, which is over the model: pressing there
                    // moves the model freely rather than along one axis.
                    let from = c + (t - c) * SHAFT_START.min(1.0);
                    consider(
                        dist_to_segment(at, from, t).min((t.distance(at) - 4.0).max(0.0)),
                        h,
                    );
                }
            }
            Handle::ScaleCorner(_) | Handle::ScaleSide(_) => {
                if let Some(p) = project(cam, rect, b.point(h.direction())) {
                    consider(p.distance(at), h);
                }
            }
            Handle::RotateX | Handle::RotateY | Handle::RotateZ => {
                let d = visible_runs(cam, rect, ring_points(b, h, px))
                    .iter()
                    .flat_map(|run| run.windows(2))
                    .map(|w| dist_to_segment(at, w[0], w[1]))
                    .fold(f32::MAX, f32::min);
                consider(d, h);
            }
        }
    }
    best.map(|b| b.1)
}

/// Whether the upright arrow points nearly at the eye (looking from above), where it can
/// be neither seen nor dragged. `c` and `tip` are its ends on screen.
fn end_on(h: Handle, c: Pos2, tip: Pos2) -> bool {
    h == Handle::MoveZ && c.distance(tip) < 2.0 * GRAB_PX
}

/// Draws the selection marks and these handles.
pub fn draw(
    painter: &egui::Painter,
    cam: &Camera,
    rect: Rect,
    b: &Frame,
    handles: &[Handle],
    hovered: Option<Handle>,
    active: Option<Handle>,
) {
    let p = CORNERS.map(|side| project(cam, rect, b.point(side)));
    // Outline box: the full box faintly, plus corner brackets (as in the screenshots).
    const EDGES: [(usize, usize); 12] = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    let faint = Stroke::new(1.0, OUTLINE.gamma_multiply(0.35));
    let bracket = Stroke::new(1.8, OUTLINE);
    for (a, c) in EDGES {
        if let (Some(pa), Some(pc)) = (p[a], p[c]) {
            painter.line_segment([pa, pc], faint);
            let d = pc - pa;
            let k = (14.0 / d.length().max(1.0)).min(0.35);
            painter.line_segment([pa, pa + d * k], bracket);
            painter.line_segment([pc, pc - d * k], bracket);
        }
    }
    let emphasis = |h: Handle| {
        if active == Some(h) {
            2.2
        } else if hovered == Some(h) {
            1.6
        } else {
            1.0
        }
    };
    let Some(c) = project(cam, rect, b.center) else {
        return;
    };
    let px = cam.world_per_pixel(b.center, rect);
    for &h in handles {
        let color = color_of(h);
        let e = emphasis(h);
        let col = if e > 1.0 {
            color.lerp_to_gamma(Color32::WHITE, 0.25)
        } else {
            color
        };
        match h {
            Handle::MoveX | Handle::MoveY | Handle::MoveZ => {
                let Some(t) = project(cam, rect, arrow_tip(b, h, px)) else {
                    continue;
                };
                if end_on(h, c, t) {
                    continue;
                }
                painter.line_segment([c, t], Stroke::new(2.0 * e, col));
                // Arrow head: a triangle pointing along the shaft, and a small cube near it.
                let dir = (t - c).normalized();
                let side = egui::vec2(-dir.y, dir.x);
                let head = 11.0 + 3.0 * e;
                painter.add(Shape::convex_polygon(
                    vec![
                        t + dir * head,
                        t + side * head * 0.45,
                        t - side * head * 0.45,
                    ],
                    col,
                    Stroke::NONE,
                ));
                let cube =
                    egui::Rect::from_center_size(t - dir * 10.0, egui::vec2(9.0, 9.0) * e.min(1.4));
                painter.rect_filled(cube, 1.0, col);
            }
            Handle::ScaleCorner(_) | Handle::ScaleSide(_) => {
                let Some(pc) = project(cam, rect, b.point(h.direction())) else {
                    continue;
                };
                painter.rect_filled(
                    egui::Rect::from_center_size(pc, egui::vec2(11.0, 11.0) * e.min(1.4)),
                    2.0,
                    col,
                );
                painter.rect_stroke(
                    egui::Rect::from_center_size(pc, egui::vec2(11.0, 11.0) * e.min(1.4)),
                    2.0,
                    Stroke::new(1.0, Color32::from_black_alpha(140)),
                    egui::StrokeKind::Outside,
                );
            }
            Handle::RotateX | Handle::RotateY | Handle::RotateZ => {
                for run in visible_runs(cam, rect, ring_points(b, h, px)) {
                    painter.add(Shape::line(run, Stroke::new(1.6 * e, col)));
                }
            }
        }
    }
    // Centre lines, as the reference shows for the move tool.
    if handles.contains(&Handle::MoveX) {
        let base = b.center - Vec3::new(0.0, 0.0, b.size.z / 2.0);
        if let Some(pb) = project(cam, rect, base) {
            painter.line_segment([c, pb], Stroke::new(1.0, BLUE.gamma_multiply(0.8)));
        }
    }
}

/// Signed angle (radians) from the box centre to the mouse, measured on screen the
/// mathematical way (counter-clockwise positive).
pub fn screen_angle(center: Pos2, at: Pos2) -> f32 {
    (-(at.y - center.y)).atan2(at.x - center.x)
}

/// How much (degrees) a ring drag turns the object about `axis`, which the ring goes round. A turn about an axis
/// looks counter-clockwise when the axis points towards the camera.
pub fn ring_turn(cam: &Camera, axis: Vec3, start_angle: f32, now_angle: f32) -> f32 {
    let mut d = now_angle - start_angle;
    while d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    }
    while d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    let sign = if axis.dot(cam.toward_eye()) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    d.to_degrees() * sign
}

/// The rotation angles after a ring drag turned them by `turn` degrees: within half a turn
/// either way, to a tenth of a degree. The rings are drawn about the plate's directions,
/// so they turn about those.
pub fn turned_by(rotation: Vec3, h: Handle, turn: f32) -> Vec3 {
    let wrap = |a: f32| {
        let a = (a + 180.0).rem_euclid(360.0) - 180.0;
        (a * 10.0).round() / 10.0
    };
    let r = match h {
        Handle::RotateX => rotation_turned_about(rotation, 0, turn),
        Handle::RotateY => rotation_turned_about(rotation, 1, turn),
        _ => rotation + Vec3::new(0.0, 0.0, turn),
    };
    Vec3::new(wrap(r.x), wrap(r.y), wrap(r.z))
}

/// How far along the line through `origin` the mouse is, in lengths of `dir` (1 long):
/// the point of the line nearest to the mouse ray. `None` when they run side by side.
pub fn along_line(cam: &Camera, rect: Rect, origin: Vec3, dir: Vec3, at: Pos2) -> Option<f32> {
    let (eye, ray) = cam.ray(at, rect);
    let ray = ray.normalized();
    let slant = ray.dot(dir);
    let apart = 1.0 - slant * slant;
    if apart < 1e-3 {
        return None;
    }
    let from_eye = origin - eye;
    Some((ray.dot(from_eye) * slant - dir.dot(from_eye)) / apart)
}

/// Where the mouse ray meets the plane through `origin` that `normal` stands on.
pub fn plane_point(cam: &Camera, rect: Rect, origin: Vec3, normal: Vec3, at: Pos2) -> Option<Vec3> {
    let (eye, ray) = cam.ray(at, rect);
    let slant = ray.normalized().dot(normal);
    if slant.abs() < 1e-3 {
        return None;
    }
    let along = (origin - eye).dot(normal) / ray.dot(normal);
    (along > 0.0).then(|| eye + ray * along)
}

/// Uniform scale from dragging a corner: how far the mouse is from the centre now,
/// compared with when the drag started.
pub fn scale_ratio(center: Pos2, start: Pos2, now: Pos2) -> f32 {
    let s = center.distance(start).max(4.0);
    (center.distance(now) / s).clamp(0.05, 20.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube_bounds() -> Frame {
        Frame::from(&Bounds {
            min: Vec3::new(-10.0, -10.0, 0.0),
            max: Vec3::new(10.0, 10.0, 20.0),
        })
    }

    fn view() -> (Camera, Rect) {
        (
            Camera::for_plate(220.0, 220.0),
            Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 800.0)),
        )
    }

    #[test]
    fn pressing_the_centre_moves_freely_not_along_one_axis() {
        let (cam, rect) = view();
        let b = cube_bounds();
        let centre = cam.project(b.center, rect).unwrap().0;
        assert_eq!(pick(&cam, rect, &b, &handles(Tool::Move), centre), None);
    }

    #[test]
    fn a_ring_partly_behind_the_camera_is_not_bridged() {
        let (cam, rect) = view();
        // Three points in front, one far behind the camera, three in front again.
        let eye_side = Vec3::new(0.0, -100_000.0, 100_000.0);
        let near = |x: f32| Vec3::new(x, 0.0, 0.0);
        let pts = vec![
            near(-30.0),
            near(-20.0),
            near(-10.0),
            eye_side,
            near(10.0),
            near(20.0),
            near(30.0),
        ];
        let runs = visible_runs(&cam, rect, pts);
        assert_eq!(
            runs.iter().map(Vec::len).collect::<Vec<_>>(),
            [3, 3],
            "{runs:?}"
        );
    }

    #[test]
    fn each_tool_grabs_its_own_handles() {
        let (cam, rect) = view();
        let b = cube_bounds();
        let px = cam.world_per_pixel(b.center, rect);
        let tip = cam
            .project(arrow_tip(&b, Handle::MoveX, px), rect)
            .unwrap()
            .0;
        assert_eq!(
            pick(&cam, rect, &b, &handles(Tool::Move), tip),
            Some(Handle::MoveX)
        );
        let ytip = cam
            .project(arrow_tip(&b, Handle::MoveY, px), rect)
            .unwrap()
            .0;
        assert_eq!(
            pick(&cam, rect, &b, &handles(Tool::Move), ytip),
            Some(Handle::MoveY)
        );
        let corner = cam.project(b.point(CORNERS[6]), rect).unwrap().0;
        assert_eq!(
            pick(&cam, rect, &b, &handles(Tool::Scale), corner),
            Some(Handle::ScaleCorner(6))
        );
        assert_eq!(
            pick(
                &cam,
                rect,
                &b,
                &handles(Tool::Move),
                corner + egui::vec2(200.0, 200.0)
            ),
            None
        );
        // A point on the blue ring picks rotate-Z (45° round, away from where the
        // rings cross each other).
        let on_z = cam
            .project(ring_points(&b, Handle::RotateZ, px)[RING_SAMPLES / 8], rect)
            .unwrap()
            .0;
        assert_eq!(
            pick(&cam, rect, &b, &handles(Tool::Rotate), on_z),
            Some(Handle::RotateZ)
        );
    }

    #[test]
    fn dragging_a_ring_turns_the_right_way() {
        let (cam, _) = view();
        // The camera looks down from above, so +Z points towards it: a
        // counter-clockwise drag on screen is a positive turn about Z.
        assert!(ring_turn(&cam, Handle::RotateZ.direction(), 0.0, 0.5) > 0.0);
        assert!(
            (ring_turn(&cam, Handle::RotateZ.direction(), 3.0, -3.0)
                - (-6.0 + std::f32::consts::TAU).to_degrees())
            .abs()
                < 1e-3,
            "wraps around"
        );
    }

    #[test]
    fn corner_drags_scale_evenly() {
        let c = Pos2::new(100.0, 100.0);
        assert!(
            (scale_ratio(c, Pos2::new(150.0, 100.0), Pos2::new(200.0, 100.0)) - 2.0).abs() < 1e-4
        );
        assert!(
            (scale_ratio(c, Pos2::new(150.0, 100.0), Pos2::new(125.0, 100.0)) - 0.5).abs() < 1e-4
        );
    }
}

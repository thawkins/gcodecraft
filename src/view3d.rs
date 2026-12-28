//! The 3D view: an orbiting camera, the build plate, shaded models and the sliced toolpaths.
//! Drawn with egui's painter (flat-shaded triangles sorted back to front).

use crate::geometry::{Bounds, Vec3};
use crate::model::Triangle;
use crate::slicer::{PathKind, SliceResult};
use crate::theme;
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke};

#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    /// Degrees around the vertical axis; 0 looks at the plate from the front.
    pub yaw: f32,
    /// Degrees above the plate.
    pub pitch: f32,
    pub distance: f32,
    pub target: Vec3,
}

const FOV_DEG: f32 = 40.0;
/// How near and how far one can zoom, in mm.
const NEAREST_MM: f32 = 40.0;
const FURTHEST_MM: f32 = 2000.0;
/// Points nearer to the eye than this (mm) are not drawn.
pub const NEAREST: f32 = 1.0;

impl Camera {
    pub fn for_plate(bed_x: f32, bed_y: f32) -> Self {
        Self {
            yaw: 0.0,
            pitch: 38.0,
            distance: bed_x.max(bed_y) * 1.7,
            target: Vec3::new(0.0, 0.0, 15.0),
        }
    }

    fn basis(&self) -> (Vec3, Vec3, Vec3, Vec3) {
        let (sy, cy) = self.yaw.to_radians().sin_cos();
        let (sp, cp) = self.pitch.to_radians().sin_cos();
        let offset = Vec3::new(sy * cp, -cy * cp, sp) * self.distance;
        let eye = self.target + offset;
        let forward = (offset * -1.0).normalized();
        let right = forward.cross(Vec3::new(0.0, 0.0, 1.0)).normalized();
        let up = right.cross(forward);
        (eye, forward, right, up)
    }

    fn focal(rect: Rect) -> f32 {
        rect.height() / (2.0 * (FOV_DEG.to_radians() / 2.0).tan())
    }

    /// Screen position and depth of a point, or None when it is behind the camera.
    /// Projecting many points? Build a `View` once and use `View::project`.
    pub fn project(&self, p: Vec3, rect: Rect) -> Option<(Pos2, f32)> {
        View::new(self, rect).project(p)
    }

    /// The ray from the eye through `screen`: its start and direction (not unit length).
    pub fn ray(&self, screen: Pos2, rect: Rect) -> (Vec3, Vec3) {
        let (eye, forward, right, up) = self.basis();
        let f = Self::focal(rect);
        let c = rect.center();
        let dir = forward + right * ((screen.x - c.x) / f) + up * (-(screen.y - c.y) / f);
        (eye, dir)
    }

    /// Where the mouse ray meets the plate (z = 0).
    pub fn plate_point(&self, screen: Pos2, rect: Rect) -> Option<Vec3> {
        self.level_point(screen, rect, 0.0)
    }

    /// Where the mouse ray meets the level plane at `height`.
    pub fn level_point(&self, screen: Pos2, rect: Rect, height: f32) -> Option<Vec3> {
        let (eye, dir) = self.ray(screen, rect);
        if dir.z.abs() < 1e-6 {
            return None;
        }
        let t = (height - eye.z) / dir.z;
        (t > 0.0).then(|| eye + dir * t)
    }

    /// Turns around what is looked at, no lower than `lowest` degrees above the plate.
    pub fn orbit(&mut self, delta: egui::Vec2, lowest: f32) {
        self.yaw -= delta.x * 0.4;
        self.pitch = (self.pitch + delta.y * 0.4).clamp(lowest, 89.0);
    }

    pub fn pan(&mut self, delta: egui::Vec2, rect: Rect) {
        let (_, _, right, up) = self.basis();
        let scale = self.distance / Self::focal(rect);
        self.target = self.target + right * (-delta.x * scale) + up * (delta.y * scale);
    }

    /// Turns to look straight at a surface that faces `normal`, with `middle` in the centre.
    pub fn look_at(&mut self, middle: Vec3, normal: Vec3) {
        let level = normal.x.hypot(normal.y);
        if level > 1e-3 {
            self.yaw = normal.x.atan2(-normal.y).to_degrees();
        } else {
            self.yaw = 0.0;
        }
        // Not quite straight up or down, where there is no telling which way is up.
        self.pitch = normal.z.atan2(level).to_degrees().clamp(-89.0, 89.0);
        self.target = middle;
    }

    pub fn zoom(&mut self, scroll: f32) {
        self.zoom_by((scroll * 0.0015).exp());
    }

    /// Makes what is looked at so many times as large.
    pub fn zoom_by(&mut self, times: f32) {
        // `fit` can have gone further away than one can zoom out.
        let furthest = self.distance.max(FURTHEST_MM);
        self.distance = (self.distance / times).clamp(NEAREST_MM, furthest);
    }

    /// Moves so that this box fills the view, but keeps the direction it looks in.
    pub fn fit(&mut self, bounds: &Bounds, rect: Rect) {
        /// How much of the view the box may take up.
        const SHARE: f32 = 0.85;
        if !bounds.is_valid() {
            return;
        }
        let (_, forward, right, up) = self.basis();
        let (middle, half) = (bounds.center(), bounds.size() * 0.5);
        let corners = [-1.0, 1.0].into_iter().flat_map(|x| {
            let sides = [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)];
            sides.map(|(y, z)| Vec3::new(half.x * x, half.y * y, half.z * z))
        });
        let corners: Vec<Vec3> = corners.collect();
        // Along one side of the picture, a corner that is `off` from the middle and `near`
        // mm nearer than it is in view when `off - shift` is at most `(distance - near) *
        // slope`, both ways. Gives the least distance for which there is such a shift, and
        // that shift.
        let across = |side: Vec3, pixels: f32| {
            let slope = SHARE * pixels.max(1.0) / 2.0 / Self::focal(rect).max(1.0);
            let reach = |sign: f32| {
                let each = corners.iter().map(|c| {
                    let near = -c.dot(forward);
                    c.dot(side) * sign + near * slope
                });
                each.fold(f32::MIN, f32::max)
            };
            let (high, low) = (reach(1.0), reach(-1.0));
            ((high + low) / (2.0 * slope), (high - low) / 2.0)
        };
        let (wide, along) = across(right, rect.width());
        let (tall, upward) = across(up, rect.height());
        // The end of a thin rod can be in view but too close to the eye to be drawn.
        let nearest = corners.iter().map(|c| -c.dot(forward));
        let clear = nearest.fold(0.0, f32::max) + 2.0 * NEAREST;
        self.distance = wide.max(tall).max(clear).max(NEAREST_MM);
        self.target = middle + right * along + up * upward;
    }

    /// How many millimetres one screen pixel spans at the depth of `p`.
    pub fn world_per_pixel(&self, p: Vec3, rect: Rect) -> f32 {
        let (eye, forward, _, _) = self.basis();
        (p - eye).dot(forward).max(1.0) / Self::focal(rect)
    }

    /// Unit vector from the point looked at towards the camera.
    pub fn toward_eye(&self) -> Vec3 {
        let (_, forward, _, _) = self.basis();
        forward * -1.0
    }

    /// Where the light on the models comes from: over the viewer's shoulder.
    pub fn light_dir(&self) -> Vec3 {
        let (_, forward, right, up) = self.basis();
        (forward * -1.0 + up * 0.6 + right * 0.3).normalized()
    }
}

/// A camera's view basis and screen mapping for one rect, worked out once so that
/// projecting many points (a whole mesh or toolpath) does not redo the trigonometry.
pub struct View {
    pub eye: Vec3,
    /// Unit vector from the eye into the picture.
    pub forward: Vec3,
    right: Vec3,
    up: Vec3,
    focal: f32,
    center: Pos2,
}

impl View {
    pub fn new(cam: &Camera, rect: Rect) -> Self {
        let (eye, forward, right, up) = cam.basis();
        Self {
            eye,
            forward,
            right,
            up,
            focal: Camera::focal(rect),
            center: rect.center(),
        }
    }

    /// Same result as `Camera::project` for the camera and rect this view was built from.
    pub fn project(&self, p: Vec3) -> Option<(Pos2, f32)> {
        let v = p - self.eye;
        let depth = v.dot(self.forward);
        if depth < NEAREST {
            return None;
        }
        let f = self.focal / depth;
        let c = self.center;
        Some((
            Pos2::new(c.x + v.dot(self.right) * f, c.y - v.dot(self.up) * f),
            depth,
        ))
    }
}

/// The lines on the plate.
#[derive(Clone, Copy, Debug)]
pub struct PlateGrid {
    /// How far apart they are.
    pub step: f32,
    /// Every how many of them is a stronger one.
    pub strong: usize,
    /// Whether they count from the plate's corner rather than its middle.
    pub from_corner: bool,
}

impl Default for PlateGrid {
    /// Prepare's: 10 mm apart.
    fn default() -> Self {
        Self {
            step: 10.0,
            strong: 5,
            from_corner: false,
        }
    }
}

impl PlateGrid {
    /// Where its lines are along a side of the plate that reaches from -`half` to `half`,
    /// each with whether it is a stronger one.
    pub fn lines(&self, half: f32) -> impl Iterator<Item = (f32, bool)> {
        let Self { step, strong, .. } = *self;
        let start = if self.from_corner { -half } else { 0.0 };
        let first = ((-half - start) / step).ceil() as i32;
        let last = ((half - start) / step).floor() as i32;
        let is_strong = move |i: i32| i.rem_euclid(strong as i32) == 0;
        (first..=last).map(move |i| (start + i as f32 * step, is_strong(i)))
    }
}

/// Grey plate with these lines on it, if any, and the outline of the printable volume.
pub fn draw_plate(
    painter: &egui::Painter,
    cam: &Camera,
    rect: Rect,
    bed_x: f32,
    bed_y: f32,
    max_z: f32,
    grid: Option<PlateGrid>,
) {
    let view = View::new(cam, rect);
    let (hx, hy) = (bed_x / 2.0, bed_y / 2.0);
    let corners = [
        Vec3::new(-hx, -hy, 0.0),
        Vec3::new(hx, -hy, 0.0),
        Vec3::new(hx, hy, 0.0),
        Vec3::new(-hx, hy, 0.0),
    ];
    let pts: Vec<Pos2> = corners
        .iter()
        .filter_map(|c| view.project(*c).map(|p| p.0))
        .collect();
    if pts.len() == 4 {
        painter.add(Shape::convex_polygon(pts, theme::PLATE, Stroke::NONE));
    }
    let line = |a: Vec3, b: Vec3, stroke: Stroke| {
        if let (Some(pa), Some(pb)) = (view.project(a), view.project(b)) {
            painter.line_segment([pa.0, pb.0], stroke);
        }
    };
    let minor = Stroke::new(1.0, theme::PLATE_GRID);
    let major = Stroke::new(1.2, theme::PLATE_GRID_MAJOR);
    let stroke = |strong| if strong { major } else { minor };
    if let Some(grid) = grid {
        for (x, strong) in grid.lines(hx) {
            line(
                Vec3::new(x, -hy, 0.0),
                Vec3::new(x, hy, 0.0),
                stroke(strong),
            );
        }
        for (y, strong) in grid.lines(hy) {
            line(
                Vec3::new(-hx, y, 0.0),
                Vec3::new(hx, y, 0.0),
                stroke(strong),
            );
        }
    }
    let edge = Stroke::new(1.5, theme::PLATE_EDGE);
    let volume = Stroke::new(1.0, theme::VOLUME_EDGE);
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        line(a, b, edge);
        let lift = Vec3::new(0.0, 0.0, max_z);
        line(a + lift, b + lift, volume);
        line(a, a + lift, volume);
    }
    // Front marker so people know which side faces them.
    if let Some((p, _)) = view.project(Vec3::new(0.0, -hy - 6.0, 0.0)) {
        painter.text(
            p,
            egui::Align2::CENTER_CENTER,
            "front",
            egui::FontId::proportional(12.0),
            theme::TEXT_DIM,
        );
    }
}

/// One object to draw: its plate triangles and its colour.
pub struct DrawObject<'a> {
    pub triangles: &'a [Triangle],
    pub color: Color32,
}

/// Cached projection and shading data for the unchanged plate geometry.
#[derive(Default)]
pub struct ObjectDrawCache {
    key: Option<DrawCacheKey>,
    faces: Vec<ProjectedFace>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct DrawCacheKey {
    camera: [u32; 8],
    rect: [u32; 4],
}

struct ProjectedFace {
    object: usize,
    depth: f32,
    points: [Pos2; 3],
    shade: f32,
}

impl ObjectDrawCache {
    /// Drops cached geometry after an object's triangles or transforms change.
    pub fn clear(&mut self) {
        self.key = None;
    }

    fn key(cam: &Camera, rect: Rect) -> DrawCacheKey {
        DrawCacheKey {
            camera: [
                cam.yaw.to_bits(),
                cam.pitch.to_bits(),
                cam.distance.to_bits(),
                cam.target.x.to_bits(),
                cam.target.y.to_bits(),
                cam.target.z.to_bits(),
                Camera::focal(rect).to_bits(),
                rect.center().x.to_bits(),
            ],
            rect: [
                rect.min.x.to_bits(),
                rect.min.y.to_bits(),
                rect.max.x.to_bits(),
                rect.max.y.to_bits(),
            ],
        }
    }

    fn rebuild(&mut self, cam: &Camera, rect: Rect, objects: &[DrawObject<'_>]) {
        let view = View::new(cam, rect);
        let light = cam.light_dir();
        let eye = view.eye;
        self.faces.clear();
        for (object, obj) in objects.iter().enumerate() {
            for t in obj.triangles {
                let n = (t[1] - t[0]).cross(t[2] - t[0]).normalized();
                if n.dot(t[0] - eye) > 0.0 {
                    continue;
                }
                let (Some(a), Some(b), Some(c)) =
                    (view.project(t[0]), view.project(t[1]), view.project(t[2]))
                else {
                    continue;
                };
                self.faces.push(ProjectedFace {
                    object,
                    depth: (a.1 + b.1 + c.1) / 3.0,
                    points: [a.0, b.0, c.0],
                    shade: brightness(n, light),
                });
            }
        }
        self.faces.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    }
}

/// Draws model geometry using cached projection data until the camera or geometry changes.
pub fn draw_objects_cached(
    painter: &egui::Painter,
    cam: &Camera,
    rect: Rect,
    objects: &[DrawObject<'_>],
    cache: &mut ObjectDrawCache,
) {
    let key = ObjectDrawCache::key(cam, rect);
    if cache.key != Some(key) {
        cache.rebuild(cam, rect, objects);
        cache.key = Some(key);
    }
    let mut mesh = egui::Mesh::default();
    for face in &cache.faces {
        let color = objects[face.object].color;
        let col = shaded(color, face.shade);
        let base = mesh.vertices.len() as u32;
        for v in face.points {
            mesh.colored_vertex(v, col);
        }
        mesh.add_triangle(base, base + 1, base + 2);
        if mesh.vertices.len() > 60_000 {
            painter.add(Shape::mesh(std::mem::take(&mut mesh)));
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// A face's colour, given the way it faces and where the light comes from.
pub fn shade(color: Color32, normal: Vec3, light: Vec3) -> Color32 {
    shaded(color, brightness(normal, light))
}

/// How bright a face is, from 0 to 1.
fn brightness(normal: Vec3, light: Vec3) -> f32 {
    0.35 + 0.65 * normal.dot(light).max(0.0)
}

/// `color` at this brightness. It is premultiplied, so changing the red, green and blue
/// keeps a see-through colour (a modifier volume) valid; opaque ones stay opaque.
fn shaded(color: Color32, brightness: f32) -> Color32 {
    let [r, g, b, a] = color.to_array();
    let dim = |c: u8| (f32::from(c) * brightness) as u8;
    Color32::from_rgba_premultiplied(dim(r), dim(g), dim(b), a)
}

/// Flat-shaded triangles of all objects, sorted back to front.
pub fn draw_objects(painter: &egui::Painter, cam: &Camera, rect: Rect, objects: &[DrawObject]) {
    let light = cam.light_dir();
    let view = View::new(cam, rect);
    let eye = view.eye;
    let mut faces: Vec<(f32, [Pos2; 3], Color32)> = Vec::new();
    for obj in objects {
        for t in obj.triangles {
            let n = (t[1] - t[0]).cross(t[2] - t[0]).normalized();
            if n.dot(t[0] - eye) > 0.0 {
                continue;
            }
            let (Some(a), Some(b), Some(c)) =
                (view.project(t[0]), view.project(t[1]), view.project(t[2]))
            else {
                continue;
            };
            let col = shade(obj.color, n, light);
            faces.push(((a.1 + b.1 + c.1) / 3.0, [a.0, b.0, c.0], col));
        }
    }
    faces.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut mesh = egui::Mesh::default();
    for (_, p, col) in faces {
        let base = mesh.vertices.len() as u32;
        for v in p {
            mesh.colored_vertex(v, col);
        }
        mesh.add_triangle(base, base + 1, base + 2);
        if mesh.vertices.len() > 60_000 {
            painter.add(Shape::mesh(std::mem::take(&mut mesh)));
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Index of the object under the mouse, nearest first.
pub fn pick_object(cam: &Camera, rect: Rect, objects: &[&[Triangle]], at: Pos2) -> Option<usize> {
    let view = View::new(cam, rect);
    let mut best: Option<(f32, usize)> = None;
    for (i, tris) in objects.iter().enumerate() {
        for t in tris.iter() {
            let (Some(a), Some(b), Some(c)) =
                (view.project(t[0]), view.project(t[1]), view.project(t[2]))
            else {
                continue;
            };
            if inside_triangle(at, a.0, b.0, c.0) {
                let d = (a.1 + b.1 + c.1) / 3.0;
                if best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, i));
                }
            }
        }
    }
    best.map(|b| b.1)
}

fn inside_triangle(p: Pos2, a: Pos2, b: Pos2, c: Pos2) -> bool {
    let s = |p1: Pos2, p2: Pos2, p3: Pos2| {
        (p1.x - p3.x) * (p2.y - p3.y) - (p2.x - p3.x) * (p1.y - p3.y)
    };
    let (d1, d2, d3) = (s(p, a, b), s(p, b, c), s(p, c, a));
    let neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    // All three zero means the triangle has no area on screen: it covers nothing.
    (neg || pos) && !(neg && pos)
}

/// How the preview colours and repeats the toolpaths.
pub struct PathLook<'a> {
    /// Whether a kind of path is shown.
    pub visible: &'a dyn Fn(PathKind) -> bool,
    /// A path's colour, given its layer index, its index in the layer and the path.
    pub color: &'a dyn Fn(usize, usize, &crate::slicer::ToolPath) -> egui::Color32,
    /// Ditto printing: the second nozzle's copy, this far along X (mm), drawn dimmed.
    pub copy_dx: Option<f32>,
}

/// Toolpaths of layers 0..=`upto`; the top one drawn brighter and thicker.
pub fn draw_toolpaths(
    painter: &egui::Painter,
    cam: &Camera,
    rect: Rect,
    result: &SliceResult,
    upto: usize,
    look: &PathLook,
) {
    let total: usize = result
        .layers
        .iter()
        .take(upto + 1)
        .map(|l| l.paths.len())
        .sum();
    let view = View::new(cam, rect);
    // Very busy prints: thin out older layers so the view stays smooth.
    let stride = (total / 40_000).max(1);
    for (li, layer) in result.layers.iter().enumerate().take(upto + 1) {
        let current = li == upto;
        if !current && li % stride != 0 {
            continue;
        }
        for (pi, path) in layer.paths.iter().enumerate() {
            if !(look.visible)(path.kind) {
                continue;
            }
            let base = (look.color)(li, pi, path);
            let (width, color) = if current {
                (2.0, base)
            } else {
                (1.0, base.gamma_multiply(0.75))
            };
            let copies = [Some(0.0), look.copy_dx];
            for (ci, dx) in copies.iter().enumerate() {
                let Some(dx) = dx else { continue };
                let mut pts: Vec<Pos2> = path
                    .points
                    .iter()
                    .filter_map(|p| view.project(Vec3::new(p.x + dx, p.y, layer.z)).map(|q| q.0))
                    .collect();
                if path.closed && !pts.is_empty() {
                    pts.push(pts[0]);
                }
                if pts.len() < 2 {
                    continue;
                }
                // The Ditto copy is drawn dimmer than the part itself.
                let color = if ci == 0 {
                    color
                } else {
                    color.gamma_multiply(0.45)
                };
                painter.add(Shape::line(pts, Stroke::new(width, color)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plate_centre_projects_into_the_view_and_back() {
        let cam = Camera::for_plate(220.0, 220.0);
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
        let (screen, depth) = cam.project(Vec3::default(), rect).unwrap();
        assert!(rect.contains(screen) && depth > 0.0);
        let back = cam.plate_point(screen, rect).unwrap();
        assert!(back.length() < 1e-2, "{back:?}");
    }

    #[test]
    fn a_point_behind_the_camera_is_not_drawn() {
        let cam = Camera::for_plate(220.0, 220.0);
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
        let behind = cam.toward_eye() * 1.0e6;
        assert!(cam.project(behind, rect).is_none());
    }

    #[test]
    fn a_triangle_squashed_to_a_point_covers_nothing() {
        let a = Pos2::new(5.0, 5.0);
        assert!(!inside_triangle(Pos2::new(100.0, 40.0), a, a, a));
        assert!(!inside_triangle(a, a, a, a));
    }

    #[test]
    fn a_real_triangle_still_covers_its_inside_and_edges() {
        let (a, b, c) = (
            Pos2::new(0.0, 0.0),
            Pos2::new(10.0, 0.0),
            Pos2::new(0.0, 10.0),
        );
        assert!(inside_triangle(Pos2::new(2.0, 2.0), a, b, c));
        assert!(inside_triangle(Pos2::new(5.0, 0.0), a, b, c), "on an edge");
        assert!(!inside_triangle(Pos2::new(9.0, 9.0), a, b, c));
    }

    fn corners(b: &Bounds) -> Vec<Vec3> {
        let pick = |i: usize, bit: usize, low: f32, high: f32| match i >> bit & 1 {
            0 => low,
            _ => high,
        };
        (0..8)
            .map(|i| {
                Vec3::new(
                    pick(i, 0, b.min.x, b.max.x),
                    pick(i, 1, b.min.y, b.max.y),
                    pick(i, 2, b.min.z, b.max.z),
                )
            })
            .collect()
    }

    fn bounds(low: [f32; 3], high: [f32; 3]) -> Bounds {
        Bounds::of([low, high].map(|[x, y, z]| Vec3::new(x, y, z)))
    }

    #[test]
    fn test_fit_shows_every_corner() {
        let boxes = [
            bounds([0.0, 0.0, 0.0], [2.0, 2.0, 2.0]),
            bounds([-5.0, -5.0, 0.0], [5.0, 5.0, 900.0]),
            bounds([300.0, -260.0, 40.0], [420.0, -250.0, 45.0]),
            bounds([-4000.0, 0.0, 0.0], [4000.0, 10.0, 10.0]),
        ];
        for size in [egui::vec2(1200.0, 800.0), egui::vec2(400.0, 900.0)] {
            let rect = Rect::from_min_size(Pos2::new(30.0, 50.0), size);
            for (yaw, pitch) in [(0.0, 38.0), (0.0, 89.0), (130.0, 0.0), (-60.0, -70.0)] {
                for b in &boxes {
                    let mut cam = Camera::for_plate(220.0, 220.0);
                    (cam.yaw, cam.pitch) = (yaw, pitch);
                    cam.fit(b, rect);
                    let on_screen = |p| cam.project(p, rect).expect("in front of the eye").0;
                    let seen: Vec<Pos2> = corners(b).into_iter().map(on_screen).collect();
                    assert!(seen.iter().all(|p| rect.contains(*p)), "{b:?} {seen:?}");
                    // And not much smaller than it could be, unless it is tiny.
                    let taken = Rect::from_points(&seen).size() / rect.size();
                    let least = if b.size().x > 2.0 { 0.75 } else { 0.0 };
                    assert!(taken.x.max(taken.y) > least, "{b:?} {taken:?}");
                }
            }
        }
    }

    #[test]
    fn test_fit_shows_the_near_end_of_a_thin_rod() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1200.0, 800.0));
        let rod = bounds([0.0, 0.0, 0.0], [0.4, 0.4, 300.0]);
        let mut cam = Camera::for_plate(220.0, 220.0);
        cam.pitch = 89.0;
        cam.fit(&rod, rect);
        for corner in corners(&rod) {
            let seen = cam.project(corner, rect).map(|(at, _)| rect.contains(at));
            assert_eq!(seen, Some(true), "{corner:?}");
        }
    }

    #[test]
    fn test_fit_keeps_the_direction() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut cam = Camera::for_plate(220.0, 220.0);
        (cam.yaw, cam.pitch) = (33.0, -12.0);
        cam.fit(&bounds([5.0, 5.0, 0.0], [50.0, 20.0, 80.0]), rect);
        assert_eq!((cam.yaw, cam.pitch), (33.0, -12.0));
    }

    #[test]
    fn test_zooming_far_out_goes_on_from_there() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
        let mut cam = Camera::for_plate(220.0, 220.0);
        cam.fit(&bounds([-4000.0, 0.0, 0.0], [4000.0, 10.0, 10.0]), rect);
        let far = cam.distance;
        assert!(far > 2000.0);
        cam.zoom_by(1.2);
        assert!((cam.distance - far / 1.2).abs() < 0.1);
    }
}

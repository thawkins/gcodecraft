//! Draws a design's finished bodies in the 3D view and finds the one under the mouse.

use super::body::{Body, BodyKind};
use super::marks::MarkKind;
use super::measure::Measurement;
use super::outline::Edges;
use super::paint::{self, Colour, Paint};
use super::scene::{Evaluated, Scene};
use super::sketch::Sketch;
use super::snap::Guide;
use super::underlay::Underlay;
use super::units::Units;
use super::workplane::Workplane;
use super::{BodyId, DesignDoc, Selection};
use crate::geometry::{Bounds, Vec3};
use crate::gizmo;
use crate::model::{PlacedObject, Triangle};
use crate::raster::{self, Hatch, Solid};
use crate::theme;
use crate::view3d::{Camera, PlateGrid, View};
use eframe::egui::{self, vec2, Color32, Pos2, Rect, Shape, Stroke, TextureOptions, Vec2};
use std::collections::HashMap;

/// How far from the mouse, in points, a body can be and still be picked.
const PICK_TOLERANCE: f32 = 4.0;
/// The most pixels painted for one picture. A larger view is painted coarser and
/// stretched, so that turning it stays smooth.
const MAX_PIXELS: f32 = 2_000_000.0;
/// The dashes around a hole and the gaps between them, in points.
const DASH: (f32, f32) = (6.0, 4.0);

/// What is on show: the design, its finished shapes, and what is picked out in it.
pub struct DesignView<'a> {
    pub doc: &'a DesignDoc,
    pub scene: &'a Scene,
    pub selection: &'a Selection,
    /// The body under the mouse.
    pub hovered: Option<BodyId>,
    /// Shows the solids cut open.
    pub opened: Option<&'a Opened>,
    /// Hatches faces that lean out from upright by more than this, in degrees.
    pub hatch: Option<f32>,
}

/// The solids cut off at a height, to look inside.
pub struct Opened {
    pub at: f32,
    /// What is left of each.
    pub solids: HashMap<BodyId, Vec<Triangle>>,
}

/// What the mouse is on.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub body: BodyId,
    pub point: Vec3,
    /// The triangle of the body's finished shape.
    pub triangle: usize,
}

/// The front-most body under `at`, or else the front-most one within a few points of it.
pub fn pick(cam: &Camera, rect: Rect, doc: &DesignDoc, scene: &Scene, at: Pos2) -> Option<Hit> {
    let front_most = |at: Pos2| {
        let (eye, dir) = cam.ray(at, rect);
        scene
            .shown(doc.design())
            .filter(|(_, shape)| meets(&shape.bounds, eye, dir))
            .filter_map(|(body, shape)| {
                let hit = PlacedObject::face_hit_triangles(shape.mesh.triangles(), eye, dir);
                hit.map(|(triangle, along)| {
                    let point = eye + dir * along;
                    let body = body.id;
                    (
                        Hit {
                            body,
                            point,
                            triangle,
                        },
                        along,
                    )
                })
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    };
    let around = |radius: f32| {
        (0..8)
            .filter_map(|i| {
                let turn = std::f32::consts::FRAC_PI_4 * i as f32;
                front_most(at + Vec2::angled(turn) * radius)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
    };
    front_most(at)
        .or_else(|| around(PICK_TOLERANCE / 2.0))
        .or_else(|| around(PICK_TOLERANCE))
        .map(|(hit, _)| hit)
}

/// Whether a ray passes through a box, which is quicker to tell than through a mesh.
fn meets(bounds: &Bounds, eye: Vec3, dir: Vec3) -> bool {
    let sides = [
        (bounds.min.x, bounds.max.x, eye.x, dir.x),
        (bounds.min.y, bounds.max.y, eye.y, dir.y),
        (bounds.min.z, bounds.max.z, eye.z, dir.z),
    ];
    let (mut enter, mut leave) = (0.0f32, f32::INFINITY);
    for (low, high, from, step) in sides {
        if step == 0.0 {
            if from < low || from > high {
                return false;
            }
            continue;
        }
        let (a, b) = ((low - from) / step, (high - from) / step);
        enter = enter.max(a.min(b));
        leave = leave.min(a.max(b));
    }
    // A little slack: rounding must not lose a ray that grazes a face.
    enter <= leave * 1.0001 + 1e-3
}

/// Draws short arrows along X, Y and Z at the plate's front left corner.
pub fn draw_axes(painter: &egui::Painter, cam: &Camera, rect: Rect, bed_x: f32, bed_y: f32) {
    const LENGTH_MM: f32 = 20.0;
    let corner = Vec3::new(-bed_x / 2.0, -bed_y / 2.0, 0.0);
    let axes = [
        (Vec3::new(1.0, 0.0, 0.0), gizmo::RED, "X"),
        (Vec3::new(0.0, 1.0, 0.0), gizmo::GREEN, "Y"),
        (Vec3::new(0.0, 0.0, 1.0), gizmo::BLUE, "Z"),
    ];
    let view = View::new(cam, rect);
    for (dir, color, name) in axes {
        let ends = [corner, corner + dir * LENGTH_MM].map(|p| view.project(p));
        if let [Some((from, _)), Some((to, _))] = ends {
            painter.arrow(from, to - from, Stroke::new(2.0, color));
            painter.text(
                to + (to - from).normalized() * 9.0,
                egui::Align2::CENTER_CENTER,
                name,
                egui::FontId::proportional(12.0),
                color,
            );
        }
    }
}

/// Numbers at the stronger lines of the plate's grid, counted from its front left corner.
pub fn draw_plate_numbers(
    painter: &egui::Painter,
    cam: &Camera,
    rect: Rect,
    bed: (f32, f32),
    grid: &PlateGrid,
    units: Units,
) {
    const BESIDE_MM: f32 = 5.0;
    let (hx, hy) = (bed.0 / 2.0, bed.1 / 2.0);
    let view = View::new(cam, rect);
    let write = |at: Vec3, from_corner: f32| {
        if let Some((at, _)) = view.project(at) {
            painter.text(
                at,
                egui::Align2::CENTER_CENTER,
                units.number(f64::from(from_corner), 0),
                egui::FontId::proportional(10.0),
                theme::TEXT_DIM,
            );
        }
    };
    let strong = |half: f32| {
        let lines = grid.lines(half).filter(|(_, strong)| *strong);
        // The corner itself has the axis arrows.
        lines.skip(1).map(|(at, _)| at)
    };
    for x in strong(hx) {
        write(Vec3::new(x, -hy - BESIDE_MM, 0.0), x + hx);
    }
    for y in strong(hy) {
        write(Vec3::new(-hx - BESIDE_MM, y, 0.0), y + hy);
    }
}

/// What a picture of the bodies depends on.
#[derive(Clone, Debug, PartialEq)]
struct PictureKey {
    camera: Camera,
    rect: Rect,
    size: [usize; 2],
    revision: u64,
    shapes: u64,
    opened: Option<f32>,
    hatch: Option<f32>,
}

/// A painted body's triangles by colour, and what they were sorted from.
struct Painted {
    shapes: u64,
    colour: Colour,
    paint: Vec<Paint>,
    pieces: Vec<(Colour, Vec<Triangle>)>,
}

impl Painted {
    fn of(body: &Body, shape: &Evaluated, scene: &Scene) -> Self {
        Self {
            shapes: scene.version(),
            colour: body.colour,
            paint: body.paint.clone(),
            pieces: paint::pieces(&shape.mesh, body.colour, &scene.paint(body)),
        }
    }

    fn is_current(&self, body: &Body, scene: &Scene) -> bool {
        self.shapes == scene.version() && self.colour == body.colour && self.paint == body.paint
    }
}

/// The last picture of the bodies, painted again only when something in it changed.
#[derive(Default)]
pub struct ViewCache {
    painted: HashMap<BodyId, Painted>,
    key: Option<PictureKey>,
    texture: Option<egui::TextureHandle>,
}

impl ViewCache {
    /// Remembers `key`, and says whether it differs from the last one.
    fn changed(&mut self, key: PictureKey) -> bool {
        let changed = self.key.as_ref() != Some(&key);
        self.key = Some(key);
        changed
    }
}

/// Draws the bodies, then the outlines of holes and of selected and hovered bodies.
pub fn draw(
    painter: &egui::Painter,
    cam: &Camera,
    rect: Rect,
    view: &DesignView<'_>,
    cache: &mut ViewCache,
) {
    if !rect.is_positive() {
        return;
    }
    let design = view.doc.design();
    let key = PictureKey {
        camera: cam.clone(),
        rect,
        size: picture_size(rect, painter.pixels_per_point()),
        revision: view.doc.revision(),
        shapes: view.scene.version(),
        opened: view.opened.map(|o| o.at),
        hatch: view.hatch,
    };
    let size = key.size;
    if cache.changed(key) {
        let is_painted = |b: &Body| !b.hole && !b.paint.is_empty() && view.opened.is_none();
        cache
            .painted
            .retain(|id, _| design.body(*id).is_some_and(is_painted));
        for (body, shape) in view.scene.shown(design).filter(|(b, _)| is_painted(b)) {
            let there = cache.painted.get(&body.id);
            if !there.is_some_and(|p| p.is_current(body, view.scene)) {
                cache
                    .painted
                    .insert(body.id, Painted::of(body, shape, view.scene));
            }
        }
        let mut solids: Vec<Solid> = Vec::new();
        for (body, shape) in view.scene.shown(design) {
            if let Some(painted) = cache.painted.get(&body.id) {
                solids.extend(painted.pieces.iter().map(|([r, g, b], piece)| Solid {
                    triangles: piece,
                    color: Color32::from_rgb(*r, *g, *b),
                }));
                continue;
            }
            solids.push(Solid {
                triangles: match view.opened.and_then(|o| o.solids.get(&body.id)) {
                    Some(left) => left,
                    None => shape.mesh.triangles(),
                },
                color: colour(body),
            });
        }
        cache.texture = (!solids.is_empty()).then(|| {
            const STRIPE_POINTS: f32 = 4.0;
            let stripe = STRIPE_POINTS * size[0] as f32 / rect.width();
            let hatch = view.hatch.map(|angle| Hatch {
                angle,
                color: theme::DESIGN_PROBLEM,
                stripe: stripe.round() as usize,
            });
            let picture = raster::paint(cam, rect, size, &solids, hatch);
            painter
                .ctx()
                .load_texture("design bodies", picture, TextureOptions::LINEAR)
        });
    }
    if let Some(texture) = &cache.texture {
        let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
        painter.image(texture.id(), rect, whole, Color32::WHITE);
    }
    for (body, shape) in view.scene.shown(design) {
        let selected = view.selection.contains(body.id);
        let hovered = view.hovered == Some(body.id);
        if let Some(stroke) = outline_stroke(body.hole, selected, hovered) {
            draw_outline(painter, cam, rect, (body, shape), stroke);
        }
    }
}

/// Draws a reference point as a ringed cross, or a guide line.
pub fn draw_mark(painter: &egui::Painter, cam: &Camera, rect: Rect, mark: &MarkKind) {
    const ARM: f32 = 7.0;
    let stroke = Stroke::new(1.5, theme::DESIGN_GUIDE);
    let view = View::new(cam, rect);
    let [Some((a, _)), Some((b, _))] = mark.ends().map(|p| view.project(p)) else {
        return;
    };
    match mark {
        MarkKind::Point(_) => {
            painter.circle_stroke(a, ARM * 0.6, stroke);
            for arm in [vec2(ARM, 0.0), vec2(0.0, ARM)] {
                painter.line_segment([a - arm, a + arm], stroke);
            }
        }
        MarkKind::Line { .. } => {
            painter.line_segment([a, b], stroke);
        }
    }
}

/// Draws the point a body turns about.
pub fn draw_pivot(painter: &egui::Painter, cam: &Camera, rect: egui::Rect, at: Vec3) {
    if let Some((p, _)) = cam.project(at, rect) {
        painter.circle(
            p,
            5.0,
            crate::gizmo::ORANGE,
            Stroke::new(1.5, Color32::WHITE),
        );
    }
}

/// Draws a measurement's lines, a dot at each picked point, and the numbers.
pub fn draw_measurement(
    painter: &egui::Painter,
    cam: &Camera,
    rect: Rect,
    made: &Measurement,
    points: &[Vec3],
) {
    let view = View::new(cam, rect);
    let on_screen = |p: &Vec3| view.project(*p).map(|(at, _)| at);
    let stroke = Stroke::new(2.0, Color32::WHITE);
    for line in &made.lines {
        let ends: Vec<Pos2> = line.points.iter().filter_map(on_screen).collect();
        let Some(middle) = line.label.as_ref().and_then(|_| match ends[..] {
            [a, b] => Some(a + (b - a) * 0.5),
            _ => ends.get(ends.len() / 2).copied(),
        }) else {
            painter.line(ends, stroke);
            continue;
        };
        painter.line(ends, stroke);
        let label = line.label.as_deref().unwrap_or_default();
        let font = egui::FontId::proportional(14.0);
        let text = painter.layout_no_wrap(label.into(), font, Color32::WHITE);
        let place = Rect::from_center_size(middle - vec2(0.0, 14.0), text.size());
        painter.rect_filled(place.expand(3.0), 3.0, theme::BG);
        painter.galley(place.min, text, Color32::WHITE);
    }
    for at in points.iter().filter_map(on_screen) {
        painter.circle(
            at,
            4.0,
            theme::DESIGN_WORKPLANE,
            Stroke::new(1.0, Color32::WHITE),
        );
    }
}

/// Draws a note's text on a card above the place it is pinned to.
pub fn draw_pinned(painter: &egui::Painter, at: Pos2, text: &str) {
    const ABOVE: f32 = 26.0;
    const WIDEST: f32 = 180.0;
    let font = egui::FontId::proportional(13.0);
    let text = painter.layout(text.into(), font, theme::DESIGN_NOTE_TEXT, WIDEST);
    let foot = at - vec2(0.0, ABOVE);
    let place = Rect::from_min_size(foot - vec2(0.0, text.size().y), text.size()).expand(5.0);
    painter.line_segment([at, foot], Stroke::new(1.5, theme::DESIGN_NOTE));
    painter.circle_filled(at, 3.0, theme::DESIGN_NOTE);
    painter.rect_filled(place, 3.0, theme::DESIGN_NOTE);
    painter.galley(place.min + vec2(5.0, 5.0), text, theme::DESIGN_NOTE_TEXT);
}

/// Draws the workplane as a sheet of 10 mm squares, with an arrow the way it faces.
pub fn draw_workplane(painter: &egui::Painter, cam: &Camera, rect: Rect, plane: &Workplane) {
    const SQUARES: i32 = 5;
    const SQUARE_MM: f32 = 10.0;
    let view = View::new(cam, rect);
    let on_screen = |x: f32, y: f32, z: f32| {
        let p = plane.point(Vec3::new(x, y, z) * SQUARE_MM);
        view.project(p).map(|(at, _)| at)
    };
    let line = |from: Option<Pos2>, to: Option<Pos2>, stroke: Stroke| {
        if let (Some(from), Some(to)) = (from, to) {
            painter.line_segment([from, to], stroke);
        }
    };
    let end = SQUARES as f32;
    for i in -SQUARES..=SQUARES {
        let edge = i.abs() == SQUARES;
        let color = theme::DESIGN_WORKPLANE;
        let stroke = match edge {
            true => Stroke::new(1.5, color),
            false => Stroke::new(1.0, color.gamma_multiply(0.4)),
        };
        let at = i as f32;
        line(on_screen(at, -end, 0.0), on_screen(at, end, 0.0), stroke);
        line(on_screen(-end, at, 0.0), on_screen(end, at, 0.0), stroke);
    }
    if let (Some(from), Some(to)) = (on_screen(0.0, 0.0, 0.0), on_screen(0.0, 0.0, 1.5)) {
        let stroke = Stroke::new(2.0, theme::DESIGN_WORKPLANE);
        painter.arrow(from, to - from, stroke);
    }
}

/// The colour of what is picked, or of what a click would pick.
fn pick_color(picked: bool) -> Color32 {
    if picked {
        theme::DESIGN_WORKPLANE
    } else {
        Color32::WHITE
    }
}

/// Fills in a face that is picked, or that a click would pick.
pub fn draw_face(
    painter: &egui::Painter,
    cam: &Camera,
    rect: Rect,
    triangles: &[Triangle],
    picked: bool,
) {
    fill_triangles(
        painter,
        cam,
        rect,
        triangles,
        pick_color(picked).gamma_multiply(0.6),
    );
}

/// Fills in a place that will not print well.
pub fn draw_problem(painter: &egui::Painter, cam: &Camera, rect: Rect, triangles: &[Triangle]) {
    let fill = theme::DESIGN_PROBLEM.gamma_multiply(0.85);
    fill_triangles(painter, cam, rect, triangles, fill);
}

fn fill_triangles(
    painter: &egui::Painter,
    cam: &Camera,
    rect: Rect,
    triangles: &[Triangle],
    fill: Color32,
) {
    let view = View::new(cam, rect);
    // One mesh, because polygons get softened edges, which stick out of thin triangles.
    let mut mesh = egui::Mesh::default();
    for t in triangles {
        if let [Some(a), Some(b), Some(c)] = t.map(|p| view.project(p)) {
            let first = mesh.vertices.len() as u32;
            for (at, _) in [a, b, c] {
                mesh.colored_vertex(at, fill);
            }
            mesh.add_triangle(first, first + 1, first + 2);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Draws an edge that is picked, or that a click would pick.
pub fn draw_edge(painter: &egui::Painter, cam: &Camera, rect: Rect, edge: &[Vec3], picked: bool) {
    let color = pick_color(picked);
    let view = View::new(cam, rect);
    draw_line(painter, &view, edge, false, Stroke::new(4.0, color));
}

/// How much of a sketch to show.
#[derive(Clone, Copy, Debug)]
pub enum SketchLook<'a> {
    /// Its lines only, faintly.
    Closed,
    /// Its lines and points, and which of its curves are picked.
    Open { picked: &'a [usize] },
}

/// Draws the picture under a sketch.
pub fn draw_underlay(
    painter: &egui::Painter,
    cam: &Camera,
    rect: Rect,
    sketch: &Sketch,
    underlay: &Underlay,
    texture: egui::TextureId,
) {
    /// Each way in this many pieces: within one, the picture is not drawn in perspective.
    const PIECES: u32 = 24;
    let view = View::new(cam, rect);
    let mut mesh = egui::Mesh::with_texture(texture);
    let color = Color32::WHITE.gamma_multiply(underlay.opacity);
    let part = |i: u32| i as f32 / PIECES as f32;
    for (j, i) in (0..=PIECES).flat_map(|j| (0..=PIECES).map(move |i| (j, i))) {
        let (across, down) = (part(i), part(j));
        let at = sketch.placed(underlay.placed(across.into(), down.into()));
        let Some((pos, _)) = view.project(at) else {
            // Partly behind the camera: too near to be of use.
            return;
        };
        let uv = Pos2::new(across, down);
        mesh.vertices.push(egui::epaint::Vertex { pos, uv, color });
        if i < PIECES && j < PIECES {
            let first = j * (PIECES + 1) + i;
            let below = first + PIECES + 1;
            mesh.add_triangle(first, first + 1, below);
            mesh.add_triangle(first + 1, below, below + 1);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Draws a sketch on its sheet; guides are dashed.
pub fn draw_sketch(
    painter: &egui::Painter,
    cam: &Camera,
    rect: Rect,
    sketch: &Sketch,
    look: SketchLook,
) {
    /// How far off the true curve it is drawn, in mm.
    const WITHIN: f64 = 0.02;
    let view = View::new(cam, rect);
    for (i, curve) in sketch.curves.iter().enumerate() {
        let (width, color) = match look {
            SketchLook::Closed => (1.5, theme::TEXT_DIM),
            SketchLook::Open { picked } if picked.contains(&i) => (3.5, pick_color(true)),
            SketchLook::Open { .. } => (2.0, pick_color(false)),
        };
        let line = sketch.flattened(i, WITHIN);
        let line: Vec<Vec3> = line.into_iter().map(|p| sketch.placed(p)).collect();
        draw_line(
            painter,
            &view,
            &line,
            curve.guide,
            Stroke::new(width, color),
        );
    }
    if let SketchLook::Open { .. } = look {
        for p in &sketch.points {
            if let Some((at, _)) = view.project(sketch.placed(*p)) {
                painter.circle(at, 3.0, theme::BG, Stroke::new(1.5, Color32::WHITE));
            }
        }
        for (at, note) in sketch.notes() {
            if let Some((at, _)) = view.project(sketch.placed(at)) {
                draw_note(painter, at + vec2(6.0, 4.0), &note);
            }
        }
    }
}

/// Writes something at a place on the screen.
pub fn draw_note(painter: &egui::Painter, at: Pos2, note: &str) {
    let font = egui::FontId::proportional(14.0);
    let text = painter.layout_no_wrap(note.into(), font, Color32::WHITE);
    let place = Rect::from_min_size(at, text.size());
    painter.rect_filled(place.expand(4.0), 3.0, theme::BG);
    painter.galley(place.min, text, Color32::WHITE);
}

/// Draws a line in space, dashed or not.
fn draw_line(painter: &egui::Painter, view: &View, line: &[Vec3], dashed: bool, stroke: Stroke) {
    // Points behind the camera split the line.
    let on_screen: Vec<Option<Pos2>> = line
        .iter()
        .map(|p| view.project(*p).map(|(at, _)| at))
        .collect();
    for part in on_screen.split(Option::is_none) {
        let part: Vec<Pos2> = part.iter().copied().flatten().collect();
        if part.len() < 2 {
            continue;
        }
        if dashed {
            painter.extend(Shape::dashed_line(&part, stroke, DASH.0, DASH.1));
        } else {
            painter.line(part, stroke);
        }
    }
}

/// Draws dashed lines through what a dragged body snapped to.
pub fn draw_guides(painter: &egui::Painter, cam: &Camera, rect: Rect, guides: &[Guide]) {
    let view = View::new(cam, rect);
    let stroke = Stroke::new(1.5, theme::DESIGN_GUIDE);
    for guide in guides {
        let ends = [guide.from, guide.to].map(|p| view.project(p));
        if let [Some((from, _)), Some((to, _))] = ends {
            painter.extend(Shape::dashed_line(&[from, to], stroke, DASH.0, DASH.1));
        }
    }
}

/// The picture's width and height in pixels: the screen's own, unless that is too many.
fn picture_size(rect: Rect, pixels_per_point: f32) -> [usize; 2] {
    let full = rect.size() * pixels_per_point;
    let scale = (MAX_PIXELS / (full.x * full.y)).sqrt().min(1.0);
    let pixels = (full * scale).round().max(vec2(1.0, 1.0));
    [pixels.x as usize, pixels.y as usize]
}

/// Holes share one see-through tint; solids show their own colour.
fn colour(body: &Body) -> Color32 {
    if body.hole {
        return theme::DESIGN_HOLE;
    }
    let [r, g, b] = body.colour;
    Color32::from_rgb(r, g, b)
}

/// How a body's outline is drawn, if it is. A selected body's is thicker as well as
/// coloured, so it does not take colour to tell.
fn outline_stroke(hole: bool, selected: bool, hovered: bool) -> Option<Stroke> {
    if selected {
        Some(Stroke::new(3.0, theme::OBJECT_SELECTED))
    } else if hovered {
        Some(Stroke::new(1.5, theme::TEXT))
    } else {
        hole.then(|| Stroke::new(1.5, theme::DESIGN_HOLE_EDGE))
    }
}

/// Draws a body's outline over everything, so that it shows through what is in front.
fn draw_outline(
    painter: &egui::Painter,
    cam: &Camera,
    rect: Rect,
    (body, shape): (&Body, &Evaluated),
    stroke: Stroke,
) {
    let view = View::new(cam, rect);
    // Every dot of a relief would have its own outline.
    let own = match body.kind {
        BodyKind::Relief(_) => None,
        BodyKind::Primitive(_)
        | BodyKind::Mesh(_)
        | BodyKind::Group(_)
        | BodyKind::Sketch(_)
        | BodyKind::Part(_) => shape.edges.around(view.eye),
    };
    let lines = own.or_else(|| Edges::of(&body.frame(shape.bounds)).around(view.eye));
    for line in lines.unwrap_or_default() {
        draw_line(painter, &view, &line, body.hole, stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::super::primitive::Primitive;
    use super::*;

    fn block(x: f32, y: f32, z: f32) -> Primitive {
        Primitive::Box { x, y, z }
    }

    fn worked_out(doc: &DesignDoc) -> Scene {
        let mut scene = Scene::default();
        scene.settle(doc);
        scene
    }

    fn view() -> (Camera, Rect) {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        (Camera::for_plate(220.0, 220.0), rect)
    }

    fn picked(doc: &DesignDoc, scene: &Scene, at: Pos2) -> Option<BodyId> {
        let (cam, rect) = view();
        pick(&cam, rect, doc, scene, at).map(|hit| hit.body)
    }

    #[test]
    fn test_picking_gives_the_front_most_body() {
        let mut doc = DesignDoc::default();
        let (slab, post) = doc
            .edit(|d| {
                let slab = d.add_primitive(block(200.0, 200.0, 5.0));
                let post = d.add_primitive(block(10.0, 10.0, 40.0));
                d.body_mut(post).expect("the post").hole = true;
                (slab, post)
            })
            .expect("valid");
        let (cam, rect) = view();
        let at = |p: Vec3| cam.project(p, rect).expect("in view").0;
        let post_middle = at(Vec3::new(0.0, -5.0, 20.0));
        let scene = worked_out(&doc);
        assert_eq!(picked(&doc, &scene, post_middle), Some(post));
        let beside = at(Vec3::new(60.0, 0.0, 5.0));
        assert_eq!(picked(&doc, &scene, beside), Some(slab));
        let corner = Pos2::new(2.0, 2.0);
        assert_eq!(picked(&doc, &scene, corner), None);
        // A hidden body lets the one behind it be picked.
        doc.edit(|d| d.body_mut(post).expect("the post").visible = false)
            .expect("valid");
        assert_eq!(picked(&doc, &scene, post_middle), Some(slab));
    }

    #[test]
    fn test_picking_forgives_a_near_miss() {
        let mut doc = DesignDoc::default();
        let id = doc
            .edit(|d| d.add_primitive(block(20.0, 20.0, 20.0)))
            .expect("valid");
        let scene = worked_out(&doc);
        let (cam, rect) = view();
        let edge = cam.project(Vec3::new(10.0, -10.0, 10.0), rect);
        let edge = edge.expect("in view").0;
        let beside = |d: f32| picked(&doc, &scene, edge + vec2(d, 0.0));
        assert_eq!(beside(PICK_TOLERANCE - 1.0), Some(id));
        assert_eq!(beside(PICK_TOLERANCE + 2.0), None);
    }

    /// Draws a frame and says which picture was shown.
    fn frame(
        ctx: &egui::Context,
        cam: &Camera,
        view: &DesignView<'_>,
        cache: &mut ViewCache,
    ) -> Option<PictureKey> {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(80.0, 60.0));
        let painter = egui::Painter::new(ctx.clone(), egui::LayerId::background(), rect);
        let before = cache.key.clone();
        draw(&painter, cam, rect, view, cache);
        (cache.key != before).then(|| cache.key.clone()).flatten()
    }

    #[test]
    fn test_the_picture_is_painted_again_only_when_something_in_it_changes() {
        let mut doc = DesignDoc::default();
        let id = doc
            .edit(|d| d.add_primitive(block(20.0, 20.0, 20.0)))
            .expect("valid");
        let mut scene = worked_out(&doc);
        let mut selection = Selection::default();
        let (mut cam, _) = view();
        let ctx = egui::Context::default();
        let mut cache = ViewCache::default();
        let mut painted = |cam: &Camera, doc: &DesignDoc, scene: &Scene, selection: &Selection| {
            let view = DesignView {
                doc,
                scene,
                selection,
                hovered: Some(id),
                opened: None,
                hatch: None,
            };
            frame(&ctx, cam, &view, &mut cache).is_some()
        };
        assert!(painted(&cam, &doc, &scene, &selection));
        assert!(!painted(&cam, &doc, &scene, &selection));
        // Outlines are drawn on top, so picking a body out leaves the picture alone.
        selection.set(Some(id));
        assert!(!painted(&cam, &doc, &scene, &selection));
        cam.orbit(vec2(10.0, 0.0), 5.0);
        assert!(painted(&cam, &doc, &scene, &selection));
        doc.edit(|d| d.body_mut(id).expect("the body").colour = [1, 2, 3])
            .expect("valid");
        assert!(painted(&cam, &doc, &scene, &selection));
        assert!(!painted(&cam, &doc, &scene, &selection));
        // A new shape shows as soon as it is ready, some time after the edit.
        doc.edit(|d| d.body_mut(id).expect("the body").position.x = 30.0)
            .expect("valid");
        assert!(painted(&cam, &doc, &scene, &selection));
        scene.settle(&doc);
        assert!(painted(&cam, &doc, &scene, &selection));
    }

    #[test]
    fn test_large_views_are_painted_coarser() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 500.0));
        assert_eq!(picture_size(rect, 1.0), [1000, 500]);
        let [w, h] = picture_size(rect, 4.0);
        assert!(w * h <= 2_010_000 && w == 2 * h, "{w} x {h}");
    }
}

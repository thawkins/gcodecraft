//! Exact shapes: true cylinders and flat faces rather than triangles, as needed to round,
//! bevel and hollow. This is the only code that uses OpenCASCADE, through `cadrum`.
//!
//! An imported mesh has no exact shape until one is made of it, and neither has a group that
//! holds one. STEP files hold exact shapes.

use super::body::{Body, BodyKind};
use super::cut::Stretch;
use super::feature::Feature;
use super::group::{Group, GroupOp, Surface as Skin};
use super::kernel::indexed;
use super::paint::Colour;
use super::primitive::{Primitive, ROUND_SIDES};
use super::sketch::{Form, Outline, Sketch, Vec2};
use super::solid::{Making, SketchSolid};
use super::units::short;
use crate::geometry::{Bounds, Vec3};
use crate::model::{Mesh, Triangle};
use cadrum::{
    Boundary, Color, DVec3, Edge, Face, Frame, Solid, Step, Surface, SurfaceKind, Tessellation,
};
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::sync::Arc;

/// The fewest sides at which a cylinder counts as round.
const ROUND_FROM: u32 = 32;
/// How far off an edge or face the point that names it may be, as a share of the
/// shape's longest side.
const FIND_WITHIN: f64 = 0.01;

const UNEVEN: &str = "A shape that is stretched unevenly can't be rounded or hollowed.";

const NOT_EXACT: &str = "Only shapes made in the Design tab can be rounded or hollowed, \
                         not meshes. \"Make exact\" turns a mesh with few faces into one.";

/// The most triangles a mesh can have to be made exact. More take seconds, and are round
/// shapes whose flat pieces nobody wants to round one by one.
pub const MOST_TRIANGLES: usize = 2000;

/// An exact shape that no steps lead to, as it came from a file.
#[derive(Clone, Debug)]
pub struct Kept {
    /// The library's own form, with the middle of the box around it at the origin.
    pub data: Arc<[u8]>,
    pub scale: f64,
    /// Whether it is a mirror image, left to right and front to back.
    pub mirrored: [bool; 2],
}

impl Kept {
    fn solids(&self) -> Result<Vec<Solid>, String> {
        let solids = Solid::read_brep(&mut &*self.data).map_err(went_wrong)?;
        let mirrors = [DVec3::X, DVec3::Y].into_iter().zip(self.mirrored);
        let place = |mut solid: Solid| {
            if self.scale != 1.0 {
                solid = solid.scale(DVec3::ZERO, self.scale);
            }
            for (across, _) in mirrors.clone().filter(|(_, mirrored)| *mirrored) {
                solid = solid.mirror(DVec3::ZERO, across);
            }
            solid
        };
        Ok(solids.into_iter().map(place).collect())
    }
}

/// The solids as a surface that keeps its exact shape, and where its middle was.
fn kept(solids: &[Solid]) -> Result<(Skin, Vec3), String> {
    let corners = solids.iter().flat_map(Solid::bounding_box).map(single);
    let (mesh, _) = triangles(solids, longest(Bounds::of(corners).size()))?;
    let (surface, middle) = Skin::checked(mesh)?;
    let centred: Vec<Solid> = solids
        .iter()
        .map(|s| s.clone().translate(point(middle) * -1.0))
        .collect();
    let mut data = Vec::new();
    Solid::write_brep(&centred, &mut data).map_err(went_wrong)?;
    let kept = Kept {
        data: data.into(),
        scale: 1.0,
        mirrored: [false; 2],
    };
    Ok((surface.with_exact(kept), middle))
}

/// A closed mesh as an exact shape with flat faces, and where its middle was.
pub fn from_mesh(mesh: &Mesh) -> Result<(Skin, Vec3), String> {
    kept(&faceted(mesh)?)
}

/// A closed mesh as solids: triangles that lie flat against each other become one face.
fn faceted(mesh: &Mesh) -> Result<Vec<Solid>, String> {
    let count = mesh.triangles().len();
    if count > MOST_TRIANGLES {
        return Err(format!(
            "It has {count} triangles, and a mesh can be made exact up to {MOST_TRIANGLES}. \
             \"Simplify\" can make it fewer."
        ));
    }
    let (mut solids, mut hollows) = (Vec::new(), Vec::new());
    for piece in connected(mesh) {
        let faces: Result<Vec<Face>, _> = piece.iter().map(|t| flat(&t.map(point))).collect();
        let solid = Solid::sew(&faces.map_err(went_wrong)?, 1e-6).map_err(went_wrong)?;
        let volume = |[a, b, c]: &Triangle| point(*a).dot(point(*b).cross(point(*c)));
        match piece.iter().map(volume).sum::<f64>() < 0.0 {
            true => hollows.push(solid),
            false => solids.push(solid),
        }
    }
    match hollows.is_empty() {
        true => tidy(Ok(solids)),
        false => join(&solids, &hollows),
    }
}

/// The triangles sorted into closed surfaces that don't touch.
fn connected(mesh: &Mesh) -> Vec<Vec<Triangle>> {
    let (numbers, corners) = indexed(mesh.triangles());
    let mut leader: Vec<usize> = (0..numbers.len() / 3).collect();
    let find = |leader: &mut Vec<usize>, mut i: usize| {
        while leader[i] != i {
            leader[i] = leader[leader[i]];
            i = leader[i];
        }
        i
    };
    let corners = corners.as_chunks::<3>().0;
    for [a, b, c] in corners {
        for other in [b, c] {
            let (a, b) = (
                find(&mut leader, *a as usize),
                find(&mut leader, *other as usize),
            );
            leader[b] = a;
        }
    }
    let mut pieces: HashMap<usize, Vec<Triangle>> = HashMap::new();
    for (triangle, [a, ..]) in mesh.triangles().iter().zip(corners) {
        let piece = find(&mut leader, *a as usize);
        pieces.entry(piece).or_default().push(*triangle);
    }
    let mut pieces: Vec<_> = pieces.into_iter().collect();
    pieces.sort_unstable_by_key(|(leader, _)| *leader);
    pieces.into_iter().map(|(_, piece)| piece).collect()
}

/// A flat face with these corners.
fn flat(corners: &[DVec3]) -> Result<Face, cadrum::Error> {
    let along = (corners[1] - corners[0]).normalize();
    let normal = along.cross(corners[2] - corners[0]).normalize();
    let plane = Surface {
        origin: corners[0],
        axis_z: normal,
        axis_x: along,
        kind: SurfaceKind::Plane,
    };
    Face::face(&plane, &Edge::polygon(corners)?)
}

/// The shapes in a STEP file: each with its colour if it has one, and where its middle is.
pub fn read_step(file: &[u8]) -> Result<Vec<(Option<Colour>, Skin, Vec3)>, String> {
    let solids = Solid::read_step(&mut &*file, Step::default())
        .map_err(|_| "It is not a STEP file that can be read.".to_string())?;
    if solids.is_empty() {
        return Err("There are no solids in it.".into());
    }
    let shape = |solid: Solid| {
        let part = |n: f32| (n.clamp(0.0, 1.0) * 255.0).round() as u8;
        let colour = solid.colormap().get(&solid.id());
        let colour = colour.map(|c| [part(c.r), part(c.g), part(c.b)]);
        kept(&[solid]).map(|(surface, middle)| (colour, surface, middle))
    };
    solids.into_iter().map(shape).collect()
}

/// These bodies with their finished meshes as a STEP file, moved by `origin`. A body
/// without an exact shape is written with flat faces.
pub fn write_step<'a>(
    bodies: impl Iterator<Item = (&'a Body, &'a Mesh)>,
    origin: Vec3,
) -> Result<Vec<u8>, String> {
    let mut all = Vec::new();
    for (body, mesh) in bodies {
        let [r, g, b] = body.colour.map(|part| f32::from(part) / 255.0);
        let solids = placed(body).or_else(|_| faceted(mesh));
        let solids = solids.map_err(|why| format!("{}: {why}", body.title()))?;
        all.extend(
            solids
                .into_iter()
                .map(|s| s.translate(point(origin)).color(Color { r, g, b })),
        );
    }
    let mut file = Vec::new();
    Solid::write_step(&all, &mut file, Step::default()).map_err(went_wrong)?;
    Ok(file)
}

/// A body's shape with its features, with its middle at the origin. It can take a moment
/// with many edges.
pub fn mesh(body: &Body) -> Result<Mesh, String> {
    triangles(&finished(body)?, longest(body.kind.size())).map(|(mesh, _)| mesh)
}

/// The shape of a group of these bodies, where they stand.
pub fn group_mesh(op: GroupOp, bodies: &[Body]) -> Result<Mesh, String> {
    let corners = bodies.iter().map(Body::bounds).flat_map(|b| [b.min, b.max]);
    let size = Bounds::of(corners).size();
    triangles(&assembled(op, bodies)?, longest(size)).map(|(mesh, _)| mesh)
}

/// The solid made from a sketch, standing on the sheet it was drawn on.
pub fn sketch_mesh(sketch: &Sketch, making: &Making) -> Result<Mesh, String> {
    let solids = made(sketch, making)?;
    let corners = solids.iter().flat_map(Solid::bounding_box).map(single);
    let size = longest(Bounds::of(corners).size());
    triangles(&solids, size).map(|(mesh, _)| mesh)
}

/// An edge of a body's exact shape, or a face of it.
#[derive(Clone, Debug)]
pub struct Part<Look> {
    /// The point that names it in a feature.
    pub name: Vec3,
    /// Where it is on the plate.
    pub look: Look,
}

/// What can be picked on a body: its edges as lines and its faces as triangles.
#[derive(Clone, Debug, Default)]
pub struct Parts {
    pub edges: Vec<Part<Vec<Vec3>>>,
    pub faces: Vec<Part<Vec<Triangle>>>,
}

/// The edges and faces of a body where it stands. Like `mesh`, it can take a moment.
pub fn parts(body: &Body) -> Result<Parts, String> {
    let size = body.kind.size();
    let name = |p: Vec3| Vec3::new(p.x / size.x, p.y / size.y, p.z / size.z) * 2.0;
    let place = |p: Vec3| p.turned(body.rotation) + body.position;
    let mut parts = Parts::default();
    for solid in finished(body)? {
        for edge in sharp(&solid) {
            let line = edge.approximation_segments(fineness(longest(size)));
            let line: Vec<Vec3> = line.into_iter().map(single).collect();
            let Some(middle) = halfway(&line) else {
                continue;
            };
            parts.edges.push(Part {
                name: name(middle),
                look: line.iter().copied().map(place).collect(),
            });
        }
        let (mesh, faces) = triangles(std::slice::from_ref(&solid), longest(size))?;
        for face in solid.iter_face().map(Face::id) {
            let of = mesh.triangles().iter().zip(&faces);
            let of: Vec<Triangle> = of.filter(|(_, f)| **f == face).map(|(t, _)| *t).collect();
            let area = |[a, b, c]: &Triangle| (*b - *a).cross(*c - *a).length();
            let Some([a, b, c]) = of.iter().max_by(|a, b| area(a).total_cmp(&area(b))) else {
                continue;
            };
            parts.faces.push(Part {
                name: name((*a + *b + *c) * (1.0 / 3.0)),
                look: of.iter().map(|t| t.map(place)).collect(),
            });
        }
    }
    Ok(parts)
}

/// The point halfway along a line. Its ends would not do as names: other edges have them too.
fn halfway(line: &[Vec3]) -> Option<Vec3> {
    let length = |ends: &[Vec3]| (ends[1] - ends[0]).length();
    let mut left = line.windows(2).map(length).sum::<f32>() / 2.0;
    for ends in line.windows(2) {
        let long = length(ends);
        if left <= long && long > 0.0 {
            return Some(ends[0] + (ends[1] - ends[0]) * (left / long));
        }
        left -= long;
    }
    line.last().copied()
}

fn single(v: DVec3) -> Vec3 {
    Vec3::new(v.x as f32, v.y as f32, v.z as f32)
}

fn point(v: Vec3) -> DVec3 {
    DVec3::new(v.x.into(), v.y.into(), v.z.into())
}

fn longest(size: Vec3) -> f64 {
    size.x.max(size.y).max(size.z).into()
}

/// The solids of a body, unplaced, with its features worked in.
fn finished(body: &Body) -> Result<Vec<Solid>, String> {
    let mut solids = plain(&body.kind)?;
    for feature in &body.features {
        solids = with_feature(&solids, feature, body.kind.size())?;
    }
    Ok(solids)
}

/// The solids of a body where it stands.
fn placed(body: &Body) -> Result<Vec<Solid>, String> {
    let turn = point(body.rotation);
    let turned = |s: Solid| {
        s.rotate_x(turn.x.to_radians())
            .rotate_y(turn.y.to_radians())
            .rotate_z(turn.z.to_radians())
            .translate(point(body.position))
    };
    Ok(finished(body)?.into_iter().map(turned).collect())
}

fn plain(kind: &BodyKind) -> Result<Vec<Solid>, String> {
    match kind {
        BodyKind::Primitive(shape) => primitive(*shape).map(|s| vec![s]),
        BodyKind::Mesh(surface) => match surface.exact() {
            Some(kept) => kept.solids(),
            None => Err(NOT_EXACT.into()),
        },
        BodyKind::Part(_) => Err(NOT_EXACT.into()),
        BodyKind::Relief(_) => Err("A relief can't be rounded, hollowed or offset.".into()),
        BodyKind::Group(group) => combined(group),
        BodyKind::Sketch(solid) => from_sketch(solid),
    }
}

fn went_wrong(_: cadrum::Error) -> String {
    "The exact shape could not be worked out.".into()
}

fn primitive(shape: Primitive) -> Result<Solid, String> {
    let up = |height: f32| DVec3::Z * f64::from(height);
    let round = |radius: f32, height: f32| Solid::cylinder(radius.into(), up(height));
    let (solid, height) = match shape {
        Primitive::Box { x, y, z } => {
            let half = DVec3::new(x.into(), y.into(), z.into()) / 2.0;
            (Solid::cube(-half, half), 0.0)
        }
        Primitive::Cylinder {
            radius,
            height,
            sides,
        } if sides >= ROUND_FROM => (round(radius, height), height),
        Primitive::Cylinder {
            radius,
            height,
            sides,
        }
        | Primitive::Prism {
            radius,
            sides,
            height,
        } => {
            let base = Edge::polygon(&corners(radius, sides, 0.0)).map_err(went_wrong)?;
            let solid = Solid::extrude(&base, up(height)).map_err(went_wrong)?;
            (solid, height)
        }
        Primitive::Cone {
            bottom,
            top,
            height,
        } if bottom == top => (round(bottom, height), height),
        Primitive::Cone {
            bottom,
            top,
            height,
        } => (Solid::cone(bottom.into(), top.into(), up(height)), height),
        Primitive::Sphere { radius } => (Solid::sphere(radius.into()), 0.0),
        Primitive::Tube {
            outer,
            inner,
            height,
        } => {
            let cut = (&round(outer, height) - &round(inner, height)).build();
            (cut.map_err(went_wrong)?, height)
        }
        Primitive::Torus { outer, tube } => {
            let ring = Solid::torus((outer - tube).into(), tube.into(), DVec3::Z);
            (ring, 0.0)
        }
        Primitive::Wedge { x, y, z } => {
            let half = DVec3::new(x.into(), y.into(), z.into()) / 2.0;
            let side =
                [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0)].map(|(y, z)| DVec3::new(-1.0, y, z) * half);
            let side = Edge::polygon(&side).map_err(went_wrong)?;
            let along = DVec3::X * f64::from(x);
            (Solid::extrude(&side, along).map_err(went_wrong)?, 0.0)
        }
        Primitive::Pyramid {
            radius,
            sides,
            height,
        } => (pyramid(radius, sides, height)?, 0.0),
    };
    Ok(solid.translate(up(height) / -2.0))
}

/// The corners of a flat many-sided shape at this height, the first one to the right.
fn corners(radius: f32, sides: u32, z: f64) -> Vec<DVec3> {
    let at = |i: u32| {
        let (sin, cos) = (TAU * f64::from(i) / f64::from(sides)).sin_cos();
        DVec3::new(cos, sin, 0.0) * f64::from(radius) + DVec3::Z * z
    };
    (0..sides).map(at).collect()
}

fn pyramid(radius: f32, sides: u32, height: f32) -> Result<Solid, String> {
    let half = f64::from(height) / 2.0;
    let (base, tip) = (corners(radius, sides, -half), DVec3::Z * half);
    let next = base.iter().cycle().skip(1);
    let sides = base.iter().zip(next).map(|(a, b)| flat(&[*a, *b, tip]));
    let faces: Result<Vec<Face>, _> = std::iter::once(flat(&base)).chain(sides).collect();
    let faces = faces.map_err(went_wrong)?;
    Solid::sew(&faces, 1e-6).map_err(went_wrong)
}

/// A body made from a sketch, with its middle at the origin.
fn from_sketch(solid: &SketchSolid) -> Result<Vec<Solid>, String> {
    if let Making::Hatch(_) = solid.making() {
        return Err(NOT_EXACT.into());
    }
    let by = solid.even_scale().map(f64::from).ok_or(UNEVEN)?;
    let mut making = solid.making().clone();
    if let Making::Extrude { height, .. } = &mut making {
        // This is its height after it was scaled.
        *height /= by as f32;
    }
    let mut middle = point(solid.middle());
    if let Making::Extrude { .. } = making {
        middle.z /= by;
    }
    let made = made(solid.sketch(), &making)?;
    let centred = |s: Solid| s.translate(-middle).scale(DVec3::ZERO, by);
    Ok(made.into_iter().map(centred).collect())
}

/// Makes a sketch into solids, one for each of its areas unless they touch.
fn made(sketch: &Sketch, making: &Making) -> Result<Vec<Solid>, String> {
    let sheet = |p: Vec2| DVec3::new(p.x, p.y, 0.0);
    let areas = sketch.profiles()?;
    let mut solids = Vec::new();
    match making {
        Making::Extrude { height, both } => {
            let up = DVec3::Z * f64::from(*height);
            let from = if *both { up / -2.0 } else { DVec3::ZERO };
            for area in &areas {
                let mut edges = outline_edges(sketch, &area.outer, &sheet)?;
                for hole in &area.holes {
                    edges.extend(outline_edges(sketch, hole, &sheet)?);
                }
                let solid = Solid::extrude(&edges, up).map_err(went_wrong)?;
                solids.push(solid.translate(from));
            }
        }
        Making::Revolve { about, degrees } => {
            let (origin, way) = about.line(sketch)?;
            let side = |p: Vec2| way.cross(p - origin) / way.length();
            let (mut left, mut right) = (false, false);
            for (curve, _) in areas.iter().flat_map(|a| &a.outer) {
                for p in sketch.flattened(*curve, 0.01) {
                    left |= side(p) > 1e-4;
                    right |= side(p) < -1e-4;
                }
            }
            if left && right {
                return Err("The outline crosses the line it turns about.".into());
            }
            let turn = f64::from(*degrees).to_radians();
            for area in &areas {
                let mut edges = outline_edges(sketch, &area.outer, &sheet)?;
                for hole in &area.holes {
                    edges.extend(outline_edges(sketch, hole, &sheet)?);
                }
                let solid = Solid::revolve(&edges, sheet(origin), sheet(way), turn);
                solids.push(solid.map_err(went_wrong)?);
            }
        }
        Making::Sweep { path } => {
            let place = |p: Vec2| point(path.placed(p));
            let line = path.path()?;
            let start = |o: &Outline| -> Option<DVec3> {
                let (curve, forward) = o.first()?;
                let points = path.flattened(*curve, 0.01);
                let p = if *forward {
                    points.first()
                } else {
                    points.last()
                };
                p.map(|p| place(*p))
            };
            // It starts at the end that is nearer to the sheet, and right on that.
            let back: Outline = line.iter().rev().map(|(c, f)| (*c, !f)).collect();
            let height = |o: &Outline| start(o).map_or(f64::MAX, |p| p.z.abs());
            let line = if height(&back) < height(&line) {
                back
            } else {
                line
            };
            let lift = DVec3::Z * start(&line).map_or(0.0, |p| p.z);
            let spine = outline_edges(path, &line, &|p| place(p) - lift)?;
            let up = Frame::Up(point(path.plane.normal()));
            let led = |o: &Outline| -> Result<Solid, String> {
                let made = Solid::sweep(&outline_edges(sketch, o, &sheet)?, &spine, up);
                let why = "The outline can't be led along this line. It should not run along \
                           the sheet, and bend less sharply than the outline is wide.";
                made.ok()
                    .filter(|s| s.volume() > 0.0)
                    .ok_or_else(|| why.to_string())
            };
            for area in &areas {
                let holes: Vec<Solid> = area.holes.iter().map(led).collect::<Result<_, _>>()?;
                solids.extend(join(&[led(&area.outer)?], &holes)?);
            }
        }
        Making::Loft { through, straight } => {
            let mut sections = Vec::new();
            for sketch in std::iter::once(sketch).chain(through) {
                let mut areas = sketch.profiles()?;
                let one = areas.pop().filter(|_| areas.is_empty());
                sections.push((sketch, one.ok_or("Each sketch of a loft needs one area.")?));
            }
            let holes = sections[0].1.holes.len();
            if sections.iter().any(|(_, a)| a.holes.len() != holes) {
                return Err("The sketches of a loft need as many holes each.".into());
            }
            // Outline 0 is the outer one, and the holes follow.
            let skin = |i: usize| -> Result<Solid, String> {
                let mut wires = Vec::new();
                for (n, (sketch, area)) in sections.iter().enumerate() {
                    let outline = match i {
                        0 => &area.outer,
                        i => &area.holes[i - 1],
                    };
                    wires.push(match n {
                        0 => outline_edges(sketch, outline, &sheet)?,
                        _ => outline_edges(sketch, outline, &|p| point(sketch.placed(p)))?,
                    });
                }
                let made = Solid::loft(&wires, *straight);
                made.ok()
                    .filter(|s| s.volume() > 0.0)
                    .ok_or_else(|| "These sketches can't be stretched into one shape.".into())
            };
            let holes: Vec<Solid> = (1..=holes).map(&skin).collect::<Result<_, _>>()?;
            solids = join(&[skin(0)?], &holes)?;
        }
        // Its many lines are only ever triangles.
        Making::Hatch(_) => return Err(NOT_EXACT.into()),
    }
    Ok(solids)
}

/// The curves of an outline or a path, in order, with their points put in space by `place`.
fn outline_edges(
    sketch: &Sketch,
    outline: &Outline,
    place: &dyn Fn(Vec2) -> DVec3,
) -> Result<Vec<Edge>, String> {
    let mut edges = Vec::new();
    for (curve, forward) in outline {
        /// Every how many of its points a smooth curve is led through here.
        const EVERY: usize = 4;
        let mut points = sketch.flattened(*curve, 0.01);
        if !forward {
            points.reverse();
        }
        let ends = points.first().zip(points.last());
        let (Some((a, b)), Some(halfway)) = (ends, points.get(points.len() / 2)) else {
            continue;
        };
        let (a, b, halfway) = (place(*a), place(*b), place(*halfway));
        let edge = match &sketch.curves[*curve].form {
            Form::Line { .. } => Edge::line(a, b),
            Form::Arc { .. } => Edge::arc_3pts(a, halfway, b),
            Form::Circle { middle, radius } => {
                let middle = sketch.points[*middle];
                let at = |x, y| place(middle + Vec2::new(x, y)) - place(middle);
                let axis = at(1.0, 0.0).cross(at(0.0, 1.0));
                Edge::circle(*radius, axis).map(|e| e.translate(place(middle)))
            }
            Form::Spline { .. } => {
                let mut through: Vec<DVec3> =
                    points.iter().step_by(EVERY).map(|p| place(*p)).collect();
                let closed = a.distance(b) < 1e-6;
                if closed {
                    through.pop();
                }
                let end = if closed {
                    Boundary::Periodic
                } else {
                    Boundary::NotAKnot
                };
                Edge::bspline(&through, end)
            }
        };
        edges.push(edge.map_err(went_wrong)?);
    }
    Ok(edges)
}

/// A group's shape: what `group::combine` does, with exact shapes.
fn combined(group: &Group) -> Result<Vec<Solid>, String> {
    let scale = group.scale();
    if (scale.x - scale.y).abs().max((scale.x - scale.z).abs()) > 1e-4 * scale.x {
        return Err(UNEVEN.into());
    }
    let made = assembled(group.op, &group.parts())?;
    let by = f64::from(scale.x);
    Ok(made.iter().map(|s| s.scale(DVec3::ZERO, by)).collect())
}

/// The shape of bodies made into one, where they stand. An array's copies are bodies here.
fn assembled(op: GroupOp, members: &[Body]) -> Result<Vec<Solid>, String> {
    let only_holes = members.iter().all(|m| m.hole);
    let (mut solids, mut holes) = (Vec::new(), Vec::new());
    for m in members {
        let of = if m.hole && !only_holes {
            &mut holes
        } else {
            &mut solids
        };
        of.push(placed(m)?);
    }
    let solids =
        match op {
            GroupOp::Hull | GroupOp::Adapter | GroupOp::Simplify(_) => return Err(
                "A hull, an adapter or a simplified shape can't be rounded, hollowed or offset."
                    .into(),
            ),
            GroupOp::Join | GroupOp::Array(_) | GroupOp::Offset(_) | GroupOp::Stretch(_) => {
                solids.into_iter().flatten().collect()
            }
            GroupOp::Intersect => {
                let mut left = solids.into_iter();
                let mut shared = left.next().unwrap_or_default();
                for next in left {
                    shared = meet(&shared, &next)?;
                }
                shared
            }
        };
    let holes: Vec<Solid> = holes.into_iter().flatten().collect();
    let made = join(&solids, &holes)?;
    match op {
        GroupOp::Offset(by) => made.iter().map(|s| offset(s, by)).collect(),
        GroupOp::Stretch(stretch) => {
            let from = members.first().map(|m| m.position).unwrap_or_default();
            stretched(&made, stretch, from)
        }
        GroupOp::Join
        | GroupOp::Intersect
        | GroupOp::Array(_)
        | GroupOp::Hull
        | GroupOp::Adapter
        | GroupOp::Simplify(_) => Ok(made),
    }
}

/// A solid grown by this much on every side, or shrunk when it is negative.
fn offset(solid: &Solid, by: f32) -> Result<Solid, String> {
    if by == 0.0 {
        return Ok(solid.clone());
    }
    let made = solid.offset(by.into(), solid.iter_face()).ok();
    // One shrunk beyond nothing comes back turned inside out.
    let good = |made: &Solid| {
        let (now, was) = (made.volume(), solid.volume());
        now > 0.0 && (now > was) == (by > 0.0)
    };
    made.filter(good).ok_or_else(|| {
        format!(
            "The shape can't be offset by {} mm. Try less.",
            short(by.into())
        )
    })
}

/// What `Stretch::of` does, with exact shapes.
fn stretched(solids: &[Solid], stretch: Stretch, from: Vec3) -> Result<Vec<Solid>, String> {
    let (base, along) = (point(from + stretch.through), point(stretch.along));
    let by = along * f64::from(stretch.by);
    let side = |facing: DVec3| meet(solids, &[Solid::half_space(base, facing)]);
    let (low, high) = (side(-along)?, side(along)?);
    let on_plane = |f: &&Face| {
        let square = |axis: DVec3| axis.normalize().dot(along).abs() > 1.0 - 1e-9;
        let flat = f.surface().filter(|s| matches!(s.kind, SurfaceKind::Plane));
        let near = |s: Surface| (s.origin - base).dot(along).abs() < 1e-6;
        flat.is_some_and(|s| square(s.axis_z) && near(s))
    };
    let sections = low.iter().flat_map(|s| s.iter_face().filter(on_plane));
    let (mut parts, mut area) = (Vec::new(), 0.0);
    for face in sections {
        area += face.area();
        parts.push(Solid::extrude(face.iter_edge(), by).map_err(went_wrong)?);
    }
    parts.extend(low);
    parts.extend(high.into_iter().map(|s| s.translate(by)));
    let made = join(&parts, &[])?;
    let volume = |solids: &[Solid]| solids.iter().map(Solid::volume).sum::<f64>();
    let want = volume(solids) + area * by.length();
    if (volume(&made) - want).abs() > want * 1e-4 {
        return Err("The exact shape could not be worked out.".into());
    }
    Ok(made)
}

/// All these solids as one, less the holes. Solids that don't touch stay separate.
fn join(solids: &[Solid], holes: &[Solid]) -> Result<Vec<Solid>, String> {
    let count = solids.len() as i64;
    // For each solid: inside it, and outside every hole. The numbers count from 1.
    let clause = |i: i64| {
        let outside = (1..=holes.len() as i64).map(move |h| -(count + h));
        std::iter::once(i).chain(outside).chain([0])
    };
    let clauses: Vec<i64> = (1..=count).flat_map(clause).collect();
    tidy(Solid::boolean_build(solids.iter().chain(holes), &clauses))
}

/// The space that both have.
fn meet(a: &[Solid], b: &[Solid]) -> Result<Vec<Solid>, String> {
    let pairs = (1..=a.len()).flat_map(|i| (1..=b.len()).map(move |j| (i, a.len() + j)));
    let clauses: Vec<i64> = pairs.flat_map(|(i, j)| [i as i64, j as i64, 0]).collect();
    tidy(Solid::boolean_build(a.iter().chain(b), &clauses))
}

/// Makes one face of those that lie flat against each other.
fn tidy(made: Result<Vec<Solid>, cadrum::Error>) -> Result<Vec<Solid>, String> {
    let solids = made.map_err(went_wrong)?;
    let clean = solids.iter().map(|s| s.clean().map_err(went_wrong));
    clean.collect()
}

/// A solid with some faces taken away and the faces around them grown over the gap. This
/// works where they leave whole openings, as the sides of a hole do.
fn without(solid: &Solid, picked: &[usize]) -> Result<Solid, cadrum::Error> {
    if picked.is_empty() {
        return Ok(solid.clone());
    }
    let is_picked = |i: usize| picked.contains(&i);
    let (gone, stay): (Vec<_>, Vec<_>) =
        solid.iter_face().enumerate().partition(|f| is_picked(f.0));
    let gone: HashSet<u64> = gone
        .iter()
        .flat_map(|f| f.1.iter_edge())
        .map(Edge::id)
        .collect();
    let (mut kept, mut grown) = (Vec::new(), Vec::new());
    for (_, face) in stay {
        let all = face.iter_edge().count();
        let left: Vec<&Edge> = face
            .iter_edge()
            .filter(|e| !gone.contains(&e.id()))
            .collect();
        match (left.len() == all, face.surface()) {
            (true, _) => kept.push(face),
            // The floor of a hole goes with its sides.
            (false, _) if left.is_empty() => {}
            (false, Some(surface)) if matches!(surface.kind, SurfaceKind::Plane) => {
                grown.push((plate(&surface, left)?, surface));
            }
            (false, _) => return Err(cadrum::Error::Sew("a curved face".into())),
        }
    }
    let base = |(plate, plane): &(Solid, Surface)| {
        let height = |f: &Face| (f.center() - plane.origin).dot(plane.axis_z).abs();
        plate.iter_face().position(|f| height(f) < 1e-6)
    };
    let bases = grown.iter().filter_map(|g| g.0.iter_face().nth(base(g)?));
    Solid::sew(kept.into_iter().chain(bases), 1e-6)
}

/// A plate 1 mm thick that stands on the flat face that these edges go round, whichever way
/// they run. Loops inside the outer one are openings.
fn plate(plane: &Surface, mut edges: Vec<&Edge>) -> Result<Solid, cadrum::Error> {
    let near = |a: DVec3, b: DVec3| a.distance(b) < 1e-6;
    let mut loops: Vec<Vec<&Edge>> = Vec::new();
    while let Some(first) = edges.pop() {
        let (mut ring, mut end) = (vec![first], first.end_point());
        let goes_on = |e: &&Edge, p: DVec3| near(e.start_point(), p) || near(e.end_point(), p);
        while let Some(next) = edges.iter().position(|e| goes_on(e, end)) {
            let next = edges.swap_remove(next);
            end = if near(next.start_point(), end) {
                next.end_point()
            } else {
                next.start_point()
            };
            ring.push(next);
        }
        loops.push(ring);
    }
    // The outer loop has to come first, and is the one that takes up the most room.
    let room = |ring: &Vec<&Edge>| {
        let points = ring
            .iter()
            .flat_map(|e| e.approximation_segments(fineness(1.0)));
        longest(Bounds::of(points.map(single)).size())
    };
    loops.sort_by(|a, b| room(b).total_cmp(&room(a)));
    Solid::extrude(loops.into_iter().flatten(), plane.axis_z)
}

/// Works one feature into a shape of this size.
fn with_feature(solids: &[Solid], feature: &Feature, size: Vec3) -> Result<Vec<Solid>, String> {
    let (amount, picks) = feature.parts();
    let amount = amount.unwrap_or_default();
    let mm = f64::from(amount);
    let amount = short(mm);
    let near = longest(size) * FIND_WITHIN;
    let points = picks.iter().map(|p| point(*p) * point(size) / 2.0);
    // For each solid, which of its edges or faces are picked.
    let mut picked = vec![Vec::new(); solids.len()];
    for p in points {
        let (solid, item) = match feature {
            Feature::Fillet { .. } | Feature::Chamfer { .. } => {
                let edges = |s: &Solid| nearest(sharp(s).map(|e| e.project(p).0), p);
                closest(solids.iter().map(edges), near).ok_or("An edge is no longer there.")?
            }
            Feature::Shell { .. } | Feature::Delete { .. } => {
                let faces = |s: &Solid| nearest(s.iter_face().map(|f| f.project(p).0), p);
                closest(solids.iter().map(faces), near).ok_or("A face is no longer there.")?
            }
        };
        picked[solid].push(item);
    }
    let work = |(s, picked): (&Solid, &Vec<usize>)| {
        let edges = || picked.iter().filter_map(|i| sharp(s).nth(*i));
        let open = picked.iter().filter_map(|i| s.iter_face().nth(*i));
        let (made, why) = match feature {
            Feature::Fillet { .. } => (
                s.fillet_edges(mm, edges()),
                format!("These edges can't be rounded by {amount} mm. Try a smaller radius."),
            ),
            Feature::Chamfer { .. } => (
                s.chamfer_edges(mm, edges()),
                format!("These edges can't be bevelled by {amount} mm. Try a smaller distance."),
            ),
            Feature::Delete { .. } => (
                without(s, picked),
                "These faces can't be deleted. Pick every face of a hole or of what sticks \
                 out; a rounded edge can be removed in the Properties card."
                    .into(),
            ),
            Feature::Shell { .. } => (
                s.shell(-mm, open),
                format!("A wall of {amount} mm leaves nothing hollow. Try a thinner one."),
            ),
        };
        // A wall too thick for the shape gives the shape back as it was.
        let hollow = |made: &Solid| made.volume() < s.volume() * (1.0 - 1e-6);
        let good = |made: &Solid| match feature {
            Feature::Shell { .. } => hollow(made),
            Feature::Fillet { .. } | Feature::Chamfer { .. } | Feature::Delete { .. } => true,
        };
        let fits = |made: Result<Solid, _>| made.ok().filter(|m| m.volume() > 0.0 && good(m));
        fits(made).ok_or_else(|| {
            let shell = matches!(feature, Feature::Shell { .. }) && !picked.is_empty();
            if shell && fits(s.shell(-mm, [])).is_some() {
                let why = "This face can't be left open, as when it runs on into a round edge.";
                return format!("{why} Hollow the shape first and round it after.");
            }
            why
        })
    };
    solids.iter().zip(&picked).map(work).collect()
}

/// The edges between two faces. A round face also has one where it meets itself.
fn sharp(solid: &Solid) -> impl Iterator<Item = &Edge> {
    let mut faces: HashMap<u64, u32> = HashMap::new();
    for face in solid.iter_face() {
        let edges: HashSet<u64> = face.iter_edge().map(Edge::id).collect();
        for id in edges {
            *faces.entry(id).or_default() += 1;
        }
    }
    let shared = move |e: &&Edge| faces.get(&e.id()).is_some_and(|n| *n > 1);
    solid.iter_edge().filter(shared)
}

/// The nearest of these points to `p`, as its number and distance.
fn nearest(points: impl Iterator<Item = DVec3>, p: DVec3) -> Option<(usize, f64)> {
    let far = points.map(|q| q.distance(p)).enumerate();
    far.min_by(|a, b| a.1.total_cmp(&b.1))
}

/// The nearest of all: which list it was in, and its number there; `None` when it is
/// further off than `limit`.
fn closest(
    found: impl Iterator<Item = Option<(usize, f64)>>,
    limit: f64,
) -> Option<(usize, usize)> {
    let found = found
        .enumerate()
        .filter_map(|(list, best)| best.map(|(item, far)| (list, item, far)));
    let (list, item, far) = found.min_by(|a, b| a.2.total_cmp(&b.2))?;
    (far <= limit).then_some((list, item))
}

/// How closely triangles and lines follow a shape: about as the basic shapes' own do.
fn fineness(longest: f64) -> Tessellation {
    Tessellation {
        deflection_linear: (longest * 2e-4).max(0.01),
        deflection_angular: TAU / f64::from(ROUND_SIDES),
        relative_linear: false,
    }
}

/// The surface as triangles, and the number of the face that each is on.
fn triangles(solids: &[Solid], longest: f64) -> Result<(Mesh, Vec<u64>), String> {
    let made = Solid::mesh(solids, fineness(longest)).map_err(went_wrong)?;
    let at = |i: &usize| single(made.vertices[*i]);
    let corners = made.indices.as_chunks::<3>().0;
    let (triangles, faces) = corners
        .iter()
        .map(|[a, b, c]| [at(a), at(b), at(c)])
        .zip(made.face_ids.iter().copied())
        .filter(|([a, b, c], _)| a != b && b != c && a != c)
        .unzip();
    Ok((Mesh::new(triangles), faces))
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::super::group::combine;
    use super::super::kernel::Kernel;
    use super::super::{Design, DesignDoc};
    use super::*;
    use std::f64::consts::PI;

    fn body(shape: Primitive) -> Body {
        let mut design = Design::default();
        design.add_primitive(shape);
        design.bodies.remove(0)
    }

    fn cube() -> Body {
        body(Primitive::Box {
            x: 20.0,
            y: 20.0,
            z: 20.0,
        })
    }

    fn round(radius: f32) -> Body {
        body(Primitive::Cylinder {
            radius,
            height: 20.0,
            sides: 64,
        })
    }

    fn at(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }

    fn upright_edges() -> Vec<Vec3> {
        [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)]
            .map(|(x, y)| at(x, y, 0.0))
            .to_vec()
    }

    fn volume(body: &Body) -> f64 {
        body.solid().expect("a closed solid").volume()
    }

    fn assert_volume(body: &Body, want: f64) {
        let found = volume(body);
        assert!((found / want - 1.0).abs() < 2e-3, "{found}, not {want}");
    }

    #[test]
    fn test_every_basic_shape_has_an_exact_one() {
        for shape in Primitive::DEFAULTS {
            let b = body(shape);
            let solids = finished(&b).expect("a shape");
            let exact: f64 = solids.iter().map(Solid::volume).sum();
            let flat = volume(&b);
            // The circles' flat sides cost the mesh a little.
            assert!(
                (exact / flat - 1.0).abs() < 6e-3,
                "{shape:?} {exact} {flat}"
            );
            let (found, own) = (mesh(&b).expect("a mesh").bounds(), b.kind.mesh().bounds());
            assert!((found.min - own.min).length() < 0.05, "{shape:?}");
            assert!((found.max - own.max).length() < 0.05, "{shape:?}");
        }
    }

    #[test]
    fn test_rounded_and_bevelled_edges_take_off_the_right_amount() {
        let corner = 1.0 - PI / 4.0;
        let mut b = cube();
        let edges = vec![at(1.0, 1.0, 0.0)];
        b.features = vec![Feature::Fillet { radius: 3.0, edges }];
        assert_volume(&b, 8000.0 - 9.0 * corner * 20.0);
        b.features[0] = Feature::Chamfer {
            distance: 3.0,
            edges: upright_edges(),
        };
        assert_volume(&b, 8000.0 - 4.0 * 4.5 * 20.0);
        // The rim of a cylinder.
        let mut b = round(10.0);
        let edges = vec![at(0.0, -1.0, 1.0)];
        b.features = vec![Feature::Chamfer {
            distance: 2.0,
            edges,
        }];
        assert_volume(&b, PI * 2000.0 - 117.286);
    }

    #[test]
    fn test_a_feature_follows_the_size_of_its_body() {
        let mut b = cube();
        let edges = upright_edges();
        b.features = vec![Feature::Fillet { radius: 3.0, edges }];
        b.resize(at(50.0, 30.0, 10.0));
        assert_volume(&b, 15000.0 - 36.0 * (1.0 - PI / 4.0) * 10.0);
    }

    #[test]
    fn test_a_rounded_box_with_an_open_top() {
        // Acceptance scenario A3.
        let mut b = cube();
        let (edges, open) = (upright_edges(), vec![at(0.0, 0.0, 1.0)]);
        b.features = vec![
            Feature::Fillet { radius: 3.0, edges },
            Feature::Shell { wall: 2.0, open },
        ];
        let outside = 400.0 - 36.0 * (1.0 - PI / 4.0);
        let inside = 256.0 - 4.0 * (1.0 - PI / 4.0);
        assert_volume(&b, outside * 20.0 - inside * 18.0);
        if let Feature::Shell { open, .. } = &mut b.features[1] {
            open.clear();
        }
        assert_volume(&b, outside * 20.0 - inside * 16.0);
        b.features.clear();
        assert_volume(&b, 8000.0);
    }

    #[test]
    fn test_a_feature_that_does_not_fit_says_so() {
        let mut b = cube();
        let edges = upright_edges();
        b.features = vec![Feature::Fillet {
            radius: 12.0,
            edges,
        }];
        assert!(b.solid().is_err_and(|e| e.contains("smaller radius")));
        let open = vec![at(0.0, 0.0, 1.0)];
        b.features = vec![Feature::Shell { wall: 15.0, open }];
        assert!(b.solid().is_err_and(|e| e.contains("thinner")));
        let edges = vec![at(0.0, 0.0, 0.5)];
        b.features = vec![Feature::Fillet { radius: 1.0, edges }];
        assert!(b.solid().is_err_and(|e| e.contains("no longer")));
        // Rounding an imported mesh.
        b.kind = BodyKind::Mesh(super::super::group::Surface::centred(b.kind.mesh()).0);
        assert!(b.solid().is_err_and(|e| e.contains("Make exact")));
    }

    #[test]
    fn test_an_inside_corner_is_filled() {
        let mut step = cube();
        step.position = at(20.0, 0.0, 0.0);
        step.resize(at(20.0, 20.0, 10.0));
        step.position.z = 5.0;
        let made = combine(GroupOp::Join, &[cube(), step.clone()]).expect("a shape");
        let mut design = Design {
            bodies: vec![cube(), step],
            ..Default::default()
        };
        design.bodies[1].id = "b9".parse().expect("an id");
        let ids: Vec<_> = design.bodies.iter().map(|b| b.id).collect();
        let id = design.group(&ids, made).expect("a group");
        let mut b = design.body(id).expect("the group").clone();
        assert_volume(&b, 12000.0);
        let edges = vec![at(0.0, 0.0, 0.0)];
        b.features = vec![Feature::Fillet { radius: 4.0, edges }];
        assert_volume(&b, 12000.0 + 20.0 * 16.0 * (1.0 - PI / 4.0));
        let Feature::Fillet { edges, .. } = b.features.remove(0) else {
            panic!("a fillet");
        };
        b.features = vec![Feature::Chamfer {
            distance: 4.0,
            edges,
        }];
        assert_volume(&b, 12000.0 + 20.0 * 8.0);
    }

    #[test]
    fn test_the_rim_of_a_hole_in_a_group() {
        let mut drill = round(4.0);
        drill.hole = true;
        drill.position = at(3.0, 0.0, 10.0);
        let made = combine(GroupOp::Join, &[cube(), drill.clone()]).expect("a shape");
        let mut design = Design {
            bodies: vec![cube(), drill],
            ..Default::default()
        };
        design.bodies[1].id = "b9".parse().expect("an id");
        let ids: Vec<_> = design.bodies.iter().map(|b| b.id).collect();
        let id = design.group(&ids, made).expect("a group");
        let mut b = design.body(id).expect("the group").clone();
        // At the top, 4 mm behind the middle of the hole.
        let edges = vec![at(0.3, 0.4, 1.0)];
        b.features = vec![Feature::Chamfer {
            distance: 1.0,
            edges,
        }];
        // Half a square millimetre, whose middle is a third of a millimetre out.
        let bevel = 0.5 * 2.0 * PI * (4.0 + 1.0 / 3.0);
        assert_volume(&b, 8000.0 - PI * 16.0 * 20.0 - bevel);
        // It is mirrored and sized with the group, and used by a group around it.
        b.mirror(0, 0.0);
        assert_volume(&b, 8000.0 - PI * 16.0 * 20.0 - bevel);
        let whole = combine(GroupOp::Join, &[b.clone()]).expect("a shape");
        let size = whole.size();
        assert!((size - at(20.0, 20.0, 20.0)).length() < 1e-3);
        b.kind = b.kind.with_size(at(40.0, 20.0, 20.0));
        assert!(b.solid().is_err_and(|e| e.contains("unevenly")));
    }

    #[test]
    fn test_the_bracket_and_an_array_have_exact_shapes() {
        let mut doc = DesignDoc::default();
        let build = fixture::named("bracket").expect("a fixture");
        doc.edit(build).expect("valid");
        let bracket = &doc.design().bodies[0];
        let exact: f64 = finished(bracket)
            .expect("a shape")
            .iter()
            .map(Solid::volume)
            .sum();
        assert!((exact / volume(bracket) - 1.0).abs() < 1e-3);
        // Three boxes apart from each other, each with a rounded edge.
        let mut design = Design::default();
        let id = design.add_primitive(Primitive::DEFAULTS[0]);
        let step = at(50.0, 0.0, 0.0);
        let pattern = super::super::array::Pattern::Line { count: 3, step };
        let id = design.repeat(id, pattern).expect("an array");
        let b = design.body_mut(id).expect("the array");
        let edges = vec![at(1.0, 1.0, 0.0), at(-1.0, 1.0, 0.0)];
        b.features = vec![Feature::Fillet { radius: 2.0, edges }];
        assert_volume(b, 3.0 * 8000.0 - 2.0 * 4.0 * (1.0 - PI / 4.0) * 20.0);
    }

    #[test]
    fn test_the_parts_of_a_body_name_themselves() {
        let mut b = round(10.0);
        b.position = at(50.0, 0.0, 10.0);
        let found = parts(&b).expect("parts");
        // The line where the round side meets itself is not an edge.
        assert_eq!((found.edges.len(), found.faces.len()), (2, 3));
        for edge in &found.edges {
            let whole = Bounds::of(edge.look.iter().copied());
            assert!((whole.size() - at(20.0, 20.0, 0.0)).length() < 0.1);
            assert!((whole.center().x - 50.0).abs() < 0.1);
            // Rounding it by its name works, also when the body is sized.
            let mut b = b.clone();
            let edges = vec![edge.name];
            b.features = vec![Feature::Fillet { radius: 1.0, edges }];
            b.resize(at(33.0, 33.0, 7.0));
            assert!(volume(&b) < PI * 16.5 * 16.5 * 7.0 - 15.0);
        }
        let mut b = cube();
        b.features = vec![Feature::Fillet {
            radius: 3.0,
            edges: upright_edges(),
        }];
        let rounded = parts(&b).expect("parts");
        assert_eq!(rounded.faces.len(), 10);
        let ends = rounded.faces.iter().filter(|f| f.name.z.abs() > 0.99);
        for face in ends.clone() {
            let mut b = b.clone();
            let open = vec![face.name];
            b.features.push(Feature::Shell { wall: 1.0, open });
            assert!(b.solid().is_ok(), "{:?}", face.name);
        }
        assert_eq!(ends.count(), 2);
        // A side runs on into the round edges, so it cannot be left open.
        let side = rounded.faces.iter().find(|f| f.name.x < -0.99);
        let open = vec![side.expect("a side").name];
        b.features.push(Feature::Shell { wall: 1.0, open });
        assert!(parts(&b).is_err_and(|why| why.contains("round it after")));
    }

    #[test]
    fn test_deleting_the_faces_of_a_hole_fills_it() {
        // Right through, and 5 mm into the top.
        for z in [10.0, 25.0] {
            let mut drill = round(4.0);
            drill.hole = true;
            drill.position = at(3.0, 0.0, z);
            let mut design = Design {
                bodies: vec![cube(), drill],
                ..Default::default()
            };
            design.bodies[1].id = "b9".parse().expect("an id");
            let ids: Vec<_> = design.bodies.iter().map(|b| b.id).collect();
            let made = combine(GroupOp::Join, &design.bodies).expect("a shape");
            let id = design.group(&ids, made).expect("a group");
            let mut b = design.body(id).expect("the group").clone();
            assert!(volume(&b) < 7900.0);
            // The wall of the hole, just below the top.
            b.features = vec![Feature::Delete {
                faces: vec![at(0.7, 0.0, 0.9)],
            }];
            assert_volume(&b, 8000.0);
        }
        // The side of a box can't be healed.
        let mut b = cube();
        let faces = vec![at(1.0, 0.0, 0.0)];
        b.features = vec![Feature::Delete { faces }];
        assert!(mesh(&b).is_err_and(|e| e.contains("every face")));
    }

    #[test]
    fn test_the_same_result_every_time() {
        let mut b = cube();
        let edges = upright_edges();
        b.features = vec![Feature::Fillet { radius: 3.0, edges }];
        let once = mesh(&b).expect("a mesh").into_triangles();
        assert_eq!(once, mesh(&b).expect("a mesh").triangles());
    }

    /// A group of a box with rounded edges and a drill through it.
    fn drilled() -> Body {
        let mut base = cube();
        base.features = vec![Feature::Fillet {
            radius: 3.0,
            edges: upright_edges(),
        }];
        let mut drill = round(4.0);
        drill.hole = true;
        let mut design = Design {
            bodies: vec![base, drill],
            ..Default::default()
        };
        design.bodies[1].id = "b9".parse().expect("an id");
        let ids: Vec<_> = design.bodies.iter().map(|b| b.id).collect();
        let made = combine(GroupOp::Join, &design.bodies).expect("a shape");
        let id = design.group(&ids, made).expect("a group");
        design.body(id).expect("the group").clone()
    }

    #[test]
    fn test_step_files_give_back_the_same_shapes() {
        let mut turned = drilled();
        turned.position = at(30.0, -10.0, 12.0);
        turned.rotation = at(0.0, 20.0, 45.0);
        turned.colour = [200, 40, 90];
        let mut plain = turned.clone();
        plain.kind = BodyKind::Mesh(Skin::centred(Mesh::cube(at(10.0, 10.0, 10.0))).0);
        let bodies = [turned, plain];
        let meshes: Vec<Mesh> = bodies.iter().map(|b| b.placed_mesh()).collect();
        let file = write_step(bodies.iter().zip(&meshes), at(110.0, 110.0, 0.0));
        let shapes = read_step(&file.expect("a file")).expect("its own file");
        assert_eq!(shapes.len(), 2);
        for ((colour, surface, middle), was) in shapes.iter().zip(&bodies) {
            assert_eq!(*colour, Some(was.colour));
            assert!((*middle - was.position - at(110.0, 110.0, 0.0)).length() < 0.02);
            let mut body = was.clone();
            body.kind = BodyKind::Mesh(surface.clone());
            assert!((volume(&body) / volume(was) - 1.0).abs() < 2e-3);
        }
        // The hole and the round edges are still round.
        let kept = shapes[0].1.exact().expect("exact");
        let faces = kept.solids().expect("a solid")[0].iter_face().count();
        assert_eq!(faces, 11);
        assert!(read_step(b"solid").is_err());
    }

    #[test]
    fn test_a_mesh_made_exact_can_be_rounded_and_saved() {
        let mut design = Design::default();
        let surface = Skin::centred(Mesh::cube(at(20.0, 20.0, 20.0))).0;
        let id = design.add_body("Cube".into(), BodyKind::Mesh(surface), at(0.0, 0.0, 10.0));
        design.make_exact(id).expect("few faces");
        let body = design.body_mut(id).expect("the body");
        assert!(!body.kind.is_inexact());
        body.features = vec![Feature::Fillet {
            radius: 3.0,
            edges: upright_edges(),
        }];
        let rounded = 8000.0 - (4.0 - PI) * 9.0 * 20.0;
        assert_volume(body, rounded);
        body.mirror(0, 5.0);
        body.resize(at(40.0, 40.0, 40.0));
        // The edges stay as round as they were.
        let rounded = 64000.0 - (4.0 - PI) * 9.0 * 40.0;
        assert_volume(body, rounded);
        let saved = super::super::file::to_json(&design);
        let opened = super::super::file::from_json(&saved).expect("its own file");
        let body = opened.body(id).expect("the body");
        assert_volume(body, rounded);
        // Stretched, it is only a mesh.
        let mut body = cube();
        body.kind = opened.body(id).expect("the body").kind.clone();
        body.resize(at(40.0, 40.0, 10.0));
        assert!(body.kind.is_inexact());
    }

    #[test]
    fn test_hollows_stay_and_large_meshes_are_refused() {
        let outer = Mesh::cube(at(20.0, 20.0, 20.0));
        let inner = Mesh::cube(at(10.0, 10.0, 10.0)).moved(at(0.0, 0.0, 5.0));
        let mut inner = inner.into_triangles();
        inner.iter_mut().for_each(|t| t.swap(1, 2));
        let mesh = Mesh::joined([outer, Mesh::new(inner)]);
        let (surface, _) = from_mesh(&mesh).expect("a box with a hollow");
        let mut body = cube();
        body.kind = BodyKind::Mesh(surface);
        assert_volume(&body, 7000.0);
        let mut ball = body.kind.mesh().into_triangles();
        let one = ball[0];
        ball.resize(MOST_TRIANGLES + 1, one);
        assert!(from_mesh(&Mesh::new(ball)).is_err_and(|why| why.contains("Simplify")));
    }
}

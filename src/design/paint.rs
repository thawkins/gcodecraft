//! Colours on parts of a body's surface, and the filament that stands for each colour.
//! Like a feature, a painted place is named by a point on it, so that it is found again
//! when the shape has other measurements.

use super::body::Body;
use super::kernel::indexed;
use super::{Design, PlateId};
use crate::geometry::Vec3;
use crate::model::{Mesh, Triangle};
use std::collections::HashMap;

/// Red, green and blue.
pub type Colour = [u8; 3];

/// The most painted places on one body.
pub const MAX_PAINTS: usize = 500;
/// The highest filament number that slicers know.
pub const MAX_FILAMENT: u8 = 16;

/// A painted place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paint {
    /// A point in it. On a body, 0 is the middle of the shape and 1 its side, in each of
    /// its own directions.
    pub at: Vec3,
    /// The way the surface faces there; on a body, in its own directions.
    pub normal: Vec3,
    /// Whether it ends where the surface bends, rather than at the next sharp edge.
    pub flat: bool,
    pub colour: Colour,
}

impl Paint {
    /// Makes it fit the mirror image of its body, in one of its own directions.
    pub(super) fn mirror(&mut self, axis: usize) {
        for p in [&mut self.at, &mut self.normal] {
            *[&mut p.x, &mut p.y, &mut p.z][axis] *= -1.0;
        }
    }
}

impl Body {
    /// Painted places of this body as they are on the plate.
    pub fn place_paint(&self, paint: &[Paint]) -> Vec<Paint> {
        let half = self.kind.size() * 0.5;
        let placed = |p: &Paint| {
            let from_middle = Vec3::new(half.x * p.at.x, half.y * p.at.y, half.z * p.at.z);
            Paint {
                at: self.position + from_middle.turned(self.rotation),
                normal: p.normal.turned(self.rotation),
                ..*p
            }
        };
        paint.iter().map(placed).collect()
    }

    /// Paints a place, given as it is on the plate. `mesh` is the body's finished shape.
    /// Places that it covers are forgotten.
    pub fn paint(&mut self, new: Paint, mesh: &Mesh) {
        let skin = Skin::of(mesh);
        let regions: Vec<Vec<usize>> = self
            .place_paint(&self.paint)
            .iter()
            .map(|p| skin.find(p).map_or(Vec::new(), |t| skin.region(t, p.flat)))
            .collect();
        let Some(triangle) = skin.find(&new) else {
            return;
        };
        let covered = skin.region(triangle, new.flat);
        let mut hidden = regions
            .iter()
            .map(|region| region.iter().all(|t| covered.binary_search(t).is_ok()));
        self.paint.retain(|_| !hidden.next().unwrap_or(false));
        let now = skin.colours(self.colour, &self.place_paint(&self.paint));
        if covered.iter().all(|t| now[*t] == new.colour) || self.paint.len() >= MAX_PAINTS {
            return;
        }
        let half = self.kind.size() * 0.5;
        let own = |v: Vec3| {
            let along = |x, y, z| v.dot(Vec3::new(x, y, z).turned(self.rotation));
            Vec3::new(
                along(1.0, 0.0, 0.0),
                along(0.0, 1.0, 0.0),
                along(0.0, 0.0, 1.0),
            )
        };
        let at = own(new.at - self.position);
        self.paint.push(Paint {
            at: Vec3::new(at.x / half.x, at.y / half.y, at.z / half.z),
            normal: own(new.normal),
            ..new
        });
    }

    /// Brings its painted places into range.
    pub(super) fn clamp_paint(&mut self) {
        let is_finite = |v: Vec3| v.x.is_finite() && v.y.is_finite() && v.z.is_finite();
        self.paint
            .retain(|p| is_finite(p.at) && is_finite(p.normal));
        self.paint.truncate(MAX_PAINTS);
    }
}

/// A finished shape's surface, for finding the places on it.
struct Skin<'a> {
    triangles: &'a [Triangle],
    normals: Vec<Vec3>,
    /// The triangle across each side.
    beside: Vec<[Option<usize>; 3]>,
    /// How far off a place can be and still be found.
    reach: f32,
}

impl<'a> Skin<'a> {
    fn of(mesh: &'a Mesh) -> Self {
        let (_, corners) = indexed(mesh);
        let mut open: HashMap<[u32; 2], Vec<(usize, usize)>> = HashMap::new();
        let mut beside = vec![[None; 3]; mesh.triangles.len()];
        for (t, c) in corners.as_chunks::<3>().0.iter().enumerate() {
            for side in 0..3 {
                let ends = [c[side], c[(side + 1) % 3]];
                match open.get_mut(&[ends[1], ends[0]]).and_then(Vec::pop) {
                    Some((other, its_side)) => {
                        beside[t][side] = Some(other);
                        beside[other][its_side] = Some(t);
                    }
                    None => open.entry(ends).or_default().push((t, side)),
                }
            }
        }
        let normal = |t: &Triangle| (t[1] - t[0]).cross(t[2] - t[0]).normalized();
        Self {
            triangles: &mesh.triangles,
            normals: mesh.triangles.iter().map(normal).collect(),
            beside,
            reach: 0.05 * mesh.bounds().size().length() + 0.05,
        }
    }

    /// The triangle a painted place is named by: the nearest that faces nearly its way.
    /// None when even that is far off, as when the face is gone.
    fn find(&self, paint: &Paint) -> Option<usize> {
        let far = |t: usize| (nearest_in(&self.triangles[t], paint.at) - paint.at).length();
        let facing = |t: usize| self.normals[t].dot(paint.normal);
        (0..self.triangles.len())
            .filter(|t| facing(*t) > 0.7)
            // Of those that meet at the point, the one that faces its way the most.
            .map(|t| (t, far(t) + 0.01 * (1.0 - facing(t))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|(_, far)| *far < self.reach)
            .map(|(t, _)| t)
    }

    /// The surface around a triangle, up to where it bends or, unless `flat`, to the next
    /// sharp edge. In order of number.
    fn region(&self, from: usize, flat: bool) -> Vec<usize> {
        // About 1 and 25 degrees.
        const FLAT: f32 = 0.999_85;
        const SMOOTH: f32 = 0.9;
        let mut seen = vec![false; self.triangles.len()];
        let mut todo = vec![from];
        let mut region = Vec::new();
        seen[from] = true;
        while let Some(t) = todo.pop() {
            region.push(t);
            for other in self.beside[t].into_iter().flatten() {
                let goes_on = if flat {
                    self.normals[other].dot(self.normals[from]) > FLAT
                } else {
                    self.normals[other].dot(self.normals[t]) > SMOOTH
                };
                if goes_on && !seen[other] {
                    seen[other] = true;
                    todo.push(other);
                }
            }
        }
        region.sort_unstable();
        region
    }

    /// The colour of each triangle.
    fn colours(&self, plain: Colour, paint: &[Paint]) -> Vec<Colour> {
        let mut colours = vec![plain; self.triangles.len()];
        for paint in paint {
            if let Some(from) = self.find(paint) {
                for t in self.region(from, paint.flat) {
                    colours[t] = paint.colour;
                }
            }
        }
        colours
    }
}

/// The colour of each triangle of a finished shape: `plain`, or that of the last place
/// painted there. The places are given as they are on the plate.
pub fn colours(mesh: &Mesh, plain: Colour, paint: &[Paint]) -> Vec<Colour> {
    if paint.is_empty() {
        return vec![plain; mesh.triangles.len()];
    }
    Skin::of(mesh).colours(plain, paint)
}

/// The triangles of a finished shape sorted by colour, painted as in `colours`.
pub fn pieces(mesh: &Mesh, plain: Colour, paint: &[Paint]) -> Vec<(Colour, Vec<Triangle>)> {
    let mut pieces: Vec<(Colour, Vec<Triangle>)> = Vec::new();
    for (triangle, colour) in mesh.triangles.iter().zip(colours(mesh, plain, paint)) {
        match pieces.iter_mut().find(|(c, _)| *c == colour) {
            Some((_, piece)) => piece.push(*triangle),
            None => pieces.push((colour, vec![*triangle])),
        }
    }
    pieces
}

/// The triangles that painting at this one would colour.
pub fn region(mesh: &Mesh, triangle: usize, flat: bool) -> Vec<Triangle> {
    let region = Skin::of(mesh).region(triangle, flat).into_iter();
    region.map(|t| mesh.triangles[t]).collect()
}

/// The point of a triangle that is nearest to `p`.
fn nearest_in(t: &Triangle, p: Vec3) -> Vec3 {
    let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalized();
    let on_plane = p - normal * (p - t[0]).dot(normal);
    let sides = [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])];
    let inside = |(a, b): &(Vec3, Vec3)| (*b - *a).cross(on_plane - *a).dot(normal) >= 0.0;
    if sides.iter().all(inside) {
        return on_plane;
    }
    let on_side = |(a, b): (Vec3, Vec3)| {
        let along = b - a;
        let share = (p - a).dot(along) / along.dot(along).max(1e-12);
        a + along * share.clamp(0.0, 1.0)
    };
    let points = sides.map(on_side);
    let far = |q: &Vec3| (*q - p).length();
    let nearer = |a: Vec3, b: Vec3| if far(&b) < far(&a) { b } else { a };
    nearer(nearer(points[0], points[1]), points[2])
}

impl Design {
    /// The colours that the solids of a plate have, in the order they first come up, each
    /// with its filament's number.
    pub fn filaments(&self, plate: PlateId) -> Vec<(Colour, u8)> {
        let solids = self.bodies.iter().filter(|b| b.plate == plate && !b.hole);
        let used =
            solids.flat_map(|b| std::iter::once(b.colour).chain(b.paint.iter().map(|p| p.colour)));
        let mut filaments: Vec<(Colour, u8)> = Vec::new();
        for colour in used {
            if filaments.iter().all(|(c, _)| *c != colour) {
                let chosen = self.filaments.iter().find(|(c, _)| *c == colour);
                let next = (filaments.len() + 1).min(MAX_FILAMENT.into()) as u8;
                filaments.push((colour, chosen.map_or(next, |(_, n)| *n)));
            }
        }
        filaments
    }

    /// Chooses the filament for a colour.
    pub fn set_filament(&mut self, colour: Colour, number: u8) {
        let number = number.clamp(1, MAX_FILAMENT);
        self.filaments.retain(|(c, _)| *c != colour);
        self.filaments.push((colour, number));
    }
}

#[cfg(test)]
mod tests {
    use super::super::file;
    use super::super::primitive::Primitive;
    use super::*;

    const RED: Colour = [255, 0, 0];
    const GREEN: Colour = [0, 255, 0];

    fn paint(at: [f32; 3], normal: [f32; 3], flat: bool, colour: Colour) -> Paint {
        let [at, normal] = [at, normal].map(|[x, y, z]| Vec3::new(x, y, z));
        Paint {
            at,
            normal,
            flat,
            colour,
        }
    }

    /// The painted area of each of the two colours.
    fn areas(body: &Body) -> [f64; 2] {
        let mesh = body.placed_mesh();
        let colours = colours(&mesh, body.colour, &body.place_paint(&body.paint));
        [RED, GREEN].map(|colour| {
            let painted = mesh.triangles.iter().zip(&colours);
            let triangles = painted.filter(|(_, c)| **c == colour).map(|(t, _)| *t);
            let mesh = Mesh {
                triangles: triangles.collect(),
            };
            mesh.area()
        })
    }

    fn near(a: [f64; 2], b: [f64; 2]) {
        assert!(
            (a[0] - b[0]).abs() < 0.01 * b[0].max(1.0),
            "{a:?} for {b:?}"
        );
        assert!(
            (a[1] - b[1]).abs() < 0.01 * b[1].max(1.0),
            "{a:?} for {b:?}"
        );
    }

    fn body(shape: Primitive) -> Body {
        let mut design = Design::default();
        let id = design.add_primitive(shape);
        design.body(id).expect("a body").clone()
    }

    #[test]
    fn test_paint_covers_a_face_and_stays_on_it() {
        let mut b = body(Primitive::DEFAULTS[0]);
        let mesh = b.placed_mesh();
        b.paint(paint([3.0, 4.0, 20.0], [0.0, 0.0, 1.0], false, RED), &mesh);
        b.paint(
            paint([10.0, 1.0, 5.0], [1.0, 0.0, 0.0], false, GREEN),
            &mesh,
        );
        near(areas(&b), [400.0, 400.0]);
        b.resize(Vec3::new(10.0, 20.0, 40.0));
        b.turn_to(Vec3::new(20.0, 30.0, 40.0));
        b.position = Vec3::new(50.0, -20.0, 60.0);
        near(areas(&b), [200.0, 800.0]);
        b.mirror(0, 0.0);
        near(areas(&b), [200.0, 800.0]);
        // The mirror image has it on the other side.
        assert_eq!(b.paint[0].at.z.signum(), 1.0);
    }

    #[test]
    fn test_new_paint_takes_the_place_of_the_old() {
        let mut b = body(Primitive::DEFAULTS[0]);
        let mesh = b.placed_mesh();
        let top = |colour| paint([3.0, 4.0, 20.0], [0.0, 0.0, 1.0], false, colour);
        b.paint(top(RED), &mesh);
        b.paint(top(GREEN), &mesh);
        assert_eq!(b.paint.len(), 1);
        near(areas(&b), [0.0, 400.0]);
        // Its own colour takes the paint off.
        b.paint(top(b.colour), &mesh);
        assert!(b.paint.is_empty());
    }

    #[test]
    fn test_paint_goes_round_a_curve_unless_it_is_flat() {
        let round = Primitive::Cylinder {
            radius: 10.0,
            height: 20.0,
            sides: 64,
        };
        let mesh = body(round).placed_mesh();
        let side = mesh
            .triangles
            .iter()
            .find(|t| t.iter().any(|p| p.z != t[0].z));
        let [a, b, c] = *side.expect("a side");
        let normal = (b - a).cross(c - a).normalized();
        let middle = (a + b + c) * (1.0 / 3.0);
        for (flat, share) in [(false, 1.0), (true, 1.0 / 64.0)] {
            let mut b = body(round);
            let place = Paint {
                at: middle,
                normal,
                flat,
                colour: RED,
            };
            b.paint(place, &mesh);
            near(areas(&b), [std::f64::consts::TAU * 200.0 * share, 0.0]);
        }
    }

    #[test]
    fn test_colours_have_filaments_that_are_saved() {
        let mut d = Design::default();
        let id = d.add_primitive(Primitive::DEFAULTS[0]);
        let mesh = d.bodies[0].placed_mesh();
        let place = paint([3.0, 4.0, 20.0], [0.0, 0.0, 1.0], true, RED);
        d.body_mut(id).expect("a body").paint(place, &mesh);
        let own = d.bodies[0].colour;
        let plate = d.active_plate;
        assert_eq!(d.filaments(plate), [(own, 1), (RED, 2)]);
        d.set_filament(own, 4);
        d.set_filament(RED, 99);
        let back = file::from_json(&file::to_json(&d)).expect("a design");
        assert_eq!(back.filaments(plate), [(own, 4), (RED, MAX_FILAMENT)]);
        assert_eq!(back.bodies, d.bodies);
    }
}

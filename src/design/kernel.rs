//! The geometry kernel behind the Design tab: joins, cuts and intersects closed solids,
//! works on flat shapes and extrudes them.
//!
//! Everything else works through the `Kernel` trait, so the library doing the geometry
//! can be replaced without touching the rest of the design code.

use crate::design::flat::{arc_steps, Contour, Outline, P2};
use crate::geometry::Vec3;
use crate::model::Mesh;
use clipper2_rust::{union_subjects_d, FillRule, PathsD, Point};
use manifold_rust::cross_section::CrossSection;
use manifold_rust::linalg::Vec2;
use std::collections::HashMap;

/// The decimal places `manifold-rust` keeps when it works on flat shapes.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Task P2 puts these shapes to use")
)]
const PRECISION: i32 = 8;

/// A flat shape held by a geometry library.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Task P2 puts these shapes to use")
)]
pub trait Flat: Sized {
    /// Fills the closed contours together by the even-odd rule, whatever their
    /// winding or order. Overlapping areas cancel, so a contour given twice leaves
    /// nothing.
    fn from_outline(outline: &Outline) -> Self;
    /// The shape's contours.
    fn to_outline(&self) -> Outline;
    /// Both shapes as one.
    fn union(&self, other: &Self) -> Self;
    /// This shape with `other` cut out of it.
    fn difference(&self, other: &Self) -> Self;
    /// Only the area both shapes share.
    fn intersection(&self, other: &Self) -> Self;
    /// Grown outwards with round corners, or shrunk for a negative distance.
    fn offset(&self, distance: f64) -> Self;
    /// A line drawn `width` wide, with round ends and joins.
    fn stroke(points: &[P2], width: f64) -> Self;
    /// Whether nothing is left.
    fn is_empty(&self) -> bool;
}

/// A closed solid held by a geometry library.
pub trait Kernel: Sized {
    /// The flat shapes this kernel works with.
    type Flat: Flat;
    /// Takes a closed mesh in; a mesh that is open or not a solid gives an error.
    fn from_mesh(mesh: &Mesh) -> Result<Self, String>;
    /// The solid's surface as triangles.
    fn to_mesh(&self) -> Mesh;
    /// The volume in cubic millimetres.
    fn volume(&self) -> f64;
    /// Both solids as one.
    fn union(&self, other: &Self) -> Self;
    /// This solid with `other` cut out of it.
    fn difference(&self, other: &Self) -> Self;
    /// Only the space both solids share.
    fn intersection(&self, other: &Self) -> Self;
    /// A solid standing on z = 0; an empty shape or a height that is not above
    /// zero gives an error.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "Task P2 puts these shapes to use")
    )]
    fn extrude(flat: &Self::Flat, height: f64) -> Result<Self, String>;
    /// The area the solid covers seen from above.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "Task P2 puts these shapes to use")
    )]
    fn shadow(&self) -> Self::Flat;
}

/// Turns loose triangles into shared points (x, y, z in a row) and three point numbers
/// per triangle. Points are shared only when they are exactly equal.
pub fn indexed(mesh: &Mesh) -> (Vec<f64>, Vec<u32>) {
    let mut seen: HashMap<[u32; 3], u32> = HashMap::new();
    let mut points = Vec::new();
    let mut corners = Vec::with_capacity(mesh.triangles.len() * 3);
    for v in mesh.triangles.iter().flatten() {
        // Adding zero makes -0.0 and 0.0 the same key.
        let key = [v.x, v.y, v.z].map(|c| (c + 0.0).to_bits());
        let next = seen.len() as u32;
        let index = *seen.entry(key).or_insert_with(|| {
            points.extend([v.x, v.y, v.z].map(f64::from));
            next
        });
        corners.push(index);
    }
    (points, corners)
}

/// The reverse of `indexed`; `stride` is how many numbers each point takes up.
fn soup(points: &[f64], stride: usize, corners: impl Iterator<Item = usize>) -> Mesh {
    let corners: Vec<Vec3> = corners
        .map(|i| {
            let p = &points[i * stride..];
            Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
        })
        .collect();
    // A triangle with a repeated corner has no area, and would read as an open edge.
    let triangles = corners.as_chunks::<3>().0.iter().copied();
    Mesh {
        triangles: triangles
            .filter(|[a, b, c]| a != b && b != c && c != a)
            .collect(),
    }
}

/// Whether a mesh closes off a space: it is not empty, and every edge is walked as often
/// one way as the other. (Solids that only touch along an edge share it between four
/// triangles, so "exactly two triangles" would be too strict.)
pub fn is_watertight(mesh: &Mesh) -> bool {
    let (_, corners) = indexed(mesh);
    let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
    for t in corners.as_chunks::<3>().0 {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            *edges.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
        }
    }
    !edges.is_empty() && edges.values().all(|n| *n == 0)
}

/// How many sides `manifold-rust` should give a circle of this radius. A multiple
/// of four puts points on both axes, so bounds come out exact.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Task P2 puts these shapes to use")
)]
fn circle_sides(radius: f64) -> i32 {
    arc_steps(radius, 360.0).next_multiple_of(4) as i32
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Task P2 puts these shapes to use")
)]
fn finite(p: &P2) -> bool {
    p[0].is_finite() && p[1].is_finite()
}

/// A flat shape in `manifold-rust`.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Task P2 puts these shapes to use")
)]
pub struct RustFlat(CrossSection);

impl Flat for RustFlat {
    fn from_outline(outline: &Outline) -> Self {
        let paths: PathsD = outline
            .contours
            .iter()
            .filter(|c| c.closed && c.points.len() >= 3 && c.points.iter().all(finite))
            .map(|c| c.points.iter().map(|p| Point::new(p[0], p[1])).collect())
            .collect();
        let filled = union_subjects_d(&paths, FillRule::EvenOdd, PRECISION);
        let polygons = filled
            .iter()
            .map(|path| path.iter().map(|p| Vec2::new(p.x, p.y)).collect())
            .collect();
        Self(CrossSection::new(polygons))
    }

    fn to_outline(&self) -> Outline {
        let contours = self
            .0
            .to_polygons()
            .into_iter()
            .map(|polygon| Contour {
                points: polygon.into_iter().map(|p| [p.x, p.y]).collect(),
                closed: true,
            })
            .collect();
        Outline { contours }
    }

    fn union(&self, other: &Self) -> Self {
        Self(self.0.union(&other.0))
    }

    fn difference(&self, other: &Self) -> Self {
        Self(self.0.difference(&other.0))
    }

    fn intersection(&self, other: &Self) -> Self {
        Self(self.0.intersection(&other.0))
    }

    fn offset(&self, distance: f64) -> Self {
        if !distance.is_finite() {
            return Self(CrossSection::default());
        }
        // 1 is round joins; the mitre limit (2.0) is not used by them.
        let sides = circle_sides(distance);
        Self(self.0.offset_with_params(distance, 1, 2.0, sides))
    }

    fn stroke(points: &[P2], width: f64) -> Self {
        let radius = width / 2.0;
        if !radius.is_finite() || radius <= 0.0 || !points.iter().all(finite) {
            return Self(CrossSection::default());
        }
        let dot = CrossSection::circle(radius, circle_sides(radius));
        let at = |p: P2| dot.translate(Vec2::new(p[0], p[1]));
        let pieces: Vec<CrossSection> = points
            .windows(2)
            .map(|w| CrossSection::hull_cross_sections(&[at(w[0]), at(w[1])]))
            .collect();
        Self(CrossSection::compose(&pieces))
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// `manifold-rust`: the Manifold kernel ported to Rust.
pub struct RustManifold(manifold_rust::manifold::Manifold);

impl Kernel for RustManifold {
    type Flat = RustFlat;

    fn from_mesh(mesh: &Mesh) -> Result<Self, String> {
        let (vert_properties, tri_verts) = indexed(mesh);
        let solid =
            manifold_rust::manifold::Manifold::from_mesh_gl64(&manifold_rust::types::MeshGL64 {
                num_prop: 3,
                vert_properties,
                tri_verts: tri_verts.into_iter().map(u64::from).collect(),
                ..Default::default()
            });
        match solid.status() {
            manifold_rust::types::Error::NoError => Ok(Self(solid)),
            e => Err(format!("The shape is not a closed solid ({e:?}).")),
        }
    }

    fn to_mesh(&self) -> Mesh {
        let m = self.0.get_mesh_gl64(0);
        soup(
            &m.vert_properties,
            m.num_prop as usize,
            m.tri_verts.iter().map(|&i| i as usize),
        )
    }

    fn volume(&self) -> f64 {
        self.0.volume()
    }

    fn union(&self, other: &Self) -> Self {
        Self(self.0.union(&other.0))
    }

    fn difference(&self, other: &Self) -> Self {
        Self(self.0.difference(&other.0))
    }

    fn intersection(&self, other: &Self) -> Self {
        Self(self.0.intersection(&other.0))
    }

    fn extrude(flat: &RustFlat, height: f64) -> Result<Self, String> {
        if flat.is_empty() {
            return Err("There is no area to raise into a solid.".into());
        }
        if !height.is_finite() || height <= 0.0 {
            return Err("The height must be more than zero.".into());
        }
        let raised = manifold_rust::constructors::extrude(
            &flat.0.to_polygons(),
            height,
            0,
            0.0,
            Vec2::new(1.0, 1.0),
        );
        let solid = manifold_rust::manifold::Manifold::from_impl(raised);
        match solid.status() {
            manifold_rust::types::Error::NoError if !solid.is_empty() => Ok(Self(solid)),
            e => Err(format!("The outline cannot be made into a solid ({e:?}).")),
        }
    }

    fn shadow(&self) -> RustFlat {
        RustFlat(self.0.project())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::flat::tests::{circle, outline, rect};
    use std::f64::consts::{PI, TAU};
    use std::time::Instant;

    /// A mesh moved by (x, y, z).
    fn at(mut mesh: Mesh, x: f32, y: f32, z: f32) -> Mesh {
        for v in mesh.triangles.iter_mut().flatten() {
            *v = *v + Vec3::new(x, y, z);
        }
        mesh
    }

    /// A box with its lowest corner at (x, y, z).
    fn block(x: f32, y: f32, z: f32, size: [f32; 3]) -> Mesh {
        let [sx, sy, sz] = size;
        at(
            Mesh::cube(Vec3::new(sx, sy, sz)),
            x + sx / 2.0,
            y + sy / 2.0,
            z,
        )
    }

    /// The volume of an upright cylinder with flat sides.
    fn prism_volume(radius: f64, height: f64, sides: f64) -> f64 {
        sides / 2.0 * radius * radius * (TAU / sides).sin() * height
    }

    /// A ball made of `n` rings of `2 n` faces.
    fn ball(radius: f32, n: usize) -> Mesh {
        let point = |ring: usize, i: usize| {
            if ring == 0 || ring == n {
                return Vec3::new(0.0, 0.0, if ring == 0 { radius } else { -radius });
            }
            let down = std::f32::consts::PI * ring as f32 / n as f32;
            let round = std::f32::consts::PI * (i % (2 * n)) as f32 / n as f32;
            Vec3::new(
                radius * down.sin() * round.cos(),
                radius * down.sin() * round.sin(),
                radius * down.cos(),
            )
        };
        let mut triangles = Vec::new();
        for ring in 0..n {
            for i in 0..2 * n {
                let (a, b) = (point(ring, i), point(ring, i + 1));
                let (c, d) = (point(ring + 1, i), point(ring + 1, i + 1));
                if ring > 0 {
                    triangles.push([a, d, b]);
                }
                if ring + 1 < n {
                    triangles.push([a, c, d]);
                }
            }
        }
        Mesh { triangles }
    }

    /// Checks the f32 triangles the slicer would get.
    fn assert_watertight(mesh: &Mesh) {
        assert!(is_watertight(mesh), "the result is empty or has open edges");
    }

    /// Checks a result is watertight and has the expected volume.
    fn assert_solid<K: Kernel>(solid: &K, expected: f64) {
        assert_watertight(&solid.to_mesh());
        let volume = solid.volume();
        assert!(
            (volume - expected).abs() <= 1e-4 * expected,
            "volume {volume}, expected {expected}"
        );
    }

    fn solid<K: Kernel>(mesh: Mesh) -> K {
        K::from_mesh(&mesh).expect("a closed solid")
    }

    fn coincident_faces<K: Kernel>() {
        let base: K = solid(block(0.0, 0.0, 0.0, [20.0; 3]));
        let pocket = solid(block(5.0, 5.0, 10.0, [10.0; 3]));
        assert_solid(&base.difference(&pocket), 7000.0);
        assert_solid(&base.union(&pocket), 8000.0);
        assert_solid(&base.intersection(&pocket), 1000.0);
    }

    fn touching_boxes<K: Kernel>() {
        let base: K = solid(block(0.0, 0.0, 0.0, [20.0; 3]));
        let beside = solid(block(20.0, 0.0, 0.0, [20.0; 3]));
        let corner = solid(block(20.0, 20.0, 0.0, [20.0; 3]));
        assert_solid(&base.union(&beside), 16000.0);
        assert_solid(&base.union(&corner), 16000.0);
    }

    /// The hole's wall just touches the side of the box.
    fn tangent_hole<K: Kernel>() {
        let base: K = solid(block(-5.0, -10.0, 0.0, [20.0; 3]));
        let hole = solid(at(Mesh::cylinder(5.0, 5.0, 30.0, 64), 0.0, 0.0, -5.0));
        let left = 8000.0 - prism_volume(5.0, 20.0, 64.0);
        assert_solid(&base.difference(&hole), left);
    }

    fn enclosed_void<K: Kernel>() {
        let base: K = solid(block(0.0, 0.0, 0.0, [20.0; 3]));
        let void = solid(block(5.0, 5.0, 5.0, [10.0; 3]));
        assert_solid(&base.difference(&void), 7000.0);
    }

    /// (box - (cylinder - core)) + lid, worked from the inside out.
    fn nested_group<K: Kernel>() {
        let tall = |r: f32| at(Mesh::cylinder(r, r, 30.0, 48), 10.0, 10.0, -5.0);
        let ring = solid::<K>(tall(6.0)).difference(&solid(tall(3.0)));
        let base = solid::<K>(block(0.0, 0.0, 0.0, [20.0; 3])).difference(&ring);
        let group = base.union(&solid(block(0.0, 0.0, 20.0, [20.0, 20.0, 2.0])));
        let ring_volume = prism_volume(6.0, 20.0, 48.0) - prism_volume(3.0, 20.0, 48.0);
        assert_solid(&group, 8800.0 - ring_volume);
    }

    fn thin_sliver<K: Kernel>() {
        let base: K = solid(block(0.0, 0.0, 0.0, [20.0; 3]));
        let most = solid(block(0.0, 0.0, 0.0, [20.0 - 1.0 / 128.0, 20.0, 20.0]));
        assert_solid(&base.difference(&most), 3.125);
    }

    fn tiny_feature<K: Kernel>() {
        let plate: K = solid(block(-100.0, -100.0, 0.0, [200.0, 200.0, 2.0]));
        let pin = solid(at(Mesh::cylinder(0.05, 0.05, 2.0, 16), 90.0, 90.0, 1.0));
        let result = plate.union(&pin);
        assert_watertight(&result.to_mesh());
        let pin_volume = result.volume() - 80000.0;
        let expected = prism_volume(0.05, 1.0, 16.0);
        assert!(
            (pin_volume - expected).abs() < 0.01 * expected,
            "pin volume {pin_volume}, expected {expected}"
        );
    }

    fn rejects_open_mesh<K: Kernel>() {
        let mut open = block(0.0, 0.0, 0.0, [20.0; 3]);
        open.triangles.pop();
        assert!(K::from_mesh(&open).is_err());
        let mut doubled = block(0.0, 0.0, 0.0, [20.0; 3]);
        doubled.triangles.push(doubled.triangles[0]);
        assert!(K::from_mesh(&doubled).is_err());
    }

    fn same_result_every_time<K: Kernel>() {
        let run = || {
            let a: K = solid(ball(20.0, 48));
            let b = solid(at(ball(20.0, 48), 7.0, 3.0, 1.0));
            let c = solid(at(Mesh::cylinder(4.0, 4.0, 60.0, 64), 0.0, 0.0, -30.0));
            a.difference(&b).union(&c).to_mesh().triangles
        };
        assert!(run() == run());
    }

    /// Spec NFR-2: two bodies of up to 100k triangles within 2 s.
    fn large_operands<K: Kernel>() {
        let (a, b) = (ball(20.0, 150), at(ball(20.0, 150), 7.0, 3.0, 1.0));
        let count = a.triangles.len();
        let start = Instant::now();
        let result = solid::<K>(a).difference(&solid(b)).to_mesh();
        let took = start.elapsed();
        println!("KERNEL-TIMING {count} + {count} triangles: {took:?}");
        assert_watertight(&result);
        assert!(took.as_secs_f32() < 2.0, "took {took:?}");
    }

    /// Two shapes at odd angles: |A - B| + |A and B| = |A|, and |A or B| follows.
    fn volumes_add_up<K: Kernel>() {
        let mut turned = Mesh::cube(Vec3::new(15.0, 15.0, 15.0));
        for v in turned.triangles.iter_mut().flatten() {
            let (s, c) = 0.7_f32.sin_cos();
            *v = Vec3::new(v.x * c - v.y * s, v.x * s + v.y * c, v.z);
            *v = Vec3::new(v.x, v.y * c - v.z * s + 3.0, v.y * s + v.z * c + 2.0);
        }
        let a: K = solid(ball(12.0, 32));
        let b = solid(turned);
        let (cut, both) = (a.difference(&b), a.intersection(&b));
        assert_solid(&cut, a.volume() - both.volume());
        assert_solid(&a.union(&b), a.volume() + b.volume() - both.volume());
    }

    /// Cutting many holes one after another keeps the mesh closed.
    fn many_cuts_stay_watertight<K: Kernel>() {
        let mut plate: K = solid(block(0.0, 0.0, 0.0, [100.0, 100.0, 4.0]));
        for i in 0..100 {
            let (x, y) = ((i % 10) as f32, (i / 10) as f32);
            let hole = Mesh::cylinder(3.0, 3.0, 6.0, 24);
            plate = plate.difference(&solid(at(hole, 5.0 + 10.0 * x, 5.0 + 10.0 * y, -1.0)));
        }
        assert_solid(&plate, 40000.0 - 100.0 * prism_volume(3.0, 4.0, 24.0));
    }

    fn flat(contours: Vec<Contour>) -> RustFlat {
        RustFlat::from_outline(&outline(contours).even_odd())
    }

    fn extruded(flat: &RustFlat, height: f64) -> RustManifold {
        RustManifold::extrude(flat, height).expect("a solid")
    }

    /// Checks a solid is watertight and within 0.1 % of the expected volume.
    fn assert_near(solid: &RustManifold, expected: f64) {
        assert_watertight(&solid.to_mesh());
        assert_close(solid.volume(), expected);
    }

    fn assert_close(value: f64, expected: f64) {
        assert!(
            (value - expected).abs() <= 1e-3 * expected,
            "got {value}, expected {expected}"
        );
    }

    fn assert_bounds(flat: &RustFlat, min: P2, max: P2) {
        let (lo, hi) = flat.to_outline().bounds().expect("points");
        for (got, want) in lo.into_iter().chain(hi).zip(min.into_iter().chain(max)) {
            assert!((got - want).abs() <= 0.01, "bounds {lo:?} {hi:?}");
        }
    }

    #[test]
    fn test_plate_with_a_hole() {
        let plate = flat(vec![rect(0.0, 0.0, 20.0, 10.0), circle(10.0, 5.0, 3.0)]);
        assert_near(&extruded(&plate, 5.0), 5.0 * (200.0 - 9.0 * PI));
    }

    #[test]
    fn test_offset_grows_with_round_corners() {
        let grown = flat(vec![rect(0.0, 0.0, 20.0, 10.0)]).offset(1.0);
        assert_bounds(&grown, [-1.0, -1.0], [21.0, 11.0]);
        assert_close(grown.to_outline().area(), 260.0 + PI);
    }

    #[test]
    fn test_offset_past_the_middle_is_empty() {
        let gone = flat(vec![rect(0.0, 0.0, 20.0, 10.0)]).offset(-6.0);
        assert!(gone.is_empty());
        assert!(RustManifold::extrude(&gone, 5.0).is_err());
    }

    #[test]
    fn test_stroke_has_round_ends_and_joins() {
        let line = RustFlat::stroke(&[[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]], 2.0);
        assert_eq!(line.to_outline().contours.len(), 1);
        assert_bounds(&line, [-1.0, -1.0], [11.0, 11.0]);
    }

    #[test]
    fn test_blind_pocket_flush_with_the_top() {
        let block = extruded(&flat(vec![rect(0.0, 0.0, 20.0, 10.0)]), 5.0);
        let pocket = extruded(&flat(vec![circle(10.0, 5.0, 3.0)]), 2.0);
        let pocket = solid(at(pocket.to_mesh(), 0.0, 0.0, 3.0));
        assert_near(&block.difference(&pocket), 1000.0 - 18.0 * PI);
    }

    fn closed(points: &[P2]) -> Contour {
        Contour {
            points: points.to_vec(),
            closed: true,
        }
    }

    const BOWTIE: [P2; 4] = [[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 10.0]];

    #[test]
    fn test_crossing_polyline_is_solid_or_refused() {
        let bowtie = flat(vec![closed(&BOWTIE)]);
        assert_close(bowtie.to_outline().area(), 50.0);
        assert_near(&extruded(&bowtie, 5.0), 250.0);
    }

    #[test]
    fn test_figure_of_eight_hole_cuts_both_halves() {
        let hole = BOWTIE.map(|[x, y]| [x + 10.0, y + 10.0]);
        let plate = flat(vec![rect(0.0, 0.0, 30.0, 30.0), closed(&hole)]);
        assert_close(plate.to_outline().area(), 850.0);
        assert_near(&extruded(&plate, 5.0), 4250.0);
    }

    /// The same bowtie with its crossing given as a point, visited twice.
    #[test]
    fn test_bowtie_through_a_repeated_point_keeps_both_halves() {
        let bowtie = flat(vec![closed(&[
            [0.0, 0.0],
            [5.0, 5.0],
            [10.0, 10.0],
            [10.0, 0.0],
            [5.0, 5.0],
            [0.0, 10.0],
        ])]);
        assert_near(&extruded(&bowtie, 5.0), 250.0);
    }

    /// Two edges of this one lie on the same line and overlap, so two filled parts
    /// share an edge; the area is the sum of its five parts.
    #[test]
    fn test_doubled_back_contour_keeps_parts_that_share_an_edge() {
        let contour = closed(&[
            [8.0, 8.0],
            [3.0, 2.0],
            [9.0, 3.0],
            [6.0, 9.0],
            [8.0, 5.0],
            [8.0, 1.0],
            [4.0, 7.0],
        ]);
        let shape = flat(vec![contour]);
        assert_close(shape.to_outline().area(), 11.8685);
        assert_near(&extruded(&shape, 2.0), 23.7370);
    }

    /// A corner lands on another edge only to within rounding.
    #[test]
    fn test_nearly_touching_contour_keeps_both_halves() {
        let shape = flat(vec![closed(&[
            [33.77737419453763, -20.936029242540894],
            [12.500000000000002, 7.299999999999999],
            [-8.777374194537625, 35.53602924254089],
            [40.736029242540894, 28.577374194537626],
            [12.5, 7.300000000000001],
            [-15.736029242540894, -13.977374194537624],
        ])]);
        assert_close(shape.to_outline().area(), 1250.0);
        assert_near(&extruded(&shape, 2.0), 2500.0);
    }

    #[test]
    fn test_crossing_contours_do_not_depend_on_corner_or_winding() {
        let square = rect(0.0, 0.0, 20.0, 20.0);
        for start in 0..4 {
            for reversed in [false, true] {
                let mut other = rect(10.0, 5.0, 20.0, 10.0);
                other.points.rotate_left(start);
                if reversed {
                    other.points.reverse();
                }
                for pair in [[&square, &other], [&other, &square]] {
                    let shape = flat(pair.into_iter().cloned().collect());
                    assert_close(shape.to_outline().area(), 400.0);
                }
            }
        }
    }

    #[test]
    fn test_contour_given_twice_leaves_nothing() {
        let square = rect(0.0, 0.0, 10.0, 10.0);
        assert!(flat(vec![square.clone(), square]).is_empty());
    }

    /// Far beyond any plate: an error or nothing is fine, a panic or a hang is not.
    #[test]
    fn test_huge_coordinates_do_not_panic() {
        for size in [1e12, 1e300] {
            let huge = flat(vec![rect(-size, -size, 2.0 * size, 2.0 * size)]);
            let small = flat(vec![rect(0.0, 0.0, 10.0, 10.0)]);
            for shape in [&huge, &small] {
                for height in [5.0, size] {
                    if let Ok(solid) = RustManifold::extrude(shape, height) {
                        solid.to_mesh();
                    }
                }
                shape.offset(1.0).to_outline();
            }
            small.offset(size).to_outline();
            small.offset(-size).to_outline();
            RustFlat::stroke(&[[0.0, 0.0], [size, size]], 2.0).to_outline();
            RustFlat::stroke(&[[0.0, 0.0], [10.0, 0.0]], size).to_outline();
        }
    }

    /// A contour that visits a point twice makes zero-area triangles there.
    #[test]
    fn test_pinched_contour_is_solid() {
        let pinched = flat(vec![Contour {
            points: vec![
                [0.0, 1.0],
                [2.0, 1.0],
                [2.0, 2.0],
                [0.0, 1.0],
                [0.0, 0.0],
                [3.0, 0.0],
            ],
            closed: true,
        }]);
        assert_watertight(&extruded(&pinched, 2.0).to_mesh());
    }

    #[test]
    fn test_shadow_of_a_block() {
        let block: RustManifold = solid(block(0.0, 0.0, 0.0, [20.0, 10.0, 5.0]));
        assert_close(block.shadow().to_outline().area(), 200.0);
    }

    #[test]
    fn test_set_operations_on_flats() {
        let a = flat(vec![rect(0.0, 0.0, 20.0, 10.0)]);
        let b = flat(vec![rect(10.0, 0.0, 20.0, 10.0)]);
        assert_close(a.union(&b).to_outline().area(), 300.0);
        assert_close(a.difference(&b).to_outline().area(), 100.0);
        assert_close(a.intersection(&b).to_outline().area(), 100.0);
    }

    #[test]
    fn test_unusable_input_is_dropped_or_refused() {
        let bad = flat(vec![
            Contour {
                points: vec![[0.0, 0.0], [1.0, 0.0]],
                closed: true,
            },
            Contour {
                points: vec![[0.0, 0.0], [f64::NAN, 0.0], [1.0, f64::INFINITY]],
                closed: true,
            },
            Contour {
                points: vec![[0.0, 0.0], [5.0, 0.0], [5.0, 5.0]],
                closed: false,
            },
        ]);
        assert!(bad.is_empty());
        assert!(RustFlat::stroke(&[[0.0, 0.0], [f64::NAN, 1.0]], 2.0).is_empty());
        assert!(RustFlat::stroke(&[[0.0, 0.0], [1.0, 1.0]], f64::NAN).is_empty());
        let square = flat(vec![rect(0.0, 0.0, 10.0, 10.0)]);
        assert!(square.offset(f64::NAN).is_empty());
        for height in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(RustManifold::extrude(&square, height).is_err(), "{height}");
        }
    }

    /// Runs the 12 cases of the Design tab specification (section 9.1) on one kernel.
    macro_rules! suite {
        ($name:ident, $kernel:ty, $($case:ident),+ $(,)?) => {
            mod $name {
                $(#[test]
                fn $case() {
                    super::$case::<$kernel>();
                })+
            }
        };
        ($name:ident, $kernel:ty) => {
            suite!(
                $name, $kernel, coincident_faces, touching_boxes, tangent_hole, enclosed_void,
                nested_group, thin_sliver, tiny_feature, rejects_open_mesh,
                same_result_every_time, large_operands, volumes_add_up,
                many_cuts_stay_watertight,
            );
        };
    }

    suite!(rust_manifold, crate::design::kernel::RustManifold);
}

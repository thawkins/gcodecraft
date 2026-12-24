//! The geometry kernel behind the Design tab: joins, cuts and intersects closed solids.
//!
//! Everything else works through the `Kernel` trait, so the library doing the geometry
//! can be replaced without touching the rest of the design code.

use super::section::Section;
use crate::geometry::Vec3;
use crate::model::{Mesh, Triangle};
use std::collections::HashMap;

/// A closed solid held by a geometry library.
pub trait Kernel: Sized {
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
    /// The same solid somewhere else.
    fn moved(&self, x: f64, y: f64, z: f64) -> Self;
    /// An upright solid with this section, from Z = 0 up.
    fn raised(section: &Section, height: f64) -> Self;
    /// The level cut through it at this height.
    fn section(&self, z: f64) -> Section;
    /// What it covers seen from above.
    fn shadow(&self) -> Section;
    /// The smallest distance to the other solid, or `within` when that is less.
    fn gap(&self, other: &Self, within: f64) -> f64;
    /// The same solid turned by these angles in degrees: about X, then Y, then Z.
    fn rotated(&self, x: f64, y: f64, z: f64) -> Self;
    /// The smallest solid without hollows that holds all these points.
    fn hull_of(points: &[Vec3]) -> Self;
    /// The same with fewer triangles, nowhere further off than this many mm.
    fn simplified(&self, within: f64) -> Self;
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

/// Whether two corners of a triangle are the same point.
pub fn has_no_surface([a, b, c]: &Triangle) -> bool {
    a == b || b == c || c == a
}

/// The reverse of `indexed`; `stride` is how many numbers each point takes up.
fn soup(points: &[f64], stride: usize, corners: impl Iterator<Item = usize>) -> Mesh {
    let corners: Vec<Vec3> = corners
        .map(|i| {
            let p = &points[i * stride..];
            Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32)
        })
        .collect();
    // Points very near each other can fall together, which leaves triangles without a
    // surface. The others still close without them.
    let triangles = corners.as_chunks::<3>().0.iter().copied();
    Mesh {
        triangles: triangles.filter(|t| !has_no_surface(t)).collect(),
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

/// The triangles that fill a closed outline which does not cross itself, going
/// anticlockwise, as numbers of its corners.
pub fn filled(outline: &[[f64; 2]]) -> Vec<[usize; 3]> {
    let corner = |p: &[f64; 2]| manifold_rust::linalg::Vec2::new(p[0], p[1]);
    let outlines = vec![outline.iter().map(corner).collect()];
    let triangles = manifold_rust::polygon::triangulate(&outlines, -1.0, true);
    let number = |i: i32| usize::try_from(i).unwrap_or_default();
    let triangles = triangles.iter();
    triangles
        .map(|t| [number(t.x), number(t.y), number(t.z)])
        .collect()
}

/// `manifold-rust`: the Manifold kernel ported to Rust.
pub struct RustManifold(manifold_rust::manifold::Manifold);

impl Kernel for RustManifold {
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

    fn raised(section: &Section, height: f64) -> Self {
        let outlines = section.0.to_polygons();
        let straight = manifold_rust::linalg::Vec2::new(1.0, 1.0);
        Self(manifold_rust::manifold::Manifold::extrude(
            &outlines, height, 0, 0.0, straight,
        ))
    }

    fn section(&self, z: f64) -> Section {
        Section(self.0.slice(z))
    }

    fn shadow(&self) -> Section {
        Section(self.0.project())
    }

    fn gap(&self, other: &Self, within: f64) -> f64 {
        self.0.min_gap(&other.0, within)
    }

    fn moved(&self, x: f64, y: f64, z: f64) -> Self {
        Self(self.0.translate(manifold_rust::linalg::Vec3::new(x, y, z)))
    }

    fn rotated(&self, x: f64, y: f64, z: f64) -> Self {
        Self(self.0.rotate(x, y, z))
    }

    fn hull_of(points: &[Vec3]) -> Self {
        let point = |p: &Vec3| manifold_rust::linalg::Vec3::new(p.x.into(), p.y.into(), p.z.into());
        let points: Vec<_> = points.iter().map(point).collect();
        Self(manifold_rust::manifold::Manifold::hull(&points))
    }

    fn simplified(&self, within: f64) -> Self {
        Self(self.0.simplify(within))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;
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

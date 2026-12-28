//! A thin upright wall that holds up a sloping face while it prints, to be broken off
//! afterwards.

use super::group::Surface;
use super::kernel::{Kernel, RustManifold};
use super::workplane::Face;
use super::{body::BodyKind, BodyId, Design};
use crate::geometry::Vec3;
use crate::model::Mesh;

/// How a rib is made, in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RibSize {
    pub thickness: f32,
    /// Between its top and the face, so that it comes off.
    pub gap: f32,
}

/// The rib under the middle of `face`, going the way it slopes, from the plate up. It
/// leaves out where the shapes in `around` are.
pub fn rib(face: &Face, size: RibSize, around: &[&Mesh]) -> Result<Mesh, String> {
    /// The foot that keeps it on the plate.
    const FOOT: f32 = 2.0;
    const FOOT_HIGH: f32 = 0.6;
    const LOWEST: f32 = 0.4;
    let (n, middle) = (face.normal, face.middle);
    if n.z > -0.05 {
        return Err("Pick a face that looks down.".into());
    }
    let corners = || face.triangles.iter().flatten();
    let level = Vec3::new(n.x, n.y, 0.0);
    let along = if level.length() > 0.02 {
        level.normalized()
    } else {
        // A level face has no slope: along its longer side.
        let far = |of: fn(&Vec3) -> f32| {
            let all = corners().map(of);
            all.fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)))
        };
        let ((x0, x1), (y0, y1)) = (far(|p| p.x), far(|p| p.y));
        match x1 - x0 >= y1 - y0 {
            true => Vec3::new(1.0, 0.0, 0.0),
            false => Vec3::new(0.0, 1.0, 0.0),
        }
    };
    let across = Vec3::new(-along.y, along.x, 0.0);
    // Where the upright sheet through the middle crosses the face.
    let (mut from, mut to) = (f32::MAX, f32::MIN);
    for t in &face.triangles {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            let (da, db) = ((a - middle).dot(across), (b - middle).dot(across));
            if (da <= 0.0) != (db <= 0.0) {
                let p = a + (b - a) * (da / (da - db));
                let s = (p - middle).dot(along);
                (from, to) = (from.min(s), to.max(s));
            }
        }
    }
    let slope = -n.dot(along) / n.z;
    let height = |s: f32| middle.z + slope * s - size.gap / -n.z;
    // Where the face is too near the plate, there is no room for it.
    if slope > 0.0 {
        from = from.max(from + (LOWEST - height(from)).max(0.0) / slope);
    } else if slope < 0.0 {
        to = to.min(to + (LOWEST - height(to)).max(0.0) / slope);
    }
    if to - from < size.thickness || height(from).min(height(to)) < LOWEST - 1e-3 {
        return Err("There is no room for a rib under this face.".into());
    }
    let base = Vec3::new(middle.x, middle.y, 0.0);
    let point =
        |s: f32, side: f32, z: f32| base + along * s + across * side + Vec3::new(0.0, 0.0, z);
    let half = size.thickness / 2.0;
    let wall = [-half, half].into_iter().flat_map(|side| {
        [
            point(from, side, 0.0),
            point(to, side, 0.0),
            point(from, side, height(from)),
            point(to, side, height(to)),
        ]
    });
    let foot = [-FOOT, FOOT].into_iter().flat_map(|side| {
        [0.0, FOOT_HIGH.min(LOWEST)]
            .into_iter()
            .flat_map(move |z| [(from, z), (to, z)])
            .map(move |(s, z)| point(s, side, z))
    });
    let hull = |points: Vec<Vec3>| RustManifold::hull_of(&points);
    let mut made = hull(wall.collect()).union(&hull(foot.collect()));
    for mesh in around {
        made = made.difference(&RustManifold::from_mesh(mesh)?);
    }
    let mesh = made.to_mesh();
    if mesh.triangles().is_empty() {
        return Err("There is no room for a rib under this face.".into());
    }
    Ok(mesh)
}

impl Design {
    /// Adds a rib to the design as a solid of its own.
    pub fn add_rib(&mut self, mesh: Mesh) -> BodyId {
        let (surface, middle) = Surface::centred(mesh);
        self.add_body("Support rib".into(), BodyKind::Mesh(surface), middle)
    }
}

#[cfg(test)]
mod tests {
    use super::super::primitive::Primitive;
    use super::super::{scene::Scene, DesignDoc};
    use super::*;

    const SIZE: RibSize = RibSize {
        thickness: 0.8,
        gap: 0.2,
    };

    /// A block of 40 x 20 x 10 tilted by this much, and its lower face.
    fn tilted(degrees: f32) -> (Mesh, Face) {
        let mut doc = DesignDoc::default();
        let edited = doc.edit(|d| {
            let id = d.add_primitive(Primitive::Box {
                x: 40.0,
                y: 20.0,
                z: 10.0,
            });
            let body = d.body_mut(id).expect("a body");
            body.rotation.y = degrees;
            body.position = Vec3::new(5.0, 3.0, 30.0);
            id
        });
        let id = edited.expect("a design");
        let mut scene = Scene::default();
        scene.settle(&doc);
        let mesh = scene.body(id).expect("a shape").mesh.clone();
        let down = |t: &[Vec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]).normalized().z;
        let lowest = (0..mesh.triangles().len())
            .min_by(|a, b| down(&mesh.triangles()[*a]).total_cmp(&down(&mesh.triangles()[*b])));
        let face = Face::of(mesh.triangles(), lowest.expect("a face")).expect("a face");
        (mesh, face)
    }

    #[test]
    fn test_a_rib_reaches_from_the_plate_to_the_face() {
        for degrees in [0.0, 30.0, -20.0] {
            let (block, face) = tilted(degrees);
            let made = rib(&face, SIZE, &[&block]).expect("a rib");
            let bounds = made.bounds();
            assert!(bounds.min.z.abs() < 1e-4);
            // Its top runs along under the face, the gap away from it.
            let on_top = made.triangles().iter().flatten().filter(|p| p.z > 1.0);
            for p in on_top {
                let below = (*p - face.middle).dot(face.normal);
                assert!((below - SIZE.gap).abs() < 1e-3, "{degrees} {below}");
            }
            let long = 40.0 * degrees.to_radians().cos();
            assert!((bounds.size().x - long).abs() < 1e-2, "{bounds:?}");
            assert!((bounds.center().y - 3.0).abs() < 1e-3);
        }
    }

    #[test]
    fn test_no_rib_on_top_or_without_room() {
        let (block, mut face) = tilted(0.0);
        face.normal = face.normal * -1.0;
        assert!(rib(&face, SIZE, &[&block]).is_err());
        let (_, mut low) = tilted(0.0);
        low.middle.z = 0.3;
        assert!(rib(&low, SIZE, &[]).is_err());
    }
}

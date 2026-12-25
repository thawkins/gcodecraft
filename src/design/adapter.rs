//! An adapter: the piece that leads from the flat top of one shape to the flat bottom of
//! another above it, such as between two pipes of different widths.

use super::kernel::Kernel;
use crate::geometry::Vec3;
use crate::model::Mesh;
use std::collections::HashMap;

/// How far from the top or bottom, in mm, a point still counts as on it.
const LEVEL_MM: f32 = 1e-3;

/// The piece between two closed shapes, one above the other. When both have one opening
/// in the faces that it joins, it has a passage between those.
pub fn between<K: Kernel>(a: &Mesh, b: &Mesh) -> Result<K, String> {
    let (low, high) = if a.bounds().min.z <= b.bounds().min.z {
        (a, b)
    } else {
        (b, a)
    };
    let (from, to) = (low.bounds().max.z, high.bounds().min.z);
    if to - from < 10.0 * LEVEL_MM {
        return Err("Put one shape above the other, with a gap for the adapter.".into());
    }
    let (from, to) = (outlines(low, from), outlines(high, to));
    let around = |a: &Outlines, b: &Outlines| -> Vec<Vec3> {
        a.outer.iter().chain(&b.outer).flatten().copied().collect()
    };
    if from.outer.is_empty() || to.outer.is_empty() {
        return Err("Both shapes need a flat face where the adapter goes.".into());
    }
    let piece = K::hull_of(&around(&from, &to));
    Ok(match (&from.inner[..], &to.inner[..]) {
        ([a], [b]) => {
            let passage: Vec<Vec3> = a.iter().chain(b).copied().collect();
            piece.difference(&K::hull_of(&passage))
        }
        (_, _) => piece,
    })
}

/// The outlines of the flat faces at one height.
struct Outlines {
    outer: Vec<Vec<Vec3>>,
    /// Around openings.
    inner: Vec<Vec<Vec3>>,
}

fn outlines(mesh: &Mesh, z: f32) -> Outlines {
    let key = |p: Vec3| [p.x, p.y].map(|c| (c + 0.0).to_bits());
    let flat = |t: &&[Vec3; 3]| t.iter().all(|p| (p.z - z).abs() < LEVEL_MM);
    // An edge that two triangles share is walked both ways, so it is not on an outline.
    let mut next = HashMap::new();
    for t in mesh.triangles().iter().filter(flat) {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            if next.remove(&(key(b), key(a))).is_none() {
                next.insert((key(a), key(b)), a);
            }
        }
    }
    let mut next: HashMap<_, _> = next.into_iter().map(|((a, b), p)| (a, (b, p))).collect();
    let mut loops = Vec::new();
    while let Some(start) = next.keys().next().copied() {
        let (mut at, mut points) = (start, Vec::new());
        while let Some((to, p)) = next.remove(&at) {
            points.push(p);
            at = to;
        }
        loops.push(points);
    }
    let area = |points: &[Vec3]| {
        let after = points.iter().cycle().skip(1);
        let spans = points.iter().zip(after);
        spans.map(|(a, b)| a.x * b.y - a.y * b.x).sum::<f32>()
    };
    // The largest one goes round the outside, and openings are walked the other way.
    let largest = loops.iter().map(|l| area(l));
    let outside = largest.max_by(|a, b| a.abs().total_cmp(&b.abs()));
    let is_outer = |l: &Vec<Vec3>| area(l) * outside.unwrap_or(1.0) > 0.0;
    let (outer, inner) = loops.into_iter().partition(is_outer);
    Outlines { outer, inner }
}

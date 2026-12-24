//! Simple solids that parts are put together from.

use super::super::kernel::{filled, has_no_surface, Kernel, RustManifold};
use super::super::section::Section;
use super::super::sketch::Vec2;
use crate::geometry::Vec3;
use crate::model::{Mesh, Triangle};
use std::f64::consts::TAU;

/// The flat sides that stand in for a circle.
pub(super) const ROUND: u32 = 64;

pub(super) type Solid = RustManifold;

pub(super) fn point(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3::new(x as f32, y as f32, z as f32)
}

/// The solid inside a closed surface.
pub(super) fn solid(triangles: Vec<Triangle>) -> Result<Solid, String> {
    let triangles = triangles.into_iter().filter(|t| !has_no_surface(t));
    Solid::from_mesh(&Mesh {
        triangles: triangles.collect(),
    })
}

/// A solid through outlines at growing heights. All have as many corners, which are joined
/// in turn, and go anticlockwise.
pub(super) fn stacked(rings: &[(Vec<Vec2>, f64)]) -> Result<Solid, String> {
    let at = |(ring, z): &(Vec<Vec2>, f64), i: usize| {
        let p = ring[i % ring.len()];
        point(p.x, p.y, *z)
    };
    let mut triangles = Vec::new();
    for pair in rings.windows(2) {
        let (low, high) = (&pair[0], &pair[1]);
        for i in 0..low.0.len() {
            let [a, b] = [at(low, i), at(low, i + 1)];
            let [c, d] = [at(high, i + 1), at(high, i)];
            triangles.extend([[a, b, c], [a, c, d]]);
        }
    }
    let ends = [(rings.first(), true), (rings.last(), false)];
    for (ring, below) in ends {
        let ring = ring.ok_or("The part has no side.")?;
        let outline: Vec<[f64; 2]> = ring.0.iter().map(|p| [p.x, p.y]).collect();
        for [a, b, c] in filled(&outline) {
            let [a, b, c] = [a, b, c].map(|i| at(ring, i));
            triangles.push(if below { [a, c, b] } else { [a, b, c] });
        }
    }
    solid(triangles)
}

/// An upright solid with this outline.
pub(super) fn upright(outline: &[Vec2], low: f64, high: f64) -> Result<Solid, String> {
    stacked(&[(outline.to_vec(), low), (outline.to_vec(), high)])
}

/// An upright solid with this section.
pub(super) fn raised(section: &Section, low: f64, high: f64) -> Solid {
    Solid::raised(section, high - low).moved(0.0, 0.0, low)
}

/// The area between two circles.
pub(super) fn ring(outer: f64, inner: f64) -> Section {
    let round = |radius: f64| Section::filled(&[polygon(ROUND, radius, 0.0)]);
    if inner <= 0.0 {
        return round(outer);
    }
    round(outer).without(&round(inner))
}

/// An outline with even corners, the first one at this angle in radians.
pub(super) fn polygon(sides: u32, radius: f64, from: f64) -> Vec<Vec2> {
    let turn = |i: u32| from + TAU * f64::from(i) / f64::from(sides);
    (0..sides).map(|i| Vec2::polar(radius, turn(i))).collect()
}

/// A solid along X whose outline is given in Y and Z.
pub(super) fn along_x(outline: &[Vec2], from: f64, to: f64) -> Result<Solid, String> {
    Ok(upright(outline, from, to)?.rotated(90.0, 0.0, 90.0))
}

/// An outline with straight sides.
pub(super) fn corners(places: &[(f64, f64)]) -> Vec<Vec2> {
    places.iter().map(|(x, y)| Vec2::new(*x, *y)).collect()
}

/// A rectangle around the origin with round corners.
pub(super) fn rounded(x: f64, y: f64, radius: f64) -> Vec<Vec2> {
    const STEPS: u32 = 12;
    let radius = radius.min(x / 2.0 - 1e-3).min(y / 2.0 - 1e-3).max(1e-3);
    let (x, y) = (x / 2.0 - radius, y / 2.0 - radius);
    let middles = [(x, y), (-x, y), (-x, -y), (x, -y)];
    let corner = |(quarter, (x, y)): (u32, (f64, f64))| {
        (0..=STEPS).map(move |i| {
            let turn = f64::from(quarter) + f64::from(i) / f64::from(STEPS);
            Vec2::new(x, y) + Vec2::polar(radius, turn * TAU / 4.0)
        })
    };
    (0..).zip(middles).flat_map(corner).collect()
}

/// A box from one corner to the opposite one.
pub(super) fn block(low: [f64; 3], high: [f64; 3]) -> Result<Solid, String> {
    let ([x, y, z], [far_x, far_y, top]) = (low, high);
    let outline = corners(&[(x, y), (far_x, y), (far_x, far_y), (x, far_y)]);
    upright(&outline, z, top)
}

/// A solid turned around the Z axis: `side` runs upwards, each place a radius (not 0) and a
/// height. With few `sides`, the radius is that of the corners.
pub(super) fn turned(side: &[(f64, f64)], sides: u32) -> Result<Solid, String> {
    let ring = |(radius, z): &(f64, f64)| (polygon(sides, *radius, 0.0), *z);
    let rings: Vec<(Vec<Vec2>, f64)> = side.iter().map(ring).collect();
    stacked(&rings)
}

/// An upright cylinder.
pub(super) fn cylinder(radius: f64, low: f64, high: f64) -> Result<Solid, String> {
    turned(&[(radius, low), (radius, high)], ROUND)
}

/// An upright six-sided bar, `across` from flat to flat.
pub(super) fn hexagon(across: f64, low: f64, high: f64) -> Result<Solid, String> {
    let corner = across / 2.0 / (TAU / 12.0).cos();
    turned(&[(corner, low), (corner, high)], 6)
}

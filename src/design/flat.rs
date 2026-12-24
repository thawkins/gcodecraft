//! The outline of solids seen from above, for laser cutters and drawing programs. Lines of
//! short pieces that stand in for a curve become arcs and circles again.

use super::dxf;
use super::kernel::{Kernel, RustManifold};
use super::pieces::Piece;
use super::section::Section;
use super::sketch::Vec2;
use crate::model::Mesh;

/// How far a corner may be from the arc it is taken into, in mm.
const OFF_ARC_MM: f64 = 1e-3;
/// How far a corner may be from the line through its neighbours to be left out, in mm.
const OFF_LINE_MM: f64 = 5e-5;
/// The most that one side of a curve turns, in degrees. Shapes with fewer sides than this
/// makes (18) are meant to have corners.
const MOST_TURN: f64 = 20.0;

/// A closed line around material or around a hole.
#[derive(Clone, Debug, PartialEq)]
pub enum Outline {
    Circle {
        middle: Vec2,
        radius: f64,
    },
    /// Corners, each with how much the line bulges on to the next one: the tangent of a
    /// quarter of the angle it turns by, more than 0 when anticlockwise.
    Corners(Vec<(Vec2, f64)>),
}

/// The outline of what the meshes cover seen from above, with its front left corner at
/// zero, and its size.
pub fn from_above<'a>(
    meshes: impl Iterator<Item = &'a Mesh>,
) -> Result<(Vec<Outline>, Vec2), String> {
    let shadow = |mesh| Ok(RustManifold::from_mesh(mesh)?.shadow());
    let shadows: Vec<Section> = meshes.map(shadow).collect::<Result<_, String>>()?;
    let area = Section::all_of(&shadows);
    let (low, high) = area.bounds();
    let from_corner = |line: Vec<Vec2>| line.iter().map(|p| *p - low).collect::<Vec<_>>();
    let outlines: Vec<Outline> = area
        .outlines()
        .into_iter()
        .filter_map(|line| rounded(&without_needless(from_corner(line))))
        .collect();
    match outlines.is_empty() {
        true => Err("There is nothing to draw.".into()),
        false => Ok((outlines, high - low)),
    }
}

/// The lines, arcs and circles of these outlines.
pub fn pieces(outlines: &[Outline]) -> Vec<Piece> {
    let of = |outline: &Outline| match outline {
        Outline::Circle { middle, radius } => vec![Piece::Circle {
            middle: *middle,
            radius: *radius,
        }],
        Outline::Corners(corners) => dxf::polyline(corners, true),
    };
    outlines.iter().flat_map(of).collect()
}

/// Leaves out the corners that lie on the line between their neighbours.
fn without_needless(line: Vec<Vec2>) -> Vec<Vec2> {
    let mut kept: Vec<Vec2> = Vec::with_capacity(line.len());
    let first = line.first().copied();
    for (i, p) in line.iter().enumerate() {
        let before = kept.last().or(line.last()).copied();
        let after = line.get(i + 1).copied().or(first);
        let (Some(a), Some(b)) = (before, after) else {
            continue;
        };
        let along = b - a;
        let off = along.cross(*p - a).abs() / along.length().max(f64::MIN_POSITIVE);
        let is_between = (*p - a).dot(*p - b) <= 0.0;
        if off > OFF_LINE_MM || !is_between {
            kept.push(*p);
        }
    }
    kept
}

/// The middle and radius of a closed line that stands for a circle.
pub(super) fn circle(line: Vec<Vec2>) -> Option<(Vec2, f64)> {
    match rounded(&without_needless(line))? {
        Outline::Circle { middle, radius } => Some((middle, radius)),
        Outline::Corners(_) => None,
    }
}

/// The outline with its curves found again; nothing when it is no outline at all.
fn rounded(line: &[Vec2]) -> Option<Outline> {
    let count = line.len();
    if count < 3 {
        return None;
    }
    let at = |i: usize| line[i % count];
    if let Some((middle, radius)) = arc_through(count, at) {
        return Some(Outline::Circle { middle, radius });
    }
    // The end of the longest curve from anywhere is a corner between two parts.
    let start = longest(count, at).0;
    let from_start = |i: usize| at(start + i);
    let mut corners = Vec::new();
    let mut done = 0;
    while done < count {
        let (sides, bulge) = longest(count - done, |i| from_start(done + i));
        corners.push((from_start(done), bulge));
        done += sides;
    }
    Some(Outline::Corners(corners))
}

/// How many sides, up to `most`, one arc from the first corner stands for, and how much it
/// bulges. A straight side is one side that does not bulge.
fn longest(most: usize, at: impl Fn(usize) -> Vec2 + Copy) -> (usize, f64) {
    let mut found = (1, 0.0);
    for sides in 3..=most {
        let Some((middle, _)) = arc_through(sides, at) else {
            break;
        };
        let turns = (0..sides).map(|i| {
            let (a, b) = (at(i) - middle, at(i + 1) - middle);
            a.cross(b).atan2(a.dot(b))
        });
        found = (sides, (turns.sum::<f64>() / 4.0).tan());
    }
    found
}

/// The circle that the corners at both ends of these many sides lie on, when the sides are
/// short enough to stand for it.
fn arc_through(sides: usize, at: impl Fn(usize) -> Vec2) -> Option<(Vec2, f64)> {
    let (a, b, c) = (at(0), at(sides / 3), at(sides * 2 / 3));
    let (ab, ac) = (b - a, c - a);
    let twice = 2.0 * ab.cross(ac);
    let (bb, cc) = (ab.dot(ab), ac.dot(ac));
    let to_middle = Vec2::new(ac.y * bb - ab.y * cc, ab.x * cc - ac.x * bb) * (1.0 / twice);
    let radius = to_middle.length();
    if !radius.is_finite() {
        return None;
    }
    let middle = a + to_middle;
    let longest = 2.0 * radius * (MOST_TURN / 2.0).to_radians().sin();
    let fits = |i: usize| {
        let off = (at(i) - middle).length() - radius;
        off.abs() < OFF_ARC_MM && (i == 0 || (at(i) - at(i - 1)).length() < longest)
    };
    (0..=sides).all(fits).then_some((middle, radius))
}

#[cfg(test)]
mod tests {
    use super::super::pieces::tests::volume;
    use super::super::primitive::Primitive;
    use super::super::{dxf, svg, Design};
    use super::*;
    use crate::geometry::Vec3;
    use std::f64::consts::PI;

    /// A plate of 40 by 40 mm with a hole of radius 10, in the middle.
    fn drilled() -> Mesh {
        let hole = Primitive::Cylinder {
            radius: 10.0,
            height: 20.0,
            sides: 64,
        };
        let plate = Mesh::cube(Vec3::new(40.0, 40.0, 5.0));
        let mut design = Design::default();
        let id = design.add_primitive(hole);
        let hole = design.body(id).expect("a body").solid().expect("solid");
        let plate = RustManifold::from_mesh(&plate).expect("solid");
        plate.difference(&hole).moved(33.0, -12.0, 0.0).to_mesh()
    }

    #[test]
    fn test_a_drilled_plate_has_four_corners_and_a_true_circle() {
        let (outlines, size) = from_above([&drilled()].into_iter()).expect("outlines");
        assert!((size - Vec2::new(40.0, 40.0)).length() < 1e-4, "{size:?}");
        assert_eq!(outlines.len(), 2);
        assert!(outlines
            .iter()
            .any(|o| matches!(o, Outline::Corners(c) if c.len() == 4)));
        assert!(outlines.iter().any(|o| matches!(o,
            Outline::Circle { middle, radius }
            if (radius - 10.0).abs() < 1e-3 && (*middle - Vec2::new(20.0, 20.0)).length() < 1e-3)));
        let drawings = [
            svg::read(&svg::write(&outlines, size)),
            dxf::read(&dxf::write(&outlines)),
        ];
        for drawing in drawings {
            let drawing = drawing.expect("its own files can be read");
            assert_eq!(drawing.pieces.len(), 5);
            let (volume, _) = volume(&drawing);
            assert!((volume / (1600.0 - PI * 100.0) - 1.0).abs() < 2e-3);
        }
    }

    #[test]
    fn test_round_corners_become_arcs_both_ways_round() {
        // A bar 10 mm high with round ends, and a round bite out of its lower side.
        let half = |x: f64, y: f64, from: f64, turn: f64| {
            (0..=32)
                .map(move |i| Vec2::new(x, y) + Vec2::polar(5.0, from + turn * f64::from(i) / 32.0))
        };
        let line: Vec<Vec2> = half(0.0, 0.0, PI, -PI)
            .chain(half(15.0, 5.0, -PI / 2.0, PI))
            .chain(half(-15.0, 5.0, PI / 2.0, PI))
            .collect();
        let Some(Outline::Corners(corners)) = rounded(&line) else {
            panic!("no outline");
        };
        assert_eq!(corners.len(), 6, "{corners:?}");
        let arcs: Vec<f64> = corners.iter().map(|c| c.1).filter(|b| *b != 0.0).collect();
        assert_eq!(arcs.len(), 3, "{corners:?}");
        assert!(arcs.iter().all(|b| (b.abs() - 1.0).abs() < 1e-6));
        assert_eq!(arcs.iter().filter(|b| **b < 0.0).count(), 1);
    }

    #[test]
    fn test_few_sides_stay_corners() {
        for sides in [3, 4, 6, 12] {
            let corner = |i: i32| Vec2::polar(10.0, 2.0 * PI * f64::from(i) / f64::from(sides));
            let line: Vec<Vec2> = (0..sides).map(corner).collect();
            let Some(Outline::Corners(corners)) = rounded(&line) else {
                panic!("a round outline with {sides} sides");
            };
            assert_eq!(corners.len(), sides as usize);
        }
    }
}

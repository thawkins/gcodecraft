//! Brackets: walls at right angles, with screw holes through their faces.

// The outlines are from gcodekit6 (crates/gcodekit6-designer/src/parametric_shapes.rs),
// Copyright (c) 2024-2026 Tim Hawkins and GCodeKit Contributors, Copyright (c) 2026 feveal,
// under the MIT licence, whose terms are those in the LICENSE file of this program.

use super::super::kernel::Kernel;
use super::super::sketch::Vec2;
use super::profiles::sides;
use super::shaping::{along_x, corners, polygon, upright, Solid};
use super::{mm, Field, Sort, Values};

const FAMILY: &str = "Plates, holes and fans";
/// The least that is left between a hole and an edge or another hole, in mm.
const LEFT: f64 = 0.4;

const THICK: Field = mm("thick", "Wall thickness", 0.4, 500.0, 5.0);
const HOLE: Field = mm("hole", "Hole diameter", 0.0, 500.0, 2.5);
const SPACING: Field = mm("spacing", "Holes from the ends", 0.1, 1000.0, 15.0);
const HEIGHT: Field = mm("height", "Height", 0.4, 1000.0, 20.0);

/// A level round bar to cut a hole with, from one place to the other: to the back, or else
/// to the right. `across` is where it is to the side, and `up` the height of its middle.
fn drill(
    back: bool,
    across: f64,
    up: f64,
    hole: f64,
    (from, to): (f64, f64),
) -> Result<Solid, String> {
    // Turned to the back, what was behind is on the left.
    let side = if back { -across } else { across };
    let circle = polygon(sides(hole / 2.0), hole / 2.0, 0.0);
    let circle: Vec<Vec2> = circle.iter().map(|p| *p + Vec2::new(side, up)).collect();
    let bar = along_x(&circle, from, to)?;
    Ok(if back {
        bar.rotated(0.0, 0.0, 90.0)
    } else {
        bar
    })
}

/// Where two holes go in a wall between these ends, as far from each.
fn two_holes(v: &Values, (from, to): (f64, f64)) -> Result<[f64; 2], String> {
    let (hole, spacing) = (v.get("hole"), v.get("spacing"));
    let places = [from + spacing, to - spacing];
    let apart = (places[1] - places[0]).abs();
    if apart < hole + LEFT || places.iter().any(|at| !fits(*at, hole, (from, to))) {
        return Err(NO_ROOM.into());
    }
    Ok(places)
}

const NO_ROOM: &str =
    "The holes do not fit there: change their size or how far they are from the ends.";

/// Whether a hole here stays inside a wall between these ends.
fn fits(at: f64, hole: f64, (from, to): (f64, f64)) -> bool {
    let room = hole / 2.0 + LEFT;
    at - from >= room && to - at >= room
}

/// Whether there are holes to drill. Gives the reason when they are too wide.
fn has_holes(v: &Values) -> Result<bool, String> {
    let hole = v.get("hole");
    if hole > 0.0 && hole > v.get("height") - 2.0 * LEFT {
        return Err("The holes are too wide for this height.".into());
    }
    Ok(hole > 0.0)
}

/// An L with its corner at the front left, and two holes in each wall.
fn angle(v: &Values) -> Result<Solid, String> {
    let (x, y, t) = (v.get("x"), v.get("y"), v.get("thick"));
    if t >= x.min(y) {
        return Err("The walls are too thick for this size.".into());
    }
    let (high, hole) = (v.get("height"), v.get("hole"));
    let outline = [(0.0, 0.0), (x, 0.0), (x, t), (t, t), (t, y), (0.0, y)];
    let mut made = upright(&corners(&outline), 0.0, high)?;
    if has_holes(v)? {
        for (back, long) in [(true, x), (false, y)] {
            for at in two_holes(v, (t, long))? {
                let bar = drill(back, at, high / 2.0, hole, (-1.0, t + 1.0))?;
                made = made.difference(&bar);
            }
        }
    }
    Ok(made)
}

/// A U that is open at the back, with two holes in the wall at the front and one near the
/// end of each side.
fn channel(v: &Values) -> Result<Solid, String> {
    let (x, y, t) = (v.get("x"), v.get("y"), v.get("thick"));
    if t >= y || 2.0 * t >= x {
        return Err("The walls are too thick for this size.".into());
    }
    let (high, hole) = (v.get("height"), v.get("hole"));
    let outline = [
        (0.0, 0.0),
        (x, 0.0),
        (x, y),
        (x - t, y),
        (x - t, t),
        (t, t),
        (t, y),
        (0.0, y),
    ];
    let mut made = upright(&corners(&outline), 0.0, high)?;
    if has_holes(v)? {
        for at in two_holes(v, (t, x - t))? {
            let bar = drill(true, at, high / 2.0, hole, (-1.0, t + 1.0))?;
            made = made.difference(&bar);
        }
        let at = y - v.get("spacing");
        if !fits(at, hole, (t, y)) {
            return Err(NO_ROOM.into());
        }
        // One bar goes through both sides.
        let bar = drill(false, at, high / 2.0, hole, (-1.0, x + 1.0))?;
        made = made.difference(&bar);
    }
    Ok(made)
}

pub(super) static ANGLE: Sort = Sort {
    id: "l-bracket",
    label: "L-bracket",
    family: FAMILY,
    hole: false,
    fields: &[
        mm("x", "Width", 1.0, 1000.0, 80.0),
        mm("y", "Depth", 1.0, 1000.0, 60.0),
        THICK,
        HOLE,
        SPACING,
        HEIGHT,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("height"),
    build: |v| Ok(angle(v)?.to_mesh()),
};

pub(super) static CHANNEL: Sort = Sort {
    id: "u-bracket",
    label: "U-bracket",
    family: FAMILY,
    hole: false,
    fields: &[
        mm("x", "Width", 1.0, 1000.0, 100.0),
        mm("y", "Depth", 1.0, 1000.0, 40.0),
        THICK,
        HOLE,
        SPACING,
        HEIGHT,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("height"),
    build: |v| Ok(channel(v)?.to_mesh()),
};

#[cfg(test)]
mod tests {
    use super::super::super::kernel::is_watertight;
    use super::super::tests::{solid, volume};
    use super::*;
    use std::f64::consts::PI;

    fn values(sort: &'static Sort, changes: &[(&str, f64)]) -> Values {
        let mut values = Values::new(sort);
        changes.iter().for_each(|(key, v)| values.set(key, *v));
        values
    }

    /// A pin of this diameter, level and pointing back or to the right.
    fn pin(back: bool, across: f64, along: (f64, f64)) -> Solid {
        drill(back, across, 10.0, 1.0, along).expect("a pin")
    }

    #[test]
    fn test_brackets_have_holes_through_the_faces_of_their_walls() {
        // Each hole: whether it goes to the back, how far along its wall, and where that is.
        let (front, left, right) = ((0.0, 5.0), (0.0, 5.0), (95.0, 100.0));
        let of_angle = [
            (true, 20.0, front),
            (true, 65.0, front),
            (false, 20.0, left),
            (false, 45.0, left),
        ];
        let of_channel = [
            (true, 20.0, front),
            (true, 80.0, front),
            (false, 25.0, left),
            (false, 25.0, right),
        ];
        let hole = PI * 1.25f64.powi(2) * 5.0;
        for (sort, walls, holes) in [
            (&ANGLE, 80.0 * 5.0 + 55.0 * 5.0, of_angle),
            (&CHANNEL, 100.0 * 5.0 + 2.0 * 35.0 * 5.0, of_channel),
        ] {
            let plain = volume(sort, &[("hole", 0.0)]);
            assert!((plain / (walls * 20.0) - 1.0).abs() < 1e-6);
            let bracket = solid(sort, &[]);
            let cut = (plain - bracket.volume()) / hole;
            assert!((cut - 4.0).abs() < 0.03, "{} {cut}", sort.id);
            for (back, across, along) in holes {
                let through = bracket.intersection(&pin(back, across, along)).volume();
                assert!(through < 1e-9, "{} {across}", sort.id);
            }
        }
    }

    #[test]
    fn test_brackets_that_do_not_fit_say_why() {
        for sort in [&ANGLE, &CHANNEL] {
            let refused = |changes: &[(&str, f64)]| {
                (sort.build)(&values(sort, changes)).expect_err("no bracket")
            };
            assert!(refused(&[("thick", 60.0)]).contains("thick"));
            assert!(refused(&[("thick", 90.0)]).contains("thick"));
            assert!(refused(&[("hole", 19.5)]).contains("height"));
            for spacing in [1.0, 39.0, 58.0, 200.0] {
                let sizes = [("spacing", spacing), ("y", 40.0)];
                assert!(refused(&sizes).contains("ends"), "{spacing}");
            }
        }
        // Two holes in a wall would run into each other.
        let sizes = values(&ANGLE, &[("spacing", 27.0)]);
        assert!((ANGLE.build)(&sizes).is_err_and(|why| why.contains("ends")));
    }

    #[test]
    fn test_brackets_of_any_size_are_one_closed_piece_or_say_why() {
        let mut made = 0;
        for sort in [&ANGLE, &CHANNEL] {
            for thick in [0.4, 3.0, 20.0] {
                for hole in [0.0, 0.1, 5.0, 15.0] {
                    for spacing in [1.0, 8.0, 15.0, 30.0] {
                        for height in [0.4, 6.0, 20.0] {
                            let mut sizes = values(sort, &[("thick", thick), ("hole", hole)]);
                            sizes.set("spacing", spacing);
                            sizes.set("height", height);
                            if let Ok(mesh) = (sort.build)(&sizes) {
                                assert!(is_watertight(&mesh), "{sizes:?}");
                                let solid = Solid::from_mesh(&mesh).expect("a solid");
                                assert_eq!(solid.shadow().pieces().len(), 1);
                                made += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(made > 100, "{made}");
    }
}

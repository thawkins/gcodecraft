//! Brackets: walls at right angles, with holes along their height.

// The shapes are from gcodekit6 (crates/gcodekit6-designer/src/parametric_shapes.rs),
// Copyright (c) 2024-2026 Tim Hawkins and GCodeKit Contributors, Copyright (c) 2026 feveal,
// under the MIT licence, whose terms are those in the LICENSE file of this program.

use super::super::kernel::Kernel;
use super::super::section::Section;
use super::super::sketch::Vec2;
use super::profiles::sides;
use super::shaping::{corners, polygon, raised};
use super::{mm, Field, Sort, Values};

const FAMILY: &str = "Plates, holes and fans";
/// The least that is left between a hole and an edge or another hole, in mm.
const LEFT: f64 = 0.4;

const THICK: Field = mm("thick", "Wall thickness", 0.4, 500.0, 5.0);
const HOLE: Field = mm("hole", "Hole diameter", 0.0, 500.0, 2.5);
const SPACING: Field = mm("spacing", "Holes from the ends", 0.1, 1000.0, 15.0);
const HEIGHT: Field = mm("height", "Height", 0.4, 1000.0, 20.0);

/// The area inside `outline` without the holes at these places.
fn drilled(outline: &[(f64, f64)], holes: &[(f64, f64)], hole: f64) -> Section {
    let walls = Section::filled(&[corners(outline)]);
    if hole <= 0.0 {
        return walls;
    }
    let round = |(x, y): &(f64, f64)| {
        let circle = polygon(sides(hole / 2.0), hole / 2.0, 0.0);
        circle.into_iter().map(|p| p + Vec2::new(*x, *y)).collect()
    };
    walls.without(&Section::filled(
        &holes.iter().map(round).collect::<Vec<_>>(),
    ))
}

/// Whether the holes fit in walls that are `long`, each with one hole in the corner and
/// one near its end.
fn check(v: &Values, long: &[f64]) -> Result<(), String> {
    let (thick, hole, spacing) = (v.get("thick"), v.get("hole"), v.get("spacing"));
    if hole <= 0.0 {
        return Ok(());
    }
    if hole > thick - 2.0 * LEFT {
        return Err("The holes are too wide for the walls.".into());
    }
    let between = |long: &f64| long - spacing - thick / 2.0;
    if spacing < hole / 2.0 + LEFT || long.iter().any(|l| between(l) < hole + LEFT) {
        return Err("The holes do not fit there: change how far they are from the ends.".into());
    }
    Ok(())
}

/// An L with its corner at the front left.
fn angle(v: &Values) -> Result<Section, String> {
    let (x, y, t) = (v.get("x"), v.get("y"), v.get("thick"));
    if t >= x.min(y) {
        return Err("The walls are too thick for this size.".into());
    }
    check(v, &[x, y])?;
    let outline = [(0.0, 0.0), (x, 0.0), (x, t), (t, t), (t, y), (0.0, y)];
    let (middle, spacing) = (t / 2.0, v.get("spacing"));
    let holes = [
        (middle, middle),
        (x - spacing, middle),
        (middle, y - spacing),
    ];
    Ok(drilled(&outline, &holes, v.get("hole")))
}

/// A U that is open at the back.
fn channel(v: &Values) -> Result<Section, String> {
    let (x, y, t) = (v.get("x"), v.get("y"), v.get("thick"));
    if t >= y || 2.0 * t >= x {
        return Err("The walls are too thick for this size.".into());
    }
    check(v, &[y])?;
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
    let (left, right, end) = (t / 2.0, x - t / 2.0, y - v.get("spacing"));
    let holes = [(left, left), (right, left), (left, end), (right, end)];
    Ok(drilled(&outline, &holes, v.get("hole")))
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
    build: |v| Ok(raised(&angle(v)?, 0.0, v.get("height")).to_mesh()),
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
    build: |v| Ok(raised(&channel(v)?, 0.0, v.get("height")).to_mesh()),
};

#[cfg(test)]
mod tests {
    use super::super::tests::volume;
    use super::*;
    use std::f64::consts::PI;

    fn values(sort: &'static Sort, changes: &[(&str, f64)]) -> Values {
        let mut values = Values::new(sort);
        changes.iter().for_each(|(key, v)| values.set(key, *v));
        values
    }

    #[test]
    fn test_brackets_have_their_walls_and_holes() {
        let hole = PI * 1.25f64.powi(2);
        for (sort, section, walls, holes) in [
            (
                &ANGLE,
                angle as fn(&Values) -> _,
                80.0 * 5.0 + 55.0 * 5.0,
                3,
            ),
            (&CHANNEL, channel, 100.0 * 5.0 + 2.0 * 35.0 * 5.0, 4),
        ] {
            let made: Result<Section, String> = section(&values(sort, &[]));
            assert_eq!(made.expect("a bracket").outlines().len(), 1 + holes);
            let expected = (walls - holes as f64 * hole) * 20.0;
            assert!((volume(sort, &[]) / expected - 1.0).abs() < 1e-3);
            let plain = volume(sort, &[("hole", 0.0)]);
            assert!((plain / (walls * 20.0) - 1.0).abs() < 1e-6);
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
            assert!(refused(&[("hole", 4.5)]).contains("holes"));
            for spacing in [1.0, 34.0, 39.0, 58.0, 200.0] {
                let made = (sort.build)(&values(sort, &[("spacing", spacing), ("y", 40.0)]));
                assert_eq!(made.is_ok(), spacing == 34.0, "{spacing}");
            }
        }
    }
}

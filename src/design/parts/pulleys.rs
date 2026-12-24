//! Pulleys for toothed belts, V-belts and rope.

use super::super::kernel::Kernel;
use super::super::sketch::Vec2;
use super::gears::{nearest, with_bore};
use super::shaping::{cylinder, turned, upright, Solid, ROUND};
use super::{count, mm, preset, Field, Sort, Values, What};
use crate::model::Mesh;
use std::f64::consts::TAU;

const FAMILY: &str = "Gears and pulleys";
/// How far apart the teeth of a GT2 belt are, and how far its cords run outside the pulley.
const GT2_PITCH: f64 = 2.0;
const GT2_OUT: f64 = 0.254;
/// Half a groove of a GT2 pulley: from its middle and into the pulley.
const GT2_GROOVE: [(f64, f64); 12] = [
    (0.0, 0.764_47),
    (0.127_259, 0.750_044),
    (0.248_4, 0.707_276),
    (0.358_229, 0.636_924),
    (0.451_556, 0.539_75),
    (0.504_649, 0.443_762),
    (0.547_158, 0.343_077),
    (0.578_556, 0.238_423),
    (0.598_311, 0.130_528),
    (0.647_876, 0.037_218),
    (0.747_183, 0.0),
    (0.747_183, 0.0),
];

const BORE: Field = mm("bore", "Bore", 0.0, 500.0, 5.0);
const SEAT: Field = mm("seat", "Bearing seat", 0.0, 500.0, 0.0);
const SEAT_DEPTH: Field = mm("seat_depth", "Its depth", 0.2, 500.0, 5.0);
const THRUST: Field = mm("thrust", "Thrust ring", 0.0, 50.0, 0.0);

/// Drills the bore and the seat of a bearing from the top, and puts a ring around it that
/// keeps the pulley off what is beside it. `room` is the radius all this has to stay in.
fn finished(pulley: Solid, v: &Values, room: f64, high: f64) -> Result<Mesh, String> {
    let (bore, seat) = (v.get("bore") / 2.0, v.get("seat") / 2.0);
    let deep = v.get("seat_depth");
    let widest = bore.max(seat);
    if widest > room - 0.8 {
        return Err("The bore or the bearing is too wide.".into());
    }
    if seat > 0.0 && deep > high - 0.4 {
        return Err("The bearing is too thick for this pulley.".into());
    }
    let (thrust, mut made) = (v.get("thrust"), pulley);
    if thrust > 0.0 {
        let ring = (widest + 1.5).min(room);
        made = made.union(&cylinder(ring, high - 0.1, high + thrust)?);
    }
    if bore > 0.0 {
        made = made.difference(&cylinder(bore, -1.0, high + thrust + 1.0)?);
    }
    if seat > 0.0 {
        made = made.difference(&cylinder(seat, high - deep, high + thrust + 1.0)?);
    }
    Ok(made.to_mesh())
}

/// The radius of a GT2 pulley over its teeth.
fn belt_radius(teeth: f64) -> f64 {
    teeth * GT2_PITCH / TAU - GT2_OUT
}

pub(super) static BELT: Sort = Sort {
    id: "belt-pulley",
    label: "GT2 pulley",
    family: FAMILY,
    hole: false,
    fields: &[
        count("teeth", "Teeth", 10, 400, 20.0),
        mm("width", "Belt width", 1.0, 200.0, 7.0),
        mm("flange", "Flange", 0.0, 20.0, 1.0),
        mm("over", "Flange height", 0.2, 50.0, 1.5),
        mm("play", "Wider grooves", 0.0, 0.5, 0.1),
        BORE,
        SEAT,
        SEAT_DEPTH,
        THRUST,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("width"),
    build: |v| {
        let (teeth, width, flange) = (v.get("teeth"), v.get("width"), v.get("flange"));
        let radius = belt_radius(teeth);
        let half = v.get("play") / 2.0;
        let groove = |i: u32| {
            let out = Vec2::polar(1.0, TAU * f64::from(i) / teeth);
            let along = Vec2::new(-out.y, out.x);
            let left = GT2_GROOVE[1..11].iter().rev().map(|(x, y)| (-x - half, *y));
            let right = GT2_GROOVE[1..11].iter().map(|(x, y)| (x + half, *y));
            left.chain(right)
                .map(move |(x, y)| out * (radius - y) + along * x)
        };
        let outline: Vec<Vec2> = (0..teeth as u32).flat_map(groove).collect();
        let mut made = upright(&outline, 0.0, 2.0 * flange + width)?;
        let mut high = width;
        if flange > 0.0 {
            // The upper one starts with a slope, so that it prints without support.
            let (over, low) = (v.get("over"), flange + width);
            let wide = radius + over;
            let slope = [
                (radius - 0.8, low - 0.8),
                (wide, low + over),
                (wide, low + over + flange),
            ];
            high = low + over + flange;
            made = made.union(&cylinder(wide, 0.0, flange)?);
            made = made.union(&turned(&slope, ROUND)?);
        }
        finished(made, v, radius - 0.77, high)
    },
};

// The simple teeth and the list of belts are from gcodekit6
// (crates/gcodekit6-designer/src/parametric_shapes.rs and standards.rs),
// Copyright (c) 2024-2026 Tim Hawkins and GCodeKit Contributors, Copyright (c) 2026 feveal,
// under the MIT licence, whose terms are those in the LICENSE file of this program.

/// How deep the simple teeth are, whatever the belt.
const SIMPLE_DEPTH: f64 = 1.27;

/// The outline of a pulley with simple, straight teeth.
fn timing(teeth: f64, pitch: f64) -> Result<Vec<Vec2>, String> {
    let outer = teeth * pitch / TAU;
    let inner = outer - SIMPLE_DEPTH;
    if inner < 0.5 {
        return Err("Take more teeth for a belt with this pitch.".into());
    }
    let tooth = |i: u32| {
        let places = [(-0.25, inner), (-0.15, outer), (0.15, outer), (0.25, inner)];
        places.map(|(along, radius)| Vec2::polar(radius, TAU * (f64::from(i) + along) / teeth))
    };
    Ok((0..teeth as u32).flat_map(tooth).collect())
}

pub(super) static TIMING: Sort = Sort {
    id: "timing-pulley",
    label: "Timing pulley (simple teeth)",
    family: FAMILY,
    hole: false,
    fields: &[
        count("teeth", "Teeth", 6, 500, 20.0),
        mm("pitch", "Pitch", 1.0, 100.0, 5.08),
        mm("width", "Belt width", 0.4, 500.0, 9.4),
        BORE,
    ],
    preset_keys: &["pitch"],
    presets: &[
        preset("MXL (0.080\" - 2.032 mm)", &[2.032]),
        preset("T2.5 (2.5 mm)", &[2.5]),
        preset("GT3 / 3GT / HTD 3M (3 mm)", &[3.0]),
        preset("HTD 5M / T5 (5 mm)", &[5.0]),
        preset("XL (0.200\" - 5.08 mm)", &[5.08]),
        preset("HTD 8M (8 mm)", &[8.0]),
        preset("L (0.375\" - 9.525 mm)", &[9.525]),
        preset("T10 (10 mm)", &[10.0]),
    ],
    tall: Some("width"),
    build: |v| {
        let (teeth, pitch, width) = (v.get("teeth"), v.get("pitch"), v.get("width"));
        let outline = timing(teeth, pitch)?;
        with_bore(upright(&outline, 0.0, width)?, v, nearest(&outline), width)
    },
};

/// Fields that the other two pulleys share.
const DIAMETER: Field = mm("diameter", "Diameter", 5.0, 2000.0, 40.0);

pub(super) static V_GROOVE: Sort = Sort {
    id: "v-pulley",
    label: "V-belt pulley",
    family: FAMILY,
    hole: false,
    fields: &[
        DIAMETER,
        mm("width", "Width", 2.0, 500.0, 14.0),
        mm("groove", "Groove depth", 0.5, 200.0, 8.0),
        Field {
            key: "angle",
            label: "Groove angle",
            what: What::Angle(10.0, 120.0),
            new: 40.0,
        },
        mm("top", "Groove width", 1.0, 400.0, 10.0),
        BORE,
        SEAT,
        SEAT_DEPTH,
        THRUST,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("width"),
    build: |v| {
        let (radius, high) = (v.get("diameter") / 2.0, v.get("width"));
        let (deep, top) = (v.get("groove"), v.get("top") / 2.0);
        let floor = top - deep * (v.get("angle") / 2.0).to_radians().tan();
        if top > high / 2.0 - 0.4 {
            return Err("The groove is too wide for this pulley.".into());
        }
        if floor < 0.05 {
            return Err("The groove comes to a point: make it wider or less deep.".into());
        }
        if deep > radius - 1.0 {
            return Err("The groove is too deep for this pulley.".into());
        }
        let middle = high / 2.0;
        let side = [
            (radius, 0.0),
            (radius, middle - top),
            (radius - deep, middle - floor),
            (radius - deep, middle + floor),
            (radius, middle + top),
            (radius, high),
        ];
        finished(turned(&side, ROUND)?, v, radius - deep, high)
    },
};

pub(super) static ROPE: Sort = Sort {
    id: "rope-pulley",
    label: "Rope pulley",
    family: FAMILY,
    hole: false,
    fields: &[
        DIAMETER,
        mm("width", "Width", 2.0, 500.0, 10.0),
        mm("rope", "Rope", 0.5, 200.0, 6.0),
        BORE,
        SEAT,
        SEAT_DEPTH,
        THRUST,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("width"),
    build: |v| {
        const STEPS: u32 = 16;
        let (radius, high) = (v.get("diameter") / 2.0, v.get("width"));
        // The rope lies in half a circle, a little wider than itself.
        let round = v.get("rope") * 0.55;
        if round > high / 2.0 - 0.4 || round > radius - 1.0 {
            return Err("The rope is too thick for this pulley.".into());
        }
        let groove = (0..=STEPS).map(|i| {
            let angle = std::f64::consts::PI * f64::from(i) / f64::from(STEPS);
            (
                radius - round * angle.sin(),
                high / 2.0 - round * angle.cos(),
            )
        });
        let mut side = vec![(radius, 0.0)];
        side.extend(groove);
        side.push((radius, high));
        finished(turned(&side, ROUND)?, v, radius - round, high)
    },
};

#[cfg(test)]
mod tests {
    use super::super::tests::{solid, volume};
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn test_a_belt_fits_around_its_teeth() {
        // 20 teeth of 2 mm: 40 mm of belt, whose cords run 0.254 mm outside.
        assert!((TAU * (belt_radius(20.0) + GT2_OUT) - 40.0).abs() < 1e-9);
        let plain = volume(&BELT, &[("flange", 0.0), ("bore", 0.0), ("play", 0.0)]);
        let round = PI * belt_radius(20.0).powi(2) * 7.0;
        // Each groove takes about 0.8 mm2.
        let groove = (round - plain) / 7.0 / 20.0;
        assert!((0.7..0.95).contains(&groove), "{groove}");
    }

    #[test]
    fn test_a_timing_pulley_has_its_diameters() {
        let line = timing(20.0, 5.08).expect("a pulley");
        let radii = || line.iter().map(|p| p.length());
        assert!((radii().fold(0.0, f64::max) - 16.17).abs() < 0.01);
        assert!((radii().fold(f64::MAX, f64::min) - 14.90).abs() < 0.01);
        assert_eq!(TIMING.presets.len(), 8);
        for (teeth, pitch) in [(6.0, 2.0), (6.0, 10.0), (500.0, 5.08)] {
            let sizes = [("teeth", teeth), ("pitch", pitch), ("bore", 0.0)];
            assert!(volume(&TIMING, &sizes) > 0.0);
        }
        assert!(timing(6.0, 1.0).is_err_and(|why| why.contains("teeth")));
    }

    #[test]
    fn test_grooves_and_seats_have_their_size() {
        let bare = [("bore", 0.0)];
        let v = volume(&V_GROOVE, &bare);
        let side = 40.0f64.to_radians() / 2.0;
        let wide = 10.0 - 2.0 * 8.0 * side.tan();
        // The groove, as a ring of the area of its cut through the middle of that area.
        let area = (10.0 + wide) / 2.0 * 8.0;
        let middle = 20.0 - 8.0 * (10.0 + 2.0 * wide) / (3.0 * (10.0 + wide));
        let expected = PI * 400.0 * 14.0 - TAU * middle * area;
        assert!((v / expected - 1.0).abs() < 3e-3, "{v} {expected}");
        let rope = volume(&ROPE, &bare);
        assert!(rope < PI * 400.0 * 10.0 - 1.0);
        for sort in [&V_GROOVE, &ROPE, &BELT] {
            // A 608 bearing: 22 mm wide and 7 mm thick.
            let size = [("teeth", 60.0), ("diameter", 60.0), ("bore", 8.0)];
            let plain = volume(sort, &size);
            let seat = [("seat", 22.0), ("seat_depth", 7.0)];
            let seated = solid(sort, &[&size[..], &seat].concat()).volume();
            let taken = PI * (121.0 - 16.0) * 7.0;
            assert!(((plain - seated) / taken - 1.0).abs() < 3e-3, "{}", sort.id);
            let ring = solid(sort, &[&size[..], &[("thrust", 1.0)]].concat()).volume();
            let more = PI * (5.5f64.powi(2) - 16.0);
            assert!(((ring - plain) / more - 1.0).abs() < 0.01, "{}", sort.id);
        }
    }
}

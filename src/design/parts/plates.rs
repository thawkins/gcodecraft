//! Flat things with holes: stencils and grilles, rows and rings of holes to cut, and parts
//! that take a fan.

use super::super::kernel::Kernel;
use super::super::section::Section;
use super::super::sketch::Vec2;
use super::shaping::{cylinder, polygon, raised, ring, rounded, turned, upright, Solid, ROUND};
use super::{count, mm, Field, Preset, Sort, Values, What};
use std::f64::consts::TAU;

const FAMILY: &str = "Plates, holes and fans";
/// The most holes in one plate.
const MOST_HOLES: f64 = 4000.0;

const HOLES: &[&str] = &["Round", "Hexagon", "Square", "Diamond", "Triangle"];

fn hole_shape(choice: f64, size: f64) -> Vec<Vec2> {
    let half = size / 2.0;
    match choice as u32 {
        0 => polygon(32, half, 0.0),
        1 => polygon(6, half / (TAU / 12.0).cos(), TAU / 12.0),
        2 => polygon(4, half * 2f64.sqrt(), TAU / 8.0),
        3 => polygon(4, half, 0.0),
        _ => polygon(3, half, TAU / 4.0),
    }
}

pub(super) static PATTERN_PLATE: Sort = Sort {
    id: "pattern-plate",
    label: "Pattern plate, stencil",
    family: FAMILY,
    hole: false,
    fields: &[
        mm("length", "Length", 5.0, 1000.0, 80.0),
        mm("width", "Width", 5.0, 1000.0, 50.0),
        mm("thickness", "Thickness", 0.2, 100.0, 2.0),
        mm("radius", "Corners", 0.0, 500.0, 3.0),
        mm("border", "Border", 0.0, 500.0, 4.0),
        Field {
            key: "shape",
            label: "Holes",
            what: What::Choice(HOLES),
            new: 1.0,
        },
        mm("size", "Hole size", 0.5, 500.0, 6.0),
        mm("web", "Between them", 0.4, 100.0, 1.6),
        Field {
            key: "rows",
            label: "Rows",
            what: What::Choice(&["In line", "Staggered"]),
            new: 1.0,
        },
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("thickness"),
    build: |v| {
        let (x, y) = (v.get("length"), v.get("width"));
        let (size, border) = (v.get("size"), v.get("border"));
        let pitch = size + v.get("web");
        let staggered = v.get("rows") > 0.0;
        let row = if staggered {
            pitch * 0.75f64.sqrt()
        } else {
            pitch
        };
        // How many fit next to the one in the middle, each way.
        let fit = |long: f64, step: f64| ((long / 2.0 - border - size / 2.0) / step).floor();
        let (columns, rows) = (fit(x, pitch), fit(y, row));
        if columns < 0.0 || rows < 0.0 {
            return Err("The holes are too large for this plate.".into());
        }
        if (2.0 * columns + 1.0) * (2.0 * rows + 1.0) > MOST_HOLES {
            return Err("These are too many holes: make them larger.".into());
        }
        let shape = hole_shape(v.get("shape"), size);
        let (columns, rows) = (columns as i32, rows as i32);
        let mut holes = Vec::new();
        for j in -rows..=rows {
            let odd = staggered && j % 2 != 0;
            let shift = if odd { 0.5 } else { 0.0 };
            for i in -columns..=columns {
                let at = Vec2::new((f64::from(i) + shift) * pitch, f64::from(j) * row);
                if at.x.abs() <= x / 2.0 - border - size / 2.0 + 1e-9 {
                    holes.push(shape.iter().map(|p| *p + at).collect());
                }
            }
        }
        let plate = Section::filled(&[rounded(x, y, v.get("radius"))]);
        let left = plate.without(&Section::filled(&holes));
        Ok(raised(&left, 0.0, v.get("thickness")).to_mesh())
    },
};

const HOLE: Field = mm("diameter", "Hole", 0.5, 500.0, 5.0);
const DEPTH: Field = mm("depth", "Depth", 0.2, 1000.0, 10.0);

pub(super) static HOLE_GRID: Sort = Sort {
    id: "hole-grid",
    label: "Rows of holes",
    family: FAMILY,
    hole: true,
    fields: &[
        count("columns", "Along X", 1, 100, 4.0),
        count("rows", "Along Y", 1, 100, 2.0),
        mm("across", "Apart along X", 0.5, 500.0, 10.0),
        mm("up", "Apart along Y", 0.5, 500.0, 10.0),
        HOLE,
        DEPTH,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("depth"),
    build: |v| {
        let (columns, rows) = (v.get("columns"), v.get("rows"));
        if columns * rows > MOST_HOLES {
            return Err("These are too many holes.".into());
        }
        let shape = polygon(ROUND, v.get("diameter") / 2.0, 0.0);
        let place = |i: u32, count: f64, apart: f64| (f64::from(i) - (count - 1.0) / 2.0) * apart;
        let mut holes = Vec::new();
        for i in 0..columns as u32 {
            for j in 0..rows as u32 {
                let x = place(i, columns, v.get("across"));
                let at = Vec2::new(x, place(j, rows, v.get("up")));
                holes.push(shape.iter().map(|p| *p + at).collect());
            }
        }
        Ok(raised(&Section::filled(&holes), 0.0, v.get("depth")).to_mesh())
    },
};

pub(super) static HOLE_RING: Sort = Sort {
    id: "hole-ring",
    label: "Ring of holes",
    family: FAMILY,
    hole: true,
    fields: &[
        count("count", "Holes", 1, 200, 6.0),
        mm("circle", "On a circle of", 1.0, 1000.0, 40.0),
        HOLE,
        DEPTH,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("depth"),
    build: |v| {
        let shape = polygon(ROUND, v.get("diameter") / 2.0, 0.0);
        let holes: Vec<Vec<Vec2>> = (0..v.get("count") as u32)
            .map(|i| {
                let turn = TAU * f64::from(i) / v.get("count");
                let at = Vec2::polar(v.get("circle") / 2.0, turn);
                shape.iter().map(|p| *p + at).collect()
            })
            .collect();
        Ok(raised(&Section::filled(&holes), 0.0, v.get("depth")).to_mesh())
    },
};

const FAN_KEYS: &[&str] = &["size", "spacing", "screw"];
const FANS: &[Preset] = &[
    Preset {
        name: "40 mm",
        values: &[40.0, 32.0, 3.4],
    },
    Preset {
        name: "50 mm",
        values: &[50.0, 40.0, 4.4],
    },
    Preset {
        name: "60 mm",
        values: &[60.0, 50.0, 4.4],
    },
    Preset {
        name: "80 mm",
        values: &[80.0, 71.5, 4.4],
    },
    Preset {
        name: "92 mm",
        values: &[92.0, 82.5, 4.4],
    },
    Preset {
        name: "120 mm",
        values: &[120.0, 105.0, 4.4],
    },
    Preset {
        name: "140 mm",
        values: &[140.0, 124.5, 4.4],
    },
];
const FAN: Field = mm("size", "Fan", 20.0, 300.0, 40.0);
const SPACING: Field = mm("spacing", "Screws apart", 10.0, 290.0, 32.0);
const SCREW: Field = mm("screw", "Screw hole", 1.0, 10.0, 3.4);
const PLATE: Field = mm("thickness", "Plate", 0.6, 20.0, 3.0);

/// The plate that a fan is screwed to, with its opening.
fn fan_plate(v: &Values) -> Result<Section, String> {
    let (size, apart, screw) = (v.get("size"), v.get("spacing") / 2.0, v.get("screw"));
    if apart + screw / 2.0 > size / 2.0 - 0.8 {
        return Err("The screw holes are too near the edge.".into());
    }
    let places = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
    let mut holes: Vec<Vec<Vec2>> = Vec::new();
    for (x, y) in places {
        let at = Vec2::new(x * apart, y * apart);
        let round = polygon(32, screw / 2.0, 0.0);
        holes.push(round.into_iter().map(|p| p + at).collect());
    }
    holes.push(polygon(128, fan_opening(v), 0.0));
    let plate = Section::filled(&[rounded(size, size, size * 0.07)]);
    Ok(plate.without(&Section::filled(&holes)))
}

/// The radius of the opening: a wall is left beside it, and between it and the screws.
fn fan_opening(v: &Values) -> f64 {
    let (size, screw) = (v.get("size"), v.get("screw"));
    let to_screw = v.get("spacing") / 2.0 * 2f64.sqrt() - screw / 2.0;
    (size / 2.0 - 1.0).min(to_screw - 1.0)
}

pub(super) static FAN_GRILLE: Sort = Sort {
    id: "fan-grille",
    label: "Fan grille",
    family: FAMILY,
    hole: false,
    fields: &[
        FAN,
        SPACING,
        SCREW,
        PLATE,
        count("rings", "Rings", 0, 30, 3.0),
        count("spokes", "Spokes", 0, 24, 4.0),
        mm("bar", "Their width", 0.4, 20.0, 1.6),
    ],
    preset_keys: FAN_KEYS,
    presets: FANS,
    tall: Some("thickness"),
    build: |v| {
        let (open, bar) = (fan_opening(v), v.get("bar"));
        let (rings, spokes) = (v.get("rings"), v.get("spokes") as u32);
        if rings > 0.0 && spokes == 0 {
            return Err("The rings need spokes to hang on.".into());
        }
        let step = open / (rings + 0.5);
        if step < bar + 0.8 {
            return Err("There is no room for so many rings.".into());
        }
        let mut parts = vec![fan_plate(v)?];
        for i in 0..rings as u32 {
            let middle = step * (f64::from(i) + 0.5);
            parts.push(ring(middle + bar / 2.0, middle - bar / 2.0));
        }
        for i in 0..spokes {
            let out = Vec2::polar(1.0, TAU * f64::from(i) / f64::from(spokes));
            let side = Vec2::new(-out.y, out.x) * (bar / 2.0);
            // To halfway into the innermost ring; without rings they meet.
            let from = if rings > 0.0 { step / 2.0 } else { 0.0 };
            let (near, far) = (out * from, out * (open + 0.3));
            parts.push(Section::filled(&[vec![
                near - side,
                far - side,
                far + side,
                near + side,
            ]]));
        }
        Ok(raised(&Section::all_of(&parts), 0.0, v.get("thickness")).to_mesh())
    },
};

pub(super) static FAN_DUCT: Sort = Sort {
    id: "fan-duct",
    label: "Fan duct",
    family: FAMILY,
    hole: false,
    fields: &[
        FAN,
        SPACING,
        SCREW,
        PLATE,
        mm("outlet", "Pipe inside", 5.0, 300.0, 30.0),
        mm("wall", "Wall", 0.8, 20.0, 1.6),
        mm("cone", "Narrowing", 1.0, 500.0, 20.0),
        mm("pipe", "Pipe length", 0.5, 500.0, 15.0),
    ],
    preset_keys: FAN_KEYS,
    presets: FANS,
    tall: Some("pipe"),
    build: |v| {
        let (open, wall, plate) = (fan_opening(v), v.get("wall"), v.get("thickness"));
        let out = v.get("outlet") / 2.0;
        let bend = plate + v.get("cone");
        let top = bend + v.get("pipe");
        // The wall starts where it leaves the screw heads free, or as near as it can.
        let foot = open + wall.min(1.0);
        let outer: Solid = turned(
            &[
                (foot, 0.0),
                (foot, plate),
                (out + wall, bend),
                (out + wall, top),
            ],
            128,
        )?;
        let inner = [
            (open, -1.0),
            (open, plate * 0.5),
            (out, bend),
            (out, top + 1.0),
        ];
        let made = raised(&fan_plate(v)?, 0.0, plate).union(&outer);
        Ok(made.difference(&turned(&inner, 128)?).to_mesh())
    },
};

/// A tag's plate with a hole to hang it by, around writing that reaches from `low` to
/// `high`.
pub(super) fn tag(low: Vec2, high: Vec2, v: &Values) -> Result<Solid, String> {
    let (margin, hole) = (v.get("margin"), v.get("ring") / 2.0);
    let left = if hole > 0.0 { 2.0 * hole + margin } else { 0.0 };
    let (x, y) = (
        high.x - low.x + 2.0 * margin + left,
        high.y - low.y + 2.0 * margin,
    );
    let middle = Vec2::new(low.x - margin - left + x / 2.0, (low.y + high.y) / 2.0);
    let outline = rounded(x, y, v.get("radius"));
    let outline: Vec<Vec2> = outline.into_iter().map(|p| p + middle).collect();
    let plate = upright(&outline, 0.0, v.get("plate"))?;
    if hole == 0.0 {
        return Ok(plate);
    }
    let at = low.x - margin - hole;
    let drill = cylinder(hole, -1.0, v.get("plate") + 1.0)?;
    Ok(plate.difference(&drill.moved(at, middle.y, 0.0)))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{solid, volume};
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn test_patterns_have_their_holes() {
        let grid = volume(&HOLE_GRID, &[]);
        assert!((grid / (8.0 * PI * 6.25 * 10.0) - 1.0).abs() < 3e-3);
        let ring = solid(&HOLE_RING, &[]);
        assert!((ring.volume() / (6.0 * PI * 6.25 * 10.0) - 1.0).abs() < 3e-3);
        assert!((ring.to_mesh().bounds().size().x - 45.0).abs() < 0.02);
        // Square holes of 8 mm with 2 mm between them, in a plate of 60 by 40.
        let plate = [
            ("length", 60.0),
            ("width", 40.0),
            ("radius", 0.0),
            ("border", 1.0),
            ("shape", 2.0),
            ("size", 8.0),
            ("web", 2.0),
            ("rows", 0.0),
        ];
        let left = volume(&PATTERN_PLATE, &plate) / 2.0;
        assert!((left - (2400.0 - 15.0 * 64.0)).abs() < 0.1, "{left}");
        let mut full = Values::new(&PATTERN_PLATE);
        full.set("size", 60.0);
        assert!((PATTERN_PLATE.build)(&full).is_err());
    }

    #[test]
    fn test_fan_parts_fit_every_fan() {
        for sort in [&FAN_GRILLE, &FAN_DUCT] {
            for preset in sort.presets {
                let mut values = Values::new(sort);
                values.take(preset);
                let mesh = (sort.build)(&values).expect("a part");
                let size = mesh.bounds().size();
                assert!((f64::from(size.x) - preset.values[0]).abs() < 1e-3);
                // A screw goes through.
                let made = super::super::shaping::Solid::from_mesh(&mesh).expect("closed");
                let (at, screw) = (preset.values[1] / 2.0, preset.values[2] / 2.0);
                let pin = cylinder(screw - 0.05, -1.0, 2.9).expect("a pin");
                assert!(made.intersection(&pin.moved(at, -at, 0.0)).volume() < 1e-6);
            }
        }
        // The air goes through the duct.
        let duct = solid(&FAN_DUCT, &[]);
        let air = cylinder(14.9, -1.0, 40.0).expect("a column of air");
        assert!(duct.intersection(&air).volume() < 1e-6);
    }
}

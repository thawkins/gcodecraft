//! Gridfinity: bins that stand on a baseplate and on each other. The sizes are those that
//! the usual generators share: a grid of 42 mm and heights in steps of 7 mm.

use super::super::kernel::Kernel;
use super::super::sketch::Vec2;
use super::shaping::{block, cylinder, rounded, stacked, Solid};
use super::{count, mm, Field, Sort, Values, What};
use crate::model::Mesh;

const FAMILY: &str = "Boxes, hinges, chains";
const GRID: f64 = 42.0;
/// How much narrower a bin is than its part of the grid, and its corners.
const NARROWER: f64 = 0.5;
const CORNER: f64 = 3.75;
const STEP: f64 = 7.0;
/// How high the foot of a bin is, and the rim that the next bin stands in.
const FOOT: f64 = 4.75;
const LIP: f64 = 4.4;
/// How far the rim goes in at its lower end.
const LIP_WIDE: f64 = 2.6;
/// From the middle of a grid square to its magnets.
const TO_MAGNET: f64 = 13.0;

const COLUMNS: Field = count("columns", "Units along X", 1, 20, 2.0);
const ROWS: Field = count("rows", "Units along Y", 1, 20, 1.0);
const MAGNETS: Field = Field {
    key: "magnets",
    label: "Holes",
    what: What::Choice(&["None", "Magnets", "Magnets and screws"]),
    new: 0.0,
};

/// The middles of the grid's squares, around the origin.
fn squares(v: &Values) -> impl Iterator<Item = (f64, f64)> {
    let (columns, rows) = (v.get("columns"), v.get("rows"));
    let place = |i: u32, count: f64| (f64::from(i) + 0.5 - count / 2.0) * GRID;
    (0..columns as u32)
        .flat_map(move |i| (0..rows as u32).map(move |j| (place(i, columns), place(j, rows))))
}

/// The holes under one square, `high` up from its lower side.
fn holes(v: &Values, high: f64) -> Result<Option<Solid>, String> {
    const MAGNET: (f64, f64) = (6.5 / 2.0, 2.4);
    const SCREW: f64 = 1.5;
    if v.get("magnets") == 0.0 {
        return Ok(None);
    }
    let mut one = cylinder(MAGNET.0, -1.0, MAGNET.1)?;
    if v.get("magnets") > 1.0 {
        one = one.union(&cylinder(SCREW, -1.0, high)?);
    }
    let m = TO_MAGNET;
    let all = [(m, m), (-m, m), (-m, -m), (m, -m)].map(|(x, y)| one.moved(x, y, 0.0));
    let [a, b, c, d] = &all;
    Ok(Some(a.union(b).union(c).union(d)))
}

pub(super) static BIN: Sort = Sort {
    id: "gridfinity-bin",
    label: "Gridfinity bin",
    family: FAMILY,
    hole: false,
    fields: &[
        COLUMNS,
        ROWS,
        count("height", "Height (7 mm)", 2, 40, 3.0),
        mm("wall", "Wall", 0.8, 2.4, 1.2),
        count("across", "Rooms along X", 1, 20, 1.0),
        count("deep", "Rooms along Y", 1, 20, 1.0),
        Field {
            key: "lip",
            label: "Stacking rim",
            what: What::Choice(&["No", "Yes"]),
            new: 1.0,
        },
        MAGNETS,
    ],
    preset_keys: &[],
    presets: &[],
    tall: None,
    build: bin,
};

fn bin(v: &Values) -> Result<Mesh, String> {
    let long = |units: f64| units * GRID - NARROWER;
    let (x, y) = (long(v.get("columns")), long(v.get("rows")));
    let (wall, high) = (v.get("wall"), v.get("height") * STEP);
    let lip = v.get("lip") > 0.0;
    let inset =
        |by: f64| -> Vec<Vec2> { rounded(x - 2.0 * by, y - 2.0 * by, (CORNER - by).max(0.5)) };
    let top = if lip { high + LIP } else { high };
    let mut made = stacked(&[(inset(0.0), FOOT), (inset(0.0), top)])?;
    let mut room = vec![(inset(wall), STEP)];
    if lip {
        // The rim sticks in, on a slope that prints without support.
        let under = high - 1.2;
        let slope = (under - (LIP_WIDE - wall)).max(STEP + 0.1);
        room.extend([
            (inset(wall), slope),
            (inset(LIP_WIDE), under.max(slope + 0.1)),
            (inset(LIP_WIDE), high),
            (inset(1.9), high + 0.7),
            (inset(1.9), high + 2.5),
            // The rim ends in an edge of a tenth of a millimetre.
            (inset(0.1), high + 4.3),
            (inset(0.1), high + 5.0),
        ]);
    } else {
        room.push((inset(wall), high + 1.0));
    }
    made = made.difference(&stacked(&room)?);
    let mut between = |count: f64, long: f64, other: f64, along_x: bool| -> Result<(), String> {
        for i in 1..count as u32 {
            let at = (f64::from(i) / count - 0.5) * (long - 2.0 * wall);
            let (half, end) = (wall / 2.0, other / 2.0 - wall / 2.0);
            let (low, far) = match along_x {
                true => ([at - half, -end], [at + half, end]),
                false => ([-end, at - half], [end, at + half]),
            };
            let tall = if lip { high - 1.2 } else { high };
            let side = block([low[0], low[1], STEP - 0.5], [far[0], far[1], tall])?;
            made = made.union(&side);
        }
        Ok(())
    };
    between(v.get("across"), x, y, true)?;
    between(v.get("deep"), y, x, false)?;
    let foot = stacked(&[
        (rounded(35.6, 35.6, 0.8), 0.0),
        (rounded(37.2, 37.2, 1.6), 0.8),
        (rounded(37.2, 37.2, 1.6), 2.6),
        (rounded(41.5, 41.5, CORNER), FOOT),
        (rounded(41.5, 41.5, CORNER), FOOT + 0.5),
    ])?;
    let foot = match holes(v, STEP - 1.0)? {
        Some(holes) => foot.difference(&holes),
        None => foot,
    };
    for (x, y) in squares(v) {
        made = made.union(&foot.moved(x, y, 0.0));
    }
    // Screws reach up into the floor.
    if let Some(holes) = holes(v, STEP - 1.0)? {
        for (x, y) in squares(v) {
            made = made.difference(&holes.moved(x, y, 0.0));
        }
    }
    Ok(made.to_mesh())
}

pub(super) static BASEPLATE: Sort = Sort {
    id: "gridfinity-baseplate",
    label: "Gridfinity baseplate",
    family: FAMILY,
    hole: false,
    fields: &[COLUMNS, ROWS, mm("floor", "Floor", 0.0, 20.0, 0.0), MAGNETS],
    preset_keys: &[],
    presets: &[],
    tall: None,
    build: |v| {
        const DEEP: f64 = 4.65;
        /// Between two squares the ridge ends in an edge this wide, not in nothing.
        const EDGE: f64 = 0.05;
        let floor = v.get("floor");
        let magnets = v.get("magnets") > 0.0;
        if magnets && floor < 3.2 {
            return Err("Magnets need a floor of at least 3.2 mm.".into());
        }
        let (x, y) = (v.get("columns") * GRID, v.get("rows") * GRID);
        let outline = rounded(x, y, 4.0);
        let mut made = stacked(&[(outline.clone(), 0.0), (outline, floor + DEEP)])?;
        let low = if floor > 0.0 { 0.0 } else { -1.0 };
        let square = stacked(&[
            (rounded(36.3, 36.3, 1.15), low),
            (rounded(36.3, 36.3, 1.15), 0.001),
            (rounded(37.7, 37.7, 1.85), 0.7),
            (rounded(37.7, 37.7, 1.85), 2.5),
            (rounded(GRID - EDGE, GRID - EDGE, 4.0), DEEP),
            (rounded(GRID - EDGE, GRID - EDGE, 4.0), DEEP + 1.0),
        ])?;
        let square = square.moved(0.0, 0.0, floor);
        // Magnets are put in from above, screws come from below.
        let holes = holes(v, floor + 1.0)?;
        let holes = holes.map(|h| h.rotated(180.0, 0.0, 0.0).moved(0.0, 0.0, floor));
        for (x, y) in squares(v) {
            made = made.difference(&square.moved(x, y, 0.0));
            if let Some(holes) = &holes {
                made = made.difference(&holes.moved(x, y, 0.0));
            }
        }
        Ok(made.to_mesh())
    },
};

#[cfg(test)]
mod tests {
    use super::super::tests::solid;
    use super::*;

    #[test]
    fn test_a_bin_has_the_sizes_of_the_grid() {
        let size = |changes: &[(&str, f64)]| solid(&BIN, changes).to_mesh().bounds().size();
        let two = size(&[]);
        assert!((two.x - 83.5).abs() < 1e-3 && (two.y - 41.5).abs() < 1e-3);
        assert!((two.z - 25.4).abs() < 1e-3, "{two:?}");
        assert!((size(&[("lip", 0.0)]).z - 21.0).abs() < 1e-3);
        let rooms = |x: f64| solid(&BIN, &[("across", x), ("lip", 0.0)]).volume();
        // 38.9 mm deep and 14 high, 1.2 thick; the corners are away from it.
        assert!((rooms(3.0) - rooms(1.0) - 2.0 * 39.1 * 14.0 * 1.2).abs() < 1.0);
    }

    #[test]
    fn test_bins_stand_in_the_plate_and_on_each_other() {
        let bin = solid(&BIN, &[]);
        let plate = solid(&BASEPLATE, &[]);
        let shared = |other: &Solid, up: f64| other.intersection(&bin.moved(0.0, 0.0, up));
        // On the plate it stands 0.25 mm in from the slopes, so it goes down a little.
        assert!(shared(&plate, 0.0).volume() < 1e-3);
        assert!(shared(&plate, -0.5).volume() > 0.1);
        assert!(shared(&bin, 21.0).volume() < 1e-3);
        assert!(shared(&bin, 20.0).volume() > 1.0);
        // It can't go sideways by more than its gap.
        let aside = bin.moved(0.6, 0.0, 0.0);
        assert!(plate.intersection(&aside).volume() > 0.1);
    }

    #[test]
    fn test_magnets_have_their_holes() {
        let with = |sort, n: f64| solid(sort, &[("magnets", n), ("floor", 5.0)]).volume();
        let hole = std::f64::consts::PI * 3.25f64.powi(2) * 2.4;
        for sort in [&BIN, &BASEPLATE] {
            let less = with(sort, 0.0) - with(sort, 1.0);
            assert!((less / (8.0 * hole) - 1.0).abs() < 0.01, "{less}");
            assert!(with(sort, 2.0) < with(sort, 1.0));
        }
        let mut thin = Values::new(&BASEPLATE);
        thin.set("magnets", 1.0);
        assert!((BASEPLATE.build)(&thin).is_err());
    }
}

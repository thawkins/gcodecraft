//! A box and the lids that fit it. Both take the same measurements, so a box and a lid
//! with the same numbers go together.

use super::super::kernel::Kernel;
use super::super::sketch::Vec2;
use super::shaping::{along_x, corners, rounded, stacked, upright, Solid};
use super::{mm, Field, Sort, Values, What};
use crate::model::Mesh;

const FAMILY: &str = "Boxes, hinges, chains";
/// How thick the rim is that reaches into the box.
const RIM: f64 = 1.6;
/// How far the bead of a snap lid sticks out, and how far below the box's edge it is.
const BEAD: f64 = 0.6;
const BEAD_DEPTH: f64 = 2.5;
/// How far the catch of a latch sticks out, how far below the box's edge its ledge is, and
/// how thick the arm is.
const CATCH: f64 = 1.2;
const LEDGE: f64 = 7.0;
const ARM: f64 = 2.0;

const CLOSINGS: &[&str] = &["Plain", "Snap", "Latch", "Gasket"];

/// How the lid stays on, in the order of `CLOSINGS`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Closing {
    Plain,
    Snap,
    Latch,
    Gasket,
}

impl Closing {
    fn of(v: &Values) -> Self {
        match v.get("closing") as u32 {
            0 => Self::Plain,
            1 => Self::Snap,
            2 => Self::Latch,
            _ => Self::Gasket,
        }
    }
}

const CLOSING: Field = Field {
    key: "closing",
    label: "Lid",
    what: What::Choice(CLOSINGS),
    new: 1.0,
};
const LENGTH: Field = mm("length", "Inner length", 10.0, 2000.0, 60.0);
const WIDTH: Field = mm("width", "Inner width", 10.0, 2000.0, 40.0);
const RADIUS: Field = mm("radius", "Inner corners", 0.0, 500.0, 4.0);
const WALL: Field = mm("wall", "Wall", 0.8, 50.0, 2.4);

/// The outline of the opening, moved outwards.
fn opening(v: &Values, by: f64) -> Vec<Vec2> {
    let (x, y) = (v.get("length"), v.get("width"));
    rounded(x + 2.0 * by, y + 2.0 * by, v.get("radius") + by)
}

/// A bead around the opening: `out` from it at its widest, at this height.
fn bead(v: &Values, out: f64, z: f64) -> Result<Solid, String> {
    const INTO: f64 = 1.0;
    stacked(&[
        (opening(v, out - BEAD - INTO), z - BEAD - INTO),
        (opening(v, out), z),
        (opening(v, out - BEAD - INTO), z + BEAD + INTO),
    ])
}

/// The width of the arms of a latch.
fn arm_width(v: &Values) -> f64 {
    (v.get("length") * 0.4).min(20.0)
}

pub(super) static BOX: Sort = Sort {
    id: "lidded-box",
    label: "Box for a lid",
    family: FAMILY,
    hole: false,
    fields: &[
        LENGTH,
        WIDTH,
        mm("height", "Inner height", 5.0, 2000.0, 30.0),
        RADIUS,
        WALL,
        mm("floor", "Floor", 0.4, 100.0, 1.6),
        CLOSING,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("height"),
    build: lidded_box,
};

fn lidded_box(v: &Values) -> Result<Mesh, String> {
    let (wall, floor) = (v.get("wall"), v.get("floor"));
    let top = floor + v.get("height");
    let mut made = upright(&opening(v, wall), 0.0, top)?;
    match Closing::of(v) {
        Closing::Plain | Closing::Gasket => {}
        Closing::Snap => {
            if wall < BEAD + 0.6 {
                return Err("A snap lid needs a wall of at least 1.2 mm.".into());
            }
            made = made.difference(&bead(v, BEAD, top - BEAD_DEPTH)?);
        }
        Closing::Latch => {
            if top < LEDGE + ARM {
                return Err("The box is too low for a latch.".into());
            }
            // A ramp down to the ledge that the hook goes under.
            let (side, half) = (v.get("width") / 2.0 + wall, arm_width(v) / 2.0);
            let low = top - LEDGE;
            let ramp = [
                (side - 0.4, low),
                (side + CATCH, low),
                (side + CATCH, low + 0.6),
                (side - 0.4, low + 5.0),
            ];
            let ramp = along_x(&corners(&ramp), -half, half)?;
            made = made.union(&ramp).union(&ramp.rotated(0.0, 0.0, 180.0));
        }
    }
    let inside = upright(&opening(v, 0.0), floor, top + 1.0)?;
    Ok(made.difference(&inside).to_mesh())
}

pub(super) static LID: Sort = Sort {
    id: "lid",
    label: "Lid",
    family: FAMILY,
    hole: false,
    fields: &[
        LENGTH,
        WIDTH,
        RADIUS,
        WALL,
        CLOSING,
        mm("thickness", "Thickness", 0.6, 50.0, 2.0),
        mm("rim", "Rim height", 1.0, 100.0, 5.0),
        mm("gap", "Gap", 0.0, 1.0, 0.15),
        mm("cord", "Gasket cord", 0.5, 20.0, 1.5),
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("rim"),
    build: lid,
};

/// The lid lies on its top, with the rim upwards, the way it is best printed.
fn lid(v: &Values) -> Result<Mesh, String> {
    let (wall, thick, gap) = (v.get("wall"), v.get("thickness"), v.get("gap"));
    let high = thick + v.get("rim");
    let mut made = upright(&opening(v, wall), 0.0, thick)?;
    let mut rim = upright(&opening(v, -gap), thick - 0.1, high)?;
    match Closing::of(v) {
        Closing::Plain => {}
        Closing::Snap => {
            if v.get("rim") < BEAD_DEPTH + BEAD {
                return Err("A snap lid needs a rim of at least 3.1 mm.".into());
            }
            rim = rim.union(&bead(v, BEAD - gap, thick + BEAD_DEPTH)?);
        }
        Closing::Latch => {
            let (side, half) = (v.get("width") / 2.0 + wall, arm_width(v) / 2.0);
            // The arm stands clear of the catch, and its hook goes under the ledge.
            let inner = side + CATCH + gap;
            let under = thick + LEDGE + gap;
            let arm = [
                (side - 0.4, 0.0),
                (inner + ARM, 0.0),
                (inner + ARM, under + ARM + 1.0),
                (inner - 0.2, under + ARM + 1.0),
                (side + gap, under + ARM),
                (side + gap, under),
                (inner, under),
                (inner, thick),
                (side - 0.4, thick),
            ];
            let arm = along_x(&corners(&arm), -half, half)?;
            made = made.union(&arm).union(&arm.rotated(0.0, 0.0, 180.0));
        }
        Closing::Gasket => {
            let cord = v.get("cord");
            // A cord sticks out by a quarter, to be pressed.
            let (deep, half) = (0.75 * cord, cord * 0.55);
            if wall < 2.0 * half + 0.6 || thick < deep + 0.4 {
                return Err("The wall or the lid is too thin for this cord.".into());
            }
            let ring = upright(&opening(v, wall / 2.0 + half), thick - deep, thick + 1.0)?;
            let core = upright(&opening(v, wall / 2.0 - half), 0.0, thick + 2.0)?;
            made = made.difference(&ring.difference(&core));
        }
    }
    let inside = upright(&opening(v, -gap - RIM), thick, high + 1.0)?;
    Ok(made.union(&rim.difference(&inside)).to_mesh())
}

#[cfg(test)]
mod tests {
    use super::super::tests::solid;
    use super::*;

    #[test]
    fn test_every_lid_fits_its_box_and_two_of_them_hold_on() {
        const TOP: f64 = 31.6;
        for closing in 0..CLOSINGS.len() {
            let closing = ("closing", closing as f64);
            let open = solid(&BOX, &[closing]);
            // Turned over and put on.
            let lid = solid(&LID, &[closing]).rotated(180.0, 0.0, 0.0);
            let on = |up: f64| lid.moved(0.0, 0.0, TOP + 2.0 + up);
            assert!(open.intersection(&on(0.001)).volume() < 0.01, "{closing:?}");
            let holds = open.intersection(&on(1.0)).volume() > 0.5;
            let expected = [false, true, true, false][closing.1 as usize];
            assert_eq!(holds, expected, "{closing:?}");
            // The rim keeps its gap and no more: moved by it, it still goes in.
            let aside = |by: f64| on(8.0).moved(by, 0.0, 0.0);
            if closing.1 == 0.0 {
                let on = |by: f64| aside(by).moved(0.0, 0.0, -7.9);
                assert!(open.intersection(&on(0.14)).volume() < 0.01);
                assert!(open.intersection(&on(0.2)).volume() > 0.1);
            }
        }
        let mut thin = Values::new(&LID);
        thin.set("closing", 3.0);
        thin.set("wall", 1.2);
        assert!((LID.build)(&thin).is_err());
    }
}

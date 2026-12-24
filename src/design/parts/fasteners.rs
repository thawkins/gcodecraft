//! Threaded rods and holes, screws and nuts.

use super::super::kernel::Kernel;
use super::shaping::{cylinder, hexagon, turned, ROUND};
use super::thread::{Form, Thread, FORMS};
use super::{mm, Field, Preset, Sort, Values, What};
use crate::model::Mesh;

const FAMILY: &str = "Screws and threads";
/// How deep a screw head reaches into its shank, so that they are one.
const INTO: f64 = 0.01;

const FORM: Field = Field {
    key: "form",
    label: "Thread",
    what: What::Choice(FORMS),
    new: 0.0,
};
const DIAMETER: Field = mm("diameter", "Diameter", 1.0, 500.0, 8.0);
const PITCH: Field = mm("pitch", "Pitch", 0.2, 50.0, 1.25);
const LENGTH: Field = mm("length", "Length", 0.5, 1000.0, 20.0);

/// The gap all around: a printed screw needs one to turn in its nut.
const fn gap(new: f64) -> Field {
    mm("gap", "Gap", 0.0, 2.0, new)
}

fn thread(values: &Values, length: f64, grown: f64) -> Thread {
    Thread {
        form: Form::of(values.get("form")),
        diameter: values.get("diameter"),
        pitch: values.get("pitch"),
        length,
        grown,
    }
}

const THREADS: &[Preset] = &[
    size("M2", &[0.0, 2.0, 0.4]),
    size("M2.5", &[0.0, 2.5, 0.45]),
    size("M3", &[0.0, 3.0, 0.5]),
    size("M4", &[0.0, 4.0, 0.7]),
    size("M5", &[0.0, 5.0, 0.8]),
    size("M6", &[0.0, 6.0, 1.0]),
    size("M8", &[0.0, 8.0, 1.25]),
    size("M10", &[0.0, 10.0, 1.5]),
    size("M12", &[0.0, 12.0, 1.75]),
    size("M14", &[0.0, 14.0, 2.0]),
    size("M16", &[0.0, 16.0, 2.0]),
    size("M18", &[0.0, 18.0, 2.5]),
    size("M20", &[0.0, 20.0, 2.5]),
    size("M24", &[0.0, 24.0, 3.0]),
    size("M30", &[0.0, 30.0, 3.5]),
    size("M36", &[0.0, 36.0, 4.0]),
    size("M8 x 1 fine", &[0.0, 8.0, 1.0]),
    size("M10 x 1 fine", &[0.0, 10.0, 1.0]),
    size("M10 x 1.25 fine", &[0.0, 10.0, 1.25]),
    size("M12 x 1.25 fine", &[0.0, 12.0, 1.25]),
    size("M12 x 1.5 fine", &[0.0, 12.0, 1.5]),
    size("M14 x 1.5 fine", &[0.0, 14.0, 1.5]),
    size("M16 x 1.5 fine", &[0.0, 16.0, 1.5]),
    size("M20 x 1.5 fine", &[0.0, 20.0, 1.5]),
    size("M24 x 2 fine", &[0.0, 24.0, 2.0]),
    size("#4-40 UNC", &[0.0, 2.8448, 25.4 / 40.0]),
    size("#6-32 UNC", &[0.0, 3.5052, 25.4 / 32.0]),
    size("#8-32 UNC", &[0.0, 4.1656, 25.4 / 32.0]),
    size("#10-24 UNC", &[0.0, 4.826, 25.4 / 24.0]),
    size("1/4-20 UNC", &[0.0, 6.35, 25.4 / 20.0]),
    size("5/16-18 UNC", &[0.0, 7.9375, 25.4 / 18.0]),
    size("3/8-16 UNC", &[0.0, 9.525, 25.4 / 16.0]),
    size("7/16-14 UNC", &[0.0, 11.1125, 25.4 / 14.0]),
    size("1/2-13 UNC", &[0.0, 12.7, 25.4 / 13.0]),
    size("5/8-11 UNC", &[0.0, 15.875, 25.4 / 11.0]),
    size("3/4-10 UNC", &[0.0, 19.05, 25.4 / 10.0]),
    size("1-8 UNC", &[0.0, 25.4, 25.4 / 8.0]),
    size("#4-48 UNF", &[0.0, 2.8448, 25.4 / 48.0]),
    size("#6-40 UNF", &[0.0, 3.5052, 25.4 / 40.0]),
    size("#8-36 UNF", &[0.0, 4.1656, 25.4 / 36.0]),
    size("#10-32 UNF", &[0.0, 4.826, 25.4 / 32.0]),
    size("1/4-28 UNF", &[0.0, 6.35, 25.4 / 28.0]),
    size("5/16-24 UNF", &[0.0, 7.9375, 25.4 / 24.0]),
    size("3/8-24 UNF", &[0.0, 9.525, 25.4 / 24.0]),
    size("7/16-20 UNF", &[0.0, 11.1125, 25.4 / 20.0]),
    size("1/2-20 UNF", &[0.0, 12.7, 25.4 / 20.0]),
    size("5/8-18 UNF", &[0.0, 15.875, 25.4 / 18.0]),
    size("3/4-16 UNF", &[0.0, 19.05, 25.4 / 16.0]),
    size("1-12 UNF", &[0.0, 25.4, 25.4 / 12.0]),
    size("G 1/8", &[1.0, 9.728, 25.4 / 28.0]),
    size("G 1/4", &[1.0, 13.157, 25.4 / 19.0]),
    size("G 3/8", &[1.0, 16.662, 25.4 / 19.0]),
    size("G 1/2", &[1.0, 20.955, 25.4 / 14.0]),
    size("G 3/4", &[1.0, 26.441, 25.4 / 14.0]),
    size("G 1", &[1.0, 33.249, 25.4 / 11.0]),
    size("G 1 1/4", &[1.0, 41.91, 25.4 / 11.0]),
    size("G 1 1/2", &[1.0, 47.803, 25.4 / 11.0]),
    size("G 2", &[1.0, 59.614, 25.4 / 11.0]),
    size("NPT 1/8", &[2.0, 10.287, 25.4 / 27.0]),
    size("NPT 1/4", &[2.0, 13.716, 25.4 / 18.0]),
    size("NPT 3/8", &[2.0, 17.145, 25.4 / 18.0]),
    size("NPT 1/2", &[2.0, 21.336, 25.4 / 14.0]),
    size("NPT 3/4", &[2.0, 26.67, 25.4 / 14.0]),
    size("NPT 1", &[2.0, 33.401, 25.4 / 11.5]),
    size("NPT 1 1/4", &[2.0, 42.164, 25.4 / 11.5]),
    size("NPT 1 1/2", &[2.0, 48.26, 25.4 / 11.5]),
    size("NPT 2", &[2.0, 60.325, 25.4 / 11.5]),
];

const fn size(name: &'static str, values: &'static [f64]) -> Preset {
    Preset { name, values }
}

pub(super) static STUD: Sort = Sort {
    id: "stud",
    label: "Threaded rod",
    family: FAMILY,
    hole: false,
    fields: &[FORM, DIAMETER, PITCH, LENGTH, gap(0.0)],
    preset_keys: &["form", "diameter", "pitch"],
    presets: THREADS,
    tall: Some("length"),
    build: |v| {
        let thread = thread(v, v.get("length"), -v.get("gap"));
        Ok(thread.stud(false)?.to_mesh())
    },
};

pub(super) static TAPPED_HOLE: Sort = Sort {
    id: "tapped-hole",
    label: "Threaded hole",
    family: FAMILY,
    hole: true,
    fields: &[FORM, DIAMETER, PITCH, LENGTH, gap(0.2)],
    preset_keys: &["form", "diameter", "pitch"],
    presets: THREADS,
    tall: Some("length"),
    build: |v| {
        let thread = thread(v, v.get("length"), v.get("gap"));
        Ok(thread.bore(false)?.to_mesh())
    },
};

const HEAD_WIDTH: Field = mm("head_width", "Head width", 1.5, 800.0, 13.0);
const HEAD_HEIGHT: Field = mm("head_height", "Head height", 0.5, 500.0, 5.3);
const KEY: Field = mm("key", "Hex key", 0.7, 200.0, 6.0);

/// The shank of a screw that stands on its head, `from` this height on.
fn shank(v: &Values, from: f64) -> Result<super::shaping::Solid, String> {
    let thread = thread(v, v.get("length"), -v.get("gap"));
    Ok(thread.stud(true)?.moved(0.0, 0.0, from - INTO))
}

fn head_is_wider(v: &Values) -> Result<(), String> {
    if v.get("head_width") <= v.get("diameter") {
        return Err("The head has to be wider than the thread.".into());
    }
    Ok(())
}

/// The hole for a hex key, from the plate up.
fn key_hole(v: &Values, deep: f64) -> Result<super::shaping::Solid, String> {
    if v.get("key") / (30.0f64.to_radians().cos()) >= v.get("head_width") - 0.4 {
        return Err("The hex key is too large for the head.".into());
    }
    hexagon(v.get("key"), -1.0, deep)
}

pub(super) static HEX_SCREW: Sort = Sort {
    id: "hex-screw",
    label: "Hex screw",
    family: FAMILY,
    hole: false,
    fields: &[
        DIAMETER,
        PITCH,
        LENGTH,
        HEAD_WIDTH,
        HEAD_HEIGHT,
        gap(0.0),
        FORM,
    ],
    preset_keys: &["form", "diameter", "pitch", "head_width", "head_height"],
    presets: &[
        size("M2", &[0.0, 2.0, 0.4, 4.0, 1.4]),
        size("M2.5", &[0.0, 2.5, 0.45, 5.0, 1.7]),
        size("M3", &[0.0, 3.0, 0.5, 5.5, 2.0]),
        size("M4", &[0.0, 4.0, 0.7, 7.0, 2.8]),
        size("M5", &[0.0, 5.0, 0.8, 8.0, 3.5]),
        size("M6", &[0.0, 6.0, 1.0, 10.0, 4.0]),
        size("M8", &[0.0, 8.0, 1.25, 13.0, 5.3]),
        size("M10", &[0.0, 10.0, 1.5, 16.0, 6.4]),
        size("M12", &[0.0, 12.0, 1.75, 18.0, 7.5]),
        size("M16", &[0.0, 16.0, 2.0, 24.0, 10.0]),
        size("M20", &[0.0, 20.0, 2.5, 30.0, 12.5]),
    ],
    tall: Some("length"),
    build: |v| {
        head_is_wider(v)?;
        let high = v.get("head_height");
        let head = hexagon(v.get("head_width"), 0.0, high)?;
        Ok(head.union(&shank(v, high)?).to_mesh())
    },
};

pub(super) static SOCKET_SCREW: Sort = Sort {
    id: "socket-screw",
    label: "Socket screw",
    family: FAMILY,
    hole: false,
    fields: &[
        DIAMETER,
        PITCH,
        LENGTH,
        HEAD_WIDTH,
        mm("head_height", "Head height", 0.5, 500.0, 8.0),
        KEY,
        gap(0.0),
        FORM,
    ],
    preset_keys: &[
        "form",
        "diameter",
        "pitch",
        "head_width",
        "head_height",
        "key",
    ],
    presets: &[
        size("M2", &[0.0, 2.0, 0.4, 3.8, 2.0, 1.5]),
        size("M2.5", &[0.0, 2.5, 0.45, 4.5, 2.5, 2.0]),
        size("M3", &[0.0, 3.0, 0.5, 5.5, 3.0, 2.5]),
        size("M4", &[0.0, 4.0, 0.7, 7.0, 4.0, 3.0]),
        size("M5", &[0.0, 5.0, 0.8, 8.5, 5.0, 4.0]),
        size("M6", &[0.0, 6.0, 1.0, 10.0, 6.0, 5.0]),
        size("M8", &[0.0, 8.0, 1.25, 13.0, 8.0, 6.0]),
        size("M10", &[0.0, 10.0, 1.5, 16.0, 10.0, 8.0]),
        size("M12", &[0.0, 12.0, 1.75, 18.0, 12.0, 10.0]),
        size("M16", &[0.0, 16.0, 2.0, 24.0, 16.0, 14.0]),
        size("M20", &[0.0, 20.0, 2.5, 30.0, 20.0, 17.0]),
    ],
    tall: Some("length"),
    build: |v| {
        head_is_wider(v)?;
        let high = v.get("head_height");
        let head = cylinder(v.get("head_width") / 2.0, 0.0, high)?;
        let screw = head.union(&shank(v, high)?);
        Ok(screw.difference(&key_hole(v, high / 2.0)?).to_mesh())
    },
};

pub(super) static COUNTERSUNK_SCREW: Sort = Sort {
    id: "countersunk-screw",
    label: "Countersunk screw",
    family: FAMILY,
    hole: false,
    fields: &[
        DIAMETER,
        PITCH,
        LENGTH,
        mm("head_width", "Head width", 1.5, 800.0, 17.92),
        mm("key", "Hex key", 0.7, 200.0, 5.0),
        gap(0.0),
        FORM,
    ],
    preset_keys: &["form", "diameter", "pitch", "head_width", "key"],
    presets: &[
        size("M3", &[0.0, 3.0, 0.5, 6.72, 2.0]),
        size("M4", &[0.0, 4.0, 0.7, 8.96, 2.5]),
        size("M5", &[0.0, 5.0, 0.8, 11.2, 3.0]),
        size("M6", &[0.0, 6.0, 1.0, 13.44, 4.0]),
        size("M8", &[0.0, 8.0, 1.25, 17.92, 5.0]),
        size("M10", &[0.0, 10.0, 1.5, 22.4, 6.0]),
        size("M12", &[0.0, 12.0, 1.75, 26.88, 8.0]),
        size("M16", &[0.0, 16.0, 2.0, 33.6, 10.0]),
        size("M20", &[0.0, 20.0, 2.5, 40.32, 12.0]),
    ],
    tall: Some("length"),
    build: |v| {
        head_is_wider(v)?;
        // A cone of 90 degrees down to the thread.
        let (wide, thin) = (v.get("head_width") / 2.0, v.get("diameter") / 2.0);
        let high = wide - thin;
        let head = turned(&[(wide, 0.0), (thin, high)], ROUND)?;
        let screw = head.union(&shank(v, high)?);
        let deep = (high * 0.6).max(v.get("key") * 0.4);
        Ok(screw.difference(&key_hole(v, deep)?).to_mesh())
    },
};

pub(super) static NUT: Sort = Sort {
    id: "nut",
    label: "Nut",
    family: FAMILY,
    hole: false,
    fields: &[
        DIAMETER,
        PITCH,
        mm("width", "Width", 2.0, 800.0, 13.0),
        mm("height", "Height", 0.5, 500.0, 6.8),
        gap(0.2),
        FORM,
    ],
    preset_keys: &["form", "diameter", "pitch", "width", "height"],
    presets: &[
        size("M2", &[0.0, 2.0, 0.4, 4.0, 1.6]),
        size("M2.5", &[0.0, 2.5, 0.45, 5.0, 2.0]),
        size("M3", &[0.0, 3.0, 0.5, 5.5, 2.4]),
        size("M4", &[0.0, 4.0, 0.7, 7.0, 3.2]),
        size("M5", &[0.0, 5.0, 0.8, 8.0, 4.7]),
        size("M6", &[0.0, 6.0, 1.0, 10.0, 5.2]),
        size("M8", &[0.0, 8.0, 1.25, 13.0, 6.8]),
        size("M10", &[0.0, 10.0, 1.5, 16.0, 8.4]),
        size("M12", &[0.0, 12.0, 1.75, 18.0, 10.8]),
        size("M16", &[0.0, 16.0, 2.0, 24.0, 14.8]),
        size("M20", &[0.0, 20.0, 2.5, 30.0, 18.0]),
    ],
    tall: Some("height"),
    build: nut,
};

fn nut(v: &Values) -> Result<Mesh, String> {
    let high = v.get("height");
    let thread = thread(v, high, v.get("gap"));
    if thread.crest()? > v.get("width") / 2.0 - 0.4 {
        return Err("The nut has to be wider than its thread.".into());
    }
    let nut = hexagon(v.get("width"), 0.0, high)?;
    Ok(nut.difference(&thread.bore(true)?).to_mesh())
}

#[cfg(test)]
mod tests {
    use super::super::tests::{solid, volume};
    use super::*;

    #[test]
    fn test_a_screw_turns_in_its_nut_with_the_gap_between() {
        for (diameter, pitch) in [(8.0, 1.25), (3.0, 0.5)] {
            let size = [("diameter", diameter), ("pitch", pitch)];
            let nut = solid(&NUT, &size);
            let rod = |grown: f64| {
                let thread = Thread {
                    form: Form::Sixty,
                    diameter,
                    pitch,
                    length: 20.0,
                    grown,
                };
                thread.rod(-2.0, 12.0, false).expect("a rod")
            };
            // The nut's gap is 0.2: a rod grown by a little less still fits, one grown by
            // more does not.
            assert!(nut.intersection(&rod(0.0)).volume() < 1e-6);
            assert!(nut.intersection(&rod(0.19)).volume() < 1e-3);
            assert!(nut.intersection(&rod(0.23)).volume() > 0.1);
        }
    }

    #[test]
    fn test_screws_have_a_head_and_a_hole_for_the_key() {
        let rod = volume(&STUD, &[("length", 30.0)]);
        let hex = volume(&HEX_SCREW, &[("length", 30.0)]);
        // A six-sided bar holds 0.866 of its width squared.
        let head = 0.75f64.sqrt() * 13.0 * 13.0 * 5.3;
        assert!((hex - head - rod).abs() < 40.0, "{hex} {head} {rod}");
        let plain = volume(&SOCKET_SCREW, &[("key", 0.7)]);
        let keyed = volume(&SOCKET_SCREW, &[]);
        let hole = 0.75f64.sqrt() * (36.0 - 0.49) * 4.0;
        assert!((plain - keyed - hole).abs() < 0.1);
        let wrong = Values::new(&HEX_SCREW);
        let mut wrong = wrong;
        wrong.set("head_width", 7.0);
        assert!((HEX_SCREW.build)(&wrong).is_err());
    }
}

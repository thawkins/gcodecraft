//! Holes for things that are put into a print: heat-set inserts and magnets.

use super::super::kernel::Kernel;
use super::shaping::{cylinder, turned, ROUND};
use super::{mm, Preset, Sort, Values};
use crate::model::Mesh;

const FAMILY: &str = "Holes for bought parts";
const KEYS: &[&str] = &["diameter", "depth"];

const fn size(name: &'static str, values: &'static [f64]) -> Preset {
    Preset { name, values }
}

pub(super) static INSERT_HOLE: Sort = Sort {
    id: "insert-hole",
    label: "Heat-set insert hole",
    family: FAMILY,
    hole: true,
    fields: &[
        mm("diameter", "Diameter", 0.5, 100.0, 4.0),
        mm("depth", "Insert length", 0.5, 200.0, 5.7),
        mm("below", "Room below", 0.0, 200.0, 1.0),
        mm("bevel", "Bevel", 0.0, 10.0, 0.4),
        mm("gap", "Gap", 0.0, 2.0, 0.0),
    ],
    preset_keys: KEYS,
    presets: &[
        size("M2 x 4", &[3.2, 4.0]),
        size("M3 x 3", &[4.0, 3.0]),
        size("M2.5 or M3 x 5.7", &[4.0, 5.7]),
        size("M4 x 8.1", &[5.6, 8.1]),
        size("M5 x 9.5", &[6.4, 9.5]),
        size("M6 x 12.7", &[8.0, 12.7]),
        size("M8 x 12.7", &[9.7, 12.7]),
    ],
    tall: Some("below"),
    build: |v| {
        let radius = v.get("diameter") / 2.0 + v.get("gap");
        let high = v.get("depth") + v.get("below");
        let bevel = v.get("bevel").min(high / 2.0);
        let side = [
            (radius, 0.0),
            (radius, high - bevel),
            (radius + bevel, high),
        ];
        let count = if bevel > 0.0 { 3 } else { 2 };
        Ok(turned(&side[..count], ROUND)?.to_mesh())
    },
};

pub(super) static MAGNET_HOLE: Sort = Sort {
    id: "magnet-hole",
    label: "Magnet hole",
    family: FAMILY,
    hole: true,
    fields: &[
        mm("diameter", "Diameter", 0.5, 200.0, 6.0),
        mm("depth", "Thickness", 0.2, 100.0, 2.0),
        mm("gap", "Gap", 0.0, 2.0, 0.1),
        mm("push_diameter", "Push-out hole", 0.0, 100.0, 0.0),
        mm("push_depth", "Its depth", 0.1, 500.0, 5.0),
    ],
    preset_keys: KEYS,
    presets: &[
        size("5 x 2", &[5.0, 2.0]),
        size("6 x 2", &[6.0, 2.0]),
        size("6 x 3", &[6.0, 3.0]),
        size("8 x 3", &[8.0, 3.0]),
        size("10 x 2", &[10.0, 2.0]),
        size("10 x 3", &[10.0, 3.0]),
        size("12 x 3", &[12.0, 3.0]),
        size("15 x 3", &[15.0, 3.0]),
        size("20 x 3", &[20.0, 3.0]),
    ],
    tall: None,
    build: magnet_hole,
};

/// The magnet lies flush with the mouth; the hole below it, if any, is to push it out by.
fn magnet_hole(v: &Values) -> Result<Mesh, String> {
    let (radius, gap) = (v.get("diameter") / 2.0 + v.get("gap"), v.get("gap"));
    let push = v.get("push_diameter") / 2.0;
    let low = if push > 0.0 { v.get("push_depth") } else { 0.0 };
    let mut hole = cylinder(radius, low, low + v.get("depth") + gap)?;
    if push > 0.0 {
        if push >= radius {
            return Err("The push-out hole has to be narrower than the magnet.".into());
        }
        hole = hole.union(&cylinder(push, 0.0, low + gap / 2.0 + 0.05)?);
    }
    Ok(hole.to_mesh())
}

#[cfg(test)]
mod tests {
    use super::super::super::Design;
    use super::super::tests::volume;
    use super::*;
    use crate::design::workplane::{BasePlane, Workplane};
    use std::f64::consts::PI;

    #[test]
    fn test_holes_have_the_size_of_their_preset_and_the_gap() {
        for sort in [&INSERT_HOLE, &MAGNET_HOLE] {
            for preset in sort.presets {
                let mut values = Values::new(sort);
                values.take(preset);
                values.set("gap", 0.15);
                values.set("bevel", 0.0);
                values.set("below", 0.0);
                let size = (sort.build)(&values).expect("a hole").bounds().size();
                let [across, deep] = [preset.values[0], preset.values[1]];
                assert!((f64::from(size.x) - across - 0.3).abs() < 1e-4);
                let room = if sort.id == "magnet-hole" { 0.15 } else { 0.0 };
                assert!((f64::from(size.z) - deep - room).abs() < 1e-4);
            }
        }
        let with = volume(&MAGNET_HOLE, &[("push_diameter", 2.0)]);
        let more = with - volume(&MAGNET_HOLE, &[]);
        assert!((more / (5.0 * PI) - 1.0).abs() < 0.01, "{more}");
    }

    #[test]
    fn test_a_hole_sinks_into_the_workplane() {
        let mut design = Design {
            workplane: Some(Workplane {
                offset: 20.0,
                ..BasePlane::Plate.into()
            }),
            ..Design::default()
        };
        let id = design.add_part(&MAGNET_HOLE).expect("a hole");
        let bounds = design.body(id).expect("a body").bounds();
        assert!((bounds.max.z - 20.01).abs() < 1e-3, "{bounds:?}");
    }
}

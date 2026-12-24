//! Parts that move and are printed in one go: a hinge and a chain for cables. They turn on
//! cones, which need no support.

use super::super::kernel::Kernel;
use super::shaping::{block, cylinder, turned, Solid, ROUND};
use super::{count, mm, Sort, Values};
use std::f64::consts::SQRT_2;

const FAMILY: &str = "Boxes, hinges, chains";
/// The radius that stands in for the tip of a cone.
const TIP: f64 = 0.02;

/// A cone that lies along X with its foot at the origin, pointing to more X. Moved out of
/// its surface by `gap`, it is the hole for another one.
fn pin(radius: f64, gap: f64) -> Result<Solid, String> {
    let more = gap * SQRT_2;
    let side = [(radius + more, 0.0), (TIP, radius + more - TIP)];
    Ok(turned(&side, ROUND)?.rotated(0.0, 90.0, 0.0))
}

pub(super) static HINGE: Sort = Sort {
    id: "hinge",
    label: "Hinge",
    family: FAMILY,
    hole: false,
    fields: &[
        mm("length", "Length", 8.0, 1000.0, 40.0),
        mm("leaf", "Leaf width", 3.0, 500.0, 20.0),
        mm("thickness", "Thickness", 0.8, 50.0, 3.0),
        mm("knuckle", "Knuckle", 4.0, 100.0, 8.0),
        count("knuckles", "Knuckles", 3, 51, 5.0),
        mm("gap", "Gap", 0.1, 2.0, 0.35),
        count("screws", "Screws a leaf", 0, 20, 2.0),
        mm("screw", "Screw hole", 1.0, 30.0, 3.4),
    ],
    preset_keys: &[],
    presets: &[],
    tall: None,
    build: |v| {
        let [a, b] = leaves(v)?;
        Ok(a.union(&b).to_mesh())
    },
};

/// The two halves of a hinge, laid open. It turns about X, half a knuckle above the plate.
fn leaves(v: &Values) -> Result<[Solid; 2], String> {
    let (long, gap, thick) = (v.get("length"), v.get("gap"), v.get("thickness"));
    let (radius, knuckles) = (v.get("knuckle") / 2.0, v.get("knuckles") as u32);
    let wide = (long - gap * f64::from(knuckles - 1)) / f64::from(knuckles);
    let cone = (radius * 0.6).min(wide * 0.4);
    if wide < 2.0 {
        return Err("The knuckles are too narrow: take fewer, or a longer hinge.".into());
    }
    if thick > radius {
        return Err("The leaves can be at most half as thick as the knuckle.".into());
    }
    let clear = radius + gap;
    let far = clear + v.get("leaf");
    let leaf = |first: u32| -> Result<Solid, String> {
        let mut leaf = block([0.0, clear, 0.0], [long, far, thick])?;
        for i in (first..knuckles).step_by(2) {
            let from = f64::from(i) * (wide + gap);
            let round = cylinder(radius, 0.0, wide)?.rotated(0.0, 90.0, 0.0);
            // A flat strip along the plate, for a first layer that holds.
            let mut own = round.moved(from, 0.0, radius);
            let web = block([from, 0.0, 0.0], [from + wide, clear + 0.5, thick])?;
            own = own.union(&web);
            if i > 0 {
                own = own.difference(&pin(cone, gap)?.moved(from - gap, 0.0, radius));
            }
            if i + 1 < knuckles {
                let pin = pin(cone, 0.0)?.moved(from + wide - 0.01, 0.0, radius);
                own = own.union(&pin);
            }
            leaf = leaf.union(&own);
        }
        let screws = v.get("screws") as u32;
        for i in 0..screws {
            let x = long * (f64::from(i) + 0.5) / f64::from(screws);
            let hole = cylinder(v.get("screw") / 2.0, -1.0, thick + 1.0)?;
            leaf = leaf.difference(&hole.moved(x, (clear + far) / 2.0, 0.0));
        }
        Ok(leaf.moved(-long / 2.0, 0.0, 0.0))
    };
    // The other leaf is mirrored: its knuckles go to the other side.
    let other = leaf(1)?;
    let other = flipped(&other)?;
    Ok([leaf(0)?, other])
}

/// The mirror image, front to back.
fn flipped(solid: &Solid) -> Result<Solid, String> {
    let mut mesh = solid.to_mesh();
    for t in &mut mesh.triangles {
        t.iter_mut().for_each(|p| p.y = -p.y);
        t.swap(1, 2);
    }
    Solid::from_mesh(&mesh)
}

pub(super) static CHAIN: Sort = Sort {
    id: "cable-chain",
    label: "Cable chain",
    family: FAMILY,
    hole: false,
    fields: &[
        count("links", "Links", 1, 100, 4.0),
        mm("width", "Inner width", 4.0, 300.0, 15.0),
        mm("height", "Inner height", 3.0, 200.0, 10.0),
        mm("wall", "Wall", 1.2, 20.0, 2.0),
        mm("gap", "Gap", 0.1, 2.0, 0.35),
    ],
    preset_keys: &[],
    presets: &[],
    tall: None,
    build: |v| {
        let link = link(v)?;
        let mut chain = link.moved(0.0, 0.0, 0.0);
        for i in 1..v.get("links") as u32 {
            chain = chain.union(&link.moved(f64::from(i) * step(v), 0.0, 0.0));
        }
        Ok(chain.to_mesh())
    },
};

/// How far one link is from the next.
fn step(v: &Values) -> f64 {
    let high = v.get("height") + 2.0 * v.get("wall");
    high + 2.0 * v.get("gap") + (0.8 * high).max(6.0)
}

/// One link: its wide end turns about Y at X = 0, around the narrow end of the link before
/// it. Both ends are round, so that links can bend all the way.
fn link(v: &Values) -> Result<Solid, String> {
    let (wall, gap, half) = (v.get("wall"), v.get("gap"), v.get("width") / 2.0);
    let high = v.get("height") + 2.0 * wall;
    let (radius, step) = (high / 2.0, step(v));
    // Between the two ends, floor, ceiling and sides are one.
    let (from, to) = (radius + gap, step - radius - gap);
    let narrow = half + wall;
    let wide = narrow + gap + wall;
    // An upright plate with a round end, thick from `near` to `far` of the middle.
    let cheek = |x: f64, until: f64, near: f64, far: f64| -> Result<Solid, String> {
        let round = cylinder(radius, near, far)?.rotated(-90.0, 0.0, 0.0);
        let (low, end) = (x.min(until), x.max(until));
        let bar = block([low, near, 0.0], [end, far, high])?;
        Ok(round.moved(x, 0.0, radius).union(&bar))
    };
    let cone = (wall * 0.75).min(radius * 0.6);
    let across = |pin: Solid| pin.rotated(0.0, 0.0, -90.0);
    let mut side = cheek(0.0, to, narrow + gap, wide)?;
    let pin_at = |y: f64| move |pin: Solid| pin.moved(0.0, y, radius);
    side = side.union(&pin_at(narrow + gap + 0.01)(across(pin(cone, 0.0)?)));
    let mut inner = cheek(step, from, half, narrow)?;
    let hole = pin_at(narrow + gap)(across(pin(cone, gap)?));
    inner = inner.difference(&hole.moved(step, 0.0, 0.0));
    let joint = block([from, half, 0.0], [to, wide, high])?;
    let side = side.union(&inner).union(&joint);
    let plate = |low: f64| block([from, -half - 0.5, low], [to, half + 0.5, low + wall]);
    let link = side.union(&flipped(&side)?);
    Ok(link.union(&plate(0.0)?).union(&plate(high - wall)?))
}

#[cfg(test)]
mod tests {
    use super::super::tests::solid;
    use super::*;

    #[test]
    fn test_a_hinge_turns_all_the_way_without_touching() {
        for changes in [&[][..], &[("knuckles", 2.0 + 1.0), ("gap", 0.2)]] {
            let mut values = Values::new(&HINGE);
            changes.iter().for_each(|(key, v)| values.set(key, *v));
            let [a, b] = leaves(&values).expect("two leaves");
            let axis = 4.0;
            for angle in [0.0, 20.0, 90.0, 135.0, 179.0] {
                let b = b.moved(0.0, 0.0, -axis).rotated(-angle, 0.0, 0.0);
                let b = b.moved(0.0, 0.0, axis);
                assert!(a.intersection(&b).volume() < 1e-3, "{angle}");
            }
            // The cones hold it: it can't be pulled apart.
            let apart = b.moved(0.0, -1.5, 0.0);
            assert!(a.intersection(&apart).volume() > 0.1);
        }
        let mut wrong = Values::new(&HINGE);
        wrong.set("knuckles", 40.0);
        assert!((HINGE.build)(&wrong).is_err());
    }

    #[test]
    fn test_a_chain_has_its_links_and_they_bend() {
        let one = solid(&CHAIN, &[("links", 1.0)]).volume();
        let five = solid(&CHAIN, &[("links", 5.0)]);
        assert!((five.volume() / one - 5.0).abs() < 1e-3);
        let values = Values::new(&CHAIN);
        let link = link(&values).expect("a link");
        let radius = 7.0;
        for angle in [0.0, 30.0, 60.0] {
            let next = link.moved(0.0, 0.0, -radius).rotated(0.0, angle, 0.0);
            let next = next.moved(step(&values), 0.0, radius);
            assert!(link.intersection(&next).volume() < 1e-3, "{angle}");
        }
        let pulled = link.moved(step(&values) + 1.5, 0.0, 0.0);
        assert!(link.intersection(&pulled).volume() > 0.1);
    }
}

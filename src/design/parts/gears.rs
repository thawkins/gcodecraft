//! Gears. The shape of a tooth is found the way a gear is cut: a rack (or a worm) rolls
//! past, and what it never touches is left. So teeth fit whatever their number is.

use super::super::kernel::Kernel;
use super::super::sketch::Vec2;
use super::shaping::{cylinder, stacked, turned, upright, Solid, ROUND};
use super::thread::led;
use super::{count, mm, Field, Sort, Values, What};
use crate::model::Mesh;
use std::f64::consts::{PI, TAU};

const FAMILY: &str = "Gears and pulleys";
/// How far teeth reach beyond the pitch line and below it, for a module of 1.
const ABOVE: f64 = 1.0;
const BELOW: f64 = 1.25;

const MODULE: Field = mm("module", "Module", 0.2, 50.0, 2.0);
const PRESSURE: Field = Field {
    key: "pressure",
    label: "Pressure angle",
    what: What::Angle(14.5, 30.0),
    new: 20.0,
};
const BORE: Field = mm("bore", "Bore", 0.0, 500.0, 5.0);
/// How much thinner the teeth are, so that printed ones run.
const PLAY: Field = mm("play", "Play", 0.0, 2.0, 0.1);

/// The rack that cuts a gear, around a tooth of the gear.
struct Rack {
    module: f64,
    tan: f64,
    play: f64,
}

impl Rack {
    fn of(v: &Values) -> Self {
        Self {
            module: v.get("module"),
            tan: v.get("pressure").to_radians().tan(),
            play: v.get("play"),
        }
    }

    fn pitch(&self) -> f64 {
        PI * self.module
    }

    /// Half the width it leaves for a tooth, this far beyond the pitch line.
    fn half_gap(&self, beyond: f64) -> f64 {
        self.pitch() / 4.0 - beyond * self.tan - self.play / 2.0
    }
}

/// The half tooth of a gear with this pitch radius: at `radius`, the angle its side is at.
/// `cutter` says, for a place this far along the rack and from the gear's middle, how far
/// the rack's material is from there; less than 0 inside it.
fn side(radius: f64, pitch: f64, most: f64, lowest: f64, cutter: impl Fn(f64, f64) -> f64) -> f64 {
    const ROLLS: u32 = 120;
    // Nearer the middle, nothing is cut.
    let reach = (lowest / radius).min(1.0).acos();
    let is_cut = |angle: f64| {
        (0..=ROLLS).any(|i| {
            let seen = reach * (2.0 * f64::from(i) / f64::from(ROLLS) - 1.0);
            let place = Vec2::polar(radius, seen);
            // It got there by rolling: turned by this much, the rack moved along.
            cutter(place.y - pitch * (seen - angle), place.x) < 0.0
        })
    };
    let (mut free, mut cut) = (0.0, most);
    for _ in 0..24 {
        let middle = (free + cut) / 2.0;
        if is_cut(middle) {
            cut = middle;
        } else {
            free = middle;
        }
    }
    free
}

/// The outline of a gear from the two sides of a tooth, given at these radii upwards.
fn outline(teeth: u32, sides: &[(f64, f64, f64)]) -> Vec<Vec2> {
    let tooth = |i: u32| {
        let turn = TAU * f64::from(i) / f64::from(teeth);
        let up = sides
            .iter()
            .map(move |(r, right, _)| Vec2::polar(*r, turn - right));
        let down = sides.iter().rev();
        up.chain(down.map(move |(r, _, left)| Vec2::polar(*r, turn + left)))
    };
    (0..teeth).flat_map(tooth).collect()
}

fn with_bore(gear: Solid, v: &Values, room: f64, high: f64) -> Result<Mesh, String> {
    let bore = v.get("bore") / 2.0;
    if bore > room - 0.8 {
        return Err("The bore is too wide.".into());
    }
    if bore == 0.0 {
        return Ok(gear.to_mesh());
    }
    Ok(gear
        .difference(&cylinder(bore, -1.0, high + 1.0)?)
        .to_mesh())
}

pub(super) static SPUR: Sort = Sort {
    id: "spur-gear",
    label: "Gear",
    family: FAMILY,
    hole: false,
    fields: &[
        count("teeth", "Teeth", 6, 400, 20.0),
        MODULE,
        PRESSURE,
        mm("width", "Width", 0.4, 500.0, 8.0),
        BORE,
        PLAY,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("width"),
    build: |v| {
        const STEPS: u32 = 14;
        let (rack, teeth) = (Rack::of(v), v.get("teeth"));
        let module = rack.module;
        let pitch = module * teeth / 2.0;
        let (low, high) = (pitch - BELOW * module, pitch + ABOVE * module);
        let cutter = |along: f64, out: f64| {
            // The rack's own teeth end at the bottom of the gaps.
            let gap = rack.half_gap(out - pitch);
            if out < low || along > rack.pitch() - gap {
                1.0
            } else {
                gap - along
            }
        };
        let sides: Vec<(f64, f64, f64)> = (0..=STEPS)
            .map(|i| {
                let radius = low + (high - low) * f64::from(i) / f64::from(STEPS);
                let side = side(radius, pitch, PI / teeth, low, cutter);
                (radius, side, side)
            })
            .collect();
        if sides
            .last()
            .is_none_or(|(r, side, _)| r * side < 0.05 * module)
        {
            return Err("These teeth would come to a point: take more of them.".into());
        }
        let width = v.get("width");
        let gear = upright(&outline(teeth as u32, &sides), 0.0, width)?;
        with_bore(gear, v, low, width)
    },
};

const WORM_DIAMETER: Field = mm("diameter", "Worm diameter", 2.0, 500.0, 20.0);

pub(super) static WORM: Sort = Sort {
    id: "worm",
    label: "Worm",
    family: FAMILY,
    hole: false,
    fields: &[
        MODULE,
        PRESSURE,
        WORM_DIAMETER,
        mm("length", "Length", 2.0, 1000.0, 40.0),
        BORE,
        PLAY,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("length"),
    build: |v| {
        let rack = Rack::of(v);
        let (module, pitch) = (rack.module, v.get("diameter") / 2.0);
        let (crest, root) = (pitch + ABOVE * module, pitch - BELOW * module);
        if root < 0.5 * module {
            return Err("The worm is too thin for this module.".into());
        }
        // Half its own tooth: what the wheel's gap leaves, less the play.
        let half = |radius: f64| rack.half_gap(radius - pitch);
        if half(crest) < 0.05 * module {
            return Err("The worm's teeth would come to a point.".into());
        }
        let rows = [
            (-half(crest), crest),
            (half(crest), crest),
            (half(root), root),
            (rack.pitch() - half(root), root),
        ];
        let long = v.get("length");
        let worm = led(&rows, rack.pitch(), 0.0, long, |_| 0.0)?;
        // Bevelled ends, so that it finds its way into the wheel.
        let wide = crest + 0.01;
        let bevel = (wide - root).min(long * 0.4);
        let ends = [
            (root, 0.0),
            (wide, bevel),
            (wide, long - bevel),
            (root, long),
        ];
        let worm = worm.intersection(&turned(&ends, ROUND)?);
        with_bore(worm, v, root, long)
    },
};

pub(super) static WHEEL: Sort = Sort {
    id: "worm-wheel",
    label: "Worm wheel",
    family: FAMILY,
    hole: false,
    fields: &[
        count("teeth", "Teeth", 12, 400, 30.0),
        MODULE,
        PRESSURE,
        WORM_DIAMETER,
        mm("width", "Width", 0.4, 500.0, 10.0),
        BORE,
        PLAY,
    ],
    preset_keys: &[],
    presets: &[],
    tall: None,
    build: wheel,
};

/// A wheel that lies around its worm: its teeth lean along with the worm's thread and are
/// hollowed out to its roundness. Worked out in slices, as seen by a worm along Y.
fn wheel(v: &Values) -> Result<Mesh, String> {
    const SLICES: u32 = 12;
    const STEPS: u32 = 9;
    let (rack, teeth, width) = (Rack::of(v), v.get("teeth"), v.get("width"));
    let (module, worm) = (rack.module, v.get("diameter") / 2.0);
    let pitch = module * teeth / 2.0;
    let apart = pitch + worm;
    if worm <= 1.5 * module || width / 2.0 > 0.8 * (worm - ABOVE * module) {
        return Err("The wheel is too wide for this worm.".into());
    }
    let mut rings = Vec::new();
    for slice in 0..=SLICES {
        let z = width * f64::from(slice) / f64::from(SLICES);
        let s = z - width / 2.0;
        // Where the worm's roundness is, seen in this slice.
        let near = |radius: f64| apart - (radius * radius - s * s).sqrt();
        let low = near(worm + BELOW * module);
        let high = near(worm - ABOVE * module).min(pitch + 1.6 * module);
        // The thread is further along away from the middle slice.
        let lead = |out: f64| rack.pitch() * (s / (apart - out)).atan() / TAU;
        let lean = lead(pitch) / pitch;
        let cutter = |side: f64| {
            let (rack, lead) = (&rack, &lead);
            move |along: f64, out: f64| {
                let gap = rack.half_gap(worm - (apart - out).hypot(s));
                let along = along - side * (lead(out) - lead(pitch));
                if out < low || along > rack.pitch() - gap {
                    1.0
                } else {
                    gap - along
                }
            }
        };
        let most = PI / teeth;
        let sides: Vec<(f64, f64, f64)> = (0..=STEPS)
            .map(|i| {
                let radius = low + (high - low) * f64::from(i) / f64::from(STEPS);
                let left = side(radius, pitch, most, low, cutter(1.0));
                let right = side(radius, pitch, most, low, cutter(-1.0));
                (radius, right - lean, left + lean)
            })
            .collect();
        rings.push((outline(teeth as u32, &sides), z));
    }
    with_bore(stacked(&rings)?, v, pitch - BELOW * module, width)
}

#[cfg(test)]
mod tests {
    use super::super::tests::solid;
    use super::*;

    fn overlap(a: &Solid, b: &Solid) -> f64 {
        a.intersection(b).volume()
    }

    #[test]
    fn test_a_gear_has_its_teeth_and_diameters() {
        for (teeth, module) in [(20.0, 2.0), (9.0, 1.0), (60.0, 0.8)] {
            let sizes = [("teeth", teeth), ("module", module), ("bore", 2.0)];
            let gear = solid(&SPUR, &sizes);
            let mesh = gear.to_mesh();
            let radii = mesh.triangles.iter().flatten().map(|p| p.x.hypot(p.y));
            let outer = f64::from(radii.fold(0.0, f32::max));
            assert!((2.0 * outer - module * (teeth + 2.0)).abs() < 1e-3);
            // A ring at the pitch line is cut into as many pieces as there are teeth.
            let pitch = module * teeth / 2.0;
            let top: Vec<f64> = (0..3600)
                .map(|i| {
                    let p = Vec2::polar(pitch, TAU * f64::from(i) / 3600.0);
                    let pin = turned(&[(module * 0.01, 1.0), (module * 0.01, 1.1)], 4);
                    let pin = pin.expect("a pin").moved(p.x, p.y, 0.0);
                    if i % 4 == 0 {
                        overlap(&gear, &pin)
                    } else {
                        -1.0
                    }
                })
                .filter(|v| *v >= 0.0)
                .collect();
            let into = |(a, b): (&f64, &f64)| *a <= 0.0 && *b > 0.0;
            let count = top
                .iter()
                .zip(top.iter().cycle().skip(1))
                .filter(|p| into(*p));
            assert_eq!(count.count(), teeth as usize);
        }
    }

    #[test]
    fn test_gears_run_together_at_the_sum_of_their_pitch_radii() {
        for [small, large] in [[20.0, 33.0], [8.0, 20.0]] {
            let gear = |teeth: f64| solid(&SPUR, &[("teeth", teeth)]);
            let (a, b) = (gear(small), gear(large));
            let apart = small + large;
            for step in 0..5 {
                let turn = 360.0 / small * f64::from(step) / 5.0;
                let a = a.rotated(0.0, 0.0, turn);
                // A gap of the other one faces a tooth of the first.
                let start = 180.0 + 180.0 / large;
                let b = b.rotated(0.0, 0.0, start - turn * small / large);
                let near = b.moved(apart, 0.0, 0.0);
                assert!(
                    overlap(&a, &near) < 0.02,
                    "{small} {step} {}",
                    overlap(&a, &near)
                );
                // They do touch when they are a little closer.
                let closer = b.moved(apart - 0.4, 0.0, 0.0);
                assert!(overlap(&a, &closer) > 0.05);
            }
        }
    }

    #[test]
    fn test_a_worm_runs_in_its_wheel() {
        let worm = solid(&WORM, &[("length", 30.0)]);
        let wheel = solid(&WHEEL, &[]).moved(0.0, 0.0, -5.0);
        let pitch = PI * 2.0;
        // Along Y, beside the wheel.
        let worm = worm.moved(0.0, 0.0, -15.0).rotated(-90.0, 0.0, 0.0);
        let least = |apart: f64, turn: f64| {
            let turned = wheel.rotated(0.0, 0.0, turn);
            let at = |i: i32| pitch * f64::from(i) / 40.0;
            let overlaps = (0..40).map(|i| overlap(&turned, &worm.moved(apart, at(i), 0.0)));
            overlaps.fold(f64::MAX, f64::min)
        };
        // 30 teeth of module 2, and half the worm's 20 mm.
        assert!(least(40.0, 0.0) < 0.2, "{}", least(40.0, 0.0));
        assert!(least(40.0, 5.0) < 0.2, "{}", least(40.0, 5.0));
        assert!(least(39.0, 0.0) > 1.0);
    }
}

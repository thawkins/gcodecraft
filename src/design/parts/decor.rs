//! Springs, vases and cookie cutters.

use super::super::kernel::Kernel;
use super::super::section::Section;
use super::super::sketch::Vec2;
use super::shaping::{cylinder, point, polygon, raised, rounded, solid, stacked};
use super::{count, mm, Field, Sort, Values, What};
use crate::model::Mesh;
use std::f64::consts::{PI, TAU};

const FAMILY: &str = "Text, springs, vases and more";

pub(super) static SPRING: Sort = Sort {
    id: "spring",
    label: "Spring",
    family: FAMILY,
    hole: false,
    fields: &[
        mm("diameter", "Outer diameter", 3.0, 500.0, 20.0),
        mm("wire", "Wire", 0.6, 50.0, 2.0),
        mm("height", "Height", 2.0, 1000.0, 30.0),
        mm("turns", "Turns", 1.0, 100.0, 5.0),
        Field {
            key: "section",
            label: "Wire shape",
            what: What::Choice(&["Round", "Square"]),
            new: 0.0,
        },
        Field {
            key: "ends",
            label: "Ends",
            what: What::Choice(&["Open", "Flat rings"]),
            new: 1.0,
        },
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("height"),
    build: spring,
};

fn spring(v: &Values) -> Result<Mesh, String> {
    const STEPS: f64 = 48.0;
    let (wire, high, turns) = (v.get("wire"), v.get("height"), v.get("turns"));
    let middle = v.get("diameter") / 2.0 - wire / 2.0;
    if middle < wire {
        return Err("The wire is too thick for this diameter.".into());
    }
    let climb = high - wire;
    if climb / turns < wire * 1.1 {
        return Err("The turns touch each other: take fewer, or a longer spring.".into());
    }
    // The wire's cut, outwards and upwards.
    let cut = match v.get("section") as u32 {
        0 => polygon(16, wire / 2.0, 0.0),
        _ => polygon(4, wire / 2.0 * 2f64.sqrt(), TAU / 8.0),
    };
    let steps = (turns * STEPS).ceil() as usize;
    let at = |step: usize, i: usize| {
        let share = step as f64 / steps as f64;
        let (sin, cos) = (TAU * turns * share).sin_cos();
        let p = cut[i % cut.len()];
        let radius = middle + p.x;
        point(radius * cos, radius * sin, wire / 2.0 + climb * share + p.y)
    };
    let mut triangles = Vec::new();
    for i in 0..cut.len() {
        for step in 0..steps {
            let [a, b] = [at(step, i), at(step + 1, i)];
            let [c, d] = [at(step + 1, i + 1), at(step, i + 1)];
            triangles.extend([[a, b, c], [a, c, d]]);
        }
        if i > 0 && i + 1 < cut.len() {
            triangles.push([at(0, 0), at(0, i), at(0, i + 1)]);
            triangles.push([at(steps, 0), at(steps, i + 1), at(steps, i)]);
        }
    }
    let mut made = solid(triangles)?;
    if v.get("ends") > 0.0 {
        let (outer, inner) = (middle + wire / 2.0, middle - wire / 2.0);
        for low in [0.0, high - wire] {
            let ring = cylinder(outer, low, low + wire)?;
            let ring = ring.difference(&cylinder(inner, low - 1.0, low + wire + 1.0)?);
            made = made.union(&ring);
        }
    }
    Ok(made.to_mesh())
}

pub(super) static VASE: Sort = Sort {
    id: "vase",
    label: "Vase",
    family: FAMILY,
    hole: false,
    fields: &[
        Field {
            key: "shape",
            label: "Shape",
            what: What::Choice(&["Straight", "Belly", "Waist", "Bottle", "Flared"]),
            new: 1.0,
        },
        mm("diameter", "Foot", 10.0, 500.0, 50.0),
        mm("height", "Height", 10.0, 1000.0, 120.0),
        count("ripples", "Ripples", 0, 60, 8.0),
        mm("depth", "Their depth", 0.0, 50.0, 2.0),
        Field {
            key: "twist",
            label: "Twist",
            what: What::Angle(-720.0, 720.0),
            new: 60.0,
        },
        mm("wall", "Wall (0: solid)", 0.0, 20.0, 1.6),
        mm("floor", "Floor", 0.4, 50.0, 2.0),
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("height"),
    build: |v| {
        const LEVELS: u32 = 60;
        const AROUND: u32 = 180;
        let (foot, high) = (v.get("diameter") / 2.0, v.get("height"));
        let (ripples, depth) = (v.get("ripples"), v.get("depth"));
        let twist = v.get("twist").to_radians();
        // How wide it is, as a share of its foot, at a share of its height.
        let wide = |t: f64| match v.get("shape") as u32 {
            0 => 1.0,
            1 => 1.0 + 0.5 * (PI * t).sin(),
            2 => 1.0 - 0.35 * (PI * t).sin(),
            3 => 0.75 + 0.45 * (PI * (0.15 + 1.25 * t.min(0.8))).sin(),
            _ => 1.0 + 0.6 * t * t,
        };
        let ring = |z: f64, inset: f64| {
            let t = z / high;
            let around = (0..AROUND).map(|i| {
                let angle = TAU * f64::from(i) / f64::from(AROUND);
                let wave = depth * (ripples * (angle + twist * t)).cos();
                let radius = foot * wide(t.clamp(0.0, 1.0)) + wave - inset;
                Vec2::polar(radius.max(0.5), angle)
            });
            (around.collect::<Vec<_>>(), z)
        };
        let levels = |from: f64, to: f64, inset: f64| {
            let step = move |i: u32| from + (to - from) * f64::from(i) / f64::from(LEVELS);
            (0..=LEVELS).map(move |i| ring(step(i), inset))
        };
        let outer = stacked(&levels(0.0, high, 0.0).collect::<Vec<_>>())?;
        let (wall, floor) = (v.get("wall"), v.get("floor"));
        if wall == 0.0 {
            return Ok(outer.to_mesh());
        }
        if floor >= high {
            return Err("The floor is thicker than the vase is high.".into());
        }
        let mut inner: Vec<_> = levels(floor, high, wall).collect();
        // Past the rim, so that it is open.
        if let Some((rim, z)) = inner.last().cloned() {
            inner.push((rim, z + 1.0));
        }
        Ok(outer.difference(&stacked(&inner)?).to_mesh())
    },
};

const SHAPES: &[&str] = &["Heart", "Star", "Circle", "Flower", "Drop", "Square"];

/// The outline of a cookie, `size` mm at its widest or highest.
fn cookie(shape: f64, size: f64) -> Vec<Vec2> {
    const AROUND: u32 = 120;
    let half = size / 2.0;
    let around = |at: &dyn Fn(f64) -> Vec2| -> Vec<Vec2> {
        let turn = |i: u32| TAU * f64::from(i) / f64::from(AROUND);
        (0..AROUND).map(|i| at(turn(i))).collect()
    };
    let raw = match shape as u32 {
        // The well-known heart curve, which starts at its upper dent.
        0 => around(&|a| {
            let (b, c, d) = ((2.0 * a).cos(), (3.0 * a).cos(), (4.0 * a).cos());
            let up = 13.0 * a.cos() - 5.0 * b - 2.0 * c - d;
            Vec2::new(-16.0 * a.sin().powi(3), up)
        }),
        1 => (0..10)
            .map(|i| {
                let radius = if i % 2 == 0 { 1.0 } else { 0.5 };
                Vec2::polar(radius, TAU / 4.0 + TAU * f64::from(i) / 10.0)
            })
            .collect(),
        2 => polygon(AROUND, 1.0, 0.0),
        3 => around(&|a| Vec2::polar(1.0 + 0.18 * (6.0 * a).cos(), a)),
        4 => around(&|a| {
            // A circle drawn out to a point at the top.
            let narrower = (a / 2.0).sin();
            Vec2::new(-a.sin() * narrower * 0.8, a.cos())
        }),
        _ => rounded(2.0, 2.0, 0.2),
    };
    let far = |of: fn(&Vec2) -> f64| {
        let all = raw.iter().map(of);
        all.fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)))
    };
    let ((x0, x1), (y0, y1)) = (far(|p| p.x), far(|p| p.y));
    let middle = Vec2::new((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let scale = half / ((x1 - x0).max(y1 - y0) / 2.0);
    raw.iter().map(|p| (*p - middle) * scale).collect()
}

pub(super) static CUTTER: Sort = Sort {
    id: "cookie-cutter",
    label: "Cookie cutter",
    family: FAMILY,
    hole: false,
    fields: &[
        Field {
            key: "shape",
            label: "Shape",
            what: What::Choice(SHAPES),
            new: 0.0,
        },
        mm("size", "Cookie", 10.0, 300.0, 60.0),
        mm("height", "Height", 4.0, 60.0, 14.0),
        mm("blade", "Blade", 0.4, 5.0, 0.8),
        mm("wall", "Wall", 0.4, 10.0, 1.6),
        mm("rim", "Rim width", 0.0, 30.0, 4.0),
        mm("rim_height", "Rim height", 0.4, 20.0, 2.0),
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("height"),
    // It stands on its rim, with the blade upwards.
    build: |v| {
        let inside = Section::filled(&[cookie(v.get("shape"), v.get("size"))]);
        let (high, rim) = (v.get("height"), v.get("rim_height"));
        let (blade, wall) = (v.get("blade"), v.get("wall").max(v.get("blade")));
        if rim > high - 1.0 {
            return Err("The rim is higher than the cutter.".into());
        }
        let wide = |by: f64| inside.grown(by).without(&inside);
        let foot = raised(&wide(wall + v.get("rim")), 0.0, rim);
        let body = raised(&wide(wall), 0.0, (rim + high) / 2.0);
        let edge = raised(&wide(blade), 0.0, high);
        Ok(foot.union(&body).union(&edge).to_mesh())
    },
};

#[cfg(test)]
mod tests {
    use super::super::tests::{solid, volume};
    use super::*;

    #[test]
    fn test_a_spring_is_its_wire_and_its_size() {
        let open = [("ends", 0.0)];
        let made = solid(&SPRING, &open);
        let size = made.to_mesh().bounds().size();
        assert!((size.z - 30.0).abs() < 0.05 && (size.x - 20.0).abs() < 0.1);
        // The area of the wire's cut times the way around; upright cuts are as large.
        let cut = 16.0 / 2.0 * (TAU / 16.0).sin();
        let expected = cut * TAU * 9.0 * 5.0;
        assert!((made.volume() / expected - 1.0).abs() < 0.01);
        assert!(volume(&SPRING, &[]) > made.volume());
        let mut tight = Values::new(&SPRING);
        tight.set("turns", 14.0);
        assert!((SPRING.build)(&tight).is_err());
    }

    #[test]
    fn test_every_vase_holds_water() {
        for shape in 0..5 {
            let shape = [("shape", f64::from(shape))];
            let vase = solid(&VASE, &shape);
            let full = solid(&VASE, &[shape[0], ("wall", 0.0)]);
            assert!((vase.to_mesh().bounds().size().z - 120.0).abs() < 1e-3);
            let part = vase.volume() / full.volume();
            assert!((0.05..0.35).contains(&part), "{shape:?} {part}");
            // Open above, closed below.
            let core = cylinder(3.0, 2.05, 130.0).expect("a core");
            assert!(vase.intersection(&core).volume() < 1e-6);
            let plug = cylinder(3.0, 0.0, 2.0).expect("a plug");
            assert!((vase.intersection(&plug).volume() / plug.volume() - 1.0).abs() < 1e-3);
        }
    }

    #[test]
    fn test_a_cutter_leaves_the_cookie_free() {
        for (shape, name) in SHAPES.iter().enumerate() {
            let cutter = solid(&CUTTER, &[("shape", shape as f64)]);
            let size = cutter.to_mesh().bounds().size();
            // Wall and rim on both sides of the cookie; points stand out a little less.
            let widest = f64::from(size.x.max(size.y));
            assert!((60.0..=71.3).contains(&widest), "{name} {widest}");
            let dough = Section::filled(&[cookie(shape as f64, 60.0)]);
            let dough = raised(&dough.grown(-0.01), -1.0, 20.0);
            assert!(cutter.intersection(&dough).volume() < 1e-3, "{name}");
        }
    }
}

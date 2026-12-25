//! Looks for places in a design that will not print well, and measures the gaps between
//! shapes.
//!
//! The finished shapes are cut into layers, as printing does. Each layer is compared with
//! the one below it, so that a shape resting on another one counts as carried by it.

use super::kernel::{Kernel, RustManifold};
use super::scene::Evaluated;
use super::section::Section;
use super::sketch::Vec2;
use super::BodyId;
use crate::geometry::{Bounds, Vec3};
use crate::model::Triangle;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The most findings that are listed.
const MOST: usize = 200;
/// Gaps wider than this, in mm, are not measured.
pub const WIDEST_GAP: f64 = 10.0;

/// What the check needs to know of the printer and the print.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub nozzle: f32,
    /// How far from upright a face can lean out, in degrees.
    pub support_angle: f32,
    pub layer_height: f32,
    /// The plate's width and depth, and the greatest height.
    pub room: Vec3,
}

/// A shape to look at.
#[derive(Clone)]
pub struct Subject {
    pub id: BodyId,
    pub name: String,
    pub shape: Arc<Evaluated>,
}

/// What can be wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The shape could not be worked out or does not close.
    Broken,
    OffPlate,
    /// Starts in the air.
    Floating,
    /// Tall, with little to stand on.
    Wobbly,
    Overhang,
    Thin,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Broken => "Not a closed shape",
            Self::OffPlate => "Outside the plate",
            Self::Floating => "Starts in the air",
            Self::Wobbly => "Little to stand on",
            Self::Overhang => "Overhang",
            Self::Thin => "Thin wall",
        }
    }

    /// What to do about it.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Broken => "Change its sizes, or repair the model it came from.",
            Self::OffPlate => "Move it onto the plate or make it smaller.",
            Self::Floating => {
                "Set it down on the plate or on another shape, or turn on supports in Prepare."
            }
            Self::Wobbly => "Print it with a brim, or lay it on a larger face.",
            Self::Overhang => "Turn the shape, put a rib under it, or turn on supports in Prepare.",
            Self::Thin => "Make it at least as thick as the nozzle is wide, or it can go missing.",
        }
    }
}

/// A place that will not print well.
#[derive(Clone, Debug)]
pub struct Finding {
    pub kind: Kind,
    pub body: BodyId,
    pub name: String,
    /// More about it, such as how thin it is.
    pub detail: String,
    /// The heights between which it is.
    pub from: f32,
    pub to: f32,
    /// The height at which it is marked: where there is most of it.
    pub at: f32,
    /// The place itself at that height; empty when it is the whole shape.
    pub marked: Vec<Triangle>,
    pub bounds: Bounds,
}

impl Finding {
    /// One about a whole shape.
    pub fn whole(kind: Kind, id: BodyId, name: &str, bounds: Bounds, detail: String) -> Self {
        Self {
            kind,
            body: id,
            name: name.into(),
            detail,
            from: bounds.min.z,
            to: bounds.max.z,
            at: bounds.max.z,
            marked: Vec::new(),
            bounds,
        }
    }
}

/// The corners of the box around an area.
type Around = (Vec2, Vec2);

/// Whether the first box has the second in it, or nearly.
fn encloses(a: &Around, b: &Around) -> bool {
    const SLACK: f64 = 1e-3;
    let low = b.0.x > a.0.x - SLACK && b.0.y > a.0.y - SLACK;
    low && b.1.x < a.1.x + SLACK && b.1.y < a.1.y + SLACK
}

/// Whether two boxes meet.
fn meet(a: &Around, b: &Around) -> bool {
    let apart = |a: &Around, b: &Around| a.0.x > b.1.x || a.0.y > b.1.y;
    !apart(a, b) && !apart(b, a)
}

/// A place that goes on from layer to layer.
struct Place {
    kind: Kind,
    first: usize,
    last: usize,
    /// Its pieces in the last layer, grown by how far they can shift, with their boxes.
    near: Vec<(Around, Section)>,
    /// The layer with most of it, and what it is there.
    most: (usize, Section),
    area: f64,
    body: usize,
}

/// Everything found, from the bottom up. Stops early, with what it has, when `stop` is set.
pub fn check(subjects: &[Subject], limits: &Limits, stop: &AtomicBool) -> Vec<Finding> {
    let mut found = Vec::new();
    let mut solids = Vec::new();
    for subject in subjects {
        let bounds = subject.shape.bounds;
        if let Some(how) = off_plate(&bounds, limits.room) {
            let kind = Kind::OffPlate;
            found.push(Finding::whole(kind, subject.id, &subject.name, bounds, how));
        }
        match RustManifold::from_mesh(&subject.shape.mesh) {
            Ok(solid) => solids.push((subject, solid)),
            Err(why) => {
                let kind = Kind::Broken;
                found.push(Finding::whole(kind, subject.id, &subject.name, bounds, why));
            }
        }
    }
    let high = f64::from(limits.layer_height.max(0.02));
    let middle = |layer: usize| (layer as f64 + 0.5) * high;
    let top = solids.iter().map(|(s, _)| s.shape.bounds.max.z);
    let layers = (f64::from(top.fold(0.0, f32::max)) / high).ceil() as usize;
    let mut places: Vec<Place> = Vec::new();
    let mut below = Section::default();
    for layer in 0..layers {
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let cuts: Vec<Section> = solids
            .iter()
            .map(|(_, solid)| solid.section(middle(layer)))
            .collect();
        let now = Section::all_of(&cuts);
        if layer == 0 {
            for ((subject, _), cut) in solids.iter().zip(&cuts) {
                found.extend(wobbly(subject, cut));
            }
        }
        for (kind, area) in looked_at(&now, (layer > 0).then_some(&below), limits, stop) {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            note(&mut places, kind, area, layer, &cuts);
        }
        below = now;
    }
    for place in places {
        let (layer, section) = &place.most;
        let kind = place.kind;
        // A single narrow strip is no overhang worth telling about.
        if kind == Kind::Overhang && place.area < 1.0 {
            continue;
        }
        // The lowest edge of a slope is thin too, for a layer or two.
        if kind == Kind::Thin && place.last < place.first + 2 {
            continue;
        }
        let Some((subject, _)) = solids.get(place.body) else {
            continue;
        };
        let at = ((*layer as f64 + 1.0) * high) as f32;
        let marked = section.triangles(at);
        let detail = match kind {
            Kind::Thin => format!("about {:.2} mm", thickness(section)),
            Kind::Overhang => format!("{:.0} mm\u{b2}", place.area),
            Kind::Broken | Kind::OffPlate | Kind::Floating | Kind::Wobbly => String::new(),
        };
        found.push(Finding {
            kind,
            body: subject.id,
            name: subject.name.clone(),
            detail,
            from: (place.first as f64 * high) as f32,
            to: ((place.last as f64 + 1.0) * high) as f32,
            at,
            bounds: Bounds::of(marked.iter().flatten().copied()),
            marked,
        });
    }
    found.sort_by(|a, b| a.from.total_cmp(&b.from));
    found.truncate(MOST);
    found
}

/// How a shape is outside the space there is, if it is.
fn off_plate(bounds: &Bounds, room: Vec3) -> Option<String> {
    const SLACK: f32 = 0.01;
    let beyond = |low: f32, high: f32, room: f32| (-low).max(high) - room / 2.0;
    let beside =
        beyond(bounds.min.x, bounds.max.x, room.x).max(beyond(bounds.min.y, bounds.max.y, room.y));
    if beside > SLACK {
        return Some(format!("{beside:.1} mm over the edge"));
    }
    if bounds.min.z < -SLACK {
        return Some(format!("{:.1} mm below the plate", -bounds.min.z));
    }
    let above = bounds.max.z - room.z;
    (above > SLACK).then(|| format!("{above:.1} mm too high"))
}

/// Whether a shape that stands on the plate, with this for its foot, may fall over.
fn wobbly(subject: &Subject, foot: &Section) -> Option<Finding> {
    /// How many times higher than its foot is wide.
    const TOO_HIGH: f64 = 10.0;
    let area = foot.area();
    let bounds = subject.shape.bounds;
    if area <= 0.0 || f64::from(bounds.max.z) < TOO_HIGH * area.sqrt() {
        return None;
    }
    let detail = format!("{area:.1} mm\u{b2} for {:.0} mm of height", bounds.max.z);
    let mut finding = Finding::whole(Kind::Wobbly, subject.id, &subject.name, bounds, detail);
    finding.from = 0.0;
    Some(finding)
}

/// What is wrong in one layer, given the one below; the first one lies on the plate.
/// Stops early, with what it has, when `stop` is set.
fn looked_at(
    now: &Section,
    below: Option<&Section>,
    limits: &Limits,
    stop: &AtomicBool,
) -> Vec<(Kind, Section)> {
    /// Rounding leaves slivers, which are nothing.
    const SLIVER: f64 = 0.01;
    /// How much wider a wall is let through than the nozzle exactly, in mm.
    const SLACK: f64 = 0.01;
    let mut found = Vec::new();
    if let Some(below) = below {
        let mut carried = Vec::new();
        // Each lies in one piece, so only pieces around it need a look, and the largest
        // tells soonest. Comparing with all that is below takes long with thousands.
        let resting = now.common(below).pieces().into_iter();
        let mut resting: Vec<_> = resting.map(|p| (p.area(), p.bounds(), p)).collect();
        resting.sort_by(|a, b| b.0.total_cmp(&a.0));
        for piece in now.pieces() {
            if stop.load(Ordering::Relaxed) {
                return found;
            }
            if piece.area() < SLIVER {
                continue;
            }
            let around = piece.bounds();
            let near = resting.iter().filter(|(_, b, _)| encloses(&around, b));
            let mut rests = 0.0;
            for (_, _, part) in near {
                rests += piece.common(part).area();
                if rests >= SLIVER / 10.0 {
                    break;
                }
            }
            if rests < SLIVER / 10.0 {
                found.push((Kind::Floating, piece));
            } else {
                carried.push(piece);
            }
        }
        let lean = f64::from(limits.support_angle.clamp(0.0, 85.0)).to_radians();
        let reach = f64::from(limits.layer_height) * lean.tan() + 0.02;
        let over = Section::all_of(&carried).without(&below.grown(reach));
        let over = over.pieces().into_iter().filter(|p| p.area() > SLIVER);
        found.extend(over.map(|p| (Kind::Overhang, p)));
    }
    // What is lost when the edge goes in by half a nozzle and out again is too thin.
    let nozzle = f64::from(limits.nozzle);
    let half = nozzle / 2.0 - SLACK;
    let printed = now.grown(-half).grown(half + 5.0 * SLACK);
    let thin = now.without(&printed).pieces().into_iter();
    // Sharp corners always lose a little.
    let thin = thin.filter(|p| p.area() > nozzle * nozzle);
    found.extend(thin.map(|p| (Kind::Thin, p)));
    found
}

/// Adds what was found in a layer to the place it goes on from, or as a new one.
fn note(places: &mut Vec<Place>, kind: Kind, area: Section, layer: usize, cuts: &[Section]) {
    /// How far a place can shift from one layer to the next, in mm.
    const SHIFT: f64 = 1.0;
    let (size, around) = (area.area(), area.bounds());
    let going_on = places.iter_mut().rev().find(|p| {
        p.kind == kind
            && p.last + 2 >= layer
            && p.near
                .iter()
                .any(|(b, near)| meet(b, &around) && near.common(&area).area() > 0.0)
    });
    let grown = area.grown(SHIFT);
    let near = (grown.bounds(), grown);
    if let Some(place) = going_on {
        place.area += size;
        if size > place.most.1.area() {
            place.most = (layer, area.clone());
        }
        // Two pieces of one layer that belong to the same place are both kept.
        if place.last != layer {
            place.near.clear();
        }
        place.near.push(near);
        place.last = layer;
        return;
    }
    let shares = cuts.iter().map(|cut| cut.common(&area).area());
    let body = shares.enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
    places.push(Place {
        kind,
        first: layer,
        last: layer,
        near: vec![near],
        most: (layer, area),
        area: size,
        body: body.map_or(0, |(i, _)| i),
    });
}

/// Roughly how thick a long thin area is.
fn thickness(section: &Section) -> f64 {
    2.0 * section.area() / section.edge().max(1e-9)
}

/// How two shapes lie to each other.
#[derive(Clone, Debug)]
pub struct Clearance {
    pub names: [String; 2],
    /// The smallest gap in mm; `None` when it is more than `WIDEST_GAP`.
    pub gap: Option<f64>,
    /// How much of them is in the same place, in cubic mm, and where that is.
    pub overlap: f64,
    pub marked: Vec<Triangle>,
}

/// The gap between every two of these shapes.
pub fn clearances(subjects: &[Subject], stop: &AtomicBool) -> Result<Vec<Clearance>, String> {
    let solids: Vec<RustManifold> = subjects
        .iter()
        .map(|s| RustManifold::from_mesh(&s.shape.mesh))
        .collect::<Result<_, _>>()?;
    let mut found = Vec::new();
    for (i, a) in solids.iter().enumerate() {
        for (j, b) in solids.iter().enumerate().skip(i + 1) {
            if stop.load(Ordering::Relaxed) {
                return Ok(found);
            }
            let both = a.intersection(b);
            let overlap = both.volume();
            let collide = overlap > 1e-4;
            found.push(Clearance {
                names: [i, j].map(|i| subjects[i].name.clone()),
                gap: if collide {
                    Some(0.0)
                } else {
                    smallest_gap(a, b)
                },
                overlap: if collide { overlap } else { 0.0 },
                marked: match collide {
                    true => both.to_mesh().into_triangles(),
                    false => Vec::new(),
                },
            });
        }
    }
    Ok(found)
}

/// Looks near first, because looking further takes much longer.
fn smallest_gap(a: &RustManifold, b: &RustManifold) -> Option<f64> {
    [0.5, 2.0, WIDEST_GAP]
        .into_iter()
        .map(|within| (a.gap(b, within), within))
        .find(|(gap, within)| gap < within)
        .map(|(gap, _)| gap)
}

/// How much plastic shapes are.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Amount {
    /// Cubic and square millimetres.
    pub volume: f64,
    pub area: f64,
}

impl Amount {
    /// Of all these together.
    pub fn of<'a>(shapes: impl IntoIterator<Item = &'a Evaluated>) -> Self {
        shapes.into_iter().fold(Self::default(), |sum, shape| Self {
            volume: sum.volume + shape.volume,
            area: sum.area + shape.area,
        })
    }

    /// In grams when it is solid, for a density in g/cm3.
    pub fn mass(&self, density: f32) -> f64 {
        self.volume / 1000.0 * f64::from(density)
    }

    /// The length of filament in metres, for its diameter in mm.
    pub fn filament(&self, diameter: f32) -> f64 {
        let across = f64::from(diameter);
        self.volume / (std::f64::consts::PI / 4.0 * across * across) / 1000.0
    }
}

#[cfg(test)]
mod tests {
    use super::super::primitive::Primitive;
    use super::super::scene::Scene;
    use super::super::{Design, DesignDoc};
    use super::*;

    const LIMITS: Limits = Limits {
        nozzle: 0.4,
        support_angle: 50.0,
        layer_height: 0.2,
        room: Vec3::new(220.0, 220.0, 250.0),
    };

    fn block(x: f32, y: f32, z: f32) -> Primitive {
        Primitive::Box { x, y, z }
    }

    fn subjects(build: impl FnOnce(&mut Design)) -> Vec<Subject> {
        let mut doc = DesignDoc::default();
        doc.edit(build).expect("a design");
        let mut scene = Scene::default();
        scene.settle(&doc);
        scene.subjects(doc.design(), |_| true)
    }

    fn kinds(build: impl FnOnce(&mut Design)) -> Vec<Kind> {
        let found = check(&subjects(build), &LIMITS, &AtomicBool::new(false));
        found.iter().map(|f| f.kind).collect()
    }

    /// Adds a box with its bottom at `z`.
    fn put(d: &mut Design, shape: Primitive, x: f32, z: f32) {
        let id = d.add_primitive(shape);
        if let Some(body) = d.body_mut(id) {
            body.position = Vec3::new(x, 0.0, z + shape.size().z / 2.0);
        }
    }

    #[test]
    fn test_a_plain_block_is_fine_and_a_thin_one_is_not() {
        assert!(kinds(|d| put(d, block(20.0, 20.0, 10.0), 0.0, 0.0)).is_empty());
        assert!(kinds(|d| put(d, block(20.0, 0.5, 4.0), 0.0, 0.0)).is_empty());
        let thin = subjects(|d| put(d, block(20.0, 0.3, 4.0), 0.0, 0.0));
        let found = check(&thin, &LIMITS, &AtomicBool::new(false));
        let [one] = found.as_slice() else {
            panic!("{found:?}");
        };
        assert_eq!(one.kind, Kind::Thin);
        assert_eq!(one.detail, "about 0.30 mm");
        assert!((one.to - 4.0).abs() < 1e-3 && one.from == 0.0);
    }

    #[test]
    fn test_only_what_nothing_carries_floats() {
        let table = |up: f32| {
            move |d: &mut Design| {
                put(d, block(20.0, 20.0, 10.0), 0.0, 0.0);
                put(d, block(20.0, 20.0, 10.0), 0.0, 10.0 + up);
            }
        };
        assert!(kinds(table(0.0)).is_empty());
        assert_eq!(kinds(table(3.0)), [Kind::Floating]);
    }

    #[test]
    fn test_overhangs_count_from_the_support_angle() {
        let cone = |top: f32| Primitive::Cone {
            bottom: 5.0,
            top,
            height: 10.0,
        };
        // Leaning out by 45 and by 60 degrees.
        assert!(kinds(|d| put(d, cone(15.0), 0.0, 0.0)).is_empty());
        let wide = kinds(|d| put(d, cone(5.0 + 17.3), 0.0, 0.0));
        assert_eq!(wide, [Kind::Overhang]);
    }

    #[test]
    fn test_findings_go_from_the_bottom_up() {
        let found = kinds(|d| {
            put(d, block(10.0, 0.3, 5.0), 40.0, 30.0);
            put(d, block(2.0, 2.0, 60.0), -40.0, 0.0);
            put(d, block(20.0, 20.0, 10.0), 105.0, 0.0);
            put(d, block(10.0, 10.0, 10.0), 0.0, 8.0);
        });
        let mut low: Vec<Kind> = found[..2].to_vec();
        low.sort_by_key(|k| k.label());
        assert_eq!(low, [Kind::Wobbly, Kind::OffPlate]);
        assert_eq!(found[2..], [Kind::Floating, Kind::Floating, Kind::Thin]);
    }

    #[test]
    fn test_gaps_and_collisions_are_measured() {
        let two = |x: f32| {
            subjects(|d| {
                put(d, block(10.0, 10.0, 10.0), 0.0, 0.0);
                put(d, block(10.0, 10.0, 10.0), x, 0.0);
            })
        };
        let measured = |x: f32| {
            let found = clearances(&two(x), &AtomicBool::new(false)).expect("two solids");
            found.into_iter().next().expect("one pair")
        };
        let near = measured(10.3);
        assert!((near.gap.expect("near") - 0.3).abs() < 1e-4 && near.marked.is_empty());
        assert!((measured(14.0).gap.expect("near") - 4.0).abs() < 1e-4);
        assert!(measured(40.0).gap.is_none());
        let hit = measured(9.0);
        assert!((hit.overlap - 100.0).abs() < 1e-3 && !hit.marked.is_empty());
        // Touching is not colliding.
        let touching = measured(10.0);
        assert!(touching.overlap == 0.0 && touching.gap.expect("near") < 1e-6);
    }

    #[test]
    fn test_the_amount_of_plastic() {
        let shapes = subjects(|d| put(d, block(10.0, 20.0, 30.0), 0.0, 0.0));
        let amount = Amount::of(shapes.iter().map(|s| &*s.shape));
        assert!((amount.volume - 6000.0).abs() < 1e-3);
        assert!((amount.area - 2200.0).abs() < 1e-3);
        assert!((amount.mass(1.24) - 7.44).abs() < 1e-4);
        // 6 cm3 through a hole of 2.405 mm2.
        assert!((amount.filament(1.75) - 2.4945).abs() < 1e-3);
    }

    #[test]
    fn test_a_dithered_relief_is_checked_in_time() {
        use super::super::relief::{tests::picture, Dither, Relief, Settings};
        let settings = Settings {
            x: 50.0,
            dither: Dither::Bayer,
            ..Settings::default()
        };
        let grey = picture(100, 100, |x, _| (x * 2) as u8);
        let dots = subjects(|d| {
            d.add_relief("Dots".into(), Relief::of(grey.into(), settings));
        });
        let start = std::time::Instant::now();
        let found = check(&dots, &LIMITS, &AtomicBool::new(false));
        assert_eq!(found.len(), 8);
        // It takes 2 to 3 seconds, and took 40 when each dot was compared with all others.
        assert!(start.elapsed().as_secs() < 15, "{:?}", start.elapsed());
    }
}

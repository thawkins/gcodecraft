//! Flat shapes: rectangles, circles and the like, each as high as asked, with their corners
//! cut, their edge moved, or only a wall along it.

use super::super::kernel::Kernel;
use super::super::section::Section;
use super::super::sketch::Vec2;
use super::shaping::{corners, polygon, raised};
use super::{count, mm, Field, Sort, Values, What};
use crate::geometry::Vec3;
use crate::model::Mesh;
use std::f64::consts::TAU;

/// Sorts under this heading follow a size given in the view with their own numbers: see
/// `sized`.
pub(super) const FAMILY: &str = "Flat shapes";
/// No chord is further from its curve than this, in mm.
const WITHIN: f64 = 0.01;
/// Corners that turn this much or more are rounded or bevelled: 15 degrees, with room for
/// rounding errors.
const SHARP: f64 = TAU / 24.0 - 1e-9;

const fn choice(key: &'static str, label: &'static str, names: &'static [&'static str]) -> Field {
    Field {
        key,
        label,
        what: What::Choice(names),
        new: 0.0,
    }
}

const NO_YES: &[&str] = &["No", "Yes"];
const X: Field = mm("x", "Width", 0.01, 1000.0, 40.0);
const Y: Field = mm("y", "Depth", 0.01, 1000.0, 20.0);
const DIAMETER: Field = mm("diameter", "Diameter", 0.01, 1000.0, 20.0);
const HEIGHT: Field = mm("height", "Height", 0.01, 1000.0, 10.0);
const FILLET: Field = mm("fillet", "Corner fillet", 0.0, 500.0, 0.0);
const CHAMFER: Field = mm("chamfer", "Corner chamfer", 0.0, 500.0, 0.0);
const OFFSET: Field = mm("offset", "Offset", -500.0, 500.0, 0.0);
const KEEP: Field = choice("keep", "Keep original", NO_YES);

/// The flat sides for a full circle of this radius.
pub(super) fn sides(radius: f64) -> u32 {
    let half = (1.0 - (WITHIN / radius.abs()).min(1.0)).acos();
    let needed = (TAU / 2.0 / half).ceil() as u32;
    // At least 32, so that the corners of a rounded corner are not taken for sharp ones.
    needed.max(32).next_multiple_of(4)
}

/// What is done to a corner.
#[derive(Clone, Copy, Debug)]
pub(super) enum CornerCut {
    /// Rounded, with this radius.
    Round(f64),
    /// Cut off, this far along each side.
    Flat(f64),
}

/// The outline with its sharp corners cut. A cut takes at most half of each side next to it.
pub(super) fn cut_corners(outline: &[Vec2], cut: CornerCut) -> Vec<Vec2> {
    let (CornerCut::Round(size) | CornerCut::Flat(size)) = cut;
    let mut outline = outline.to_vec();
    skip_repeats(&mut outline);
    if size <= 0.0 {
        return outline;
    }
    let mut result = Vec::new();
    let before = outline.iter().cycle().skip(outline.len().saturating_sub(1));
    let after = outline.iter().cycle().skip(1);
    for ((&corner, &last), &next) in outline.iter().zip(before).zip(after) {
        let (into, out) = (corner - last, next - corner);
        let half = into.length().min(out.length()) / 2.0;
        let (into, out) = (into * (1.0 / into.length()), out * (1.0 / out.length()));
        let turn = into.cross(out).atan2(into.dot(out));
        if turn.abs() < SHARP {
            result.push(corner);
            continue;
        }
        match cut {
            CornerCut::Flat(far) => {
                let far = far.min(half);
                result.extend([corner - into * far, corner + out * far]);
            }
            CornerCut::Round(radius) => {
                let tan = (turn.abs() / 2.0).tan();
                let far = (radius * tan).min(half);
                let radius = far / tan;
                let side = Vec2::new(-into.y, into.x) * turn.signum();
                let middle = corner - into * far + side * radius;
                let from = (side * -1.0).angle();
                let steps = (f64::from(sides(radius)) * turn.abs() / TAU)
                    .ceil()
                    .max(1.0);
                result.extend(
                    (0..=steps as u32)
                        .map(|i| middle + Vec2::polar(radius, from + turn * f64::from(i) / steps)),
                );
            }
        }
    }
    // Two cuts that take a whole side meet in one place.
    skip_repeats(&mut result);
    result
}

/// Leaves out a point that is where the one before it is, the first following the last.
fn skip_repeats(outline: &mut Vec<Vec2>) {
    let same = |a: Vec2, b: Vec2| (a - b).length() < 1e-9;
    outline.dedup_by(|a, b| same(*a, *b));
    while outline.len() > 1 && same(outline[0], outline[outline.len() - 1]) {
        outline.pop();
    }
}

/// The area of a shape with this outline, after its corner fillet and chamfer (for shapes
/// that have them), its offset and Keep original.
pub(super) fn finished(outline: Vec<Vec2>, v: &Values) -> Result<Section, String> {
    let own = |key| {
        v.fields()
            .find(|(f, _)| f.key == key)
            .map_or(0.0, |(_, n)| n)
    };
    let outline = cut_corners(&outline, CornerCut::Round(own("fillet")));
    let outline = cut_corners(&outline, CornerCut::Flat(own("chamfer")));
    let shape = Section::filled(&[outline]);
    let offset = v.get("offset");
    if offset == 0.0 {
        return Ok(shape);
    }
    let moved = shape.grown_round(offset, sides(offset));
    if moved.area() <= 0.0 {
        return Err("The offset leaves no area.".into());
    }
    Ok(match (v.get("keep") > 0.0, offset > 0.0) {
        (false, _) => moved,
        (true, true) => moved.without(&shape),
        (true, false) => shape.without(&moved),
    })
}

fn flat(section: Result<Section, String>, v: &Values) -> Result<Mesh, String> {
    Ok(raised(&section?, 0.0, v.get("height")).to_mesh())
}

fn rectangle(v: &Values) -> Result<Section, String> {
    let (x, y) = (v.get("x") / 2.0, v.get("y") / 2.0);
    let outline = corners(&[(-x, -y), (x, -y), (x, y), (-x, y)]);
    // A slot takes all that a cut can: half the smaller side.
    let radius = if v.get("slot") > 0.0 {
        x.min(y)
    } else {
        v.get("radius")
    };
    finished(cut_corners(&outline, CornerCut::Round(radius)), v)
}

fn circle(v: &Values) -> Result<Section, String> {
    let radius = v.get("diameter") / 2.0;
    finished(polygon(sides(radius), radius, 0.0), v)
}

fn ellipse(v: &Values) -> Result<Section, String> {
    let (x, y) = (v.get("x") / 2.0, v.get("y") / 2.0);
    let round = polygon(sides(x.max(y)), 1.0, 0.0);
    finished(
        round.iter().map(|p| Vec2::new(p.x * x, p.y * y)).collect(),
        v,
    )
}

/// A line along X with round ends. Its offset moves it sideways, to +Y when above 0.
fn line(v: &Values) -> Result<Section, String> {
    let (half, radius) = (v.get("length") / 2.0, v.get("line") / 2.0);
    let steps = sides(radius) / 2;
    let at = |y: f64| {
        let end = |x: f64, from: f64| {
            (0..=steps).map(move |i| {
                let turn = from + f64::from(i) / f64::from(steps) / 2.0;
                Vec2::new(x, y) + Vec2::polar(radius, turn * TAU)
            })
        };
        let outline = end(half, -0.25).chain(end(-half, 0.25)).collect();
        Section::filled(&[outline])
    };
    let offset = v.get("offset");
    Ok(if v.get("keep") > 0.0 && offset != 0.0 {
        Section::all_of(&[at(0.0), at(offset)])
    } else {
        at(offset)
    })
}

const CORNERS: &[&str] = &["Front left", "Front right", "Back left", "Back right"];

fn triangle(v: &Values) -> Result<Section, String> {
    let (x, y) = (v.get("x") / 2.0, v.get("y") / 2.0);
    // Which sides of the middle the right angle is on.
    let (left, front) = match v.get("corner") as u32 {
        0 => (-1.0, -1.0),
        1 => (1.0, -1.0),
        2 => (-1.0, 1.0),
        _ => (1.0, 1.0),
    };
    let mut places = [
        (left * x, front * y),
        (-left * x, front * y),
        (left * x, -front * y),
    ];
    // Outlines go anticlockwise.
    if left * front < 0.0 {
        places.swap(1, 2);
    }
    finished(corners(&places), v)
}

fn regular(v: &Values) -> Result<Section, String> {
    let outline = polygon(v.get("sides") as u32, v.get("diameter") / 2.0, 0.0);
    finished(outline, v)
}

type Shape = fn(&Values) -> Result<Section, String>;

/// The numbers of a flat shape that sizing changes, and whether each sets its width (0) or
/// its depth (1).
type Sizing = (Shape, &'static [(&'static str, usize)]);

/// The width and depth of a shape.
fn extent(shape: Shape, v: &Values) -> Option<[f64; 2]> {
    let (low, high) = shape(v).ok()?.bounds();
    Some([high.x - low.x, high.y - low.y])
}

/// How much to add to each number to reach `target`, judged by what a little more of each
/// does (Newton's method). With one number, the second row and column stay as of 1.
fn step(
    (shape, numbers): Sizing,
    values: &Values,
    found: [f64; 2],
    target: [f64; 2],
) -> Option<[f64; 2]> {
    let mut slopes = [[1.0, 0.0], [0.0, 1.0]];
    let mut miss = [0.0; 2];
    for (j, &(key, _)) in numbers.iter().enumerate() {
        const LITTLE: f64 = 0.5;
        let mut probe = values.clone();
        probe.set(key, values.get(key) + LITTLE);
        probe.clamp();
        // At the most it can be, a little less.
        if probe.get(key) == values.get(key) {
            probe.set(key, values.get(key) - LITTLE);
        }
        let there = extent(shape, &probe)?;
        let more = probe.get(key) - values.get(key);
        for (i, &(_, axis)) in numbers.iter().enumerate() {
            slopes[i][j] = (there[axis] - found[axis]) / more;
        }
        miss[j] = target[numbers[j].1] - found[numbers[j].1];
    }
    let [[a, b], [c, d]] = slopes;
    let det = a * d - b * c;
    let [m, n] = miss;
    (det.abs() > 1e-6).then_some([(m * d - b * n) / det, (a * n - c * m) / det])
}

/// Gives a flat shape the numbers for a new width and depth; other parts are left as they
/// are. A circle or polygon follows the side that changed most, and a line keeps its
/// width. When no numbers in range give that size, it stops at the nearest found.
pub(super) fn sized(values: &mut Values, was: Vec3, size: Vec3) {
    const ROUNDS: u32 = 12;
    // The least width or depth aimed for. Below 0.01 no part can be built, and the other
    // side of a polygon or a cut shape can be smaller than the one asked.
    const LEAST: f64 = 0.02;
    let sort = values.sort();
    if sort.family != FAMILY {
        return;
    }
    let (across, along) = (f64::from(size.x / was.x), f64::from(size.y / was.y));
    let diameter: &[(&str, usize)] = if (across - 1.0).abs() >= (along - 1.0).abs() {
        &[("diameter", 0)]
    } else {
        &[("diameter", 1)]
    };
    const BOTH: &[(&str, usize)] = &[("x", 0), ("y", 1)];
    let sizing: Sizing = if sort == &RECTANGLE {
        (rectangle, BOTH)
    } else if sort == &ELLIPSE {
        (ellipse, BOTH)
    } else if sort == &TRIANGLE {
        (triangle, BOTH)
    } else if sort == &CIRCLE {
        (circle, diameter)
    } else if sort == &POLYGON {
        (regular, diameter)
    } else {
        (line, &[("length", 0)])
    };
    let (shape, numbers) = sizing;
    let Some(mut found) = extent(shape, values) else {
        return;
    };
    // By how much it is to change, so that a side left alone stays exactly as it is.
    let target = [
        (found[0] + f64::from(size.x - was.x)).max(LEAST),
        (found[1] + f64::from(size.y - was.y)).max(LEAST),
    ];
    let miss = |found: [f64; 2]| {
        let each = numbers.iter().map(|&(_, a)| (target[a] - found[a]).abs());
        // Summed, so that one side at its limit does not hide what the other gains.
        each.sum::<f64>()
    };
    let mut best = values.clone();
    for _ in 0..ROUNDS {
        if miss(found) < 1e-3 {
            break;
        }
        let Some(full) = step(sizing, &best, found, target) else {
            break;
        };
        // Less of the step when all of it goes too far.
        let better = (0..6).find_map(|halved| {
            let mut next = best.clone();
            for (&(key, _), add) in numbers.iter().zip(full) {
                next.set(key, best.get(key) + add / f64::from(1 << halved));
            }
            next.clamp();
            let there = extent(shape, &next)?;
            (miss(there) < miss(found)).then_some((next, there))
        });
        let Some(better) = better else {
            break;
        };
        (best, found) = better;
    }
    *values = best;
}

pub(super) static RECTANGLE: Sort = Sort {
    id: "flat-rectangle",
    label: "Rectangle",
    family: FAMILY,
    hole: false,
    fields: &[
        X,
        Y,
        mm("radius", "Corner radius", 0.0, 500.0, 0.0),
        choice("slot", "Slot", NO_YES),
        HEIGHT,
        FILLET,
        CHAMFER,
        OFFSET,
        KEEP,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("height"),
    build: |v| flat(rectangle(v), v),
};

pub(super) static CIRCLE: Sort = Sort {
    id: "flat-circle",
    label: "Circle",
    family: FAMILY,
    hole: false,
    fields: &[DIAMETER, HEIGHT, OFFSET, KEEP],
    preset_keys: &[],
    presets: &[],
    tall: Some("height"),
    build: |v| flat(circle(v), v),
};

pub(super) static ELLIPSE: Sort = Sort {
    id: "flat-ellipse",
    label: "Ellipse",
    family: FAMILY,
    hole: false,
    fields: &[X, Y, HEIGHT, OFFSET, KEEP],
    preset_keys: &[],
    presets: &[],
    tall: Some("height"),
    build: |v| flat(ellipse(v), v),
};

pub(super) static LINE: Sort = Sort {
    id: "flat-line",
    label: "Line",
    family: FAMILY,
    hole: false,
    fields: &[
        mm("length", "Length", 0.01, 1000.0, 40.0),
        mm("line", "Line width", 0.01, 500.0, 2.0),
        HEIGHT,
        OFFSET,
        KEEP,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("height"),
    build: |v| flat(line(v), v),
};

pub(super) static TRIANGLE: Sort = Sort {
    id: "flat-triangle",
    label: "Triangle",
    family: FAMILY,
    hole: false,
    fields: &[
        X,
        Y,
        choice("corner", "Right angle", CORNERS),
        HEIGHT,
        FILLET,
        CHAMFER,
        OFFSET,
        KEEP,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("height"),
    build: |v| flat(triangle(v), v),
};

pub(super) static POLYGON: Sort = Sort {
    id: "flat-polygon",
    label: "Polygon",
    family: FAMILY,
    hole: false,
    fields: &[
        DIAMETER,
        count("sides", "Sides", 3, 256, 6.0),
        HEIGHT,
        FILLET,
        CHAMFER,
        OFFSET,
        KEEP,
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("height"),
    build: |v| flat(regular(v), v),
};

#[cfg(test)]
mod tests {
    use super::super::super::body::{Body, BodyKind};
    use super::super::super::Design;
    use super::super::tests::volume;
    use super::*;
    use std::f64::consts::PI;

    /// The area of a shape with some of its measurements changed.
    fn area(sort: &'static Sort, changes: &[(&str, f64)]) -> f64 {
        let mut values = Values::new(sort);
        changes.iter().for_each(|(key, v)| values.set(key, *v));
        volume(sort, changes) / values.get("height")
    }

    fn near(found: f64, expected: f64) {
        assert!(
            (found / expected - 1.0).abs() < 1e-3,
            "{found}, not {expected}"
        );
    }

    /// A body of this part, and its size.
    fn body_with(values: Values) -> (Body, Vec3) {
        let mut design = Design::default();
        let id = design.add_part(values.sort()).expect("a part");
        let mut body = design.body_mut(id).expect("a body").clone();
        body.set_part(values).expect("a part");
        let size = body.kind.size();
        (body, size)
    }

    #[test]
    fn test_rectangle_corner_radius() {
        let found = area(&RECTANGLE, &[("x", 20.0), ("y", 10.0), ("radius", 2.0)]);
        near(found, 200.0 - (4.0 - PI) * 4.0);
    }

    #[test]
    fn test_slot_uses_half_the_smaller_side() {
        let slot = [("x", 50.0), ("y", 20.0), ("radius", 5.0), ("slot", 1.0)];
        near(area(&RECTANGLE, &slot), 30.0 * 20.0 + 100.0 * PI);
    }

    #[test]
    fn test_corner_radius_is_limited() {
        let of = |radius| area(&RECTANGLE, &[("x", 20.0), ("y", 10.0), ("radius", radius)]);
        near(of(50.0), of(5.0));
    }

    #[test]
    fn test_chamfer_cuts_four_corners() {
        let found = area(&RECTANGLE, &[("x", 20.0), ("y", 10.0), ("chamfer", 2.0)]);
        near(found, 192.0);
    }

    #[test]
    fn test_fillet_matches_corner_radius() {
        let found = area(&RECTANGLE, &[("x", 20.0), ("y", 10.0), ("fillet", 2.0)]);
        near(found, 200.0 - (4.0 - PI) * 4.0);
    }

    #[test]
    fn test_curves_stay_within_a_hundredth() {
        type Shape = fn(&Values) -> Result<Section, String>;
        let outlines = |sort: &'static Sort, shape: Shape, changes: &[(&str, f64)]| {
            let mut values = Values::new(sort);
            changes.iter().for_each(|(key, v)| values.set(key, *v));
            shape(&values).expect("a shape").outlines()
        };
        let middles = |line: &[Vec2]| {
            let next = line.iter().cycle().skip(1);
            let sides = line.iter().zip(next);
            sides.map(|(a, b)| (*a + *b) * 0.5).collect::<Vec<_>>()
        };
        for line in outlines(&CIRCLE, circle, &[("diameter", 200.0)]) {
            let nearest = middles(&line)
                .iter()
                .map(|p| p.length())
                .fold(1e9, f64::min);
            assert!(nearest >= 99.99 - 1e-6, "{nearest}");
        }
        let grown = [("x", 1.0), ("y", 1.0), ("offset", 100.0)];
        for line in outlines(&RECTANGLE, rectangle, &grown) {
            let out = |v: f64| (v.abs() - 0.5).max(0.0);
            let from_square = middles(&line).into_iter().map(|p| out(p.x).hypot(out(p.y)));
            let nearest = from_square.fold(1e9, f64::min);
            assert!(nearest >= 99.99 - 1e-6, "{nearest}");
        }
    }

    #[test]
    fn test_keep_original_makes_a_wall() {
        let wall = |offset| {
            let changes = [("x", 20.0), ("y", 10.0), ("offset", offset), ("keep", 1.0)];
            area(&RECTANGLE, &changes)
        };
        near(wall(1.0), 60.0 + PI);
        near(wall(-1.0), 200.0 - 18.0 * 8.0);
    }

    #[test]
    fn test_keep_original_without_offset_changes_nothing() {
        let found = area(&RECTANGLE, &[("x", 20.0), ("y", 10.0), ("keep", 1.0)]);
        near(found, 200.0);
    }

    #[test]
    fn test_line_offset_and_keep() {
        let ten = [("length", 10.0), ("line", 1.0)];
        near(area(&LINE, &ten), 10.0 + PI / 4.0);
        let mut values = Values::new(&LINE);
        ten.iter().for_each(|(key, v)| values.set(key, *v));
        values.set("offset", 3.0);
        let (low, high) = line(&values).expect("a line").bounds();
        assert!(((low.y + high.y) / 2.0 - 3.0).abs() < 1e-6);
        values.set("keep", 1.0);
        assert_eq!(line(&values).expect("two lines").pieces().len(), 2);
    }

    #[test]
    fn test_too_large_offset_gives_a_reason() {
        let mut values = Values::new(&RECTANGLE);
        values.set("y", 10.0);
        values.set("x", 20.0);
        values.set("offset", -6.0);
        let made = (RECTANGLE.build)(&values);
        assert!(made.is_err_and(|e| e.contains("no area")));
    }

    #[test]
    fn test_sizing_changes_the_numbers() {
        let sized = |sort: &'static Sort, size: &dyn Fn(Vec3) -> Vec3| {
            let mut design = Design::default();
            let id = design.add_part(sort).expect("a part");
            let body = design.body_mut(id).expect("a body");
            let new = size(body.kind.size());
            body.resize(new);
            let BodyKind::Part(part) = &body.kind else {
                panic!("a part");
            };
            part.values().clone()
        };
        let is = |values: &Values, key: &str, expected: f64| {
            let found = values.get(key);
            assert!((found - expected).abs() < 1e-3, "{key} {found}");
        };
        for sort in [&RECTANGLE, &ELLIPSE, &TRIANGLE] {
            let values = sized(sort, &|_| Vec3::new(30.0, 12.0, 5.0));
            is(&values, "x", 30.0);
            is(&values, "y", 12.0);
            is(&values, "height", 5.0);
        }
        let circle = sized(&CIRCLE, &|was| Vec3::new(30.0, 30.0, was.z));
        is(&circle, "diameter", 30.0);
        let wider = sized(&CIRCLE, &|was| Vec3::new(was.x, 10.0, was.z));
        is(&wider, "diameter", 10.0);
        let polygon = sized(&POLYGON, &|was| was * 2.0);
        is(&polygon, "diameter", 40.0);
        is(&polygon, "sides", 6.0);
        let line = sized(&LINE, &|was| Vec3::new(2.0 * was.x, was.y, was.z));
        is(&line, "length", 82.0);
        is(&line, "line", 2.0);
    }

    #[test]
    fn test_sizing_gives_the_size_asked_for_with_offsets_and_fillets() {
        for sort in [&CIRCLE, &POLYGON, &RECTANGLE, &TRIANGLE] {
            let mut cases = vec![("offset", 5.0), ("offset", -3.0), ("offset", -8.0)];
            if sort.fields.iter().any(|f| f.key == "fillet") {
                cases.push(("fillet", 3.0));
            }
            for (key, value) in cases {
                for by in [1.6, 3.0, 0.8] {
                    let mut values = Values::new(sort);
                    if sort == &TRIANGLE {
                        // Large enough for an offset of -8 to leave something.
                        values.set("x", 80.0);
                        values.set("y", 60.0);
                    }
                    values.set(key, value);
                    let (mut body, was) = body_with(values);
                    let one_number = sort == &CIRCLE || sort == &POLYGON;
                    let deep = if one_number { 1.0 } else { 0.9 * by };
                    let asked = Vec3::new(was.x * by, was.y * deep, was.z);
                    body.resize(asked);
                    let now = body.kind.size();
                    let near = |a: f32, b: f32| (a - b).abs() < 0.01;
                    assert!(
                        near(now.x, asked.x) && (one_number || near(now.y, asked.y)),
                        "{} {key} {value}: {now:?}, not {asked:?}",
                        sort.id
                    );
                }
            }
        }
    }

    #[test]
    fn test_sizing_leaves_the_other_side_where_it_is() {
        let mut values = Values::new(&TRIANGLE);
        values.set("offset", -3.0);
        let (mut body, was) = body_with(values);
        body.resize(Vec3::new(60.0, was.y, was.z));
        let now = body.kind.size();
        assert!((now.x - 60.0).abs() < 0.01, "{now:?}");
        assert!((now.y - was.y).abs() < 0.01, "{now:?}, was {was:?}");
    }

    /// The measurements after a body of these is made this size.
    fn resized(values: Values, size: impl Fn(Vec3) -> Vec3) -> (Values, Vec3) {
        let (mut body, was) = body_with(values);
        body.resize(size(was));
        let BodyKind::Part(part) = &body.kind else {
            panic!("a part");
        };
        (part.values().clone(), body.kind.size())
    }

    #[test]
    fn test_sizing_past_a_limit_stops_there() {
        let is = |values: &Values, key: &str, expected: f64| {
            let found = values.get(key);
            assert!((found - expected).abs() < 1e-3, "{key} {found}");
        };
        let rectangle = Values::new(&RECTANGLE);
        let narrow = |was: Vec3| Vec3::new(0.001, was.y, was.z);
        let (values, _) = resized(rectangle.clone(), narrow);
        is(&values, "x", 0.02);
        is(&values, "y", 20.0);
        let (values, _) = resized(rectangle, |was| Vec3::new(2000.0, was.y, was.z));
        is(&values, "x", 1000.0);
        is(&values, "y", 20.0);

        let mut circle = Values::new(&CIRCLE);
        circle.set("offset", 5.0);
        let (values, size) = resized(circle, |was| Vec3::new(5.0, 5.0, was.z + 2.0));
        is(&values, "diameter", 0.01);
        is(&values, "height", 12.0);
        assert!((size.z - 12.0).abs() < 1e-3, "{size:?}");

        let line = Values::new(&LINE);
        let (values, _) = resized(line, |was| Vec3::new(1.0, was.y, was.z));
        is(&values, "length", 0.01);
        is(&values, "line", 2.0);
    }

    #[test]
    fn test_squeezing_past_zero_leaves_a_sliver_that_follows_in_height() {
        let cases = [
            (&POLYGON, "sides", 3.0),
            (&POLYGON, "sides", 5.0),
            (&POLYGON, "sides", 6.0),
            (&POLYGON, "sides", 256.0),
            (&TRIANGLE, "fillet", 3.0),
            (&TRIANGLE, "chamfer", 3.0),
        ];
        for (sort, key, value) in cases {
            let mut values = Values::new(sort);
            values.set(key, value);
            let (_, size) = resized(values, |was| Vec3::new(-30.0, was.y, was.z + 2.0));
            let id = sort.id;
            assert!(size.x < 0.1, "{id} {key} {value}: {size:?}");
            assert!((size.z - 12.0).abs() < 1e-3, "{id} {key} {value}: {size:?}");
        }
    }

    #[test]
    fn test_squeezing_further_past_zero_gives_the_same() {
        let mut values = Values::new(&RECTANGLE);
        values.set("offset", -8.0);
        let asked = |x: f32| resized(values.clone(), |was| Vec3::new(x, was.y, was.z)).1;
        assert!((asked(-5.0).x - asked(-50.0).x).abs() < 1e-3);
    }

    #[test]
    fn test_an_inward_offset_that_leaves_nothing_gives_a_reason_with_keep_too() {
        let mut values = Values::new(&RECTANGLE);
        values.set("offset", -30.0);
        values.set("keep", 1.0);
        let made = (RECTANGLE.build)(&values);
        assert!(made.is_err_and(|e| e.contains("no area")));
    }

    #[test]
    fn test_repeated_points_are_skipped_when_corners_are_cut() {
        let square = corners(&[(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (0.0, 9.0)]);
        let mut doubled = square.clone();
        doubled.insert(2, doubled[1]);
        doubled.push(doubled[0]);
        for cut in [CornerCut::Round(2.0), CornerCut::Flat(2.0)] {
            let found = cut_corners(&doubled, cut);
            assert!(found.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
            assert_eq!(found, cut_corners(&square, cut));
        }
    }

    #[test]
    fn test_triangle_right_angle_corner() {
        let places = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)];
        for (choice, (x, y)) in (0..).zip(places) {
            let mut values = Values::new(&TRIANGLE);
            values.set("corner", f64::from(choice));
            let lines = triangle(&values).expect("a triangle").outlines();
            let [line] = lines.as_slice() else {
                panic!("one outline");
            };
            assert_eq!(line.len(), 3);
            let right = Vec2::new(x * 20.0, y * 10.0);
            let at = line.iter().position(|p| (*p - right).length() < 1e-6);
            let at = at.expect("that corner");
            let (a, b) = (line[(at + 1) % 3] - right, line[(at + 2) % 3] - right);
            assert!(a.dot(b).abs() < 1e-6);
        }
    }

    #[test]
    fn test_flat_numbers_are_kept_in_range() {
        let kept = |sort: &'static Sort, key: &str, value: f64| {
            let mut values = Values::new(sort);
            values.set(key, value);
            values.clamp();
            values.get(key)
        };
        assert_eq!(kept(&POLYGON, "sides", 2.0), 3.0);
        assert_eq!(kept(&POLYGON, "sides", 9999.0), 256.0);
        assert_eq!(kept(&RECTANGLE, "x", 0.0), 0.01);
        assert_eq!(kept(&LINE, "line", 0.0), 0.01);
        assert_eq!(kept(&CIRCLE, "height", 0.0), 0.01);
        assert_eq!(kept(&CIRCLE, "diameter", f64::NAN), 20.0);
    }
}

//! Flat shapes dragged out with the mouse: what a drag makes, and where a pocket cuts.

use super::group::{combine, GroupOp};
use super::kernel::{Kernel, RustManifold};
use super::parts::{Sort, Values};
use super::scene::Scene;
use super::section::Section;
use super::sketch::Vec2;
use super::workplane::Workplane;
use super::{BodyId, Design};
use crate::geometry::Vec3;
use crate::model::Mesh;

/// A drag that is shorter, or a shape that is narrower, makes nothing, in mm.
const LEAST: f64 = 1.0;
/// The largest measurement a part can have, in mm.
const MOST: f64 = 1000.0;

/// How far a pocket sticks out of the solid where it goes through its surface, in mm, so
/// that no thin skin is left there.
const OVER: f64 = 0.01;

/// What new shapes get.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NewShape {
    /// Whether they are cut out instead of added.
    pub pocket: bool,
    pub height: f64,
    /// The width of a line.
    pub line: f64,
}

impl Default for NewShape {
    fn default() -> Self {
        Self {
            pocket: false,
            height: 10.0,
            line: 2.0,
        }
    }
}

/// A shape that was dragged out, with its place on the sheet.
#[derive(Clone, Debug)]
pub struct Drawn {
    pub values: Values,
    pub middle: Vec2,
    /// How far it is turned, anticlockwise.
    pub degrees: f64,
}

/// The shape for a drag between two places. With `equal` its sides are the same, and a line
/// goes in steps of 45 degrees.
pub fn from_drag(
    sort: &'static Sort,
    from: Vec2,
    to: Vec2,
    equal: bool,
    new: &NewShape,
) -> Option<Drawn> {
    let mut by = to - from;
    let mut values = Values::new(sort);
    let has = |key: &str| sort.fields.iter().any(|f| f.key == key);
    values.set("height", new.height);
    if has("length") {
        if equal {
            let step = std::f64::consts::FRAC_PI_4;
            let way = Vec2::polar(1.0, (by.angle() / step).round() * step);
            by = way * by.dot(way);
        }
        let long = by.length();
        if long < LEAST {
            return None;
        }
        by = by * (long.min(MOST) / long);
        values.set("length", by.length());
        values.set("line", new.line);
        return Some(Drawn {
            values,
            middle: from + by * 0.5,
            degrees: by.angle().to_degrees(),
        });
    }
    let (mut x, mut y) = (by.x.abs().min(MOST), by.y.abs().min(MOST));
    if x.min(y) < LEAST {
        return None;
    }
    if equal {
        (x, y) = (x.min(y), x.min(y));
    }
    let by = Vec2::new(x.copysign(by.x), y.copysign(by.y));
    if has("diameter") {
        values.set("diameter", x.min(y));
    } else {
        values.set("x", x);
        values.set("y", y);
    }
    if has("corner") {
        // Its right angle is where the drag began. The front comes first, and the left.
        let corner = u32::from(by.x < 0.0) + 2 * u32::from(by.y < 0.0);
        values.set("corner", corner.into());
    }
    Some(Drawn {
        values,
        middle: from + by * 0.5,
        degrees: 0.0,
    })
}

impl Drawn {
    /// Its outline on the sheet.
    pub fn outline(&self) -> Result<Vec<Vec<Vec2>>, String> {
        let turn = self.degrees.to_radians();
        let put = |p: Vec2| self.middle + Vec2::polar(p.length(), p.angle() + turn);
        let lines = self.values.outline()?.into_iter();
        Ok(lines
            .map(|line| line.into_iter().map(put).collect())
            .collect())
    }
}

/// A solid that a pocket is drawn over, and where it begins and ends there, measured up
/// from the workplane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Under {
    pub id: BodyId,
    bottom: f64,
    top: f64,
}

/// The one visible, unlocked solid that is under this outline on the workplane or above it;
/// `None` when there is none, or more than one.
pub fn solid_under(design: &Design, scene: &Scene, outline: &[Vec<Vec2>]) -> Option<Under> {
    let plane = design.sheet();
    let area = Section::filled(outline);
    let mut found = None;
    for subject in scene.subjects(design, |b| !b.locked) {
        let mesh = seen_from(&plane, &subject.shape.mesh);
        let bounds = mesh.bounds();
        let (low, high) = area.bounds();
        let (min, max) = (bounds.min, bounds.max);
        let apart = |min: f32, max: f32, low: f64, high: f64| {
            f64::from(max) <= low || f64::from(min) >= high
        };
        if apart(min.x, max.x, low.x, high.x) || apart(min.y, max.y, low.y, high.y) {
            continue;
        }
        let Ok(solid) = RustManifold::from_mesh(&mesh) else {
            continue;
        };
        let bar = RustManifold::raised(&area, f64::from(max.z - min.z) + 2.0);
        let bar = bar.moved(0.0, 0.0, f64::from(min.z) - 1.0);
        let within = solid.intersection(&bar);
        // Shapes that only touch do not count.
        if within.volume() < 1e-3 {
            continue;
        }
        let bounds = within.to_mesh().bounds();
        let under = Under {
            id: subject.id,
            bottom: bounds.min.z.into(),
            top: bounds.max.z.into(),
        };
        if found.replace(under).is_some() {
            return None;
        }
    }
    found
}

/// A mesh as it is with the workplane lying flat.
fn seen_from(plane: &Workplane, mesh: &Mesh) -> Mesh {
    let origin = plane.point(Vec3::default());
    let axes = [plane.axis(0), plane.axis(1), plane.axis(2)];
    let put = |p: Vec3| {
        let from = p - origin;
        let [x, y, z] = axes.map(|axis| from.dot(axis));
        Vec3::new(x, y, z)
    };
    Mesh {
        triangles: mesh.triangles.iter().map(|t| t.map(put)).collect(),
    }
}

/// Adds a drawn shape, standing on the workplane. A pocket over one solid goes into a group
/// with it, level with its top there. Gives the new shape or group, and whether a pocket
/// cuts something.
pub fn add(
    design: &mut Design,
    drawn: &Drawn,
    pocket: bool,
    under: Option<Under>,
) -> Result<(BodyId, bool), String> {
    let under = under.filter(|_| pocket);
    let (mut values, mut high) = (drawn.values.clone(), 0.0);
    if let Some(Under { bottom, top, .. }) = under {
        let height = values.fields().find(|(f, _)| f.key == "height");
        let mut height = height.map_or(0.0, |(_, height)| height);
        let through = top - bottom + 2.0 * OVER;
        // One that ends just short of the other side goes through it.
        if (through - 3.0 * OVER..through).contains(&height) {
            height = through;
            values.set("height", height);
        }
        high = top + OVER - height;
    }
    let foot = Vec3::new(drawn.middle.x as f32, drawn.middle.y as f32, high as f32);
    let id = design.add_part_at(values, foot, drawn.degrees as f32, pocket)?;
    let Some(Under { id: solid, .. }) = under else {
        return Ok((id, false));
    };
    let ids = [solid, id];
    let bodies = design.bodies.iter().filter(|b| ids.contains(&b.id));
    let bodies: Vec<_> = bodies.cloned().collect();
    // One that leaves nothing of the solid stays alone.
    let group = combine(GroupOp::Join, &bodies).ok();
    let group = group.and_then(|made| design.group(&ids, made));
    Ok((group.unwrap_or(id), group.is_some()))
}

#[cfg(test)]
mod tests {
    use super::super::parts::flat_sorts;
    use super::*;

    fn sort(label: &str) -> &'static Sort {
        flat_sorts().find(|s| s.label == label).expect("a sort")
    }

    fn drag(label: &str, from: (f64, f64), to: (f64, f64), equal: bool) -> Option<Drawn> {
        let place = |(x, y)| Vec2::new(x, y);
        from_drag(
            sort(label),
            place(from),
            place(to),
            equal,
            &NewShape::default(),
        )
    }

    /// A measurement of what was drawn.
    fn number(drawn: &Drawn, key: &str) -> f64 {
        let mut fields = drawn.values.fields();
        fields.find(|(f, _)| f.key == key).expect("a field").1
    }

    fn near(a: Vec2, x: f64, y: f64) -> bool {
        (a - Vec2::new(x, y)).length() < 1e-9
    }

    #[test]
    fn test_a_drag_makes_each_shape() {
        assert_eq!(flat_sorts().count(), 6);
        for label in ["Rectangle", "Ellipse", "Triangle"] {
            let made = drag(label, (0.0, 0.0), (20.0, 10.0), false).expect("a shape");
            assert_eq!((number(&made, "x"), number(&made, "y")), (20.0, 10.0));
            assert!(near(made.middle, 10.0, 5.0) && made.degrees == 0.0);
            assert_eq!(number(&made, "height"), 10.0);
        }
        for label in ["Circle", "Polygon"] {
            let made = drag(label, (0.0, 0.0), (20.0, 10.0), false).expect("a shape");
            assert_eq!(number(&made, "diameter"), 10.0);
            assert!(near(made.middle, 10.0, 5.0));
        }
        let line = drag("Line", (0.0, 0.0), (20.0, 10.0), false).expect("a line");
        assert!((number(&line, "length") - 22.36).abs() < 0.01);
        assert!((line.degrees - 26.57).abs() < 0.01);
        assert_eq!(number(&line, "line"), 2.0);
        assert!(near(line.middle, 10.0, 5.0));
    }

    #[test]
    fn test_a_short_drag_makes_nothing() {
        for sort in flat_sorts() {
            assert!(drag(sort.label, (0.0, 0.0), (0.5, 0.5), false).is_none());
            // No longer than the largest part can be.
            let far = drag(sort.label, (0.0, 0.0), (1e6, -1e6), false).expect("a shape");
            assert!(far.middle.length() < 800.0, "{}", sort.label);
        }
        assert!(drag("Rectangle", (0.0, 0.0), (20.0, 0.2), false).is_none());
        assert!(drag("Line", (0.0, 0.0), (20.0, 0.0), false).is_some());
    }

    #[test]
    fn test_the_drag_direction_does_not_matter() {
        let ends = [(0.0, 0.0), (20.0, 0.0), (0.0, 10.0), (20.0, 10.0)];
        for (i, from) in ends.into_iter().enumerate() {
            let to = ends[3 - i];
            let made = drag("Rectangle", from, to, false).expect("a rectangle");
            assert_eq!((number(&made, "x"), number(&made, "y")), (20.0, 10.0));
            assert!(near(made.middle, 10.0, 5.0));
            // The right angle of a triangle is where the drag began.
            let made = drag("Triangle", from, to, false).expect("a triangle");
            let outline = made.outline().expect("an outline").concat();
            let has = |(x, y): (f64, f64)| {
                outline
                    .iter()
                    .any(|p| (*p - Vec2::new(x, y)).length() < 1e-3)
            };
            assert!(has(from) && !has(to), "{from:?}");
        }
    }

    #[test]
    fn test_shift_makes_sides_equal_and_steps_a_line() {
        let made = drag("Rectangle", (0.0, 0.0), (-20.0, 10.0), true).expect("a square");
        assert_eq!((number(&made, "x"), number(&made, "y")), (10.0, 10.0));
        assert!(near(made.middle, -5.0, 5.0));
        let line = drag("Line", (0.0, 0.0), (10.0, 9.0), true).expect("a line");
        assert!((line.degrees - 45.0).abs() < 1e-9);
        let line = drag("Line", (0.0, 0.0), (-10.0, 1.0), true).expect("a line");
        assert!((line.degrees.abs() - 180.0).abs() < 1e-9);
        assert!(near(line.middle, -5.0, 0.0));
    }
}

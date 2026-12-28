//! Flat shapes dragged out with the mouse: what a drag makes, and where a pocket cuts.

use super::body::BodyKind;
use super::check::Subject;
use super::group::{combine, GroupOp};
use super::kernel::{Kernel, RustManifold};
use super::parts::{Sort, Values};
use super::section::Section;
use super::sketch::Vec2;
use super::workplane::Workplane;
use super::{BodyId, Design, DesignDoc};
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
struct Under {
    id: BodyId,
    bottom: f64,
    top: f64,
}

/// The one of these solids that is under this outline on the workplane or above it;
/// `None` when there is none, or more than one.
fn solid_under(design: &Design, solids: &[Subject], outline: &[Vec<Vec2>]) -> Option<Under> {
    let plane = design.sheet();
    // A hair smaller, so that a higher wall right beside it does not count as its top.
    let area = Section::filled(outline).grown(-0.002);
    let mut found = None;
    for subject in solids {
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
    Mesh::new(mesh.triangles().iter().map(|t| t.map(put)).collect())
}

/// Adds a drawn shape, standing on the workplane.
pub fn add(design: &mut Design, drawn: &Drawn, pocket: bool) -> Result<BodyId, String> {
    place(design, drawn, drawn.values.clone(), 0.0, pocket)
}

/// Adds a drawn shape with these measurements, so high above the workplane.
fn place(
    design: &mut Design,
    drawn: &Drawn,
    values: Values,
    high: f64,
    hole: bool,
) -> Result<BodyId, String> {
    let foot = Vec3::new(drawn.middle.x as f32, drawn.middle.y as f32, high as f32);
    design.add_part_at(values, foot, drawn.degrees as f32, hole)
}

/// A design with a pocket added.
#[derive(Clone, Debug)]
pub struct Cut {
    pub design: Design,
    /// The solid with the pocket, or the pocket when it stays alone.
    pub id: BodyId,
    /// The name of the solid it is cut out of, if it is.
    pub solid: Option<String>,
}

/// Adds a pocket, grouped with the one solid among these that is under it and level with its
/// top there. When there is none, or more than one, or nothing would be left of it, the
/// pocket stays alone. It can take a while with large meshes.
pub fn cut(doc: &DesignDoc, solids: &[Subject], drawn: &Drawn) -> Result<Cut, String> {
    let outline = drawn.outline()?;
    if let Some(under) = solid_under(doc.design(), solids, &outline) {
        let solid = doc.design().body(under.id).map(|b| b.title().to_owned());
        let mut doc = doc.clone();
        if let Ok(Ok(id)) = doc.edit(|d| cut_out(d, drawn, under)) {
            let design = doc.design().clone();
            return Ok(Cut { design, id, solid });
        }
    }
    let mut doc = doc.clone();
    let id = doc.edit(|d| add(d, drawn, true));
    let id = id.map_err(|e| e.to_string())??;
    let design = doc.design().clone();
    Ok(Cut {
        design,
        id,
        solid: None,
    })
}

/// Cuts a drawn shape out of a solid, which becomes a group that takes its place.
fn cut_out(design: &mut Design, drawn: &Drawn, under: Under) -> Result<BodyId, String> {
    let mut values = drawn.values.clone();
    let height = values.fields().find(|(f, _)| f.key == "height");
    let mut height = height.map_or(0.0, |(_, height)| height) + OVER;
    let through = under.top - under.bottom + 2.0 * OVER;
    // One that ends just short of the other side goes through it.
    if (through - 2.0 * OVER..through).contains(&height) {
        height = through;
    }
    values.set("height", height);
    let high = under.top + OVER - height;
    let pocket = place(design, drawn, values, high, true)?;
    let solid = design.body(under.id).ok_or("The solid is gone.")?.clone();
    // A plain group takes the pocket in, so that groups do not nest deeper and deeper.
    let joins = solid.features.is_empty()
        && matches!(&solid.kind, BodyKind::Group(g) if g.op == GroupOp::Join
            && g.scale() == Vec3::new(1.0, 1.0, 1.0)
            && g.members().iter().any(|m| !m.hole));
    if joins {
        design.take_in(solid.id, pocket)?;
        return Ok(solid.id);
    }
    let ids = [solid.id, pocket];
    let bodies = design.bodies.iter().filter(|b| ids.contains(&b.id));
    let bodies: Vec<_> = bodies.cloned().collect();
    let made = combine(GroupOp::Join, &bodies)?;
    let mut before = design.clone();
    let id = design.group(&ids, made).ok_or("The solid is gone.")?;
    let group = design.body_mut(id).ok_or("The solid is gone.")?;
    group.name = solid.title().to_owned();
    group.colour = solid.colour;
    group.bundle = solid.bundle;
    design.take_place_of(id, solid.id);
    let group = design.body(solid.id).ok_or("The solid is gone.")?;
    before.hand_notes_over(&[solid.id], group);
    design.notes = before.notes;
    Ok(solid.id)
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

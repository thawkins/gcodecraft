//! Snapping: brings a moved shape, or a side being pulled, to the plate's grid or in line
//! with the plate's middle and the other shapes.

use super::scene::Scene;
use super::units::Units;
use super::{BodyId, Design, MarkId};
use crate::geometry::{Bounds, Vec3};

/// How near, in points on the screen, something must be to snap to it.
const REACH_POINTS: f32 = 6.0;
/// Faces nearer to each other than this, in mm, count as one.
const SAME_PLACE: f32 = 0.001;
/// How far a guide line reaches past what it lines up, in mm.
const GUIDE_PAST: f32 = 8.0;

/// A direction on the plate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub const ALL: [Self; 3] = [Self::X, Self::Y, Self::Z];

    /// The axis a direction runs along, either way, if it runs along one.
    pub fn along(dir: Vec3) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.of(dir).abs() > 0.999_99)
    }

    /// A point's place on this axis.
    pub fn of(self, p: Vec3) -> f32 {
        match self {
            Self::X => p.x,
            Self::Y => p.y,
            Self::Z => p.z,
        }
    }

    /// The direction of this axis.
    pub fn unit(self) -> Vec3 {
        let mut unit = Vec3::default();
        self.set(&mut unit, 1.0);
        unit
    }

    /// Changes a point's place on this axis.
    fn set(self, p: &mut Vec3, to: f32) {
        match self {
            Self::X => p.x = to,
            Self::Y => p.y = to,
            Self::Z => p.z = to,
        }
    }

    /// The axis a guide line for this one is drawn along.
    fn guide(self) -> Self {
        match self {
            Self::X => Self::Y,
            Self::Y | Self::Z => Self::X,
        }
    }
}

/// A line showing what something snapped to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Guide {
    pub from: Vec3,
    pub to: Vec3,
}

/// One place to snap to.
#[derive(Clone, Copy, Debug)]
struct Target {
    axis: Axis,
    at: f32,
    /// Whether it is the middle of something rather than a face.
    middle: bool,
    /// The shape it belongs to; the plate has none.
    owner: Option<Bounds>,
}

/// The places on the active plate that a shape can snap to.
#[derive(Clone, Debug, Default)]
pub struct Targets {
    places: Vec<Target>,
    grid: Grid,
}

/// The grid shapes snap to: steps in these units, from the plate's corner.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Grid {
    pub units: Units,
    pub corner: Vec3,
}

impl Grid {
    /// The nearest line of the grid, which is finer the closer the view is.
    fn nearest(&self, axis: Axis, at: f32, mm_per_point: f32) -> f32 {
        let step = self.units.snap_step(mm_per_point);
        let corner = axis.of(self.corner);
        ((at - corner) / step).round() * step + corner
    }
}

impl Targets {
    /// The plate, the reference points and guide lines, and every shape on show, except
    /// the bodies or the mark that move.
    pub fn around(design: &Design, scene: &Scene, moving: &[BodyId], mark: Option<MarkId>) -> Self {
        let plate = |axis, middle| Target {
            axis,
            at: 0.0,
            middle,
            owner: None,
        };
        let mut targets = vec![
            plate(Axis::X, true),
            plate(Axis::X, false),
            plate(Axis::Y, true),
            plate(Axis::Y, false),
            plate(Axis::Z, false),
        ];
        let marks = design.marks.iter();
        for mark in marks.filter(|m| m.plate == design.active_plate && Some(m.id) != mark) {
            let [a, b] = mark.kind.ends();
            // A line only helps in the directions it runs square to.
            for axis in Axis::ALL {
                if (axis.of(a) - axis.of(b)).abs() < SAME_PLACE {
                    targets.extend([true, false].map(|middle| Target {
                        axis,
                        at: axis.of(a),
                        middle,
                        owner: Some(Bounds::of([a, b])),
                    }));
                }
            }
        }
        for (_, shape) in scene.shown(design).filter(|(b, _)| !moving.contains(&b.id)) {
            let bounds = shape.bounds;
            for axis in Axis::ALL {
                let mut faces = vec![axis.of(bounds.min), axis.of(bounds.max)];
                // Flat sides, such as the walls inside a hole.
                for t in shape.mesh.triangles() {
                    let [a, b, c] = t.map(|p| axis.of(p));
                    if (a - b).abs() < SAME_PLACE && (a - c).abs() < SAME_PLACE {
                        faces.push(a);
                    }
                }
                faces.sort_by(f32::total_cmp);
                faces.dedup_by(|a, b| (*a - *b).abs() < SAME_PLACE);
                let place = |at, middle| Target {
                    axis,
                    at,
                    middle,
                    owner: Some(bounds),
                };
                targets.extend(faces.into_iter().map(|at| place(at, false)));
                targets.push(place(axis.of(bounds.center()), true));
            }
        }
        Self {
            places: targets,
            grid: Grid::default(),
        }
    }

    /// The same places with this grid.
    pub fn on_grid(self, grid: Grid) -> Self {
        Self { grid, ..self }
    }

    /// The step of lengths that snap to nothing, in mm.
    pub fn fine_step(&self) -> f32 {
        self.grid.units.fine_step()
    }

    /// Adjusts a move of the shape in `bounds`: in each direction it goes, a face or its
    /// middle snaps to the nearest place in reach, or else its low side to the grid.
    /// `mm_per_point` is how much of the plate one point on the screen covers.
    pub fn shift(&self, bounds: &Bounds, by: Vec3, mm_per_point: f32) -> (Vec3, Vec<Guide>) {
        let mut shift = by;
        let mut hits: Vec<&Target> = Vec::new();
        for axis in Axis::ALL
            .into_iter()
            .filter(|a| a.of(by).abs() > SAME_PLACE)
        {
            let low = axis.of(bounds.min) + axis.of(by);
            let size = axis.of(bounds.size());
            let parts = [(low, false), (low + size, false), (low + size / 2.0, true)];
            let (more, hit) = match self.nearest(axis, &parts, mm_per_point) {
                Some((more, target)) => (more, Some(target)),
                None => (self.grid.nearest(axis, low, mm_per_point) - low, None),
            };
            axis.set(&mut shift, axis.of(by) + more);
            hits.extend(hit);
        }
        let moved = Bounds {
            min: bounds.min + shift,
            max: bounds.max + shift,
        };
        (shift, hits.iter().map(|t| t.guide(&moved)).collect())
    }

    /// Where a flat side being pulled to `at` along `axis` ends up, with the guide of what
    /// it snapped to. `bounds` is the shape before the pull.
    pub fn side(
        &self,
        bounds: &Bounds,
        axis: Axis,
        at: f32,
        mm_per_point: f32,
    ) -> (f32, Option<Guide>) {
        match self.nearest(axis, &[(at, false)], mm_per_point) {
            Some((more, target)) => (at + more, Some(target.guide(bounds))),
            None => (self.grid.nearest(axis, at, mm_per_point), None),
        }
    }

    /// The place in reach that is nearest to one of these parts (each with whether it is a
    /// middle), and how far that part is from it. Middles only snap to middles.
    fn nearest(
        &self,
        axis: Axis,
        parts: &[(f32, bool)],
        mm_per_point: f32,
    ) -> Option<(f32, &Target)> {
        let reach = REACH_POINTS * mm_per_point;
        let on_axis = self.places.iter().filter(|t| t.axis == axis);
        on_axis
            .flat_map(|t| {
                let alike = parts.iter().filter(|(_, middle)| *middle == t.middle);
                alike.map(move |(at, _)| (t.at - at, t))
            })
            .filter(|(more, _)| more.abs() <= reach)
            .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
    }
}

impl Target {
    /// A line through this place, long enough to reach what snapped to it.
    fn guide(&self, moved: &Bounds) -> Guide {
        let (mut low, mut high) = (moved.min, moved.max);
        if let Some(owner) = &self.owner {
            low = low.min(owner.min);
            high = high.max(owner.max);
        }
        let run = self.axis.guide();
        let mut from = moved.min;
        if self.axis == Axis::Z {
            from.y = moved.center().y;
        }
        self.axis.set(&mut from, self.at);
        let mut to = from;
        run.set(&mut from, run.of(low) - GUIDE_PAST);
        run.set(&mut to, run.of(high) + GUIDE_PAST);
        Guide { from, to }
    }
}

#[cfg(test)]
mod tests {
    use super::super::group::{combine, GroupOp};
    use super::super::marks::MarkKind;
    use super::super::primitive::Primitive;
    use super::super::DesignDoc;
    use super::*;

    /// How much of the plate one point covers in these tests: it snaps within 1.5 mm.
    const SCALE: f32 = 0.25;

    fn cube(x: f32, y: f32, size: f32) -> Bounds {
        let half = Vec3::new(size / 2.0, size / 2.0, 0.0);
        let low = Vec3::new(x, y, 0.0) - half;
        Bounds {
            min: low,
            max: low + Vec3::new(size, size, size),
        }
    }

    /// The places to snap to with one 20 mm box at (50, 30) next to the moving shape.
    fn beside_a_box() -> Targets {
        let mut doc = DesignDoc::default();
        let moving = doc
            .edit(|d| {
                let still = d.add_primitive(Primitive::DEFAULTS[0]);
                if let Some(body) = d.body_mut(still) {
                    body.position = Vec3::new(50.0, 30.0, 10.0);
                }
                d.add_primitive(Primitive::DEFAULTS[0])
            })
            .expect("valid");
        let mut scene = Scene::default();
        scene.settle(&doc);
        Targets::around(doc.design(), &scene, &[moving], None)
    }

    /// Where a 10 mm cube's middle ends up along X when moved from 100 to `x`.
    fn moved(x: f32) -> (f32, usize) {
        let from = cube(100.0, 70.0, 10.0);
        let by = Vec3::new(x - 100.0, 0.0, 0.0);
        let (by, guides) = beside_a_box().shift(&from, by, SCALE);
        (100.0 + by.x, guides.len())
    }

    #[test]
    fn test_each_place_wins_when_it_is_near() {
        // Beside the box, flush with its sides, in line with its middle and the plate's.
        for (near, exact) in [
            (66.3, 65.0),
            (56.2, 55.0),
            (43.9, 45.0),
            (34.2, 35.0),
            (51.2, 50.0),
            (-1.3, 0.0),
        ] {
            assert_eq!(moved(near), (exact, 1), "{near}");
        }
    }

    #[test]
    fn test_the_grid_is_used_away_from_other_places() {
        assert_eq!(moved(80.4), (80.0, 0));
        assert_eq!(moved(66.6), (67.0, 0));
        let grid = Grid::default();
        assert_eq!(grid.nearest(Axis::X, 3.27, 0.1), 3.5);
        assert!((grid.nearest(Axis::X, 3.27, 0.02) - 3.3).abs() < 1e-5);
        // With inches the lines count from the plate's corner.
        let grid = Grid {
            units: Units::Fractions,
            corner: Vec3::new(-110.0, -110.0, 0.0),
        };
        let at = grid.nearest(Axis::X, 3.27, 1.0) + 110.0;
        assert!((at - 4.5 * 25.4).abs() < 1e-3, "{at}");
    }

    #[test]
    fn test_a_direction_that_does_not_move_is_left_alone() {
        let from = cube(100.3, 70.4, 10.0);
        let by = Vec3::new(0.0, 0.0, 9.6);
        let (by, guides) = beside_a_box().shift(&from, by, SCALE);
        assert_eq!((by.x, by.y), (0.0, 0.0));
        // The underside and the box's top.
        let (by_top, _) = beside_a_box().shift(&from, Vec3::new(0.0, 0.0, 19.0), SCALE);
        assert_eq!((by.z, by_top.z), (10.0, 20.0));
        assert_eq!(guides.len(), 1);
    }

    #[test]
    fn test_a_guide_reaches_both_shapes() {
        let from = cube(100.0, 70.0, 10.0);
        let by = Vec3::new(-34.6, 0.0, 0.0);
        let (_, guides) = beside_a_box().shift(&from, by, SCALE);
        let [guide] = guides[..] else {
            panic!("one guide: {guides:?}");
        };
        assert_eq!((guide.from.x, guide.to.x), (60.0, 60.0));
        assert!(guide.from.y < 20.0 && guide.to.y > 75.0);
    }

    #[test]
    fn test_marks_are_snapped_to() {
        let mut design = Design::default();
        design.add_mark(MarkKind::Point(Vec3::new(40.4, 3.3, 7.7)));
        let along_x = [Vec3::new(0.0, 60.0, 5.0), Vec3::new(9.0, 60.0, 5.0)];
        design.add_mark(MarkKind::Line {
            edge: along_x,
            across: Vec3::new(0.0, 1.0, 0.0),
            offset: 2.25,
        });
        let targets = Targets::around(&design, &Scene::default(), &[], None);
        let from = cube(100.0, 100.0, 10.0);
        // Its middle to the point, and its front to the line.
        let by = Vec3::new(-59.0, -33.5, 0.0);
        let (by, guides) = targets.shift(&from, by, SCALE);
        assert!((by.x + 59.6).abs() < 1e-3 && guides.len() == 2, "{by:?}");
        assert!((by.y + 32.75).abs() < 1e-3, "{by:?}");
    }

    #[test]
    fn test_a_side_stops_at_the_wall_inside_a_hole() {
        let mut doc = DesignDoc::default();
        let moving = doc
            .edit(|d| {
                for (size, hole) in [(40.0, false), (24.0, true)] {
                    let shape = Primitive::Box {
                        x: size,
                        y: size,
                        z: 20.0,
                    };
                    let id = d.add_primitive(shape);
                    if let Some(body) = d.body_mut(id) {
                        body.hole = hole;
                    }
                }
                let ids: Vec<BodyId> = d.bodies.iter().map(|b| b.id).collect();
                let made = combine(GroupOp::Join, &d.bodies).expect("a shape");
                d.group(&ids, made).expect("a group");
                d.add_primitive(Primitive::DEFAULTS[0])
            })
            .expect("valid");
        let mut scene = Scene::default();
        scene.settle(&doc);
        let targets = Targets::around(doc.design(), &scene, &[moving], None);
        let from = cube(0.0, 0.0, 20.0);
        let (at, guide) = targets.side(&from, Axis::X, 11.2, SCALE);
        assert!((at - 12.0).abs() < 0.01 && guide.is_some(), "{at}");
        let (at, _) = targets.side(&from, Axis::X, 19.1, SCALE);
        assert!((at - 20.0).abs() < 0.01, "{at}");
    }
}

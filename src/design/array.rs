//! Arrays: evenly spaced copies of one body, which stay adjustable.
//!
//! An array is a group (see `group`) with one member. This module says where the copies
//! of that member go.

use super::primitive::{within, MAX_SIZE_MM};
use crate::geometry::Vec3;

/// The most copies in one row or circle.
pub const MAX_COPIES: u32 = 200;
/// The most copies in each direction of a grid.
pub const MAX_GRID: u32 = 30;

/// Where the copies go, counting the original as the first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pattern {
    /// In a row, each `step` further than the last.
    Line { count: u32, step: Vec3 },
    /// In rows to the right and to the back.
    Grid { counts: [u32; 2], steps: [f32; 2] },
    /// Around an upright line `radius` to the left of the original, turning along, over
    /// `angle` degrees.
    Circle { count: u32, radius: f32, angle: f32 },
}

/// Where one copy goes: turned this many degrees about the upright line through zero,
/// then moved.
#[derive(Clone, Copy, Debug)]
pub struct Placement {
    pub turn: Vec3,
    pub shift: Vec3,
}

impl Placement {
    /// Where a point of the original is in this copy.
    pub fn of(&self, p: Vec3) -> Vec3 {
        p.turned(self.turn) + self.shift
    }
}

impl Pattern {
    /// A row, a grid and a circle to start with, for a body of this size, with `gap`
    /// between the copies.
    pub fn starting(size: Vec3, gap: f32) -> [Self; 3] {
        let (x, y) = (size.x + gap, size.y + gap);
        [
            Self::Line {
                count: 3,
                step: Vec3::new(x, 0.0, 0.0),
            },
            Self::Grid {
                counts: [3, 3],
                steps: [x, y],
            },
            Self::Circle {
                count: 6,
                radius: x.hypot(y),
                angle: 360.0,
            },
        ]
    }

    /// What to call it.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Line { .. } => "Line",
            Self::Grid { .. } => "Grid",
            Self::Circle { .. } => "Circle",
        }
    }

    /// The pattern with its numbers in the ranges they are allowed in.
    pub fn clamped(self) -> Self {
        let length = |v| within(v, -MAX_SIZE_MM, MAX_SIZE_MM, 0.0);
        match self {
            Self::Line { count, step } => Self::Line {
                count: count.clamp(1, MAX_COPIES),
                step: Vec3::new(length(step.x), length(step.y), length(step.z)),
            },
            Self::Grid { counts, steps } => Self::Grid {
                counts: counts.map(|n| n.clamp(1, MAX_GRID)),
                steps: steps.map(length),
            },
            Self::Circle {
                count,
                radius,
                angle,
            } => Self::Circle {
                count: count.clamp(1, MAX_COPIES),
                radius: length(radius),
                angle: within(angle, -360.0, 360.0, 360.0),
            },
        }
    }

    /// How many there are, with the original.
    pub fn count(&self) -> usize {
        match self {
            Self::Line { count, .. } | Self::Circle { count, .. } => *count as usize,
            Self::Grid { counts, .. } => (counts[0] * counts[1]) as usize,
        }
    }

    /// Where the copies of a body with its middle at `at` go. The first is the original.
    pub fn placements(&self, at: Vec3) -> Vec<Placement> {
        let moved = |shift| Placement {
            turn: Vec3::default(),
            shift,
        };
        match *self {
            Self::Line { count, step } => (0..count).map(|i| moved(step * i as f32)).collect(),
            Self::Grid { counts, steps } => (0..counts[1])
                .flat_map(|j| (0..counts[0]).map(move |i| (i, j)))
                .map(|(i, j)| moved(Vec3::new(steps[0] * i as f32, steps[1] * j as f32, 0.0)))
                .collect(),
            Self::Circle {
                count,
                radius,
                angle,
            } => {
                let middle = at - Vec3::new(radius, 0.0, 0.0);
                // In a full circle the last copy would land on the first.
                let gaps = match angle.abs() < 360.0 {
                    true => (count - 1).max(1),
                    false => count,
                };
                let place = |i: u32| {
                    let turn = Vec3::new(0.0, 0.0, angle * i as f32 / gaps as f32);
                    Placement {
                        turn,
                        shift: middle - middle.turned(turn),
                    }
                };
                (0..count).map(place).collect()
            }
        }
    }

    /// The pattern of the mirror image, left to right (axis 0) or front to back (axis 1).
    pub fn mirrored(self, axis: usize) -> Self {
        let flip = |v: f32, i: usize| if i == axis { -v } else { v };
        match self {
            Self::Line { count, step } => Self::Line {
                count,
                step: Vec3::new(flip(step.x, 0), flip(step.y, 1), flip(step.z, 2)),
            },
            Self::Grid { counts, steps } => Self::Grid {
                counts,
                steps: [flip(steps[0], 0), flip(steps[1], 1)],
            },
            Self::Circle {
                count,
                radius,
                angle,
            } => Self::Circle {
                count,
                radius: flip(radius, 0),
                angle: if axis < 2 { -angle } else { angle },
            },
        }
    }

    /// The pattern with its lengths multiplied by these factors. A circle follows the
    /// first one.
    pub fn stretched(self, by: Vec3) -> Self {
        match self {
            Self::Line { count, step } => Self::Line {
                count,
                step: Vec3::new(step.x * by.x, step.y * by.y, step.z * by.z),
            },
            Self::Grid { counts, steps } => Self::Grid {
                counts,
                steps: [steps[0] * by.x, steps[1] * by.y],
            },
            Self::Circle {
                count,
                radius,
                angle,
            } => Self::Circle {
                count,
                radius: radius * by.x,
                angle,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::primitive::Primitive;
    use super::super::scene::Scene;
    use super::super::{BodyId, DesignDoc};
    use super::*;

    /// A 10 mm cube standing at the middle of the plate, repeated.
    fn array(pattern: Pattern) -> (DesignDoc, BodyId) {
        let mut doc = DesignDoc::default();
        let id = doc
            .edit(|d| {
                let id = d.add_primitive(Primitive::Box {
                    x: 10.0,
                    y: 10.0,
                    z: 10.0,
                });
                d.repeat(id, pattern)
            })
            .expect("valid")
            .expect("an array");
        (doc, id)
    }

    fn volume(doc: &DesignDoc, id: BodyId) -> f64 {
        let mut scene = Scene::default();
        scene.settle(doc);
        scene.body(id).expect("a shape").volume
    }

    fn row(count: u32, x: f32) -> Pattern {
        Pattern::Line {
            count,
            step: Vec3::new(x, 0.0, 0.0),
        }
    }

    #[test]
    fn test_counts_and_spacing() {
        let grid = Pattern::Grid {
            counts: [3, 2],
            steps: [15.0, 20.0],
        };
        for (pattern, count, size) in [
            (row(4, 25.0), 4.0, Vec3::new(85.0, 10.0, 10.0)),
            (grid, 6.0, Vec3::new(40.0, 30.0, 10.0)),
        ] {
            let (doc, id) = array(pattern);
            let body = doc.design().body(id).expect("the array");
            assert!((body.kind.size() - size).length() < 1e-3);
            assert!((volume(&doc, id) - 1000.0 * count).abs() < 1.0);
            // The original stays where it was.
            let low = body.bounds().min;
            assert!((low - Vec3::new(-5.0, -5.0, 0.0)).length() < 1e-3);
        }
    }

    #[test]
    fn test_copies_that_overlap_become_one_solid() {
        let (doc, id) = array(row(5, 4.0));
        assert!((volume(&doc, id) - 2600.0).abs() < 1.0);
    }

    #[test]
    fn test_a_circle_turns_the_copies_along() {
        let circle = |angle| Pattern::Circle {
            count: 4,
            radius: 30.0,
            angle,
        };
        let middles = |angle| -> Vec<Vec3> {
            let (mut doc, id) = array(circle(angle));
            let parts = doc.edit(|d| d.ungroup(id)).expect("valid");
            assert_eq!(parts.expect("parts").len(), 4);
            doc.design().bodies.iter().map(|b| b.position).collect()
        };
        let near = |a: Vec3, b: [f32; 2]| (a - Vec3::new(b[0], b[1], 5.0)).length() < 1e-3;
        let full = middles(360.0);
        assert!(near(full[0], [0.0, 0.0]) && near(full[1], [-30.0, 30.0]));
        assert!(near(full[2], [-60.0, 0.0]) && near(full[3], [-30.0, -30.0]));
        // Part of a circle ends at its angle.
        let half = middles(180.0);
        assert!(near(half[3], [-60.0, 0.0]));
    }

    #[test]
    fn test_changing_the_pattern_leaves_the_original_in_place() {
        let (mut doc, id) = array(row(3, 20.0));
        let change = |doc: &mut DesignDoc, pattern| {
            doc.edit(|d| d.body_mut(id).expect("the array").set_pattern(pattern))
                .expect("valid")
        };
        change(&mut doc, row(5, -30.0)).expect("fits");
        let bounds = doc.design().body(id).expect("the array").bounds();
        assert!((bounds.max - Vec3::new(5.0, 5.0, 10.0)).length() < 1e-3);
        assert!((bounds.size().x - 130.0).abs() < 1e-3);
        assert!(
            change(&mut doc, row(200, MAX_SIZE_MM)).is_err(),
            "too large"
        );
    }

    #[test]
    fn test_a_stretched_array_shows_the_spacing_as_seen() {
        let (mut doc, id) = array(row(3, 20.0));
        doc.edit(|d| {
            let body = d.body_mut(id).expect("the array");
            body.resize(Vec3::new(100.0, 20.0, 20.0));
            assert_eq!(body.pattern(), Some(row(3, 40.0)));
            body.set_pattern(row(2, 40.0)).expect("fits");
            assert!((body.kind.size() - Vec3::new(60.0, 20.0, 20.0)).length() < 1e-3);
        })
        .expect("valid");
    }

    #[test]
    fn test_a_mirrored_array_can_still_be_changed() {
        let circle = Pattern::Circle {
            count: 3,
            radius: 20.0,
            angle: 90.0,
        };
        for pattern in [row(3, 20.0), circle] {
            let (mut doc, id) = array(pattern);
            doc.edit(|d| {
                let body = d.body_mut(id).expect("the array");
                body.mirror(0, 0.0);
                let (before, pattern) = (body.bounds(), body.pattern().expect("an array"));
                // The same pattern again gives the same shape.
                body.set_pattern(pattern).expect("fits");
                assert!((body.bounds().min - before.min).length() < 1e-2);
                assert!((body.bounds().max - before.max).length() < 1e-2);
            })
            .expect("valid");
        }
    }
}

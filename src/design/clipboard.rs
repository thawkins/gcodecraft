//! Shapes that were cut or copied, pasting them, and turning several shapes together.
//!
//! What is copied belongs to the program and not to the system: other programs can't read
//! shapes.

use super::body::Body;
use super::sketch::Vec2;
use super::{BodyId, Design};
use crate::geometry::{Bounds, Vec3};

/// How far beside the shapes their copies go, in mm.
const BESIDE: Vec3 = Vec3::new(10.0, 10.0, 0.0);

/// Shapes that were cut or copied.
#[derive(Clone, Debug, Default)]
pub struct Clipboard {
    /// A design with only these shapes, where they were.
    shapes: Design,
}

impl Clipboard {
    pub fn is_empty(&self) -> bool {
        self.shapes.bodies.is_empty()
    }

    /// The names of the shapes, one on each line.
    pub fn names(&self) -> String {
        let names: Vec<&str> = self.shapes.bodies.iter().map(Body::title).collect();
        names.join("\n")
    }
}

/// The box around these bodies.
fn around<'a>(bodies: impl Iterator<Item = &'a Body>) -> Bounds {
    Bounds::of(bodies.map(Body::bounds).flat_map(|b| [b.min, b.max]))
}

impl Design {
    /// Copies of these bodies, with the bundles that are among them as a whole.
    pub fn copy(&self, ids: &[BodyId]) -> Clipboard {
        Clipboard {
            shapes: self.excerpt(ids),
        }
    }

    /// Adds what was copied to the active plate and returns the new ids. The copies' common
    /// middle goes to `middle`, as high as it was; without one, they go 10 mm to the right
    /// and back.
    pub fn paste(&mut self, from: &Clipboard, middle: Option<Vec2>) -> Vec<BodyId> {
        if from.is_empty() {
            return Vec::new();
        }
        let shift = middle.map_or(BESIDE, |to| {
            let now = around(from.shapes.bodies.iter()).center();
            Vec3::new(to.x as f32 - now.x, to.y as f32 - now.y, 0.0)
        });
        self.insert_moved(from.shapes.clone(), shift)
    }

    /// Turns these bodies about the upright line through the middle of the box around them.
    pub fn turn_together(&mut self, ids: &[BodyId], degrees: f32) {
        let middle = around(ids.iter().filter_map(|id| self.body(*id))).center();
        for id in ids {
            if let Some(body) = self.body_mut(*id) {
                body.turn_about(middle, degrees);
            }
        }
    }
}

impl Body {
    /// Turns it about the upright line through `middle`.
    pub fn turn_about(&mut self, middle: Vec3, degrees: f32) {
        let turn = Vec3::new(0.0, 0.0, degrees);
        self.position = middle + (self.position - middle).turned(turn);
        // Angles can be typed up to 360 degrees; adding 0 makes 0 of -0.
        self.rotation.z = (self.rotation.z + degrees) % 360.0 + 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::super::primitive::Primitive;
    use super::super::snap::Axis;
    use super::super::BodyId;
    use super::*;

    /// Two boxes at these places, in a bundle.
    fn two_boxes(places: [Vec3; 2]) -> (Design, Vec<BodyId>) {
        let mut design = Design::default();
        let ids: Vec<BodyId> = places
            .into_iter()
            .map(|place| {
                let shape = Primitive::Box {
                    x: 30.0,
                    y: 20.0,
                    z: 10.0,
                };
                let id = design.add_primitive(shape);
                design.body_mut(id).expect("the box").position = place;
                id
            })
            .collect();
        design.bundle(&ids).expect("a bundle");
        (design, ids)
    }

    fn middle(design: &Design, ids: &[BodyId]) -> Vec3 {
        around(ids.iter().filter_map(|id| design.body(*id))).center()
    }

    const PLACES: [Vec3; 2] = [Vec3::new(-20.0, 0.0, 5.0), Vec3::new(40.0, 10.0, 25.0)];

    #[test]
    fn test_paste_makes_new_ids_and_bundles() {
        let (mut design, ids) = two_boxes(PLACES);
        let held = design.copy(&ids);
        let first = design.paste(&held, None);
        let second = design.paste(&held, None);
        let mut all = [ids, first.clone(), second].concat();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), 6);
        assert_eq!(design.bundles.len(), 3);
        assert_eq!(design.together_with(first[0]), first);
        for (copy, place) in first.iter().zip(PLACES) {
            let at = design.body(*copy).expect("a copy").position;
            assert!((at - place - Vec3::new(10.0, 10.0, 0.0)).length() < 1e-4);
        }
        // Part of a bundle comes on its own.
        let one = design.copy(&first[..1]);
        let one = design.paste(&one, None);
        assert_eq!(design.body(one[0]).expect("a copy").bundle, None);
    }

    #[test]
    fn test_paste_goes_to_the_place() {
        let (mut design, ids) = two_boxes(PLACES);
        let held = design.copy(&ids);
        let height = middle(&design, &ids).z;
        let copies = design.paste(&held, Some(Vec2::new(33.0, -44.0)));
        let at = middle(&design, &copies);
        assert!(
            (at - Vec3::new(33.0, -44.0, height)).length() < 1e-4,
            "{at:?}"
        );
    }

    #[test]
    fn test_paste_on_another_plate() {
        let (mut design, ids) = two_boxes(PLACES);
        let held = design.copy(&ids);
        let first = design.active_plate;
        design.add_plate();
        assert_ne!(design.active_plate, first);
        let copies = design.paste(&held, None);
        for id in copies {
            assert_eq!(design.body(id).expect("a copy").plate, design.active_plate);
        }
    }

    #[test]
    fn test_turn_about_the_common_middle() {
        let (mut design, ids) = two_boxes([Vec3::new(-30.0, 7.0, 5.0), Vec3::new(50.0, 7.0, 5.0)]);
        design.turn_together(&ids, 90.0);
        for (id, y) in ids.iter().zip([-33.0, 47.0]) {
            let body = design.body(*id).expect("a box");
            assert!((body.position - Vec3::new(10.0, y, 5.0)).length() < 1e-3);
            assert_eq!(Axis::Z.of(body.rotation), 90.0);
        }
        // Around and around, the angle stays one that can be typed.
        (0..7).for_each(|_| design.turn_together(&ids, 90.0));
        let body = design.body(ids[0]).expect("a box");
        assert!(body.rotation.z.abs() <= 360.0);
        assert!((body.position - Vec3::new(-30.0, 7.0, 5.0)).length() < 1e-3);
    }
}

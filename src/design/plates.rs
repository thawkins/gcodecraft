//! The design's plates: adding and removing them, moving bodies between them, and laying
//! bodies out on as many as they need.

use super::notes::Anchor;
use super::{BodyId, BundleId, Design, Plate, PlateId};
use crate::geometry::{Bounds, Vec3};
use std::collections::HashMap;

/// Between bodies laid out on a plate, in mm.
const GAP: f32 = 5.0;
/// Left free along the plate's edges.
const MARGIN: f32 = 5.0;

/// Bodies that are laid out as one.
struct Block {
    ids: Vec<BodyId>,
    bundle: Option<BundleId>,
    around: Bounds,
}

/// A place on the plate, from its left and its back edge.
#[derive(Clone, Copy)]
struct Spot {
    x: f32,
    y: f32,
    wide: f32,
    deep: f32,
}

impl Spot {
    /// Whether the other one is nearer than the gap.
    fn meets(&self, other: &Self) -> bool {
        let near = |a: f32, long: f32, b: f32, other: f32| {
            a < b + other + GAP - 1e-3 && b < a + long + GAP - 1e-3
        };
        near(self.x, self.wide, other.x, other.wide) && near(self.y, self.deep, other.y, other.deep)
    }
}

impl Design {
    /// Adds an empty plate after the others and makes it the active one.
    pub fn add_plate(&mut self) -> PlateId {
        let id = PlateId(self.take_id());
        let taken = |n: &usize| self.plates.iter().any(|p| p.name == format!("Plate {n}"));
        let number = (self.plates.len() + 1..).find(|n| !taken(n));
        let name = format!("Plate {}", number.unwrap_or_default());
        self.plates.push(Plate { id, name });
        self.active_plate = id;
        id
    }

    /// Whether nothing is on this plate.
    pub fn plate_is_empty(&self, id: PlateId) -> bool {
        self.bodies.iter().all(|b| b.plate != id)
            && self.marks.iter().all(|m| m.plate != id)
            && self.sketches.iter().all(|s| s.plate != id)
            && self.notes.iter().all(|n| match n.anchor {
                Anchor::Place { plate, .. } => plate != id,
                Anchor::Body { .. } => true,
            })
    }

    /// Removes a plate that is empty and not the only one. The one before it becomes active
    /// when it was.
    pub fn remove_plate(&mut self, id: PlateId) {
        let at = self.plates.iter().position(|p| p.id == id);
        let Some(at) = at.filter(|_| self.plates.len() > 1 && self.plate_is_empty(id)) else {
            return;
        };
        self.plates.remove(at);
        if self.active_plate == id {
            self.active_plate = self.plates[at.saturating_sub(1)].id;
        }
    }

    /// Moves these bodies, and those bundled with them, to the same place on another plate.
    pub fn put_on_plate(&mut self, ids: &[BodyId], plate: PlateId) {
        let bundles: Vec<BundleId> = ids.iter().filter_map(|id| self.body(*id)?.bundle).collect();
        for body in &mut self.bodies {
            if ids.contains(&body.id) || body.bundle.is_some_and(|b| bundles.contains(&b)) {
                body.each_mut(&mut |part| part.plate = plate);
            }
        }
    }

    /// Lays out the active plate's bodies in rows, on new plates too when they need more
    /// room than one of this size. `finished` has the boxes around their finished shapes.
    /// Locked and hidden bodies stay; bundles stay together, and holes with the solid they
    /// are in. Gives the number of plates added.
    pub fn arrange(&mut self, finished: &HashMap<BodyId, Bounds>, bed: (f32, f32)) -> usize {
        let room = (bed.0 - 2.0 * MARGIN, bed.1 - 2.0 * MARGIN);
        let (corner_x, corner_y) = (-room.0 / 2.0, room.1 / 2.0);
        let spot = |b: &Bounds| Spot {
            x: b.min.x - corner_x,
            y: corner_y - b.max.y,
            wide: b.size().x,
            deep: b.size().y,
        };
        let (mut blocks, mut taken) = self.blocks(finished, spot);
        blocks.sort_by(|a, b| b.around.size().y.total_cmp(&a.around.size().y));
        let first = self.active_plate;
        let mut plate = first;
        let mut added = 0;
        while !blocks.is_empty() {
            let is_free = taken.is_empty();
            let (mut x, mut y, mut deepest) = (0.0f32, 0.0f32, 0.0f32);
            let (mut placed, mut left) = (Vec::new(), Vec::new());
            for block in blocks {
                let size = block.around.size();
                let mut at = Spot {
                    x,
                    y,
                    wide: size.x,
                    deep: size.y,
                };
                let mut row = deepest;
                loop {
                    if let Some(there) = taken.iter().find(|t| t.meets(&at)) {
                        at.x = there.x + there.wide + GAP;
                        if at.x + at.wide <= room.0 {
                            continue;
                        }
                        // Nothing can stand beside it; it is as if the row had it.
                        row = row.max(there.y + there.deep - at.y);
                    } else if at.x == 0.0 || at.x + at.wide <= room.0 {
                        break;
                    }
                    (at.x, at.y) = (0.0, at.y + row.max(1.0) + GAP);
                    row = 0.0;
                }
                // One that is larger than the plate gets a plate of its own.
                if at.y + at.deep > room.1 && !(placed.is_empty() && taken.is_empty()) {
                    left.push(block);
                    continue;
                }
                deepest = if at.y > y { size.y } else { row.max(size.y) };
                (x, y) = (at.x + at.wide + GAP, at.y);
                placed.push((block, at));
            }
            let far =
                |of: fn(&Spot) -> f32| placed.iter().map(|(_, at)| of(at)).fold(0.0, f32::max);
            // In the middle of the plate, if nothing stands on it already.
            let (across, down) = if is_free {
                let (wide, deep) = (far(|s| s.x + s.wide), far(|s| s.y + s.deep));
                ((room.0 - wide) / 2.0, (room.1 - deep) / 2.0)
            } else {
                (0.0, 0.0)
            };
            for (block, at) in placed {
                let to = Vec3::new(corner_x + at.x + across, corner_y - at.y - down, 0.0);
                let (min, max) = (block.around.min, block.around.max);
                let by = to - Vec3::new(min.x, max.y, 0.0);
                self.put_on_plate(&block.ids, plate);
                for id in block.ids {
                    if let Some(body) = self.body_mut(id) {
                        body.position = body.position + by;
                    }
                }
            }
            blocks = left;
            taken.clear();
            if !blocks.is_empty() {
                plate = self.add_plate();
                added += 1;
            }
        }
        self.active_plate = first;
        added
    }

    /// The active plate's bodies in blocks that belong together, and the places of those
    /// that stay.
    fn blocks(
        &self,
        finished: &HashMap<BodyId, Bounds>,
        spot: impl Fn(&Bounds) -> Spot,
    ) -> (Vec<Block>, Vec<Spot>) {
        let fixed = |bundle: BundleId| {
            self.bodies
                .iter()
                .any(|b| b.bundle == Some(bundle) && b.locked)
        };
        let (mut blocks, mut taken): (Vec<Block>, Vec<Spot>) = (Vec::new(), Vec::new());
        let here = self
            .bodies
            .iter()
            .filter(|b| b.plate == self.active_plate && b.visible);
        // Holes come last, when the solids they are in are known.
        let (holes, solids): (Vec<_>, Vec<_>) = here.partition(|b| b.hole);
        for body in solids.into_iter().chain(holes) {
            let Some(bounds) = finished.get(&body.id).copied() else {
                continue;
            };
            if body.locked || body.bundle.is_some_and(fixed) {
                if !body.hole {
                    taken.push(spot(&bounds));
                }
                continue;
            }
            let same = |b: &Block| match body.bundle {
                Some(bundle) => b.bundle == Some(bundle),
                None => body.hole && overlap(&b.around, &bounds),
            };
            match blocks.iter_mut().find(|b| same(b)) {
                Some(block) => {
                    if !body.hole {
                        let (a, b) = (block.around, bounds);
                        block.around = Bounds::of([a.min, a.max, b.min, b.max]);
                    }
                    block.ids.push(body.id);
                }
                None => blocks.push(Block {
                    ids: vec![body.id],
                    bundle: body.bundle,
                    around: bounds,
                }),
            }
        }
        (blocks, taken)
    }
}

fn overlap(a: &Bounds, b: &Bounds) -> bool {
    let along = |a0: f32, a1: f32, b0: f32, b1: f32| a0 < b1 && b0 < a1;
    along(a.min.x, a.max.x, b.min.x, b.max.x)
        && along(a.min.y, a.max.y, b.min.y, b.max.y)
        && along(a.min.z, a.max.z, b.min.z, b.max.z)
}

#[cfg(test)]
mod tests {
    use super::super::file;
    use super::super::primitive::Primitive;
    use super::*;

    fn boxes(design: &mut Design, sizes: &[(f32, f32)]) -> Vec<BodyId> {
        let add = |(x, y): &(f32, f32)| {
            design.add_primitive(Primitive::Box {
                x: *x,
                y: *y,
                z: 10.0,
            })
        };
        sizes.iter().map(add).collect()
    }

    fn arrange(design: &mut Design, bed: f32) -> usize {
        let bounds = design.bodies.iter().map(|b| (b.id, b.bounds())).collect();
        design.arrange(&bounds, (bed, bed))
    }

    /// Checks that bodies on the same plate are apart and on the plate.
    fn check(design: &Design, bed: f32) {
        for (i, a) in design.bodies.iter().enumerate() {
            let (min, max) = (a.bounds().min, a.bounds().max);
            assert!(min.x >= -bed / 2.0 && max.x <= bed / 2.0, "{}", a.id);
            assert!(min.y >= -bed / 2.0 && max.y <= bed / 2.0, "{}", a.id);
            for b in design.bodies[..i].iter().filter(|b| b.plate == a.plate) {
                assert!(!overlap(&a.bounds(), &b.bounds()), "{} and {}", a.id, b.id);
            }
        }
    }

    #[test]
    fn test_plates_are_added_named_and_removed() {
        let mut d = Design::default();
        let first = d.active_plate;
        let second = d.add_plate();
        assert_eq!(
            (d.plates[1].name.as_str(), d.active_plate),
            ("Plate 2", second)
        );
        let id = boxes(&mut d, &[(10.0, 10.0)])[0];
        assert_eq!(d.body(id).expect("a box").plate, second);
        d.remove_plate(second);
        assert_eq!(d.plates.len(), 2, "it is not empty");
        d.put_on_plate(&[id], first);
        d.remove_plate(second);
        assert_eq!((d.plates.len(), d.active_plate), (1, first));
        d.put_on_plate(&[id], first);
        d.remove_plate(first);
        assert_eq!(d.plates.len(), 1, "the only one stays");
        d.validate().expect("valid");
    }

    #[test]
    fn test_plates_come_back_from_the_file() {
        let mut d = Design::default();
        boxes(&mut d, &[(10.0, 10.0)]);
        d.add_plate();
        d.plates[1].name = "Lids".into();
        boxes(&mut d, &[(20.0, 10.0)]);
        let back = file::from_json(&file::to_json(&d)).expect("a design");
        assert_eq!(
            (&back.plates, back.active_plate),
            (&d.plates, d.active_plate)
        );
        assert_eq!(back.bodies, d.bodies);
    }

    #[test]
    fn test_arranging_adds_plates_as_needed() {
        let mut d = Design::default();
        boxes(&mut d, &[(30.0, 30.0); 9]);
        assert_eq!(arrange(&mut d, 120.0), 0);
        check(&d, 120.0);
        boxes(&mut d, &[(30.0, 30.0); 11]);
        assert_eq!(arrange(&mut d, 120.0), 2);
        check(&d, 120.0);
        let count = |i: usize| {
            d.bodies
                .iter()
                .filter(|b| b.plate == d.plates[i].id)
                .count()
        };
        assert_eq!([0, 1, 2].map(count), [9, 9, 2]);
        assert_eq!(d.active_plate, d.plates[0].id);
        // One too large for the plate still comes to an end.
        let mut d = Design::default();
        boxes(&mut d, &[(300.0, 300.0), (10.0, 10.0)]);
        assert_eq!(arrange(&mut d, 120.0), 1);
    }

    #[test]
    fn test_arranging_leaves_locked_ones_and_keeps_together_what_belongs() {
        let mut d = Design::default();
        let ids = boxes(
            &mut d,
            &[
                (40.0, 40.0),
                (30.0, 30.0),
                (30.0, 30.0),
                (10.0, 10.0),
                (30.0, 20.0),
            ],
        );
        d.body_mut(ids[0]).expect("a box").locked = true;
        d.body_mut(ids[3]).expect("a box").hole = true;
        d.body_mut(ids[2]).expect("a box").position.x = 100.0;
        d.body_mut(ids[3]).expect("a box").position.x = 105.0;
        assert_eq!(arrange(&mut d, 120.0), 0);
        let at = |i: usize| d.body(ids[i]).expect("a box").position;
        assert_eq!(at(0), Vec3::new(0.0, 0.0, 5.0));
        assert_eq!(at(3).x - at(2).x, 5.0);
        d.bodies.retain(|b| b.id != ids[3]);
        check(&d, 120.0);
    }
}

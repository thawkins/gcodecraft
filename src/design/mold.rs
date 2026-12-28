//! Makes the two halves of a mold around a shape. Each half is a group with the shape in it
//! as a hole, so everything about it can still be changed.

use super::body::Body;
use super::group::{combine, GroupOp};
use super::primitive::Primitive;
use super::{BodyId, Design};
use crate::geometry::{Bounds, Vec3};

/// How a mold is made, in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoldSize {
    /// Around the shape.
    pub wall: f32,
    /// Between a pin and its hole.
    pub gap: f32,
    /// How wide the hole to pour through is.
    pub pour: f32,
}

impl Design {
    /// Makes a mold around a body, whose finished shape lies in `around`, and gives its two
    /// halves. They are divided at the shape's middle height and lie open side up beside
    /// it. The body stays.
    pub fn mold(
        &mut self,
        id: BodyId,
        around: &Bounds,
        size: MoldSize,
    ) -> Result<Vec<BodyId>, String> {
        const PIN: f32 = 3.0;
        const PIN_TIP: f32 = 2.0;
        const APART: f32 = 5.0;
        if size.wall < 2.0 * PIN + 2.0 {
            return Err("The mold's wall is too thin for its pins.".into());
        }
        let mut design = self.clone();
        let (middle, inside) = (around.center(), around.size());
        let wide =
            Vec3::new(inside.x, inside.y, 0.0) + Vec3::new(1.0, 1.0, 0.0) * (2.0 * size.wall);
        let half = inside.z / 2.0 + size.wall;
        let corner = wide * 0.5 - Vec3::new(1.0, 1.0, 0.0) * (size.wall / 2.0);
        let mut halves = Vec::new();
        for upper in [false, true] {
            let up = if upper { 1.0 } else { -1.0 };
            let copy = design.duplicate(&[id]).pop();
            let copy = copy.ok_or("There is nothing to make a mold of.")?;
            if let Some(body) = design.body_mut(copy) {
                body.hole = true;
                body.locked = false;
            }
            let mut ids = vec![copy];
            let mut add = |name: &str, shape: Primitive, at: Vec3, hole: bool| {
                let id = design.add_primitive(shape);
                if let Some(body) = design.body_mut(id) {
                    body.name = name.into();
                    body.rotation = Vec3::default();
                    body.position = at;
                    body.hole = hole;
                }
                ids.push(id);
            };
            let block = Primitive::Box {
                x: wide.x,
                y: wide.y,
                z: half,
            };
            let at = middle + Vec3::new(0.0, 0.0, up * half / 2.0);
            add("Block", block, at, false);
            // Pins in the lower half, two of them so that it goes on in one way only.
            let more = if upper { size.gap } else { 0.0 };
            for (i, side) in [-1.0, 1.0].into_iter().enumerate() {
                let pin = Primitive::Cone {
                    bottom: PIN + more,
                    top: PIN_TIP + more,
                    height: PIN + more,
                };
                // One is further in, which tells front from back.
                let shift = Vec3::new(0.0, -side * i as f32 * (PIN * 2.0), 0.0);
                let at = middle + corner * side + shift;
                add(
                    "Pin",
                    pin,
                    at + Vec3::new(0.0, 0.0, (PIN + more) / 2.0),
                    upper,
                );
            }
            if upper && size.pour > 0.0 {
                let long = size.wall + inside.z / 2.0;
                let pour = Primitive::Cone {
                    bottom: size.pour / 2.0,
                    top: size.pour,
                    height: long + 1.0,
                };
                let at = middle + Vec3::new(0.0, 0.0, (long + 1.0) / 2.0);
                add("Pouring hole", pour, at, true);
            }
            let bodies: Vec<Body> = ids
                .iter()
                .filter_map(|id| design.body(*id).cloned())
                .collect();
            let made = combine(GroupOp::Join, &bodies)?;
            let group = design.group(&ids, made);
            let group = group.ok_or("There is nothing to make a mold of.")?;
            if let Some(body) = design.body_mut(group) {
                body.name = if upper {
                    "Mold, upper half"
                } else {
                    "Mold, lower half"
                }
                .into();
                body.bundle = None;
                if upper {
                    body.turn_to(Vec3::new(180.0, 0.0, 0.0));
                }
                let now = body.bounds();
                let places = if upper { wide.x + APART } else { 0.0 };
                let left = around.max.x + APART + places;
                body.position.x += left - now.min.x;
                body.position.z -= now.min.z;
            }
            halves.push(group);
        }
        *self = design;
        Ok(halves)
    }
}

#[cfg(test)]
mod tests {
    use super::super::kernel::Kernel;
    use super::super::DesignDoc;
    use super::*;

    const SIZE: MoldSize = MoldSize {
        wall: 8.0,
        gap: 0.2,
        pour: 0.0,
    };

    #[test]
    fn test_two_halves_close_around_the_shape() {
        let mut doc = DesignDoc::default();
        let made = doc.edit(|d| {
            let id = d.add_primitive(Primitive::Sphere { radius: 10.0 });
            let around = d.body(id).expect("a body").bounds();
            d.mold(id, &around, SIZE)
        });
        let halves = made.expect("a design").expect("a mold");
        let [lower, upper] = [0, 1].map(|i| {
            let body = doc.design().body(halves[i]).expect("a half");
            assert!(body.bounds().min.z.abs() < 1e-3);
            body.solid().expect("a solid")
        });
        let block = 36.0f64 * 36.0 * 18.0;
        let ball = doc.design().bodies[0].solid().expect("a ball").volume() / 2.0;
        let pin = std::f64::consts::PI * 3.0 / 3.0 * (9.0 + 6.0 + 4.0);
        assert!((lower.volume() - (block - ball + 2.0 * pin)).abs() < 3.0);
        assert!(upper.volume() < block - ball - 2.0 * pin);
        // Turned over and put on, nothing is in the same place.
        let far = |s: &super::super::kernel::RustManifold| s.to_mesh().bounds();
        let (a, b) = (far(&lower), far(&upper));
        let turned = upper.rotated(180.0, 0.0, 0.0);
        let now = far(&turned);
        let by = Vec3::new(a.min.x, a.min.y, 18.0) - now.min;
        let on = turned.moved(by.x.into(), by.y.into(), by.z.into());
        assert!(lower.intersection(&on).volume() < 0.5);
        assert!(b.min.x > a.max.x);
        // Turned round, the pins miss their holes.
        let c = far(&on).center();
        let round = on
            .moved((-c.x).into(), (-c.y).into(), 0.0)
            .rotated(0.0, 0.0, 180.0);
        let round = round.moved(c.x.into(), c.y.into(), 0.0);
        assert!(lower.intersection(&round).volume() > 1.0);
    }

    #[test]
    fn test_a_thin_wall_is_refused_and_changes_nothing() {
        let mut design = Design::default();
        let id = design.add_primitive(Primitive::Sphere { radius: 10.0 });
        let around = design.body(id).expect("a body").bounds();
        let thin = MoldSize { wall: 3.0, ..SIZE };
        assert!(design.mold(id, &around, thin).is_err());
        assert_eq!(design.bodies.len(), 1);
    }
}

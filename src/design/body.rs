//! One body of a design: its shape, where it is, and how it is shown.

use super::primitive::{within, Primitive, MAX_SIZE_MM};
use super::{BodyId, GroupId, PlateId};
use crate::geometry::Vec3;

/// The colour of a new body.
const NEW_BODY_COLOUR: [u8; 3] = [0x4a, 0x90, 0xe2];

/// What a body is made of.
#[derive(Clone, Debug, PartialEq)]
pub enum BodyKind {
    Primitive(Primitive),
}

/// One body.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub id: BodyId,
    pub name: String,
    /// The plate it stands on.
    pub plate: PlateId,
    pub kind: BodyKind,
    /// The middle of the shape, in mm from the middle of the plate's surface.
    pub position: Vec3,
    /// Degrees about X, then Y, then Z.
    pub rotation: Vec3,
    /// Red, green and blue.
    pub colour: [u8; 3],
    /// Cuts its group's solids instead of adding to them.
    pub hole: bool,
    pub visible: bool,
    /// Can't be moved or changed in the view.
    pub locked: bool,
    /// The group it is in, if any.
    pub group: Option<GroupId>,
}

impl Body {
    /// A new solid body standing at the middle of `plate`, named after its shape.
    pub fn new(id: BodyId, plate: PlateId, shape: Primitive) -> Self {
        let shape = shape.clamped();
        Self {
            id,
            name: shape.label().into(),
            plate,
            position: Vec3::new(0.0, 0.0, shape.size().z / 2.0),
            kind: BodyKind::Primitive(shape),
            rotation: Vec3::default(),
            colour: NEW_BODY_COLOUR,
            hole: false,
            visible: true,
            locked: false,
            group: None,
        }
    }

    /// Brings sizes, position and turns into their allowed ranges. A number that is not
    /// finite becomes 0 for a position or turn, and the shape's smallest size for a size.
    pub fn clamp(&mut self) {
        match &mut self.kind {
            BodyKind::Primitive(shape) => *shape = shape.clamped(),
        }
        let place = |v: f32| within(v, -MAX_SIZE_MM, MAX_SIZE_MM, 0.0);
        let turn = |v: f32| if v.is_finite() { v % 360.0 } else { 0.0 };
        let (p, r) = (self.position, self.rotation);
        self.position = Vec3::new(place(p.x), place(p.y), place(p.z));
        self.rotation = Vec3::new(turn(r.x), turn(r.y), turn(r.z));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_body_stands_on_the_plate() {
        let shape = Primitive::Sphere { radius: 8.0 };
        let b = Body::new(BodyId(3), PlateId(1), shape);
        assert_eq!(b.position, Vec3::new(0.0, 0.0, 8.0));
        assert_eq!(b.name, "Sphere");
        assert!(b.visible && !b.hole && !b.locked);
    }

    #[test]
    fn test_clamp_position_rotation_and_size() {
        let shape = Primitive::Sphere { radius: 8.0 };
        let mut b = Body::new(BodyId(3), PlateId(1), shape);
        b.kind = BodyKind::Primitive(Primitive::Sphere { radius: -1.0 });
        b.position = Vec3::new(f32::INFINITY, -1e9, 5.0);
        b.rotation = Vec3::new(f32::NAN, -450.0, 359.0);
        b.clamp();
        assert_eq!(b.position, Vec3::new(0.0, -MAX_SIZE_MM, 5.0));
        assert_eq!(b.rotation, Vec3::new(0.0, -90.0, 359.0));
        let BodyKind::Primitive(shape) = b.kind;
        assert_eq!(shape, shape.clamped());
    }
}

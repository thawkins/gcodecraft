//! One body of a design: its shape, where it is, and how it is shown.

use super::feature::Feature;
use super::group::{Group, GroupOp, Surface, ALIKE};
use super::paint::Paint;
use super::parts::Part;
use super::primitive::{within, Primitive, MAX_SIZE_MM};
use super::relief::Relief;
use super::solid::{Making, SketchSolid};
use super::{BodyId, BundleId, PlateId};
use crate::geometry::{Bounds, Vec3};
use crate::model::Mesh;
use crate::overrides::Overrides;

/// The colour of a new body.
pub(super) const NEW_BODY_COLOUR: [u8; 3] = [0x4a, 0x90, 0xe2];

/// Another body that a body was made from, and is no more: one merged into it, or the group
/// it was taken out of. Prepare may still know that one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Origin {
    pub body: BodyId,
    /// How far its foot, the middle seen from above at the bottom, is from this body's.
    pub by: Vec3,
}

/// What a body is made of.
#[derive(Clone, Debug, PartialEq)]
pub enum BodyKind {
    Primitive(Primitive),
    /// A surface with nothing left to adjust but its size.
    Mesh(Surface),
    /// Other bodies made into one.
    Group(Group),
    /// Made from a sketch.
    Sketch(SketchSolid),
    /// Ready-made, such as a screw.
    Part(Part),
    /// A picture as a height map.
    Relief(Relief),
}

impl BodyKind {
    /// What to call it in lists.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Primitive(shape) => shape.label(),
            Self::Mesh(_) => "Solid",
            Self::Part(part) => part.values().sort().label,
            Self::Relief(_) => "Relief",
            Self::Sketch(solid) => solid.making().label(),
            Self::Group(group) => match group.op {
                GroupOp::Join => "Group",
                GroupOp::Intersect => "Intersection",
                GroupOp::Array(_) => "Array",
                GroupOp::Hull => "Hull",
                GroupOp::Adapter => "Adapter",
                GroupOp::Simplify(_) => "Simplify",
                GroupOp::Offset(_) => "Offset",
                GroupOp::Stretch(_) => "Stretch",
            },
        }
    }

    /// Whether it is only known as triangles, and could be made exact.
    pub fn is_inexact(&self) -> bool {
        match self {
            Self::Mesh(surface) => surface.exact().is_none(),
            Self::Part(_) => true,
            // It has far too many faces.
            Self::Relief(_) => false,
            Self::Sketch(solid) => matches!(solid.making(), Making::Hatch(_)),
            Self::Primitive(_) | Self::Group(_) => false,
        }
    }

    /// Width, depth and height before the body is turned.
    pub fn size(&self) -> Vec3 {
        match self {
            Self::Primitive(shape) => shape.size(),
            Self::Mesh(surface) => surface.size(),
            Self::Group(group) => group.size(),
            Self::Sketch(solid) => solid.size(),
            Self::Part(part) => part.size(),
            Self::Relief(relief) => relief.size(),
        }
    }

    /// The same made this size, or as close as a basic shape can be.
    pub fn with_size(&self, size: Vec3) -> Self {
        match self {
            Self::Primitive(shape) => Self::Primitive(shape.with_size(size)),
            Self::Mesh(surface) => Self::Mesh(surface.with_size(size)),
            Self::Group(group) => Self::Group(group.with_size(size)),
            Self::Sketch(solid) => Self::Sketch(solid.with_size(size)),
            Self::Part(part) => Self::Part(part.with_size(size)),
            Self::Relief(relief) => Self::Relief(relief.with_size(size)),
        }
    }

    /// The closed surface, with its middle at the origin.
    pub fn mesh(&self) -> Mesh {
        match self {
            Self::Primitive(shape) => shape.mesh(),
            Self::Mesh(surface) => surface.mesh().clone(),
            Self::Group(group) => group.mesh(),
            Self::Sketch(solid) => solid.mesh(),
            Self::Part(part) => part.mesh(),
            Self::Relief(relief) => relief.mesh(),
        }
    }

    /// The box around `mesh` once it is turned by these degrees, without making the mesh
    /// where that is large.
    pub(super) fn bounds(&self, rotation: Vec3) -> Bounds {
        match self {
            Self::Primitive(shape) => shape.mesh().bounds_when(ALIKE, rotation),
            Self::Mesh(surface) => surface.bounds_when(ALIKE, rotation),
            Self::Group(group) => group.bounds(rotation),
            Self::Sketch(solid) => solid.bounds(rotation),
            Self::Part(part) => part.bounds(rotation),
            Self::Relief(relief) => relief.bounds(rotation),
        }
    }
}

/// One body.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub id: BodyId,
    pub name: String,
    /// The plate it stands on.
    pub plate: PlateId,
    pub kind: BodyKind,
    /// Rounded edges and the like, worked into the shape in this order.
    pub features: Vec<Feature>,
    /// The middle of the shape, in mm from the middle of the plate's surface.
    pub position: Vec3,
    /// Degrees about X, then Y, then Z.
    pub rotation: Vec3,
    /// The point it turns about: 0 is the middle of the shape and 1 its side, in each of
    /// its own directions.
    pub pivot: Vec3,
    /// Red, green and blue.
    pub colour: [u8; 3],
    /// Places with another colour. Later ones cover earlier ones.
    pub paint: Vec<Paint>,
    /// Cuts its group's solids instead of adding to them.
    pub hole: bool,
    pub visible: bool,
    /// Can't be moved or changed in the view.
    pub locked: bool,
    /// The print settings it doesn't take from the plate. In a group only the group's count.
    pub print: Overrides,
    /// The bundle it is in, which a body inside a group never is.
    pub bundle: Option<BundleId>,
    /// What it was made from, so that it takes over what was set on those in Prepare.
    pub origins: Vec<Origin>,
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
            features: Vec::new(),
            rotation: Vec3::default(),
            pivot: Vec3::default(),
            colour: NEW_BODY_COLOUR,
            paint: Vec::new(),
            hole: false,
            visible: true,
            locked: false,
            print: Overrides::default(),
            bundle: None,
            origins: Vec::new(),
        }
    }

    /// Whether the other body has the same shape in the same place, whatever its name or
    /// colour.
    pub fn same_shape(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.features == other.features
            && self.position == other.position
            && self.rotation == other.rotation
    }

    /// Its name, or what it is when it has none.
    pub fn title(&self) -> &str {
        match self.name.trim() {
            "" => self.kind.label(),
            name => name,
        }
    }

    /// The point it turns about, on the plate.
    pub fn pivot_point(&self) -> Vec3 {
        let (half, p) = (self.kind.size() * 0.5, self.pivot);
        let from_middle = Vec3::new(half.x * p.x, half.y * p.y, half.z * p.z);
        self.position + from_middle.turned(self.rotation)
    }

    /// Makes it turn about this point of the plate.
    pub fn set_pivot_point(&mut self, at: Vec3) {
        let (half, from_middle) = (self.kind.size() * 0.5, at - self.position);
        let along = |x, y, z| from_middle.dot(Vec3::new(x, y, z).turned(self.rotation));
        self.pivot = Vec3::new(
            along(1.0, 0.0, 0.0) / half.x,
            along(0.0, 1.0, 0.0) / half.y,
            along(0.0, 0.0, 1.0) / half.z,
        );
    }

    /// Gives it these angles, leaving its pivot where it is.
    pub fn turn_to(&mut self, rotation: Vec3) {
        let pivot = self.pivot_point();
        self.rotation = rotation;
        self.position = self.position + (pivot - self.pivot_point());
    }

    /// Gives the shape this size about its middle, then sets the body back to the height
    /// its underside had, so that it stays on what it stands on.
    pub fn resize(&mut self, size: Vec3) {
        let underside = self.bounds().min.z;
        self.kind = self.kind.with_size(size);
        self.position.z += underside - self.bounds().min.z;
    }

    /// Brings sizes, position and turns into their allowed ranges. A number that is not
    /// finite becomes 0 for a position or turn, and the shape's smallest size for a size.
    pub fn clamp(&mut self) {
        match &mut self.kind {
            BodyKind::Primitive(shape) => *shape = shape.clamped(),
            // Kept in range whenever their size is set.
            BodyKind::Mesh(_)
            | BodyKind::Group(_)
            | BodyKind::Sketch(_)
            | BodyKind::Part(_)
            | BodyKind::Relief(_) => {}
        }
        self.features.iter_mut().for_each(Feature::clamp);
        self.clamp_paint();
        let place = |v: f32| within(v, -MAX_SIZE_MM, MAX_SIZE_MM, 0.0);
        let turn = |v: f32| if v.is_finite() { v % 360.0 } else { 0.0 };
        let (p, r, c) = (self.position, self.rotation, self.pivot);
        self.pivot = Vec3::new(place(c.x), place(c.y), place(c.z));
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
    fn test_a_resized_body_stays_on_the_plate() {
        let mut b = Body::new(BodyId(3), PlateId(1), Primitive::DEFAULTS[0]);
        b.rotation = Vec3::new(45.0, 0.0, 0.0);
        b.position.z -= b.bounds().min.z;
        b.resize(Vec3::new(20.0, 50.0, 7.0));
        assert!(b.bounds().min.z.abs() < 1e-4);
        assert_eq!(b.kind.size(), Vec3::new(20.0, 50.0, 7.0));
    }

    #[test]
    fn test_a_body_turns_about_its_pivot() {
        let mut b = Body::new(BodyId(3), PlateId(1), Primitive::DEFAULTS[0]);
        let near = |a: Vec3, b: Vec3| (a - b).length() < 1e-3;
        let corner = Vec3::new(10.0, -10.0, 0.0);
        b.set_pivot_point(corner);
        assert!(near(b.pivot, Vec3::new(1.0, -1.0, -1.0)));
        b.turn_to(Vec3::new(0.0, 0.0, 90.0));
        assert!(near(b.pivot_point(), corner));
        assert!(near(b.position, Vec3::new(0.0, -20.0, 10.0)));
        // The pivot stays at the corner of the shape when that is sized or mirrored.
        b.resize(Vec3::new(40.0, 20.0, 20.0));
        assert!(near(b.pivot, Vec3::new(1.0, -1.0, -1.0)));
        let at = b.pivot_point();
        b.mirror(0, 0.0);
        assert!(near(b.pivot_point(), Vec3::new(-at.x, at.y, at.z)));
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
        assert!(matches!(b.kind, BodyKind::Primitive(shape) if shape == shape.clamped()));
    }
}

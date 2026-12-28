//! The workplane: a flat sheet that new shapes stand on and dragged shapes slide along,
//! in place of the plate. It also describes the flat face of a body it can be put on.

use super::body::Body;
use super::primitive::{within, MAX_SIZE_MM};
use crate::geometry::{Bounds, Vec3};
use crate::model::{coplanar_triangles, rotation_inside, Triangle};

/// A flat sheet in the design.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Workplane {
    /// The middle of what it was put on.
    pub base: Vec3,
    /// How far it is lifted off that, in mm.
    pub offset: f32,
    /// Degrees about X, then Y, then Z that turn the plate into it.
    pub rotation: Vec3,
}

/// The planes through the middle of the plate that a workplane can be put on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BasePlane {
    /// The plate itself.
    Plate,
    /// Upright, facing the front of the plate.
    Front,
    /// Upright, facing the right of the plate.
    Side,
}

impl BasePlane {
    pub const ALL: [Self; 3] = [Self::Plate, Self::Front, Self::Side];

    /// What to call it in the window.
    pub fn label(self) -> &'static str {
        match self {
            Self::Plate => "Plate",
            Self::Front => "Front",
            Self::Side => "Side",
        }
    }

    fn normal(self) -> Vec3 {
        match self {
            Self::Plate => Vec3::new(0.0, 0.0, 1.0),
            Self::Front => Vec3::new(0.0, -1.0, 0.0),
            Self::Side => Vec3::new(1.0, 0.0, 0.0),
        }
    }
}

impl From<BasePlane> for Workplane {
    fn from(plane: BasePlane) -> Self {
        Self::facing(Vec3::default(), plane.normal())
    }
}

impl Workplane {
    /// The workplane through `base` whose upper side faces `normal`. Its X direction is
    /// level, and its Y direction runs uphill where it slopes.
    pub fn facing(base: Vec3, normal: Vec3) -> Self {
        let level = normal.x.hypot(normal.y);
        let lean = level.atan2(normal.z).to_degrees();
        let heading = if level < 1e-5 {
            0.0
        } else {
            normal.x.atan2(-normal.y).to_degrees()
        };
        Self {
            base,
            offset: 0.0,
            rotation: Vec3::new(lean, 0.0, heading),
        }
    }

    /// The direction its upper side faces.
    pub fn normal(&self) -> Vec3 {
        self.axis(2)
    }

    /// Its own X (0), Y (1) or Z (2) direction on the plate.
    pub fn axis(&self, i: usize) -> Vec3 {
        let axis = [
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
        ];
        axis[i].turned(self.rotation)
    }

    /// Where a point of the plate goes when the plate is turned into this workplane.
    pub fn point(&self, on_plate: Vec3) -> Vec3 {
        self.base + self.normal() * self.offset + on_plate.turned(self.rotation)
    }

    /// Moves a body that is placed on the plate to the same place on this workplane.
    pub fn place(&self, body: &mut Body) {
        body.position = self.point(body.position);
        body.rotation = rotation_inside(self.rotation, body.rotation);
    }

    /// Brings its numbers into their allowed ranges; one that is not finite becomes 0.
    pub fn clamp(&mut self) {
        let place = |v: f32| within(v, -MAX_SIZE_MM, MAX_SIZE_MM, 0.0);
        let turn = |v: f32| if v.is_finite() { v % 360.0 } else { 0.0 };
        let (b, r) = (self.base, self.rotation);
        self.base = Vec3::new(place(b.x), place(b.y), place(b.z));
        self.offset = place(self.offset);
        self.rotation = Vec3::new(turn(r.x), turn(r.y), turn(r.z));
    }
}

/// A flat face of a finished shape, in plate coordinates.
#[derive(Clone, Debug)]
pub struct Face {
    pub triangles: Vec<Triangle>,
    /// The direction it faces, away from the shape.
    pub normal: Vec3,
    pub middle: Vec3,
}

impl Face {
    /// The flat face that a shape's triangle is part of.
    pub fn of(shape: &[Triangle], triangle: usize) -> Option<Self> {
        let faces = coplanar_triangles(shape, triangle);
        let triangles: Vec<Triangle> = faces.iter().map(|&i| shape[i]).collect();
        let [a, b, c] = *shape.get(triangle)?;
        let normal = (b - a).cross(c - a).normalized();
        let middle = Bounds::of(triangles.iter().flatten().copied()).center();
        // The middle of the box around a sloping face is on it only nearly.
        let middle = middle + normal * (a - middle).dot(normal);
        (!triangles.is_empty()).then_some(Self {
            triangles,
            normal,
            middle,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::primitive::Primitive;
    use super::super::Design;
    use super::*;

    fn near(a: Vec3, b: Vec3) -> bool {
        (a - b).length() < 1e-3
    }

    #[test]
    fn test_a_workplane_faces_the_way_it_was_told() {
        for normal in [
            Vec3::new(0.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, -1.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(-0.6, 0.0, 0.8),
            Vec3::new(1.0, -2.0, 0.5).normalized(),
        ] {
            let plane = Workplane::facing(Vec3::default(), normal);
            assert!(near(plane.normal(), normal), "{normal:?}");
            assert!(plane.point(Vec3::new(1.0, 0.0, 0.0)).z.abs() < 1e-4);
        }
    }

    #[test]
    fn test_a_new_shape_stands_on_the_workplane() {
        let mut design = Design::default();
        let mut plane = Workplane::from(BasePlane::Front);
        plane.base = Vec3::new(5.0, -10.0, 30.0);
        plane.offset = 2.0;
        design.workplane = Some(plane);
        let shape = Primitive::Cylinder {
            radius: 4.0,
            height: 10.0,
            sides: 32,
        };
        let id = design.add_primitive(shape);
        let bounds = design.body(id).expect("the body").bounds();
        // It sticks out to the front from 12 mm in front of the plate's middle.
        assert!((bounds.max.y + 12.0).abs() < 1e-3, "{bounds:?}");
        assert!((bounds.min.y + 22.0).abs() < 1e-3, "{bounds:?}");
        assert!(near(bounds.center(), Vec3::new(5.0, -17.0, 30.0)));
    }

    #[test]
    fn test_a_face_is_found_from_one_of_its_triangles() {
        let mut design = Design::default();
        let id = design.add_primitive(Primitive::Wedge {
            x: 20.0,
            y: 20.0,
            z: 20.0,
        });
        let body = design.body_mut(id).expect("the body");
        body.position.x = 40.0;
        let mesh = body.placed_mesh();
        let slope = (0..mesh.triangles().len())
            .filter_map(|i| Face::of(mesh.triangles(), i))
            .find(|f| f.normal.z > 0.1 && f.normal.z < 0.9)
            .expect("a sloping face");
        assert_eq!(slope.triangles.len(), 2);
        assert!(near(slope.middle, Vec3::new(40.0, 0.0, 10.0)));
        assert!(Face::of(mesh.triangles(), 9999).is_none());
    }

    #[test]
    fn test_clamp() {
        let mut plane = Workplane::from(BasePlane::Side);
        plane.base.x = f32::NAN;
        plane.offset = 1e9;
        plane.rotation.z = 450.0;
        plane.clamp();
        assert_eq!((plane.base.x, plane.offset), (0.0, MAX_SIZE_MM));
        assert_eq!(plane.rotation.z, 90.0);
    }
}

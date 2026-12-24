//! The basic shapes a body can be: their measurements, and the ranges those are kept in.

use crate::geometry::Vec3;
use crate::model::Mesh;
use std::f32::consts::{PI, TAU};

/// The smallest size of a shape, in mm.
pub const MIN_SIZE_MM: f32 = 0.01;
/// The largest size of a shape, and the farthest it can be placed, in mm.
pub const MAX_SIZE_MM: f32 = 100_000.0;
/// The fewest and most flat sides a round or many-sided shape can have.
pub const SIDES: std::ops::RangeInclusive<u32> = 3..=256;
/// The flat sides standing in for a circle on shapes without a side count of their own.
pub(super) const ROUND_SIDES: u32 = 64;

/// A basic shape with its measurements in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Primitive {
    Box {
        x: f32,
        y: f32,
        z: f32,
    },
    Cylinder {
        radius: f32,
        height: f32,
        sides: u32,
    },
    /// Either radius can be 0 for a point, but not both.
    Cone {
        bottom: f32,
        top: f32,
        height: f32,
    },
    Sphere {
        radius: f32,
    },
    Tube {
        outer: f32,
        inner: f32,
        height: f32,
    },
    /// A ring: `outer` is its whole radius, `tube` the radius of the ring's thickness.
    Torus {
        outer: f32,
        tube: f32,
    },
    /// A ramp: full height along the back, none along the front.
    Wedge {
        x: f32,
        y: f32,
        z: f32,
    },
    /// `radius` runs from the middle to a corner.
    Prism {
        radius: f32,
        sides: u32,
        height: f32,
    },
    /// Like a prism, but coming to a point.
    Pyramid {
        radius: f32,
        sides: u32,
        height: f32,
    },
}

/// `v` kept between `min` and `max`, or `fallback` when it is not a finite number.
pub(super) fn within(v: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if v.is_finite() {
        v.clamp(min, max)
    } else {
        fallback
    }
}

/// A length, at least `min` and at most the largest size.
fn length(v: f32, min: f32) -> f32 {
    within(v, min, MAX_SIZE_MM, min)
}

/// A radius: at least `min`, at most half the largest size.
fn radius(v: f32, min: f32) -> f32 {
    within(v, min, MAX_SIZE_MM / 2.0, min)
}

impl Primitive {
    /// One of each shape, at the size a new one gets.
    pub const DEFAULTS: [Self; 9] = [
        Self::Box {
            x: 20.0,
            y: 20.0,
            z: 20.0,
        },
        Self::Cylinder {
            radius: 10.0,
            height: 20.0,
            sides: ROUND_SIDES,
        },
        Self::Cone {
            bottom: 10.0,
            top: 0.0,
            height: 20.0,
        },
        Self::Sphere { radius: 10.0 },
        Self::Tube {
            outer: 10.0,
            inner: 7.0,
            height: 20.0,
        },
        Self::Torus {
            outer: 15.0,
            tube: 4.0,
        },
        Self::Wedge {
            x: 20.0,
            y: 20.0,
            z: 20.0,
        },
        Self::Prism {
            radius: 10.0,
            sides: 6,
            height: 20.0,
        },
        Self::Pyramid {
            radius: 14.0,
            sides: 4,
            height: 20.0,
        },
    ];

    /// The shape's name, as shown in lists.
    pub fn label(self) -> &'static str {
        match self {
            Self::Box { .. } => "Box",
            Self::Cylinder { .. } => "Cylinder",
            Self::Cone { .. } => "Cone",
            Self::Sphere { .. } => "Sphere",
            Self::Tube { .. } => "Tube",
            Self::Torus { .. } => "Torus",
            Self::Wedge { .. } => "Wedge",
            Self::Prism { .. } => "Prism",
            Self::Pyramid { .. } => "Pyramid",
        }
    }

    /// The same shape with every measurement in its allowed range, and with a tube's hole
    /// and a ring's thickness smaller than the shape around them.
    pub fn clamped(self) -> Self {
        let len = |v| length(v, MIN_SIZE_MM);
        let rad = |v| radius(v, MIN_SIZE_MM);
        let count = |n: u32| n.clamp(*SIDES.start(), *SIDES.end());
        match self {
            Self::Box { x, y, z } => Self::Box {
                x: len(x),
                y: len(y),
                z: len(z),
            },
            Self::Cylinder {
                radius,
                height,
                sides,
            } => Self::Cylinder {
                radius: rad(radius),
                height: len(height),
                sides: count(sides),
            },
            Self::Cone {
                bottom,
                top,
                height,
            } => {
                let top = radius(top, 0.0);
                // The bottom may only be a point when the top is not one.
                let least = if top < MIN_SIZE_MM { MIN_SIZE_MM } else { 0.0 };
                Self::Cone {
                    bottom: radius(bottom, least),
                    top,
                    height: len(height),
                }
            }
            Self::Sphere { radius } => Self::Sphere {
                radius: rad(radius),
            },
            Self::Tube {
                outer,
                inner,
                height,
            } => {
                let outer = radius(outer, 2.0 * MIN_SIZE_MM);
                Self::Tube {
                    outer,
                    inner: rad(inner).min(outer - MIN_SIZE_MM),
                    height: len(height),
                }
            }
            Self::Torus { outer, tube } => {
                let outer = radius(outer, 4.0 * MIN_SIZE_MM);
                Self::Torus {
                    outer,
                    // Leaves a hole through the middle.
                    tube: rad(tube).min((outer - MIN_SIZE_MM) / 2.0),
                }
            }
            Self::Wedge { x, y, z } => Self::Wedge {
                x: len(x),
                y: len(y),
                z: len(z),
            },
            Self::Prism {
                radius,
                sides,
                height,
            } => Self::Prism {
                radius: rad(radius),
                sides: count(sides),
                height: len(height),
            },
            Self::Pyramid {
                radius,
                sides,
                height,
            } => Self::Pyramid {
                radius: rad(radius),
                sides: count(sides),
                height: len(height),
            },
        }
    }

    /// Width, depth and height of the space the shape is measured in. Round and
    /// many-sided shapes count as their full circle, so flat sides may stop just short.
    pub fn size(self) -> Vec3 {
        let round = |r: f32, height: f32| Vec3::new(2.0 * r, 2.0 * r, height);
        match self {
            Self::Box { x, y, z } | Self::Wedge { x, y, z } => Vec3::new(x, y, z),
            Self::Cylinder { radius, height, .. }
            | Self::Prism { radius, height, .. }
            | Self::Pyramid { radius, height, .. } => round(radius, height),
            Self::Cone {
                bottom,
                top,
                height,
            } => round(bottom.max(top), height),
            Self::Sphere { radius } => round(radius, 2.0 * radius),
            Self::Tube { outer, height, .. } => round(outer, height),
            Self::Torus { outer, tube } => round(outer, 2.0 * tube),
        }
    }
}

/// A measurement of a shape, to change.
#[derive(Debug)]
pub enum Measure<'a> {
    /// In mm.
    Length(&'a mut f32),
    Sides(&'a mut u32),
}

impl Primitive {
    /// The measurements that the shape's size in X, Y and Z does not give, with names.
    pub fn other_measures(&mut self) -> Vec<(&'static str, Measure<'_>)> {
        match self {
            Self::Box { .. } | Self::Wedge { .. } | Self::Sphere { .. } => Vec::new(),
            Self::Cylinder { sides, .. }
            | Self::Prism { sides, .. }
            | Self::Pyramid { sides, .. } => vec![("Sides", Measure::Sides(sides))],
            Self::Cone { bottom, top, .. } => vec![
                ("Bottom radius", Measure::Length(bottom)),
                ("Top radius", Measure::Length(top)),
            ],
            Self::Tube { inner, .. } => vec![("Inner radius", Measure::Length(inner))],
            Self::Torus { tube, .. } => vec![("Ring radius", Measure::Length(tube))],
        }
    }

    /// The shape made as close to this size as it can be. A shape as wide as it is deep
    /// stays so: it follows whichever of the two changed more, and a ball follows the
    /// largest change of all.
    pub fn with_size(self, size: Vec3) -> Self {
        let now = self.size();
        let by = Vec3::new(size.x / now.x, size.y / now.y, size.z / now.z);
        let larger = |a: f32, b: f32| {
            if (b - 1.0).abs() > (a - 1.0).abs() {
                b
            } else {
                a
            }
        };
        let across = larger(by.x, by.y);
        match self {
            Self::Box { .. } => Self::Box {
                x: size.x,
                y: size.y,
                z: size.z,
            },
            Self::Wedge { .. } => Self::Wedge {
                x: size.x,
                y: size.y,
                z: size.z,
            },
            Self::Cylinder { radius, sides, .. } => Self::Cylinder {
                radius: radius * across,
                height: size.z,
                sides,
            },
            Self::Cone { bottom, top, .. } => Self::Cone {
                bottom: bottom * across,
                top: top * across,
                height: size.z,
            },
            Self::Sphere { radius } => Self::Sphere {
                radius: radius * larger(across, by.z),
            },
            Self::Tube { outer, inner, .. } => Self::Tube {
                outer: outer * across,
                inner: inner * across,
                height: size.z,
            },
            Self::Torus { outer, tube } => Self::Torus {
                outer: outer * across,
                tube: tube * by.z,
            },
            Self::Prism { radius, sides, .. } => Self::Prism {
                radius: radius * across,
                sides,
                height: size.z,
            },
            Self::Pyramid { radius, sides, .. } => Self::Pyramid {
                radius: radius * across,
                sides,
                height: size.z,
            },
        }
        .clamped()
    }

    /// The direction (0 = X, 1 = Y) in which the shape is its own mirror image.
    pub fn mirror_axis(self) -> usize {
        // A round shape's corners start at the right, so it has one to match every other
        // front to back, but with an odd number of sides not left to right.
        match self {
            Self::Wedge { .. } => 0,
            Self::Box { .. }
            | Self::Cylinder { .. }
            | Self::Cone { .. }
            | Self::Sphere { .. }
            | Self::Tube { .. }
            | Self::Torus { .. }
            | Self::Prism { .. }
            | Self::Pyramid { .. } => 1,
        }
    }

    /// Whether the shape, stretched by these uneven factors, is still such a shape.
    pub fn can_stretch(self, by: Vec3) -> bool {
        match self {
            Self::Box { .. } | Self::Wedge { .. } => true,
            Self::Cylinder { .. }
            | Self::Cone { .. }
            | Self::Tube { .. }
            | Self::Prism { .. }
            | Self::Pyramid { .. } => by.x == by.y,
            Self::Sphere { .. } | Self::Torus { .. } => false,
        }
    }

    /// The shape's closed surface, with the middle of its height at the origin.
    pub fn mesh(self) -> Mesh {
        // From the middle of the underside, out and up, to the middle of the top.
        let solid = |bottom: f32, top: f32, height: f32, sides: u32| {
            let h = height / 2.0;
            spin(&[(0.0, -h), (bottom, -h), (top, h), (0.0, h)], sides)
        };
        match self {
            Self::Box { x, y, z } => moved(Mesh::cube(Vec3::new(x, y, z)), -z / 2.0),
            Self::Cylinder {
                radius,
                height,
                sides,
            }
            | Self::Prism {
                radius,
                sides,
                height,
            } => solid(radius, radius, height, sides),
            Self::Cone {
                bottom,
                top,
                height,
            } => solid(bottom, top, height, ROUND_SIDES),
            Self::Pyramid {
                radius,
                sides,
                height,
            } => solid(radius, 0.0, height, sides),
            Self::Sphere { radius } => {
                let steps = ROUND_SIDES / 2;
                let outline: Vec<(f32, f32)> = (0..=steps)
                    .map(|i| {
                        let up = PI * i as f32 / steps as f32;
                        // Exactly on the axis at both ends, so the ball closes.
                        let r = if i == 0 || i == steps { 0.0 } else { up.sin() };
                        (radius * r, -radius * up.cos())
                    })
                    .collect();
                spin(&outline, ROUND_SIDES)
            }
            Self::Tube {
                outer,
                inner,
                height,
            } => {
                let h = height / 2.0;
                let outline = [
                    (inner, -h),
                    (outer, -h),
                    (outer, h),
                    (inner, h),
                    (inner, -h),
                ];
                spin(&outline, ROUND_SIDES)
            }
            Self::Torus { outer, tube } => {
                let outline: Vec<(f32, f32)> = (0..=ROUND_SIDES)
                    .map(|i| {
                        let a = TAU * (i % ROUND_SIDES) as f32 / ROUND_SIDES as f32;
                        (outer - tube + tube * a.cos(), tube * a.sin())
                    })
                    .collect();
                spin(&outline, ROUND_SIDES)
            }
            Self::Wedge { x, y, z } => wedge(x / 2.0, y / 2.0, z / 2.0),
        }
    }
}

/// The mesh moved up by `z`.
fn moved(mut mesh: Mesh, z: f32) -> Mesh {
    for v in mesh.triangles.iter_mut().flatten() {
        v.z += z;
    }
    mesh
}

/// The surface made by spinning an outline of (radius, height) points about the upright
/// axis in `sides` flat steps. The outline runs so that the outside is on its right, and
/// either starts and ends on the axis or ends where it began.
fn spin(outline: &[(f32, f32)], sides: u32) -> Mesh {
    let turns: Vec<(f32, f32)> = (0..sides)
        .map(|i| (TAU * i as f32 / sides as f32).sin_cos())
        .collect();
    let mut triangles = Vec::new();
    for step in outline.windows(2) {
        let (low, high) = (step[0], step[1]);
        for (i, a) in turns.iter().enumerate() {
            let b = &turns[(i + 1) % turns.len()];
            let at = |(r, z): (f32, f32), turn: &(f32, f32)| Vec3::new(r * turn.1, r * turn.0, z);
            // A point on the axis is the same all round: that triangle has no area.
            if low.0 > 0.0 {
                triangles.push([at(low, a), at(low, b), at(high, b)]);
            }
            if high.0 > 0.0 {
                triangles.push([at(low, a), at(high, b), at(high, a)]);
            }
        }
    }
    Mesh { triangles }
}

/// A ramp reaching `x`, `y` and `z` each way from the origin, highest at the back.
fn wedge(x: f32, y: f32, z: f32) -> Mesh {
    let p = |sx: f32, sy: f32, sz: f32| Vec3::new(sx * x, sy * y, sz * z);
    let (front_l, front_r) = (p(-1.0, -1.0, -1.0), p(1.0, -1.0, -1.0));
    let (back_l, back_r) = (p(-1.0, 1.0, -1.0), p(1.0, 1.0, -1.0));
    let (top_l, top_r) = (p(-1.0, 1.0, 1.0), p(1.0, 1.0, 1.0));
    Mesh {
        triangles: vec![
            [front_l, back_l, back_r],
            [front_l, back_r, front_r],
            [back_l, top_l, top_r],
            [back_l, top_r, back_r],
            [front_l, front_r, top_r],
            [front_l, top_r, top_l],
            [front_l, top_l, back_l],
            [front_r, back_r, top_r],
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_every_shape_can_be_doubled_and_made_taller() {
        for shape in Primitive::DEFAULTS {
            let size = shape.size();
            let doubled = shape.with_size(size * 2.0).size();
            assert!((doubled - size * 2.0).length() < 1e-3, "{shape:?}");
            assert_eq!(shape.with_size(size), shape);
            let taller = Vec3::new(size.x, size.y, size.z * 1.5);
            let taller = shape.with_size(taller).size();
            assert!((taller.z - size.z * 1.5).abs() < 1e-3, "{shape:?}");
        }
    }

    #[test]
    fn test_there_is_one_default_of_each_shape_in_range() {
        let kinds: std::collections::HashSet<_> =
            Primitive::DEFAULTS.map(|s| s.label()).into_iter().collect();
        assert_eq!(kinds.len(), 9);
        for shape in Primitive::DEFAULTS {
            assert_eq!(shape.clamped(), shape);
        }
    }

    /// One of each shape with every length set to `v` and every side count to `n`.
    fn all(v: f32, n: u32) -> [Primitive; 9] {
        [
            Primitive::Box { x: v, y: v, z: v },
            Primitive::Cylinder {
                radius: v,
                height: v,
                sides: n,
            },
            Primitive::Cone {
                bottom: v,
                top: v,
                height: v,
            },
            Primitive::Sphere { radius: v },
            Primitive::Tube {
                outer: v,
                inner: v,
                height: v,
            },
            Primitive::Torus { outer: v, tube: v },
            Primitive::Wedge { x: v, y: v, z: v },
            Primitive::Prism {
                radius: v,
                sides: n,
                height: v,
            },
            Primitive::Pyramid {
                radius: v,
                sides: n,
                height: v,
            },
        ]
    }

    #[test]
    fn test_every_shape_is_brought_into_range() {
        for v in [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -5.0,
            0.0,
            1e-9,
            1e9,
        ] {
            for shape in all(v, 0).into_iter().chain(all(v, u32::MAX)) {
                let fixed = shape.clamped();
                let s = fixed.size();
                for side in [s.x, s.y, s.z] {
                    assert!(
                        (MIN_SIZE_MM..=MAX_SIZE_MM).contains(&side),
                        "{shape:?} became {fixed:?}"
                    );
                }
                assert_eq!(fixed, fixed.clamped(), "clamping twice changes {shape:?}");
            }
        }
    }

    #[test]
    fn test_shapes_in_range_are_left_alone() {
        let shapes = [
            Primitive::Box {
                x: 20.0,
                y: 30.0,
                z: 0.2,
            },
            Primitive::Cone {
                bottom: 0.0,
                top: 5.0,
                height: 9.0,
            },
            Primitive::Tube {
                outer: 10.0,
                inner: 9.5,
                height: 4.0,
            },
            Primitive::Torus {
                outer: 20.0,
                tube: 4.0,
            },
            Primitive::Prism {
                radius: 7.0,
                sides: 6,
                height: 3.0,
            },
        ];
        for shape in shapes {
            assert_eq!(shape, shape.clamped());
        }
    }

    #[test]
    fn test_holes_stay_smaller_than_the_shape_and_cones_keep_a_base() {
        let tube = Primitive::Tube {
            outer: 10.0,
            inner: 50.0,
            height: 5.0,
        };
        assert!(matches!(tube.clamped(), Primitive::Tube { outer, inner, .. } if inner < outer));
        let ring = Primitive::Torus {
            outer: 10.0,
            tube: 50.0,
        };
        assert!(matches!(ring.clamped(), Primitive::Torus { outer, tube } if 2.0 * tube < outer));
        let point = Primitive::Cone {
            bottom: 0.0,
            top: 0.0,
            height: 5.0,
        };
        assert!(matches!(point.clamped(), Primitive::Cone { bottom, .. } if bottom > 0.0));
    }

    #[test]
    fn test_sides_are_limited() {
        let sides = |n| match (Primitive::Prism {
            radius: 5.0,
            sides: n,
            height: 5.0,
        })
        .clamped()
        {
            Primitive::Prism { sides, .. } => sides,
            other => panic!("a prism became {other:?}"),
        };
        assert_eq!((sides(0), sides(6), sides(9999)), (3, 6, 256));
    }
}

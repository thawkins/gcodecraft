//! Measuring in the design: lengths and angles between picked points, and which point of
//! a shape is meant when the mouse is near a corner or an edge.

use super::marks::{nearest_corner, nearest_edge, nearest_on};
use super::outline::Edges;
use super::units::Units;
use crate::geometry::Vec3;

/// What to measure with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Ruler {
    /// The distance between two points.
    #[default]
    Tape,
    /// How far apart two points are in width, depth and height.
    Square,
    /// The angle at the first point between the other two.
    Protractor,
}

impl Ruler {
    pub const ALL: [Self; 3] = [Self::Tape, Self::Square, Self::Protractor];

    /// What to call it in the window.
    pub fn label(self) -> &'static str {
        match self {
            Self::Tape => "Tape",
            Self::Square => "Square",
            Self::Protractor => "Protractor",
        }
    }

    /// How to use it.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Tape | Self::Square => "Click two points.",
            Self::Protractor => "Click the corner, then a point on each side.",
        }
    }

    /// How many points it needs.
    pub fn points(self) -> usize {
        match self {
            Self::Tape | Self::Square => 2,
            Self::Protractor => 3,
        }
    }
}

/// A line of a measurement, with what to write beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub points: Vec<Vec3>,
    pub label: Option<String>,
}

/// A finished or half finished measurement.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measurement {
    /// The result in words, once there are enough points.
    pub text: Option<String>,
    pub lines: Vec<Line>,
}

/// Measures between these points, with lengths written in these units.
pub fn measure(ruler: Ruler, points: &[Vec3], units: Units) -> Measurement {
    let written = |length: f32| units.text(length, 2);
    let plain = |points: &[Vec3]| Line {
        points: points.to_vec(),
        label: None,
    };
    match (ruler, points) {
        (Ruler::Tape, [a, b]) => {
            let length = written((*b - *a).length());
            Measurement {
                text: Some(format!("Distance {length}")),
                lines: vec![Line {
                    points: vec![*a, *b],
                    label: Some(length),
                }],
            }
        }
        (Ruler::Square, [a, b]) => {
            let across = Vec3::new(b.x, a.y, a.z);
            let level = Vec3::new(b.x, b.y, a.z);
            let by = *b - *a;
            let legs = [
                ("Width", *a, across, by.x),
                ("depth", across, level, by.y),
                ("height", level, *b, by.z),
            ];
            let words = legs.map(|(name, _, _, d)| format!("{name} {}", written(d.abs())));
            let legs = legs.into_iter().filter(|(_, _, _, d)| d.abs() >= 0.005);
            Measurement {
                text: Some(words.join(", ")),
                lines: legs
                    .map(|(_, from, to, d)| Line {
                        points: vec![from, to],
                        label: Some(written(d.abs())),
                    })
                    .collect(),
            }
        }
        (Ruler::Protractor, [corner, a, b]) => {
            let (arm_a, arm_b) = (*a - *corner, *b - *corner);
            let angle = angle_between(arm_a, arm_b);
            let mut lines = vec![plain(&[*a, *corner, *b])];
            let text = angle.map(|angle| {
                let radius = arm_a.length().min(arm_b.length()) * 0.35;
                let label = format!("{:.1}°", angle.to_degrees());
                let text = format!("Angle {label}");
                lines.push(Line {
                    points: arc(*corner, arm_a, arm_b, angle, radius),
                    label: Some(label),
                });
                text
            });
            Measurement { text, lines }
        }
        (_, points) => Measurement {
            text: None,
            lines: vec![plain(points)],
        },
    }
}

/// The angle between two directions, in radians; `None` when one has no length.
fn angle_between(a: Vec3, b: Vec3) -> Option<f32> {
    // Steadier near 0 and 180 degrees than the cosine alone.
    (a.length() > 1e-4 && b.length() > 1e-4).then(|| a.cross(b).length().atan2(a.dot(b)))
}

/// Points along the arc around `corner` from the direction `a` to `b`.
fn arc(corner: Vec3, a: Vec3, b: Vec3, angle: f32, radius: f32) -> Vec<Vec3> {
    const STEPS: usize = 24;
    let start = a.normalized();
    let across = b - start * b.dot(start);
    if across.length() < 1e-4 {
        // Straight on or straight back, the arc could lie in any plane.
        return vec![corner + start * radius];
    }
    let across = across.normalized();
    (0..=STEPS)
        .map(|i| {
            let (sin, cos) = (angle * i as f32 / STEPS as f32).sin_cos();
            corner + (start * cos + across * sin) * radius
        })
        .collect()
}

/// The point of a shape that is meant by one on its surface: a corner, the middle of a
/// straight edge, or a point of any edge, the first of these that is within `reach` mm.
pub fn meant(edges: &Edges, at: Vec3, reach: f32) -> Vec3 {
    let near = |p: &Vec3| (*p - at).length() <= reach;
    let straight = edges.straight();
    nearest_corner(&straight, at)
        .filter(near)
        .or_else(|| {
            let half_way = nearest_edge(&straight, at).map(|[a, b]| (a + b) * 0.5);
            half_way.filter(near)
        })
        .or_else(|| {
            let edge = nearest_edge(&edges.sharp(), at);
            edge.map(|edge| nearest_on(edge, at)).filter(near)
        })
        .unwrap_or(at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Mesh;

    fn text(ruler: Ruler, points: &[Vec3]) -> String {
        measure(ruler, points, Units::default())
            .text
            .expect("enough points")
    }

    #[test]
    fn test_distances() {
        let (a, b) = (Vec3::new(1.0, 2.0, 3.0), Vec3::new(4.0, -2.0, 15.0));
        assert_eq!(text(Ruler::Tape, &[a, b]), "Distance 13.00 mm");
        let square = measure(Ruler::Square, &[a, b], Units::default());
        let words = "Width 3.00 mm, depth 4.00 mm, height 12.00 mm";
        assert_eq!(square.text.as_deref(), Some(words));
        assert_eq!(square.lines.len(), 3);
        // Legs without length are not drawn.
        let level = measure(
            Ruler::Square,
            &[a, Vec3::new(9.0, 2.0, 3.0)],
            Units::default(),
        );
        assert_eq!(level.lines.len(), 1);
        assert!(measure(Ruler::Tape, &[a], Units::default()).text.is_none());
    }

    #[test]
    fn test_angles() {
        let corner = Vec3::new(5.0, 5.0, 5.0);
        let to = |x, y, z| corner + Vec3::new(x, y, z);
        for (b, angle) in [
            (to(0.0, 7.0, 0.0), "Angle 90.0°"),
            (to(3.0, 0.0, 3.0), "Angle 45.0°"),
            (to(-2.0, 0.0, 0.0), "Angle 180.0°"),
            (to(8.0, 0.0, 0.0), "Angle 0.0°"),
        ] {
            assert_eq!(
                text(Ruler::Protractor, &[corner, to(4.0, 0.0, 0.0), b]),
                angle
            );
        }
        let none = measure(
            Ruler::Protractor,
            &[corner, corner, corner],
            Units::default(),
        );
        assert_eq!(none.text, None);
        let square = [corner, to(4.0, 0.0, 0.0), to(0.0, 7.0, 0.0)];
        let arc = &measure(Ruler::Protractor, &square, Units::default()).lines[1].points;
        let end = arc.last().expect("an arc");
        assert!((*end - to(0.0, 1.4, 0.0)).length() < 1e-3, "{end:?}");
    }

    #[test]
    fn test_a_corner_is_meant_before_an_edge() {
        let edges = Edges::of(&Mesh::cube(Vec3::new(20.0, 20.0, 20.0)));
        let corners = edges.straight();
        let low = nearest_corner(&corners, Vec3::new(-99.0, -99.0, 99.0)).expect("a corner");
        let at = |x, y, z| low + Vec3::new(x, y, z);
        let is = |from: Vec3, to: Vec3| (meant(&edges, from, 1.5) - to).length() < 1e-3;
        assert!(is(at(1.0, 0.5, 0.0), low));
        assert!(is(at(10.6, 0.8, 0.0), at(10.0, 0.0, 0.0)));
        assert!(is(at(5.0, 1.0, 0.0), at(5.0, 0.0, 0.0)));
        assert!(is(at(5.0, 6.0, 0.0), at(5.0, 6.0, 0.0)));
    }
}

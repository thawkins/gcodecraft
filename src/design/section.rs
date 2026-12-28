//! Level cuts through solids: flat areas to join, compare, grow and shrink.

use super::sketch::Vec2;
use crate::geometry::Vec3;
use crate::model::Triangle;
use manifold_rust::cross_section::CrossSection;

/// A flat area, in mm.
#[derive(Clone, Default)]
pub struct Section(pub(super) CrossSection);

impl Section {
    /// The area inside these outlines, which go anticlockwise around material and clockwise
    /// around holes. Outlines may lie over each other.
    pub fn filled(outlines: &[Vec<Vec2>]) -> Self {
        let corner = |p: &Vec2| manifold_rust::linalg::Vec2::new(p.x, p.y);
        let outline = |line: &Vec<Vec2>| line.iter().map(corner).collect();
        Self(CrossSection::new(outlines.iter().map(outline).collect()))
    }

    /// Its edges, which go anticlockwise around material and clockwise around holes.
    pub fn outlines(&self) -> Vec<Vec<Vec2>> {
        let line = |line: Vec<manifold_rust::linalg::Vec2>| {
            line.iter().map(|p| Vec2::new(p.x, p.y)).collect()
        };
        self.0.to_polygons().into_iter().map(line).collect()
    }

    /// The corners of the box around it.
    pub fn bounds(&self) -> (Vec2, Vec2) {
        let around = self.0.bounds();
        let corner = |p: manifold_rust::linalg::Vec2| Vec2::new(p.x, p.y);
        (corner(around.min), corner(around.max))
    }

    /// The area covered by any of these.
    pub fn all_of(sections: &[Self]) -> Self {
        // Halves, so that no area is joined more often than needed.
        match sections {
            [] => Self::default(),
            [one] => one.clone(),
            many => {
                let (a, b) = many.split_at(many.len() / 2);
                Self(Self::all_of(a).0.union(&Self::all_of(b).0))
            }
        }
    }

    /// What is in both.
    pub fn common(&self, other: &Self) -> Self {
        Self(self.0.intersection(&other.0))
    }

    /// What is in this one only.
    pub fn without(&self, other: &Self) -> Self {
        Self(self.0.difference(&other.0))
    }

    /// The area with its edge moved outwards by `by` mm, or inwards when that is below 0.
    pub fn grown(&self, by: f64) -> Self {
        Self(self.0.offset(by))
    }

    /// The same as `grown`, with this many flat sides to a full circle round corners.
    pub fn grown_round(&self, by: f64, sides: u32) -> Self {
        const ROUND_JOINS: i32 = 1;
        let sides = i32::try_from(sides).unwrap_or(i32::MAX);
        Self(self.0.offset_with_params(by, ROUND_JOINS, 2.0, sides))
    }

    /// The same as `grown`, with corners kept sharp (cut off beyond twice `by`).
    pub fn grown_sharp(&self, by: f64) -> Self {
        const SHARP_JOINS: i32 = 2;
        Self(self.0.offset_with_params(by, SHARP_JOINS, 2.0, 0))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Its separate pieces, each with its holes.
    pub fn pieces(&self) -> Vec<Self> {
        if self.0.is_empty() {
            return Vec::new();
        }
        self.0.decompose().into_iter().map(Self).collect()
    }

    /// In square millimetres.
    pub fn area(&self) -> f64 {
        self.0.area()
    }

    /// The length of all its edges.
    pub fn edge(&self) -> f64 {
        let outlines = self.0.to_polygons();
        let long = |line: &Vec<manifold_rust::linalg::Vec2>| -> f64 {
            let next = line.iter().cycle().skip(1);
            let sides = line.iter().zip(next);
            sides.map(|(a, b)| (a.x - b.x).hypot(a.y - b.y)).sum()
        };
        outlines.iter().map(long).sum()
    }

    /// The triangles that fill it, facing up at height `z`.
    pub fn triangles(&self, z: f32) -> Vec<Triangle> {
        let outlines = self.0.to_polygons();
        let filled = manifold_rust::polygon::triangulate(&outlines, -1.0, true);
        let corners: Vec<Vec3> = outlines
            .iter()
            .flatten()
            .map(|p| Vec3::new(p.x as f32, p.y as f32, z))
            .collect();
        let corner = |i: i32| corners.get(usize::try_from(i).ok()?).copied();
        filled
            .iter()
            .filter_map(|t| Some([corner(t.x)?, corner(t.y)?, corner(t.z)?]))
            .collect()
    }
}

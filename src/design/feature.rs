//! Changes worked into a body after it has its shape: rounded and bevelled edges, and
//! hollowing. A body keeps the list, so each one can still be adjusted or taken off.

use super::primitive::{within, MAX_SIZE_MM, MIN_SIZE_MM};
use crate::geometry::Vec3;

/// The most edges or faces one feature may name.
pub const MAX_PICKS: usize = 2000;

/// One change to a body's shape. The edges and faces it is about are each named by a
/// point on them: 0 is the middle of the shape and 1 its side, in each of its own
/// directions, so they are found again when the body has another size.
#[derive(Clone, Debug, PartialEq)]
pub enum Feature {
    /// Rounds these edges.
    Fillet { radius: f32, edges: Vec<Vec3> },
    /// Bevels these edges, taking this much off both sides.
    Chamfer { distance: f32, edges: Vec<Vec3> },
    /// Leaves only a wall this thick, and takes these faces away.
    Shell { wall: f32, open: Vec<Vec3> },
    /// Takes these faces away and closes what they leave, as when a hole is filled.
    Delete { faces: Vec<Vec3> },
}

impl Feature {
    /// What to call it in lists.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Fillet { .. } => "Fillet",
            Self::Chamfer { .. } => "Chamfer",
            Self::Shell { .. } => "Hollow",
            Self::Delete { .. } => "Delete",
        }
    }

    /// Its measurement, if it has one, and the points that name its edges or faces.
    pub fn parts(&self) -> (Option<f32>, &Vec<Vec3>) {
        match self {
            Self::Fillet { radius, edges } => (Some(*radius), edges),
            Self::Chamfer { distance, edges } => (Some(*distance), edges),
            Self::Shell { wall, open } => (Some(*wall), open),
            Self::Delete { faces } => (None, faces),
        }
    }

    /// The same as `parts`, to change.
    pub fn parts_mut(&mut self) -> (Option<&mut f32>, &mut Vec<Vec3>) {
        match self {
            Self::Fillet { radius, edges } => (Some(radius), edges),
            Self::Chamfer { distance, edges } => (Some(distance), edges),
            Self::Shell { wall, open } => (Some(wall), open),
            Self::Delete { faces } => (None, faces),
        }
    }

    /// Brings its numbers into their allowed ranges.
    pub fn clamp(&mut self) {
        let (size, picks) = self.parts_mut();
        if let Some(size) = size {
            *size = within(*size, MIN_SIZE_MM, MAX_SIZE_MM, MIN_SIZE_MM);
        }
        picks.retain(|p| p.x.is_finite() && p.y.is_finite() && p.z.is_finite());
        picks.truncate(MAX_PICKS);
    }

    /// Makes it fit the mirror image of its body, left to right (axis 0) or front to
    /// back (axis 1).
    pub(super) fn mirror(&mut self, axis: usize) {
        for p in self.parts_mut().1 {
            *[&mut p.x, &mut p.y, &mut p.z][axis] *= -1.0;
        }
    }

    /// Makes it fit its body stretched evenly by this factor.
    pub(super) fn scale(&mut self, by: f32) {
        if let Some(size) = self.parts_mut().0 {
            *size *= by;
        }
    }
}

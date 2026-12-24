//! Reference points and guide lines: places kept in the design to line shapes up with.

use super::primitive::{within, MAX_SIZE_MM};
use super::workplane::Face;
use super::{MarkId, PlateId};
use crate::geometry::Vec3;

/// How far a new guide line is from its edge, in mm.
const NEW_OFFSET: f32 = 5.0;

/// One reference point or guide line.
#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub id: MarkId,
    /// The plate it belongs to.
    pub plate: PlateId,
    pub kind: MarkKind,
}

/// Where a mark is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MarkKind {
    Point(Vec3),
    /// A line beside an edge.
    Line {
        /// The ends of the edge it runs along.
        edge: [Vec3; 2],
        /// The way it lies from the edge; 1 long.
        across: Vec3,
        /// How far it is from the edge, in mm.
        offset: f32,
    },
}

impl MarkKind {
    /// A guide line in a face, beside the edge of it that is nearest to `at`. `edges` are
    /// those of the shape the face is part of.
    pub fn beside_edge(face: &Face, edges: &[[Vec3; 2]], at: Vec3) -> Option<Self> {
        let on_face = |p: Vec3| (p - face.middle).dot(face.normal).abs() < 0.01;
        let of_face: Vec<[Vec3; 2]> = edges
            .iter()
            .copied()
            .filter(|e| e.iter().all(|p| on_face(*p)))
            .collect();
        let edge = nearest_edge(&of_face, at)?;
        let across = face.normal.cross((edge[1] - edge[0]).normalized());
        let inwards = across.dot(face.middle - edge[0]) >= 0.0;
        Some(Self::Line {
            edge,
            across: across * if inwards { 1.0 } else { -1.0 },
            offset: NEW_OFFSET,
        })
    }

    /// The ends of what is drawn; twice the same place for a point.
    pub fn ends(&self) -> [Vec3; 2] {
        match self {
            Self::Point(at) => [*at; 2],
            Self::Line {
                edge,
                across,
                offset,
            } => edge.map(|p| p + *across * *offset),
        }
    }

    /// Brings its numbers into their allowed ranges; one that is not finite becomes 0.
    pub fn clamp(&mut self) {
        let place = |v: f32| within(v, -MAX_SIZE_MM, MAX_SIZE_MM, 0.0);
        let point = |p: Vec3| Vec3::new(place(p.x), place(p.y), place(p.z));
        match self {
            Self::Point(at) => *at = point(*at),
            Self::Line {
                edge,
                across,
                offset,
            } => {
                *edge = edge.map(point);
                *across = point(*across).normalized();
                *offset = place(*offset);
            }
        }
    }
}

/// The end of an edge that is nearest to `at`.
pub fn nearest_corner(edges: &[[Vec3; 2]], at: Vec3) -> Option<Vec3> {
    let corners = edges.iter().flatten().copied();
    corners.min_by(|a, b| (*a - at).length().total_cmp(&(*b - at).length()))
}

/// The edge that is nearest to `at`.
pub fn nearest_edge(edges: &[[Vec3; 2]], at: Vec3) -> Option<[Vec3; 2]> {
    let far = |e: &[Vec3; 2]| (nearest_on(*e, at) - at).length();
    edges
        .iter()
        .copied()
        .min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// The point of a line between two ends that is nearest to `at`.
pub fn nearest_on([a, b]: [Vec3; 2], at: Vec3) -> Vec3 {
    let run = b - a;
    let along = (at - a).dot(run) / run.dot(run).max(1e-12);
    a + run * along.clamp(0.0, 1.0)
}

/// The corner, the middle of an edge or the middle of the face that is nearest to a place
/// on `face`, or the place itself when none is within `reach`.
pub fn landmark(edges: &[[Vec3; 2]], face: &Face, at: Vec3, reach: f32) -> Vec3 {
    let along = edges.iter().flat_map(|[a, b]| [*a, *b, (*a + *b) * 0.5]);
    along
        .chain([face.middle])
        .map(|p| ((p - at).length(), p))
        .filter(|(off, _)| *off <= reach)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(at, |(_, p)| p)
}

#[cfg(test)]
mod tests {
    use super::super::outline::Edges;
    use super::*;
    use crate::model::Mesh;

    /// A 20 x 10 x 6 mm box standing at the middle of the plate, and its edges.
    fn block() -> (Mesh, Vec<[Vec3; 2]>) {
        let mut mesh = Mesh::cube(Vec3::new(20.0, 10.0, 6.0));
        let bounds = crate::geometry::Bounds::of(mesh.triangles.iter().flatten().copied());
        let to_middle = Vec3::new(0.0, 0.0, 3.0) - bounds.center();
        for p in mesh.triangles.iter_mut().flatten() {
            *p = *p + to_middle;
        }
        let edges = Edges::of(&mesh).straight();
        (mesh, edges)
    }

    #[test]
    fn test_the_nearest_corner_and_edge_are_found() {
        let (_, edges) = block();
        assert_eq!(edges.len(), 12);
        let at = Vec3::new(4.0, -4.0, 6.0);
        let corner = nearest_corner(&edges, at);
        assert_eq!(corner, Some(Vec3::new(10.0, -5.0, 6.0)));
        let [a, b] = nearest_edge(&edges, at).expect("an edge");
        assert_eq!((a + b) * 0.5, Vec3::new(0.0, -5.0, 6.0));
        assert_eq!(nearest_corner(&[], at), None);
    }

    #[test]
    fn test_a_guide_line_lies_in_the_face_beside_its_edge() {
        let (mesh, edges) = block();
        let top = (0..mesh.triangles.len())
            .filter_map(|i| Face::of(&mesh.triangles, i))
            .find(|f| f.normal.z > 0.9)
            .expect("the top");
        let near_front = Vec3::new(1.0, -4.0, 6.0);
        let mut line = MarkKind::beside_edge(&top, &edges, near_front).expect("a line");
        for (p, x) in line.ends().iter().zip([10.0, 10.0]) {
            assert!((p.x.abs() - x).abs() < 1e-4 && p.y.abs() < 1e-4 && p.z == 6.0);
        }
        if let MarkKind::Line { offset, .. } = &mut line {
            *offset = 2.0;
        }
        assert!(line.ends().iter().all(|p| (p.y + 3.0).abs() < 1e-4));
    }

    #[test]
    fn test_clamp() {
        let mut point = MarkKind::Point(Vec3::new(f32::NAN, 1e9, 3.0));
        point.clamp();
        assert_eq!(point.ends()[0], Vec3::new(0.0, MAX_SIZE_MM, 3.0));
    }
}

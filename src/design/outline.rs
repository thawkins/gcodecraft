//! The outline of a body as the eye sees it: the edges between the faces turned towards
//! the eye and the faces turned away. It knows nothing about windows or drawing.

use super::kernel::indexed;
use crate::geometry::Vec3;
use crate::model::Mesh;
use std::collections::HashMap;

/// A flat face: any point on it, and the way it faces.
#[derive(Clone, Copy, Debug)]
struct Face {
    point: Vec3,
    normal: Vec3,
}

impl Face {
    fn faces(&self, eye: Vec3) -> bool {
        self.normal.dot(eye - self.point) > 0.0
    }
}

/// An edge between two faces, as numbers of its end points.
#[derive(Clone, Copy, Debug)]
struct Edge {
    ends: [u32; 2],
    faces: [Face; 2],
}

/// The edges of a closed mesh that can show up in its outline, found once per mesh.
#[derive(Clone, Debug, Default)]
pub struct Edges {
    points: Vec<Vec3>,
    edges: Vec<Edge>,
}

impl Edges {
    /// The edges of `mesh`. Edges inside a flat face are left out: both sides of one
    /// always face the same way.
    pub fn of(mesh: &Mesh) -> Self {
        let (numbers, corners) = indexed(mesh);
        let points = numbers
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32))
            .collect();
        // The faces met so far whose neighbour over that edge is still to come.
        let mut open: HashMap<[u32; 2], Vec<Face>> = HashMap::new();
        let mut edges = Vec::new();
        for (t, c) in mesh.triangles.iter().zip(corners.as_chunks::<3>().0) {
            let face = Face {
                point: t[0],
                normal: (t[1] - t[0]).cross(t[2] - t[0]).normalized(),
            };
            for ends in [[c[0], c[1]], [c[1], c[2]], [c[2], c[0]]] {
                let neighbour = open.get_mut(&[ends[1], ends[0]]).and_then(Vec::pop);
                match neighbour {
                    Some(other) if face.normal.dot(other.normal) < 0.999_999 => edges.push(Edge {
                        ends,
                        faces: [face, other],
                    }),
                    Some(_) => {}
                    None => open.entry(ends).or_default().push(face),
                }
            }
        }
        Self { points, edges }
    }

    /// The lines of a drawing of the shape seen from `eye`: its outline and the sharp
    /// edges of the faces turned towards the eye.
    pub fn drawing(&self, eye: Vec3) -> Vec<[Vec3; 2]> {
        // Faces that turn less than about 25 degrees stand in for a curve.
        const SHARP: f32 = 0.9;
        self.edges
            .iter()
            .filter(|e| {
                let [a, b] = e.faces.map(|f| f.faces(eye));
                a != b || (a && e.faces[0].normal.dot(e.faces[1].normal) < SHARP)
            })
            .map(|e| e.ends.map(|i| self.points[i as usize]))
            .collect()
    }

    /// The outline seen from `eye`, as lines of joined points. A line that closes ends
    /// with the point it began with.
    pub fn around(&self, eye: Vec3) -> Vec<Vec<Vec3>> {
        let outline: Vec<[u32; 2]> = self
            .edges
            .iter()
            .filter(|e| e.faces[0].faces(eye) != e.faces[1].faces(eye))
            .map(|e| e.ends)
            .collect();
        let mut at_point: HashMap<u32, Vec<usize>> = HashMap::new();
        for (i, ends) in outline.iter().enumerate() {
            for end in ends {
                at_point.entry(*end).or_default().push(i);
            }
        }
        let mut used = vec![false; outline.len()];
        let mut lines = Vec::new();
        for (first, [start, next]) in outline.iter().copied().enumerate() {
            if std::mem::replace(&mut used[first], true) {
                continue;
            }
            let mut line = vec![start, next];
            let mut at = next;
            while let Some(&i) = at_point[&at].iter().find(|i| !used[**i]) {
                used[i] = true;
                let [a, b] = outline[i];
                at = if a == at { b } else { a };
                line.push(at);
            }
            lines.push(line.iter().map(|i| self.points[*i as usize]).collect());
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_box_seen_from_a_corner_has_a_six_sided_outline() {
        let edges = Edges::of(&Mesh::cube(Vec3::new(10.0, 10.0, 10.0)));
        assert_eq!(edges.edges.len(), 12, "the faces' diagonals are left out");
        let lines = edges.around(Vec3::new(100.0, 100.0, 100.0));
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].len(), 7);
        assert_eq!(lines[0].first(), lines[0].last());
    }

    #[test]
    fn test_a_box_seen_from_above_is_outlined_by_its_top() {
        let edges = Edges::of(&Mesh::cube(Vec3::new(10.0, 10.0, 10.0)));
        let lines = edges.around(Vec3::new(0.0, 0.0, 100.0));
        assert_eq!(lines.len(), 1);
        assert!(lines[0].iter().all(|p| p.z == 10.0));
    }
}

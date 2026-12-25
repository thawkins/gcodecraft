//! The outline of a body as the eye sees it: the edges between the faces turned towards
//! the eye and the faces turned away. It knows nothing about windows or drawing.

use super::kernel::indexed;
use crate::geometry::Vec3;
use crate::model::Mesh;
use std::collections::{HashMap, HashSet};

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

impl Edge {
    /// Faces that turn less than about 25 degrees stand in for a curve.
    fn is_sharp(&self) -> bool {
        self.faces[0].normal.dot(self.faces[1].normal) < 0.9
    }
}

/// One edge of a closed line: where it begins, and the ways its two faces face.
#[derive(Clone, Copy, Debug)]
pub struct RimEdge {
    pub from: Vec3,
    pub normals: [Vec3; 2],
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
        let (numbers, corners) = indexed(mesh.triangles());
        let points = numbers
            .as_chunks::<3>()
            .0
            .iter()
            .map(|p| Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32))
            .collect();
        // The faces met so far whose neighbour over that edge is still to come.
        let mut open: HashMap<[u32; 2], Vec<Face>> = HashMap::new();
        let mut edges = Vec::new();
        for (t, c) in mesh.triangles().iter().zip(corners.as_chunks::<3>().0) {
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

    /// The edges between faces that clearly turn, in short pieces where they are curved.
    pub fn sharp(&self) -> Vec<[Vec3; 2]> {
        let sharp = self.edges.iter().filter(|e| e.is_sharp());
        sharp
            .map(|e| e.ends.map(|i| self.points[i as usize]))
            .collect()
    }

    /// The straight edges that run from one corner to another. The short edges that stand
    /// in for a curve are left out: no corner is at their ends.
    pub fn straight(&self) -> Vec<[Vec3; 2]> {
        // Edges that turn less than this (about 0.2 and 25 degrees) run straight on, or
        // follow a curve.
        const STRAIGHT: f32 = 0.999_99;
        const CORNER: f32 = 0.9;
        let sharp = self.edges.iter().filter(|e| e.is_sharp());
        let mut lines: Vec<Option<[u32; 2]>> = sharp.map(|e| Some(e.ends)).collect();
        let mut meeting: HashMap<u32, Vec<usize>> = HashMap::new();
        for (i, ends) in lines.iter().enumerate() {
            for end in ends.iter().flatten() {
                meeting.entry(*end).or_default().push(i);
            }
        }
        // Which way a line leaves the point, and where it goes.
        let leaves = |line: [u32; 2], point: u32| {
            let to = if line[0] == point { line[1] } else { line[0] };
            let way = self.points[to as usize] - self.points[point as usize];
            (way.normalized(), to)
        };
        let mut corners = HashSet::new();
        let mut points: Vec<u32> = meeting.keys().copied().collect();
        points.sort_unstable();
        for point in points {
            let two = match meeting[&point][..] {
                [i, j] => lines[i].zip(lines[j]).map(|(a, b)| (i, j, a, b)),
                _ => None,
            };
            let Some((i, j, a, b)) = two else {
                corners.insert(point);
                continue;
            };
            let ((way_a, from), (way_b, to)) = (leaves(a, point), leaves(b, point));
            let onwards = -way_a.dot(way_b);
            if onwards < CORNER {
                corners.insert(point);
            } else if onwards > STRAIGHT {
                // One line takes the place of the two.
                (lines[i], lines[j]) = (Some([from, to]), None);
                for line in meeting.get_mut(&to).into_iter().flatten() {
                    if *line == j {
                        *line = i;
                    }
                }
            }
        }
        lines
            .into_iter()
            .flatten()
            .filter(|ends| ends.iter().all(|p| corners.contains(p)))
            .map(|ends| ends.map(|p| self.points[p as usize]))
            .collect()
    }

    /// The lines of a drawing of the shape seen from `eye`: its outline and the sharp
    /// edges of the faces turned towards the eye.
    pub fn drawing(&self, eye: Vec3) -> Vec<[Vec3; 2]> {
        self.edges
            .iter()
            .filter(|e| {
                let [a, b] = e.faces.map(|f| f.faces(eye));
                a != b || (a && e.is_sharp())
            })
            .map(|e| e.ends.map(|i| self.points[i as usize]))
            .collect()
    }

    /// All edges a drawing with hidden lines has: the sharp ones and the outline from `eye`.
    pub fn all(&self, eye: Vec3) -> Vec<[Vec3; 2]> {
        let lines = self.edges.iter().filter(|e| {
            let [a, b] = e.faces.map(|f| f.faces(eye));
            a != b || e.is_sharp()
        });
        lines
            .map(|e| e.ends.map(|i| self.points[i as usize]))
            .collect()
    }

    /// The closed lines of sharp edges that lie square to `along`.
    pub fn rims(&self, along: Vec3) -> Vec<Vec<RimEdge>> {
        const LEVEL_MM: f32 = 1e-3;
        let point = |i: u32| self.points[i as usize];
        let level: Vec<&Edge> = self
            .edges
            .iter()
            .filter(|e| {
                let [a, b] = e.ends.map(point);
                e.is_sharp() && (a - b).dot(along).abs() < LEVEL_MM
            })
            .collect();
        let ends: Vec<[u32; 2]> = level.iter().map(|e| e.ends).collect();
        let normals: HashMap<[u32; 2], [Vec3; 2]> = level
            .iter()
            .flat_map(|e| {
                let normals = e.faces.map(|f| f.normal);
                let [a, b] = e.ends;
                [([a, b], normals), ([b, a], normals)]
            })
            .collect();
        chained(&ends)
            .into_iter()
            .filter(|line| line.first() == line.last())
            .map(|line| {
                let edge = |ends: &[u32]| RimEdge {
                    from: point(ends[0]),
                    normals: normals
                        .get(&[ends[0], ends[1]])
                        .copied()
                        .unwrap_or_default(),
                };
                line.windows(2).map(edge).collect()
            })
            .collect()
    }

    /// The outline seen from `eye`, as lines of joined points. A line that closes ends
    /// with the point it began with. `None` when it has so many edges that they would
    /// cover the shape.
    pub fn around(&self, eye: Vec3) -> Option<Vec<Vec<Vec3>>> {
        const MOST_EDGES: usize = 10_000;
        let outline: Vec<[u32; 2]> = self
            .edges
            .iter()
            .filter(|e| e.faces[0].faces(eye) != e.faces[1].faces(eye))
            .map(|e| e.ends)
            .take(MOST_EDGES + 1)
            .collect();
        if outline.len() > MOST_EDGES {
            return None;
        }
        let line = |line: Vec<u32>| line.iter().map(|i| self.points[*i as usize]).collect();
        Some(chained(&outline).into_iter().map(line).collect())
    }
}

/// Joins edges, given by the numbers of their ends, into lines of points.
fn chained(edges: &[[u32; 2]]) -> Vec<Vec<u32>> {
    let mut at_point: HashMap<u32, Vec<usize>> = HashMap::new();
    for (i, ends) in edges.iter().enumerate() {
        for end in ends {
            at_point.entry(*end).or_default().push(i);
        }
    }
    let mut used = vec![false; edges.len()];
    let mut lines = Vec::new();
    for (first, [start, next]) in edges.iter().copied().enumerate() {
        if std::mem::replace(&mut used[first], true) {
            continue;
        }
        let mut line = vec![start, next];
        let mut at = next;
        while let Some(&i) = at_point[&at].iter().find(|i| !used[**i]) {
            used[i] = true;
            let [a, b] = edges[i];
            at = if a == at { b } else { a };
            line.push(at);
        }
        lines.push(line);
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::super::scene::Scene;
    use super::super::{fixture, DesignDoc};
    use super::*;

    #[test]
    fn test_a_box_seen_from_a_corner_has_a_six_sided_outline() {
        let edges = Edges::of(&Mesh::cube(Vec3::new(10.0, 10.0, 10.0)));
        assert_eq!(edges.edges.len(), 12, "the faces' diagonals are left out");
        let lines = edges.around(Vec3::new(100.0, 100.0, 100.0)).expect("lines");
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].len(), 7);
        assert_eq!(lines[0].first(), lines[0].last());
    }

    #[test]
    fn test_only_edges_between_corners_are_straight_ones() {
        let mut doc = DesignDoc::default();
        doc.edit(fixture::named("bracket").expect("the demo"))
            .expect("valid");
        let mut scene = Scene::default();
        scene.settle(&doc);
        let shape = scene.body(doc.design().bodies[0].id).expect("the bracket");
        let edges = shape.edges.straight();
        // An L pushed out: two outlines of 6, and 6 between them. The holes have none.
        assert_eq!(edges.len(), 18);
        let lengths = edges.iter().map(|[a, b]| (*b - *a).length());
        let total: f32 = lengths.sum();
        let outline = 60.0 + 40.0 + 6.0 + 34.0 + 54.0 + 6.0;
        assert!((total - 2.0 * outline - 6.0 * 40.0).abs() < 0.1, "{total}");
    }

    #[test]
    fn test_a_box_seen_from_above_is_outlined_by_its_top() {
        let edges = Edges::of(&Mesh::cube(Vec3::new(10.0, 10.0, 10.0)));
        let lines = edges.around(Vec3::new(0.0, 0.0, 100.0)).expect("lines");
        assert_eq!(lines.len(), 1);
        assert!(lines[0].iter().all(|p| p.z == 10.0));
    }
}

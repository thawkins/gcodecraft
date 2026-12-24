//! Flat outlines: the 2D shapes that are extruded into solids.
//!
//! Plain geometry only, in millimetres with counter-clockwise positive.

use std::f64::consts::TAU;

/// A point (x, y).
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Task P2 puts these shapes to use")
)]
pub type P2 = [f64; 2];

/// The farthest a chord may be from the curve it stands for.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Task P2 puts these shapes to use")
)]
const TOLERANCE: f64 = 0.01;

/// A run of straight edges; a closed one joins its last point to its first.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Task P2 puts these shapes to use")
)]
pub struct Contour {
    /// The corners in order.
    pub points: Vec<P2>,
    /// Whether it goes back to its start.
    pub closed: bool,
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Task P2 puts these shapes to use")
)]
impl Contour {
    /// The area inside, positive when counter-clockwise; an open contour has none.
    fn area(&self) -> f64 {
        if !self.closed {
            return 0.0;
        }
        self.edges()
            .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
            .sum::<f64>()
            / 2.0
    }

    /// Each edge of the closed contour.
    fn edges(&self) -> impl Iterator<Item = (P2, P2)> + '_ {
        let next = self.points.iter().cycle().skip(1);
        self.points.iter().copied().zip(next.copied())
    }

    /// Whether the outline crosses or touches itself: two edges that are not
    /// neighbours share a point.
    pub(crate) fn touches_itself(&self) -> bool {
        let mut points = self.points.clone();
        // A repeated neighbour is not a place where the outline meets itself.
        points.dedup();
        if points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        let count = points.len();
        let mut edges: Vec<(usize, P2, P2)> = (0..count)
            .map(|i| (i, points[i], points[(i + 1) % count]))
            .collect();
        // Sorted from the left, an edge only needs the ones starting before it ends.
        let left = |e: &(usize, P2, P2)| e.1[0].min(e.2[0]);
        edges.sort_by(|a, b| left(a).total_cmp(&left(b)));
        edges.iter().enumerate().any(|(k, &(i, a, b))| {
            edges[k + 1..]
                .iter()
                .take_while(|e| left(e) <= a[0].max(b[0]))
                .any(|&(j, c, d)| {
                    let apart = i.abs_diff(j);
                    apart != 1 && apart != count - 1 && segments_meet(a, b, c, d)
                })
        })
    }

    /// Whether the point is inside, counted by the edges a ray to the right crosses.
    fn contains(&self, [x, y]: P2) -> bool {
        self.edges()
            .filter(|&(a, b)| {
                (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            })
            .count()
            % 2
            == 1
    }
}

/// Whether the segments a-b and c-d share a point.
fn segments_meet(a: P2, b: P2, c: P2, d: P2) -> bool {
    // Which side of the line p-q the point r is on; zero is on it.
    let side = |p: P2, q: P2, r: P2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    let within =
        |p: P2, q: P2, r: P2| (0..2).all(|k| r[k] >= p[k].min(q[k]) && r[k] <= p[k].max(q[k]));
    let (s1, s2) = (side(a, b, c), side(a, b, d));
    let (s3, s4) = (side(c, d, a), side(c, d, b));
    (s1 * s2 < 0.0 && s3 * s4 < 0.0)
        || (s1 == 0.0 && within(a, b, c))
        || (s2 == 0.0 && within(a, b, d))
        || (s3 == 0.0 && within(c, d, a))
        || (s4 == 0.0 && within(c, d, b))
}

/// A 2D shape: outlines and the holes in them.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Task P2 puts these shapes to use")
)]
pub struct Outline {
    /// Its contours, in no particular order.
    pub contours: Vec<Contour>,
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Task P2 puts these shapes to use")
)]
impl Outline {
    /// The signed area of the closed contours, so clockwise holes take away.
    pub fn area(&self) -> f64 {
        self.contours.iter().map(Contour::area).sum()
    }

    /// The lowest and highest corner, or `None` when there are no points.
    pub fn bounds(&self) -> Option<(P2, P2)> {
        self.contours
            .iter()
            .flat_map(|c| c.points.iter().copied())
            .fold(None, |bounds, p| {
                let (lo, hi) = bounds.unwrap_or((p, p));
                Some((
                    [lo[0].min(p[0]), lo[1].min(p[1])],
                    [hi[0].max(p[0]), hi[1].max(p[1])],
                ))
            })
    }

    /// Whether any contour is open.
    pub fn is_open(&self) -> bool {
        self.contours.iter().any(|c| !c.closed)
    }

    /// The outline moved so its bounds are centred on the origin, and where that
    /// centre was.
    pub fn centred(mut self) -> (Self, P2) {
        let centre = self.bounds().map_or([0.0, 0.0], |(lo, hi)| {
            [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
        });
        for p in self.contours.iter_mut().flat_map(|c| &mut c.points) {
            *p = [p[0] - centre[0], p[1] - centre[1]];
        }
        (self, centre)
    }

    /// Winds the closed contours by how deeply they are nested: outlines
    /// counter-clockwise, holes clockwise, islands in holes counter-clockwise again.
    /// A contour that crosses itself has no one winding; `Flat::from_outline`
    /// splits it into parts that do.
    pub fn even_odd(mut self) -> Self {
        let turned: Vec<bool> = self
            .contours
            .iter()
            .enumerate()
            .map(|(i, contour)| contour.closed && (contour.area() < 0.0) != self.is_hole(i))
            .collect();
        for (contour, turn) in self.contours.iter_mut().zip(turned) {
            if turn {
                contour.points.reverse();
            }
        }
        self
    }

    /// Whether the contour at `index` lies inside an odd number of the others.
    pub(crate) fn is_hole(&self, index: usize) -> bool {
        // The middle of an edge, since contours often share corners.
        let Some((a, b)) = self.contours[index].edges().next() else {
            return false;
        };
        let probe = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let around = self
            .contours
            .iter()
            .enumerate()
            .filter(|&(j, other)| j != index && other.closed && other.contains(probe));
        around.count() % 2 == 1
    }
}

/// How many straight steps an arc needs to stay within 0.01 mm of the curve, with
/// at least 8 to a full circle.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Task P2 puts these shapes to use")
)]
pub fn arc_steps(radius: f64, turn_degrees: f64) -> usize {
    let turn = turn_degrees.abs().to_radians();
    let fewest = (8.0 * turn / TAU).ceil();
    let widest = 2.0 * (1.0 - TOLERANCE / radius.abs()).clamp(-1.0, 1.0).acos();
    // The cap keeps absurd or non-finite sizes from asking for endless points.
    (turn / widest).ceil().max(fewest).clamp(1.0, 100_000.0) as usize
}

/// An open line moved sideways, to the left for a positive distance, with mitred
/// corners. A line with fewer than two different points gives nothing.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Task P2 puts these shapes to use")
)]
pub fn shift_open(points: &[P2], distance: f64) -> Vec<P2> {
    let mut line: Vec<P2> = points
        .iter()
        .copied()
        .filter(|p| p[0].is_finite() && p[1].is_finite())
        .collect();
    line.dedup();
    let normals: Vec<P2> = line
        .windows(2)
        .map(|w| {
            let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]);
            let length = dx.hypot(dy);
            [-dy / length, dx / length]
        })
        .collect();
    let (Some(&first), Some(&last)) = (normals.first(), normals.last()) else {
        return Vec::new();
    };
    let moved = |p: P2, n: P2, by: f64| [p[0] + n[0] * by, p[1] + n[1] * by];
    let mut out = vec![moved(line[0], first, distance)];
    for (pair, &p) in normals.windows(2).zip(&line[1..]) {
        let (a, b) = (pair[0], pair[1]);
        let spread = 1.0 + a[0] * b[0] + a[1] * b[1];
        if spread < 1e-6 {
            // The line turns straight back, where a mitre would never meet.
            out.push(moved(p, a, distance));
            out.push(moved(p, b, distance));
        } else {
            out.push(moved(p, [a[0] + b[0], a[1] + b[1]], distance / spread));
        }
    }
    out.push(moved(line[line.len() - 1], last, distance));
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A counter-clockwise rectangle with its lowest corner at (x, y).
    pub(crate) fn rect(x: f64, y: f64, w: f64, h: f64) -> Contour {
        Contour {
            points: vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
            closed: true,
        }
    }

    /// A counter-clockwise circle.
    pub(crate) fn circle(x: f64, y: f64, radius: f64) -> Contour {
        let n = arc_steps(radius, 360.0);
        let points = (0..n)
            .map(|i| {
                let (s, c) = (std::f64::consts::TAU * i as f64 / n as f64).sin_cos();
                [x + radius * c, y + radius * s]
            })
            .collect();
        Contour {
            points,
            closed: true,
        }
    }

    pub(crate) fn outline(contours: Vec<Contour>) -> Outline {
        Outline { contours }
    }

    #[test]
    fn test_island_inside_a_hole() {
        let nested = outline(vec![
            rect(0.0, 0.0, 30.0, 30.0),
            rect(5.0, 5.0, 20.0, 20.0),
            rect(10.0, 10.0, 10.0, 10.0),
        ]);
        assert_eq!(nested.even_odd().area(), 900.0 - 400.0 + 100.0);
    }

    #[test]
    fn test_open_contours_have_no_area_and_centring_moves_to_the_origin() {
        let mut line = rect(0.0, 0.0, 4.0, 4.0);
        line.closed = false;
        let mixed = outline(vec![rect(10.0, 20.0, 6.0, 2.0), line]);
        assert!(mixed.is_open());
        assert_eq!(mixed.area(), 12.0);
        let (moved, centre) = mixed.centred();
        assert_eq!(centre, [8.0, 11.0]);
        assert_eq!(moved.bounds(), Some(([-8.0, -11.0], [8.0, 11.0])));
        assert_eq!(outline(Vec::new()).bounds(), None);
    }

    #[test]
    fn test_touching_itself_is_noticed() {
        let shape = |points: &[P2]| Contour {
            points: points.to_vec(),
            closed: true,
        };
        assert!(shape(&[[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 10.0]]).touches_itself());
        // A corner resting on another edge.
        let resting = [
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 10.0],
            [5.0, 0.0],
            [0.0, 10.0],
        ];
        assert!(shape(&resting).touches_itself());
        assert!(!rect(0.0, 0.0, 4.0, 4.0).touches_itself());
        assert!(!circle(0.0, 0.0, 10.0).touches_itself());
        // Repeating a neighbour, or the start at the end, is not touching.
        let repeated = [[0.0, 0.0], [4.0, 0.0], [4.0, 0.0], [0.0, 4.0], [0.0, 0.0]];
        assert!(!shape(&repeated).touches_itself());
    }

    #[test]
    fn test_shift_open_moves_left() {
        let line = [[0.0, 0.0], [10.0, 0.0]];
        assert_eq!(shift_open(&line, 3.0), [[0.0, 3.0], [10.0, 3.0]]);
        assert_eq!(shift_open(&line, -3.0), [[0.0, -3.0], [10.0, -3.0]]);
    }

    #[test]
    fn test_shift_open_mitres_corners() {
        let corner = [[0.0, 0.0], [10.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        assert_eq!(
            shift_open(&corner, 1.0),
            [[0.0, 1.0], [9.0, 1.0], [9.0, 10.0]]
        );
        let back = [[0.0, 0.0], [10.0, 0.0], [0.0, 0.0]];
        assert_eq!(
            shift_open(&back, 1.0),
            [[0.0, 1.0], [10.0, 1.0], [10.0, -1.0], [0.0, -1.0]]
        );
        assert!(shift_open(&[[1.0, 1.0]], 1.0).is_empty());
    }

    #[test]
    fn test_circle_chords_stay_within_tolerance() {
        for radius in [1.0, 10.0, 100.0] {
            let n = arc_steps(radius, 360.0);
            let sag = radius * (1.0 - (std::f64::consts::PI / n as f64).cos());
            assert!(sag <= 0.01, "radius {radius}: {sag} with {n} steps");
        }
        assert_eq!(arc_steps(0.001, 360.0), 8);
        assert_eq!(arc_steps(0.001, -90.0), 2);
        assert!(arc_steps(f64::INFINITY, 360.0) >= 1);
    }
}

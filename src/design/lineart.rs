//! Lines of a drawing of solid shapes, cut up into what can be seen and what is behind
//! something.

/// A place on the drawing (x, y), and how near it is to the eye: a number that is larger
/// for nearer places and changes evenly along straight lines.
pub type Place = [f64; 3];
pub type Line = [Place; 2];

/// The parts of the lines in front of everything, and the parts behind something.
#[derive(Debug, Default)]
pub struct Lines {
    pub seen: Vec<Line>,
    pub hidden: Vec<Line>,
}

/// How far inside a triangle a line must run to be hidden by it, in units of the drawing.
const INSIDE: f64 = 0.01;
/// The most squares along each side of the grid that the triangles are sorted into.
const MOST_SQUARES: usize = 256;

/// Cuts up `lines` by the `triangles` that hide them. A triangle hides only what is behind
/// it by more than `slack`, so that it doesn't hide its own edges.
pub fn cut_up(lines: &[Line], triangles: &[[Place; 3]], slack: f64) -> Lines {
    let grid = Grid::of(triangles);
    let mut found = Lines::default();
    // The last line each triangle was tried on, as it is found in several squares.
    let mut tried = vec![usize::MAX; triangles.len()];
    for (number, line) in lines.iter().enumerate() {
        let mut covered: Vec<[f64; 2]> = Vec::new();
        for i in grid.near(line) {
            if std::mem::replace(&mut tried[i], number) != number {
                covered.extend(hidden_by(line, &triangles[i], slack));
            }
        }
        covered.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let [from, to] = *line;
        let long = (to[0] - from[0]).hypot(to[1] - from[1]);
        // Parts shorter than this are gaps between triangles, not something to see.
        let least = 4.0 * INSIDE / long.max(INSIDE);
        let at = |t: f64| [0, 1, 2].map(|i| from[i] + (to[i] - from[i]) * t);
        let mut joined: Vec<[f64; 2]> = Vec::new();
        for [start, end] in covered {
            match joined.last_mut() {
                Some(last) if start <= last[1] + least => last[1] = last[1].max(end),
                _ => joined.push([start, end]),
            }
        }
        let mut upto = 0.0;
        for [start, end] in joined {
            if start - upto > least {
                found.seen.push([at(upto), at(start)]);
            }
            found.hidden.push([at(start), at(end)]);
            upto = end;
        }
        if upto == 0.0 || 1.0 - upto > least {
            found.seen.push([at(upto), to]);
        }
    }
    found
}

/// The part of a line behind a triangle, as fractions of its length.
fn hidden_by(line: &Line, triangle: &[Place; 3], slack: f64) -> Option<[f64; 2]> {
    let [a, b, c] = *triangle;
    let side = |a: Place, b: Place, p: Place| {
        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    };
    let area = side(a, b, c);
    if area.abs() < INSIDE * INSIDE {
        return None;
    }
    let (mut from, mut to) = (0.0f64, 1.0f64);
    // Each limit is a number that changes evenly along the line and must not be below 0.
    let mut limit = |at_ends: [f64; 2]| {
        let [p, q] = at_ends;
        if p < 0.0 && q < 0.0 {
            to = -1.0;
        } else if p < 0.0 {
            from = from.max(p / (p - q));
        } else if q < 0.0 {
            to = to.min(p / (p - q));
        }
    };
    let mut nearer = line.map(|p| -p[2] - slack);
    for (from, to, opposite) in [(a, b, c), (b, c, a), (c, a, b)] {
        let long = (to[0] - from[0]).hypot(to[1] - from[1]);
        let share = line.map(|p| side(from, to, p) / area);
        limit(share.map(|s| s * area.abs() / long - INSIDE));
        for (near, share) in nearer.iter_mut().zip(share) {
            *near += share * opposite[2];
        }
    }
    limit(nearer);
    (to > from).then_some([from, to])
}

/// The triangles sorted into squares, to find those near a line quickly.
struct Grid {
    corner: [f64; 2],
    square: [f64; 2],
    count: usize,
    held: Vec<Vec<usize>>,
}

impl Grid {
    fn of(triangles: &[[Place; 3]]) -> Self {
        let mut low = [f64::MAX; 2];
        let mut high = [f64::MIN; 2];
        for p in triangles.iter().flatten() {
            for i in 0..2 {
                low[i] = low[i].min(p[i]);
                high[i] = high[i].max(p[i]);
            }
        }
        let count = ((triangles.len() as f64).sqrt() as usize).clamp(1, MOST_SQUARES);
        let square = [0, 1].map(|i| ((high[i] - low[i]) / count as f64).max(INSIDE));
        let mut grid = Self {
            corner: low,
            square,
            count,
            held: vec![Vec::new(); count * count],
        };
        for (i, triangle) in triangles.iter().enumerate() {
            for square in grid.squares(triangle) {
                grid.held[square].push(i);
            }
        }
        grid
    }

    /// The squares that the box around these places lies on.
    fn squares(&self, places: &[Place]) -> impl Iterator<Item = usize> + use<> {
        let [across, down] = [0, 1].map(|i| {
            let along = places
                .iter()
                .map(|p| (p[i] - self.corner[i]) / self.square[i]);
            let (low, high) = along.fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(v), h.max(v)));
            let last = self.count - 1;
            (low.max(0.0) as usize).min(last)..=(high.max(0.0) as usize).min(last)
        });
        let count = self.count;
        down.flat_map(move |y| across.clone().map(move |x| y * count + x))
    }

    fn near(&self, line: &Line) -> impl Iterator<Item = usize> + '_ {
        self.squares(line)
            .flat_map(|square| self.held[square].iter().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WALL: [[Place; 3]; 2] = [
        [[0.0, 0.0, 5.0], [10.0, 0.0, 5.0], [10.0, 10.0, 5.0]],
        [[0.0, 0.0, 5.0], [10.0, 10.0, 5.0], [0.0, 10.0, 5.0]],
    ];

    fn length(lines: &[Line]) -> f64 {
        let long = |[a, b]: &Line| (a[0] - b[0]).hypot(a[1] - b[1]);
        lines.iter().map(long).sum()
    }

    #[test]
    fn test_a_line_behind_a_wall_is_hidden_only_there() {
        let across = |near: f64| [[-5.0, 5.5, near], [15.0, 5.5, near]];
        let behind = cut_up(&[across(1.0)], &WALL, 0.01);
        assert_eq!((behind.seen.len(), behind.hidden.len()), (2, 1));
        assert!((length(&behind.hidden) - 10.0).abs() < 0.1);
        for near in [9.0, 5.0] {
            let front = cut_up(&[across(near)], &WALL, 0.01);
            assert_eq!((front.seen.len(), front.hidden.len()), (1, 0));
            assert!((length(&front.seen) - 20.0).abs() < 1e-9);
        }
        // Through the wall: hidden from the middle on.
        let through = cut_up(&[[[2.0, 5.5, 9.0], [8.0, 5.5, 1.0]]], &WALL, 0.0);
        assert!((length(&through.seen) - 3.0).abs() < 0.05);
        assert!((length(&through.hidden) - 3.0).abs() < 0.05);
    }

    #[test]
    fn test_the_walls_own_edges_are_seen() {
        let [a, b, c] = WALL[0];
        let edges = [[a, b], [b, c], [c, a]];
        let made = cut_up(&edges, &WALL, 0.0);
        assert!(made.hidden.is_empty(), "{:?}", made.hidden);
        assert_eq!(made.seen.len(), 3);
        assert_eq!(cut_up(&edges, &[], 0.0).seen.len(), 3);
    }
}

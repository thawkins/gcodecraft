//! The printing order of a layer that has several separate islands: one island is
//! finished before the nozzle goes to the next. Every crossing from one part to another
//! can leave a string, so there should be no more of them than there are parts.
//!
//! Approach: each closed outer wall round material is an island; which ones are holes
//! follows from how they lie in each other, not from their direction. A path belongs to the
//! smallest island it starts in. The islands are visited nearest first from where the
//! nozzle is; within one island the slicer's order is kept.

use crate::geometry::Point2;
use crate::slicer::{area, contains, PathKind, ToolPath};

/// One separate piece of a layer.
struct Island<'a> {
    outline: &'a [Point2],
    area: f32,
    least: Point2,
    most: Point2,
}

impl<'a> Island<'a> {
    /// What is inside this path, if it is a closed outer wall.
    fn inside(path: &'a ToolPath) -> Option<Self> {
        let first = *path.points.first()?;
        let wall = path.closed && path.kind == PathKind::OuterWall;
        wall.then(|| {
            let (mut least, mut most) = (first, first);
            for p in &path.points {
                least = Point2::new(least.x.min(p.x), least.y.min(p.y));
                most = Point2::new(most.x.max(p.x), most.y.max(p.y));
            }
            Self {
                outline: &path.points,
                area: area(&path.points).abs(),
                least,
                most,
            }
        })
    }

    fn holds(&self, p: Point2) -> bool {
        let in_box =
            p.x >= self.least.x && p.x <= self.most.x && p.y >= self.least.y && p.y <= self.most.y;
        in_box && contains(self.outline, p)
    }

    /// How far `p` is from the box round this island (mm).
    fn distance(&self, p: Point2) -> f32 {
        let nearest = Point2::new(
            p.x.clamp(self.least.x, self.most.x),
            p.y.clamp(self.least.y, self.most.y),
        );
        nearest.distance(p)
    }

    fn middle(&self) -> Point2 {
        Point2::new(
            (self.least.x + self.most.x) / 2.0,
            (self.least.y + self.most.y) / 2.0,
        )
    }
}

/// Which of many boxes may hold a place, without going through them all.
struct Finder {
    low: Point2,
    cell: f32,
    /// By cell, the boxes that reach into it, in their order.
    cells: Vec<Vec<usize>>,
}

impl Finder {
    const ACROSS: usize = 64;

    fn of(islands: &[Island]) -> Self {
        let (mut low, mut high) = (islands[0].least, islands[0].most);
        for i in islands {
            low = Point2::new(low.x.min(i.least.x), low.y.min(i.least.y));
            high = Point2::new(high.x.max(i.most.x), high.y.max(i.most.y));
        }
        let cell = (high.x - low.x).max(high.y - low.y).max(0.001) / Self::ACROSS as f32;
        let cells = vec![Vec::new(); Self::ACROSS * Self::ACROSS];
        let mut finder = Self { low, cell, cells };
        for (k, i) in islands.iter().enumerate() {
            let ((x, y), (right, up)) = (finder.cell_of(i.least), finder.cell_of(i.most));
            for row in y..=up {
                for column in x..=right {
                    finder.cells[row * Self::ACROSS + column].push(k);
                }
            }
        }
        finder
    }

    /// Places outside go to the nearest cell at the edge.
    fn cell_of(&self, p: Point2) -> (usize, usize) {
        let number = |v: f32| ((v / self.cell).max(0.0) as usize).min(Self::ACROSS - 1);
        (number(p.x - self.low.x), number(p.y - self.low.y))
    }

    fn near(&self, p: Point2) -> &[usize] {
        let (column, row) = self.cell_of(p);
        &self.cells[row * Self::ACROSS + column]
    }
}

/// The turn each of a layer's `paths` is printed in, with the nozzle at `from`: paths of
/// one island share a turn. The skirt and the like come before all islands, supports
/// after them. `None` when there are no two islands to choose between.
pub fn turns(paths: &[ToolPath], from: Point2) -> Option<Vec<usize>> {
    let (at, loops): (Vec<usize>, Vec<Island>) = paths
        .iter()
        .enumerate()
        .filter_map(|(i, p)| Some((i, Island::inside(p)?)))
        .unzip();
    if loops.len() < 2 {
        return None;
    }
    // A loop inside an odd number of others is a hole.
    let finder = Finder::of(&loops);
    let hole = |(k, l): (usize, &Island)| {
        let start = l.outline[0];
        let others = finder.near(start).iter().filter(|&&j| j != k);
        others.filter(|&&j| loops[j].holds(start)).count() % 2 == 1
    };
    let holes: Vec<bool> = loops.iter().enumerate().map(hole).collect();
    let (walls, islands): (Vec<usize>, Vec<Island>) = at
        .into_iter()
        .zip(loops)
        .zip(holes)
        .filter_map(|(l, hole)| (!hole).then_some(l))
        .unzip();
    if islands.len() < 2 {
        return None;
    }

    // Nearest first, each measured from the middle of the one before.
    let mut turn_of = vec![0; islands.len()];
    let mut left: Vec<usize> = (0..islands.len()).collect();
    let mut at = from;
    let mut turn = 1;
    while let Some(k) = (0..left.len()).min_by(|&a, &b| {
        let far = |k: usize| islands[left[k]].distance(at);
        far(a).total_cmp(&far(b))
    }) {
        let island = left.remove(k);
        turn_of[island] = turn;
        at = islands[island].middle();
        turn += 1;
    }

    let finder = Finder::of(&islands);
    let island_of = |i: usize, p: Point2| {
        if let Ok(own) = walls.binary_search(&i) {
            return Some(own);
        }
        let smallest = finder
            .near(p)
            .iter()
            .copied()
            .filter(|&k| islands[k].holds(p))
            .min_by(|&a, &b| islands[a].area.total_cmp(&islands[b].area));
        // Thin parts have lines outside every wall: they go with the nearest island.
        smallest.or_else(|| {
            (0..islands.len())
                .min_by(|&a, &b| islands[a].distance(p).total_cmp(&islands[b].distance(p)))
        })
    };
    let turns = paths.iter().enumerate().map(|(i, path)| match path.kind {
        PathKind::Skirt
        | PathKind::Brim
        | PathKind::Raft
        | PathKind::PrimeTower
        | PathKind::OozeShield => 0,
        PathKind::Support => turn,
        PathKind::OuterWall
        | PathKind::InnerWall
        | PathKind::GapFill
        | PathKind::TopSurface
        | PathKind::SolidInfill
        | PathKind::Bridge
        | PathKind::SparseInfill
        | PathKind::Ironing => path
            .points
            .first()
            .and_then(|p| island_of(i, *p))
            .map_or(0, |island| turn_of[island]),
    });
    Some(turns.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(kind: PathKind, x: f32, half: f32) -> ToolPath {
        let corner = |a: f32, b: f32| Point2::new(x + a * half, b * half);
        ToolPath {
            kind,
            points: vec![
                corner(-1.0, -1.0),
                corner(1.0, -1.0),
                corner(1.0, 1.0),
                corner(-1.0, 1.0),
            ],
            closed: true,
            width: None,
        }
    }

    #[test]
    fn test_paths_of_one_island_share_a_turn() {
        use PathKind::*;
        let paths = [
            square(Skirt, 0.0, 90.0),
            square(InnerWall, 0.0, 4.0),
            square(InnerWall, 50.0, 4.0),
            square(OuterWall, 0.0, 5.0),
            square(OuterWall, 50.0, 5.0),
            square(Support, 0.0, 1.0),
            square(SparseInfill, 50.0, 3.0),
        ];
        let from = |x: f32| turns(&paths, Point2::new(x, 0.0)).expect("two islands");
        assert_eq!(from(-20.0), [0, 1, 2, 1, 2, 3, 2]);
        assert_eq!(from(70.0), [0, 2, 1, 2, 1, 3, 1]);
    }

    #[test]
    fn test_walls_may_go_round_either_way() {
        // Variable-width walls all go the other way round, holes too.
        let mut paths = [
            square(PathKind::OuterWall, 0.0, 5.0),
            square(PathKind::OuterWall, 0.0, 2.0),
            square(PathKind::OuterWall, 50.0, 5.0),
        ];
        paths.iter_mut().for_each(|p| p.points.reverse());
        let turns = turns(&paths, Point2::new(-20.0, 0.0)).expect("two islands");
        assert_eq!(turns, [1, 1, 2]);
    }

    #[test]
    fn test_one_island_keeps_its_order() {
        let mut hole = square(PathKind::OuterWall, 0.0, 2.0);
        hole.points.reverse();
        let paths = [square(PathKind::OuterWall, 0.0, 5.0), hole];
        assert!(turns(&paths, Point2::new(0.0, 0.0)).is_none());
    }

    #[test]
    fn test_a_part_in_the_hole_of_another_is_an_island_of_its_own() {
        let mut hole = square(PathKind::OuterWall, 0.0, 10.0);
        hole.points.reverse();
        let paths = [
            square(PathKind::InnerWall, 0.0, 4.0),
            square(PathKind::OuterWall, 0.0, 20.0),
            hole,
            square(PathKind::OuterWall, 0.0, 5.0),
        ];
        let turns = turns(&paths, Point2::new(-60.0, 0.0)).expect("two islands");
        assert_eq!(turns, [2, 1, 1, 2]);
    }
}

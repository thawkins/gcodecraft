//! Tree supports: thin branches from each overhang that lean together and join on
//! the way down, keeping clear of the model.
//!
//! Tips are placed under the overhang points, one per square of the support line spacing
//! and per overhang above it, the top Z gap below the overhang. Under a sloping overhang
//! the model is nearer than the XY gap there: the tip starts at the first layer down where
//! it doesn't touch the model, and goes straight down until the slope has left it the
//! whole gap.
//!
//! Going down a layer at a time, every branch thickens from the tip diameter to the branch
//! diameter over 10 mm, leans (at most 40 degrees from upright) towards the nearest other
//! branch within 10 mm, and joins it when they touch. Joined branches make a trunk of up
//! to one and a half times the branch diameter. A branch must stay the XY gap clear of the
//! model: when it isn't, it steps away from the nearest place on the model, and if that
//! doesn't clear it, it gets thinner. It ends where there is no room for a tip.
//!
//! A branch stands on the model under it, or the bottom Z gap above it, or on the plate. A
//! slope flatter than branches may lean, or one it can't keep clear of, it is let down
//! onto: straight down and thinner as needed. What ended up standing on nothing is taken
//! away again, from the bottom up. Each branch is printed as rings one line width apart
//! filling its circle.

use super::{
    contains, distance_to_box, distance_to_loop, loops_box, nearest_on, Grid, PathKind, Polygon,
    PrintSettings, ToolPath, CELL_MM,
};
use crate::geometry::Point2;

/// Branches lean at most this far from upright (degrees).
const LEAN_DEG: f32 = 40.0;
/// Branches grow from tip to full width over this much height (mm).
const GROW_MM: f32 = 10.0;
/// Branches lean towards others at most this far away (mm).
const REACH_MM: f32 = 10.0;
/// How far a tip keeps from the sloping overhang it holds up (mm).
const TIP_ROOM_MM: f32 = 0.1;
/// A branch let down onto a slope gets no thinner than this radius (mm).
const FOOT_MM: f32 = 0.5;
/// Joined branches are at most this many times as wide as one branch.
const TRUNK: f32 = 1.5;
/// A branch is let down onto slopes of the model up to this steep (the tangent: 76 degrees).
const STEEPEST: f32 = 4.0;
/// An enforced overhang leaves at least this much room per mm down (half a degree).
const LEAST_RECEDING: f32 = 0.0087;

/// A cell to hold up, how high it is there, and whether an enforcer asks for it.
type OverhangPoint = (usize, f32, bool);

#[derive(Clone, Copy, Debug)]
struct Branch {
    at: Point2,
    radius: f32,
    /// Down to this layer it goes straight down, close under the slope it holds up.
    straight_to: usize,
    /// It is being let down onto a slope of the model under it.
    landing: bool,
}

/// The sliced model, layer by layer.
pub(super) struct Model<'a> {
    /// Its cells on the grid.
    pub masks: &'a [Vec<bool>],
    pub outlines: &'a [Vec<Polygon>],
    /// The top and the height of each layer.
    pub heights: &'a [(f32, f32)],
}

/// One layer of the model, for keeping clear of it: the outlines, each with the box round
/// it.
struct Around<'a>(Vec<(&'a Polygon, (Point2, Point2))>);

impl<'a> Around<'a> {
    fn new(outline: &'a [Polygon]) -> Self {
        let boxed = |o: &'a Polygon| Some((o, loops_box(std::slice::from_ref(o))?));
        Self(outline.iter().filter_map(boxed).collect())
    }

    /// Whether the model is at this point.
    fn covers(&self, at: Point2) -> bool {
        let round = self
            .0
            .iter()
            .filter(|(_, b)| distance_to_box(at, *b) <= 0.0);
        round.filter(|(o, _)| contains(o, at)).count() % 2 == 1
    }

    /// Whether a circle keeps `room` mm from the model. Measured on the outlines: walls
    /// thinner than a cell are not on the grid.
    fn clears(&self, at: Point2, radius: f32, room: f32) -> bool {
        self.room(at, radius + room) >= radius + room
    }

    /// A point moved `step` mm away from the nearest place on the model.
    fn away(&self, at: Point2, step: f32) -> Point2 {
        let mut nearest: Option<Point2> = None;
        for (o, b) in &self.0 {
            // Not the outlines that are farther than what was found.
            if nearest.is_some_and(|p| distance_to_box(at, *b) >= at.distance(p)) {
                continue;
            }
            let ends = o.iter().zip(o.iter().cycle().skip(1));
            let places = ends.map(|(a, b)| nearest_on(at, *a, *b));
            nearest = nearest
                .into_iter()
                .chain(places)
                .min_by(|p, q| at.distance(*p).total_cmp(&at.distance(*q)));
        }
        match nearest.map(|p| (p, at.distance(p))) {
            Some((p, far)) if far > 1e-6 => {
                let by = step / far;
                Point2::new(at.x + (at.x - p.x) * by, at.y + (at.y - p.y) * by)
            }
            Some(_) | None => at,
        }
    }

    /// How far a point is from the model in mm, 0 in it. No more than `most`.
    fn room(&self, at: Point2, most: f32) -> f32 {
        let near = |least: f32, (o, b): &(&Polygon, _)| match distance_to_box(at, *b) < least {
            true => distance_to_loop(at, o).min(least),
            false => least,
        };
        let room = self.0.iter().fold(most, near);
        if self.covers(at) {
            0.0
        } else {
            room
        }
    }
}

/// Tree support lines for every layer, and the cells where branches stand on the plate
/// (for the support raft). `overhangs` are (cell, height) points to hold up: those steeper
/// than the support angle, and those in an enforcer, which can be nearly upright.
pub(super) fn tree_supports(
    grid: &Grid,
    [overhangs, enforced]: [&[(usize, f32)]; 2],
    model: &Model,
    settings: &PrintSettings,
    lw: f32,
) -> (Vec<Vec<ToolPath>>, Vec<bool>) {
    let Model {
        masks,
        outlines,
        heights,
    } = *model;
    let n = heights.len();
    let mut out = vec![Vec::new(); n];
    let mut plate = vec![false; grid.cells()];
    if n == 0 {
        return (out, plate);
    }
    let tip_r = settings.tree_tip_diameter / 2.0;
    let branch_r = (settings.tree_branch_diameter / 2.0).max(tip_r);
    let gap = settings.support_xy_gap;
    // Tips: one per square of the line spacing that has overhang in it, starting at the
    // layer the top Z gap below it.
    let step = ((settings.support_spacing / CELL_MM).round() as usize).max(1);
    let mut first_model = vec![n; grid.cells()];
    for (i, mask) in masks.iter().enumerate().rev() {
        for (f, m) in first_model.iter_mut().zip(mask) {
            if *m {
                *f = i;
            }
        }
    }
    let mut squares: std::collections::BTreeMap<(usize, usize), Vec<OverhangPoint>> =
        std::collections::BTreeMap::new();
    let enforced = enforced.iter().map(|&(cell, h)| (cell, h, true));
    for point in enforced.chain(overhangs.iter().map(|&(cell, h)| (cell, h, false))) {
        let key = ((point.0 / grid.w) / step, (point.0 % grid.w) / step);
        squares.entry(key).or_default().push(point);
    }
    let around: Vec<Around> = outlines.iter().map(|o| Around::new(o)).collect();
    // Whether the model under this point on layer `i` is a slope of at most this tangent: it
    // comes under it at most that many times as far down as it is away.
    let over_slope = |at: Point2, i: usize, need: f32, tangent: f32| {
        let room = around[i].room(at, need);
        let floor = heights[i].0 - tangent * room - heights[i].1;
        let mut under = (0..i).rev().take_while(|&j| heights[j].0 >= floor);
        !settings.supports_on_plate_only && under.any(|j| around[j].covers(at))
    };
    let mut starts: Vec<Vec<Branch>> = vec![Vec::new(); n];
    // How far down a slope just steep enough to need support is the whole gap away.
    let drop = (gap + tip_r) / settings.support_angle.to_radians().tan().max(0.5);
    // Where the tip for an overhang point starts, and on which layer.
    let tip = |&(cell, h, enforced): &OverhangPoint| -> Option<(usize, Branch)> {
        let k = heights
            .partition_point(|(z, lh)| z + settings.support_top_gap.unwrap_or(lh.max(0.15)) < h);
        if k == 0 || (settings.supports_on_plate_only && first_model[cell] < k) {
            return None;
        }
        let at = grid.center(cell % grid.w, cell / grid.w);
        let clears = |i: usize, room: f32| around[i].clears(at, tip_r, room);
        let (first, height) = heights[k - 1];
        // The highest layer with the whole gap. A slope that needs support leaves it within
        // `drop`; beside a wall there is no such layer, and no tip. An enforced overhang
        // may be steep: the search goes on for as long as the model recedes.
        let lowest = first - drop - 2.0 * height;
        let start = around[k - 1].room(at, tip_r + gap);
        let recedes = |i: usize| {
            let room = around[i].room(at, tip_r + gap);
            room >= start + (first - heights[i].0) * LEAST_RECEDING
        };
        let mut near = (0..k)
            .rev()
            .take_while(|&i| heights[i].0 >= lowest || (enforced && recedes(i)));
        let whole = near.find(|&i| {
            clears(i, gap) || (enforced && i == 0 && recedes(0) && clears(0, TIP_ROOM_MM))
        });
        let Some(whole) = whole else {
            // Close above a slope of the model there is no such layer either.
            let top = (0..k)
                .rev()
                .take_while(|&i| heights[i].0 >= lowest)
                .find(|&i| clears(i, TIP_ROOM_MM));
            let top = top.filter(|&i| over_slope(at, i, tip_r + gap, STEEPEST))?;
            let tip = Branch {
                at,
                radius: tip_r,
                straight_to: top,
                landing: true,
            };
            return Some((top, tip));
        };
        let top = (whole..k)
            .take_while(|&i| i == whole || clears(i, TIP_ROOM_MM))
            .last()
            .unwrap_or(whole);
        let tip = Branch {
            at,
            radius: tip_r,
            straight_to: whole,
            landing: false,
        };
        Some((top, tip))
    };
    // Overhangs far above each other have a tip each, at the lowest point.
    let level = 2.0 * step as f32 * CELL_MM;
    let mut put: Vec<(Point2, f32)> = Vec::new();
    let mut others: Vec<&OverhangPoint> = Vec::new();
    for points in squares.values_mut() {
        points.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        for points in points.chunk_by(|a, b| b.1 - a.1 < level) {
            if let Some((top, tip)) = tip(&points[0]) {
                put.push((tip.at, points[0].1));
                starts[top].push(tip);
            } else {
                others.extend(&points[1..]);
            }
        }
    }
    // Where there is no room at that point, at another one that no tip is near to.
    for point in others {
        let at = grid.center(point.0 % grid.w, point.0 / grid.w);
        let near = |(p, h): &(Point2, f32)| {
            p.distance(at) < step as f32 * CELL_MM && (h - point.1).abs() < level
        };
        if put.iter().any(near) {
            continue;
        }
        if let Some((top, tip)) = tip(point) {
            put.push((at, point.1));
            starts[top].push(tip);
        }
    }

    let mut layers: Vec<Vec<Branch>> = vec![Vec::new(); n];
    let mut branches: Vec<Branch> = Vec::new();
    // Layer `i` and those less than the bottom Z gap under it, from the top.
    let gap_under = |i: usize| {
        let (top, height) = heights[i];
        let floor = top - height - settings.support_bottom_gap;
        let under = (0..i).rev().take_while(move |&j| heights[j].0 > floor);
        std::iter::once(i).chain(under)
    };
    // Whether a circle has the model right under it on layer `i`, or within the bottom Z gap.
    let on_model = |at: Point2, radius: f32, i: usize| {
        gap_under(i).any(|j| around[j].covers(at) || !around[j].clears(at, radius, 0.0))
    };
    for i in (0..n).rev() {
        let (_, height) = heights[i];
        // The bottom Z gap counts under all of a branch: a slope is nearest at its edge.
        let clear =
            |b: &Branch| around[i].clears(b.at, b.radius, gap) && !on_model(b.at, b.radius, i);
        // Straight down onto the slope under it, as wide as there is room for.
        let let_down = |b: &Branch| {
            let radius = gap_under(i).fold(b.radius, |r, j| around[j].room(b.at, r));
            (radius >= FOOT_MM.min(b.radius)).then_some(Branch {
                radius,
                landing: true,
                ..*b
            })
        };
        // Branches from the layer above lean, grow and keep clear.
        let lean = height * LEAN_DEG.to_radians().tan();
        let grow = (branch_r - tip_r) * height / GROW_MM;
        let above = std::mem::take(&mut branches);
        let mut near = Near::new(REACH_MM);
        for (k, b) in above.iter().enumerate() {
            near.put(b.at, k);
        }
        for (k, b) in above.iter().enumerate() {
            if b.landing {
                branches.extend(let_down(b));
                continue;
            }
            if i >= b.straight_to {
                branches.push(*b);
                continue;
            }
            let mut next = Branch {
                radius: (b.radius + grow).min(branch_r.max(b.radius)),
                ..*b
            };
            let others = near.around(b.at).into_iter().filter(|j| *j != k);
            let nearest = others
                .map(|j| above[j].at)
                .min_by(|p, q| b.at.distance(*p).total_cmp(&b.at.distance(*q)))
                .filter(|o| b.at.distance(*o) < REACH_MM);
            if let Some(o) = nearest {
                next.at = toward(b.at, o, lean.min(b.at.distance(o) / 2.0));
            }
            // On a slope flatter than a branch may lean it stands, rather than slide down it.
            let need = b.radius + gap;
            if !clear(&next) && over_slope(b.at, i, need, 1.0 / LEAN_DEG.to_radians().tan()) {
                if let Some(down) = let_down(b) {
                    branches.push(down);
                    continue;
                }
            }
            // Rather stay where it was, or as thin as it was, than end.
            let aside = |b: Branch| {
                let mut near = gap_under(i).filter(|&j| !around[j].clears(b.at, b.radius, 0.0));
                Branch {
                    at: around[near.next().unwrap_or(i)].away(b.at, lean * 2.0),
                    ..b
                }
            };
            let way = Some(next)
                .filter(clear)
                .or_else(|| Some(aside(next)).filter(clear))
                .or_else(|| Some(*b).filter(clear))
                .or_else(|| Some(aside(*b)).filter(clear));
            branches.extend(way.or_else(|| {
                let room = gap_under(i).fold(need, |r, j| around[j].room(b.at, r));
                // Near its foot a slope may end before the branch: then it is let down onto
                // the plate.
                let low = heights[i].0 <= STEEPEST * room;
                if low || over_slope(b.at, i, need, STEEPEST) {
                    return let_down(b);
                }
                // Past a ledge or a wall, thinner and if need be nearer than the gap.
                (room >= tip_r + TIP_ROOM_MM).then_some(Branch {
                    radius: (room - gap).max(tip_r),
                    ..*b
                })
            }));
        }
        branches.extend(starts[i].iter().copied());
        // Branches that touch join, at their middle.
        branches = join(branches, branch_r * TRUNK, i, &clear);
        // A branch over the model, or within the bottom Z gap of it, stops here.
        branches.retain(|b| !on_model(b.at, 0.0, i));
        layers[i].clone_from(&branches);
    }

    // From the bottom up: what stands on nothing goes.
    for i in 1..n {
        let (below, here) = layers.split_at_mut(i);
        let below = &below[i - 1];
        // One layer lower it would be too near to the model: it stands on that.
        let stands = |b: &Branch| {
            let landed = b.landing && on_model(b.at, FOOT_MM.min(b.radius), i - 1);
            !settings.supports_on_plate_only && (landed || on_model(b.at, b.radius / 2.0, i - 1))
        };
        here[0].retain(|b| {
            below
                .iter()
                .any(|o| o.at.distance(b.at) < o.radius.max(b.radius))
                || stands(b)
        });
    }
    for (paths, branches) in out.iter_mut().zip(&layers) {
        paths.extend(branches.iter().flat_map(|b| rings(b, lw)));
    }
    for b in &layers[0] {
        let r = (b.radius / CELL_MM).ceil() as i64;
        let (cx, cy) = (
            ((b.at.x - grid.x0) / CELL_MM) as i64,
            ((b.at.y - grid.y0) / CELL_MM) as i64,
        );
        for y in (cy - r).max(0)..=(cy + r).min(grid.h as i64 - 1) {
            for x in (cx - r).max(0)..=(cx + r).min(grid.w as i64 - 1) {
                plate[y as usize * grid.w + x as usize] = true;
            }
        }
    }
    (out, plate)
}

/// `from` moved `step` mm towards `to` (no further than `to`).
fn toward(from: Point2, to: Point2, step: f32) -> Point2 {
    let d = from.distance(to);
    if d < 1e-6 {
        return from;
    }
    let t = (step / d).min(1.0);
    Point2::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t)
}

/// Numbered points, to find those near a place without going through all.
struct Near {
    /// How far away it finds all of them, in mm.
    reach: f32,
    squares: std::collections::HashMap<(i32, i32), Vec<usize>>,
}

impl Near {
    fn new(reach: f32) -> Self {
        Self {
            reach: reach.max(CELL_MM),
            squares: std::collections::HashMap::new(),
        }
    }

    fn square(&self, at: Point2) -> (i32, i32) {
        let of = |v: f32| (v / self.reach).floor() as i32;
        (of(at.x), of(at.y))
    }

    /// Adds a point. One that has moved is added again, and is found at both places.
    fn put(&mut self, at: Point2, number: usize) {
        self.squares
            .entry(self.square(at))
            .or_default()
            .push(number);
    }

    /// The points within reach of a place, and some farther away, in order.
    fn around(&self, at: Point2) -> Vec<usize> {
        let (x, y) = self.square(at);
        let squares = (y - 1..=y + 1).flat_map(|y| (x - 1..=x + 1).map(move |x| (x, y)));
        let mut found: Vec<usize> = squares
            .filter_map(|square| self.squares.get(&square))
            .flatten()
            .copied()
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }
}

/// Joins branches that touch, until none do, into branches as wide as both together, up
/// to a radius of `most`. Tips still going straight down on layer `i` are left alone, as
/// are those being let down, and two that would not be `clear` of the model as one.
fn join(
    branches: Vec<Branch>,
    most: f32,
    i: usize,
    clear: &impl Fn(&Branch) -> bool,
) -> Vec<Branch> {
    // Two touch when they are nearer than half their radii together.
    let widest = branches.iter().fold(most, |r, b| r.max(b.radius));
    let mut near = Near::new(widest);
    for (k, b) in branches.iter().enumerate() {
        near.put(b.at, k);
    }
    let mut slots: Vec<Option<Branch>> = branches.into_iter().map(Some).collect();
    let busy = |b: &Branch| b.landing || i >= b.straight_to;
    for a in 0..slots.len() {
        // As one it may touch others, also those before it, so it looks at all again.
        while let Some(p) = slots[a].filter(|p| !busy(p)) {
            let joined = near.around(p.at).into_iter().find_map(|b| {
                let q = slots[b].filter(|q| b != a && !busy(q))?;
                if p.at.distance(q.at) >= (p.radius + q.radius) * 0.5 {
                    return None;
                }
                let one = as_one(&p, &q, most);
                let thin = Branch {
                    radius: p.radius.max(q.radius),
                    ..one
                };
                Some((b, [one, thin].into_iter().find(clear)?))
            });
            let Some((b, one)) = joined else { break };
            (slots[a], slots[b]) = (Some(one), None);
            near.put(one.at, a);
        }
    }
    slots.into_iter().flatten().collect()
}

/// Two branches as one, at their middle by weight.
fn as_one(p: &Branch, q: &Branch, most: f32) -> Branch {
    let (wp, wq) = (p.radius * p.radius, q.radius * q.radius);
    Branch {
        at: toward(p.at, q.at, p.at.distance(q.at) * wq / (wp + wq)),
        radius: (wp + wq).sqrt().min(most.max(p.radius).max(q.radius)),
        straight_to: p.straight_to.min(q.straight_to),
        landing: false,
    }
}

/// A branch's circle filled with rings one line width apart, the outermost half a line
/// width inside its edge.
fn rings(b: &Branch, lw: f32) -> Vec<ToolPath> {
    let mut out = Vec::new();
    let mut r = (b.radius - lw / 2.0).max(lw * 0.25);
    loop {
        let sides = ((std::f32::consts::TAU * r / 0.8).ceil() as usize).clamp(6, 64);
        let points = (0..sides)
            .map(|k| {
                let a = std::f32::consts::TAU * k as f32 / sides as f32;
                Point2::new(b.at.x + r * a.cos(), b.at.y + r * a.sin())
            })
            .collect();
        out.push(ToolPath {
            kind: PathKind::Support,
            points,
            closed: true,
            width: None,
        });
        r -= lw;
        if r < lw * 0.5 {
            break;
        }
    }
    out
}

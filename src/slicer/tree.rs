//! Tree supports: thin branches from each overhang that lean together and join on
//! the way down, keeping clear of the model.
//!
//! Tips are placed under the overhang points, one per square of the support line
//! spacing, the top Z gap below the overhang. Under a sloping overhang the model is nearer
//! than the XY gap there: the tip starts at the first layer down where it doesn't touch
//! the model, and goes straight down until the slope has left it the whole gap.
//!
//! Going down a layer at a time, every branch thickens from the tip diameter to the branch
//! diameter over 10 mm, leans (at most 40 degrees from upright) towards the nearest other
//! branch within 10 mm, and joins it when they touch. Joined branches make a trunk of up
//! to twice the branch diameter. A branch must stay the XY gap clear of the model: when it
//! isn't, it steps away from the model along the grid's distance field, and if that
//! doesn't clear it, it ends. A branch over the model (or within the bottom Z gap of it)
//! stops there; the rest reach the plate. What ended up standing on nothing is taken away
//! again, from the bottom up. Each branch is printed as rings one line width apart
//! filling its circle.

use super::{
    contains, distance_to_box, distance_to_loop, loops_box, Grid, PathKind, Polygon, PrintSettings,
    ToolPath, CELL_MM,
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
/// Joined branches are at most this many times as wide as one branch.
const TRUNK: f32 = 2.0;

#[derive(Clone, Copy, Debug)]
struct Branch {
    at: Point2,
    radius: f32,
    /// Down to this layer it goes straight down, close under the slope it holds up.
    straight_to: usize,
}

/// One layer of the model, for keeping clear of it.
struct Around<'a> {
    /// The outlines, each with the box round it.
    loops: Vec<(&'a Polygon, (Point2, Point2))>,
    /// The distance (in cells) from each cell to the model.
    dist: Vec<f32>,
}

impl<'a> Around<'a> {
    fn new(grid: &Grid, outline: &'a [Polygon], mask: &[bool]) -> Self {
        let free: Vec<bool> = mask.iter().map(|m| !m).collect();
        let boxed = |o: &'a Polygon| Some((o, loops_box(std::slice::from_ref(o))?));
        Self {
            loops: outline.iter().filter_map(boxed).collect(),
            dist: super::lightning::distance_to_outside(grid, &free),
        }
    }

    /// Whether a circle keeps `room` mm from the model. Measured on the outlines: walls
    /// thinner than a cell are not on the grid.
    fn clears(&self, at: Point2, radius: f32, room: f32) -> bool {
        let need = radius + room;
        let near = |b: &(Point2, Point2)| distance_to_box(at, *b);
        let round = self.loops.iter().filter(|(_, b)| near(b) <= 0.0);
        let inside = round.filter(|(o, _)| contains(o, at)).count() % 2 == 1;
        let close = |(o, b): &(&Polygon, _)| near(b) < need && distance_to_loop(at, o) < need;
        !inside && !self.loops.iter().any(close)
    }
}

/// Tree support lines for every layer, and the cells where branches stand on the plate
/// (for the support raft). `overhangs` are (cell, height) points to hold up, `masks`
/// the model's cells per layer, `outlines` its outlines, `heights` the layers' (top, height).
pub(super) fn tree_supports(
    grid: &Grid,
    overhangs: &[(usize, f32)],
    masks: &[Vec<bool>],
    outlines: &[Vec<Polygon>],
    heights: &[(f32, f32)],
    settings: &PrintSettings,
    lw: f32,
) -> (Vec<Vec<ToolPath>>, Vec<bool>) {
    let n = heights.len();
    let mut out = vec![Vec::new(); n];
    let mut plate = vec![false; grid.cells()];
    if n == 0 {
        return (out, plate);
    }
    let tip_r = settings.tree_tip_diameter / 2.0;
    let branch_r = (settings.tree_branch_diameter / 2.0).max(tip_r);
    let gap = settings.support_xy_gap;
    // Tips: one per square of the line spacing that has overhang in it, at the lowest
    // overhang there, starting at the layer the top Z gap below it.
    let step = ((settings.support_spacing / CELL_MM).round() as usize).max(1);
    let mut first_model = vec![n; grid.cells()];
    for (i, mask) in masks.iter().enumerate().rev() {
        for (f, m) in first_model.iter_mut().zip(mask) {
            if *m {
                *f = i;
            }
        }
    }
    let mut squares: std::collections::HashMap<(usize, usize), (usize, f32)> =
        std::collections::HashMap::new();
    for &(cell, h) in overhangs {
        let key = ((cell % grid.w) / step, (cell / grid.w) / step);
        let e = squares.entry(key).or_insert((cell, h));
        if h < e.1 {
            *e = (cell, h);
        }
    }
    let around: Vec<Around> = (0..n)
        .map(|i| Around::new(grid, &outlines[i], &masks[i]))
        .collect();
    let mut starts: Vec<Vec<Branch>> = vec![Vec::new(); n];
    let mut tips: Vec<(usize, f32)> = squares.into_values().collect();
    tips.sort_by_key(|(c, _)| *c);
    // How far down a slope just steep enough to need support is the whole gap away.
    let drop = (gap + tip_r) / settings.support_angle.to_radians().tan().max(0.5);
    for (cell, h) in tips {
        let k = heights
            .partition_point(|(z, lh)| z + settings.support_top_gap.unwrap_or(lh.max(0.15)) < h);
        if k == 0 || (settings.supports_on_plate_only && first_model[cell] < k) {
            continue;
        }
        let at = grid.center(cell % grid.w, cell / grid.w);
        let clears = |i: usize, room: f32| around[i].clears(at, tip_r, room);
        // The highest layer with the whole gap. A slope that needs support leaves it within
        // `drop`; beside a wall there is no such layer, and no tip.
        let lowest = h - drop - 2.0 * heights[k - 1].1;
        let mut near = (0..k).rev().take_while(|&i| heights[i].0 >= lowest);
        let Some(whole) = near.find(|&i| clears(i, gap)) else {
            continue;
        };
        let top = (whole..k)
            .take_while(|&i| i == whole || clears(i, TIP_ROOM_MM))
            .last()
            .unwrap_or(whole);
        starts[top].push(Branch {
            at,
            radius: tip_r,
            straight_to: whole,
        });
    }

    let mut layers: Vec<Vec<Branch>> = vec![Vec::new(); n];
    let mut branches: Vec<Branch> = Vec::new();
    // Whether a circle has the model right under it on layer `i`, or within the bottom Z gap.
    let on_model = |at: Point2, radius: f32, i: usize| {
        let (top, height) = heights[i];
        let floor = top - height - settings.support_bottom_gap;
        let mut under = (0..i).rev().take_while(|&j| heights[j].0 > floor);
        let on = |j: usize| !around[j].clears(at, radius, 0.0);
        on(i) || under.any(on)
    };
    for i in (0..n).rev() {
        let (_, height) = heights[i];
        let clear = |b: &Branch| around[i].clears(b.at, b.radius, gap);
        // Branches from the layer above lean, grow and keep clear.
        let lean = height * LEAN_DEG.to_radians().tan();
        let grow = (branch_r - tip_r) * height / GROW_MM;
        let above = std::mem::take(&mut branches);
        for (k, b) in above.iter().enumerate() {
            if i >= b.straight_to {
                branches.push(*b);
                continue;
            }
            let mut next = Branch {
                radius: (b.radius + grow).min(branch_r.max(b.radius)),
                ..*b
            };
            let nearest = above
                .iter()
                .enumerate()
                .filter(|(j, _)| *j != k)
                .map(|(_, o)| o.at)
                .min_by(|p, q| b.at.distance(*p).total_cmp(&b.at.distance(*q)))
                .filter(|o| b.at.distance(*o) < REACH_MM);
            if let Some(o) = nearest {
                next.at = toward(b.at, o, lean.min(b.at.distance(o) / 2.0));
            }
            // Rather stay where it was, or as thin as it was, than end.
            let aside = away(grid, &around[i].dist, next.at, lean * 2.0);
            let back = away(grid, &around[i].dist, b.at, lean * 2.0);
            let ways = [
                next,
                Branch { at: aside, ..next },
                *b,
                Branch { at: back, ..*b },
            ];
            branches.extend(ways.into_iter().find(clear));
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
        let stands =
            |b: &Branch| !settings.supports_on_plate_only && on_model(b.at, b.radius / 2.0, i - 1);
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

/// `at` moved up to `step` mm away from the model: towards the neighbouring cell
/// farthest from it.
fn away(grid: &Grid, dist: &[f32], at: Point2, step: f32) -> Point2 {
    let c = grid.index_of(at);
    let (x, y) = ((c % grid.w) as i64, (c / grid.w) as i64);
    let mut best = (dist[c], c);
    for dy in -1..=1 {
        for dx in -1..=1 {
            let (nx, ny) = (x + dx, y + dy);
            if nx < 0 || ny < 0 || nx >= grid.w as i64 || ny >= grid.h as i64 {
                continue;
            }
            let nc = ny as usize * grid.w + nx as usize;
            if dist[nc] > best.0 {
                best = (dist[nc], nc);
            }
        }
    }
    toward(at, grid.center(best.1 % grid.w, best.1 / grid.w), step)
}

/// Joins branches that touch, until none do, into branches as wide as both together, up
/// to a radius of `most`. Tips still going straight down on layer `i` are left alone, and
/// so are two that would not be `clear` of the model as one.
fn join(
    mut branches: Vec<Branch>,
    most: f32,
    i: usize,
    clear: &impl Fn(&Branch) -> bool,
) -> Vec<Branch> {
    let mut a = 0;
    while a < branches.len() {
        let p = branches[a];
        let joined = (a + 1..branches.len()).find_map(|b| {
            let q = branches[b];
            let touch = p.at.distance(q.at) < (p.radius + q.radius) * 0.5;
            if !touch || i >= p.straight_to || i >= q.straight_to {
                return None;
            }
            let one = as_one(&p, &q, most);
            let thin = Branch {
                radius: p.radius.max(q.radius),
                ..one
            };
            Some((b, [one, thin].into_iter().find(clear)?))
        });
        match joined {
            // It may touch one that was passed over before: start again.
            Some((b, one)) => {
                branches[a] = one;
                branches.swap_remove(b);
                a = 0;
            }
            None => a += 1,
        }
    }
    branches
}

/// Two branches as one, at their middle by weight.
fn as_one(p: &Branch, q: &Branch, most: f32) -> Branch {
    let (wp, wq) = (p.radius * p.radius, q.radius * q.radius);
    Branch {
        at: toward(p.at, q.at, p.at.distance(q.at) * wq / (wp + wq)),
        radius: (wp + wq).sqrt().min(most.max(p.radius).max(q.radius)),
        straight_to: p.straight_to.min(q.straight_to),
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

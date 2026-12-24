//! Makes a sketch follow its rules: fixed lengths, radii and angles, and equal sizes. Arcs
//! stay round as well.
//!
//! Each rule is an equation in the places of the points and the radii of the circles. They
//! are solved together by Newton's method, always taking the step that moves things least,
//! so what no rule speaks of stays where it is.

use super::sketch::{Form, Rule, Sketch, Vec2};
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

/// The most equations solved together; more would take too long while dragging.
const MAX_EQUATIONS: usize = 400;
const MAX_STEPS: usize = 60;
/// Lengths and angles are met when they are this near, in mm and radians.
const MET: f64 = 2e-6;
/// When solving is needed, it goes on until they are this near.
const SOLVED: f64 = 1e-9;
/// Places are rounded to this many mm, which takes out the last digits that solving leaves.
const ROUND: f64 = 1e-6;
/// One equation: how far off it is, and how that changes with each number it is about.
/// Number 2i is a point's X, 2i + 1 its Y; the radii of circles come after the points.
struct Equation {
    off: f64,
    slopes: Vec<(usize, f64)>,
}

/// A length in the sketch, with how it changes.
struct Length {
    is: f64,
    slopes: Vec<(usize, f64)>,
}

/// Brings an angle into the range from -PI to PI.
fn wrapped(angle: f64) -> f64 {
    (angle + PI).rem_euclid(TAU) - PI
}

impl Sketch {
    /// Moves what has to move for all rules to be met. The points in `held` stay unless
    /// there is no other way. When the rules contradict each other nothing changes.
    pub fn solve(&mut self, held: &[usize]) -> Result<(), String> {
        if self.rules.is_empty() {
            return Ok(());
        }
        // Best is when only what is right beside the held points moves, so that a dragged
        // corner of a rectangle leaves the opposite one where it is.
        let beside = self.curves.iter().map(|c| c.form.points());
        let beside = beside.filter(|points| points.iter().any(|p| held.contains(p)));
        let beside: Vec<usize> = beside.flatten().collect();
        let far = |p: &usize| !beside.contains(p);
        let all = || 0..self.points.len();
        let first: Vec<usize> = all().filter(|p| held.contains(p) || far(p)).collect();
        for fixed in [&first, held, &[]] {
            if let Some(solved) = self.solved(fixed)? {
                *self = solved;
                return Ok(());
            }
        }
        Err("These sizes and angles contradict each other.".into())
    }

    /// The sketch with all rules met and these points where they are; `None` when that can't
    /// be.
    fn solved(&self, fixed: &[usize]) -> Result<Option<Self>, String> {
        let free = |number: usize| !fixed.contains(&(number / 2));
        let mut now = self.clone();
        let mut equations = now.equations();
        if equations.len() > MAX_EQUATIONS {
            return Err("The sketch has too many fixed sizes to work out.".into());
        }
        for step in 0..MAX_STEPS {
            let off = total(&equations);
            let enough = if step == 0 { MET } else { SOLVED };
            if equations.iter().all(|e| e.off.abs() < enough) {
                let round = |v: f64| (v / ROUND).round() * ROUND;
                for (p, was) in now.points.iter_mut().zip(&self.points) {
                    if p != was {
                        *p = Vec2::new(round(p.x), round(p.y));
                    }
                }
                return Ok(Some(now));
            }
            let step = least_step(&equations, free);
            // A full step can go too far when things have to move a lot.
            let mut share = 1.0;
            let mut next = now.moved(&step, share);
            while total(&next.equations()) >= off && share > 1e-3 {
                share /= 2.0;
                next = now.moved(&step, share);
            }
            if total(&next.equations()) > off * 0.999 {
                return Ok(None);
            }
            now = next;
            equations = now.equations();
        }
        Ok(None)
    }

    /// Works a rule in, in place of one that says something else about the same thing. With
    /// `keep` it holds from now on. When it can't be met nothing changes.
    pub fn apply(&mut self, rule: Rule, keep: bool) -> Result<(), String> {
        let mut new = self.clone();
        new.rules.retain(|r| !r.same_subject(&rule));
        new.rules.push(rule);
        // The start of what is changed stays where it is.
        let first = match rule {
            Rule::Size { curve, .. } => curve,
            Rule::Angle { line, .. } => line,
            Rule::Equal { curves } => curves[1],
        };
        let held = new.curves.get(first).map(|c| c.form.points());
        let held = held.and_then(|p| p.first().copied());
        new.solve(held.as_slice())?;
        if !keep {
            new.rules.pop();
        }
        *self = new;
        Ok(())
    }

    /// The length of a line or the radius of an arc or circle; `None` for a smooth curve.
    pub fn size_of(&self, curve: usize) -> Option<f64> {
        self.length(curve).map(|l| l.is)
    }

    /// The angle of a line, anticlockwise in degrees, from another one or from X.
    pub fn angle_of(&self, line: usize, from: Option<usize>) -> Option<f64> {
        let from = match from {
            Some(from) => self.way(from)?.2.angle(),
            None => 0.0,
        };
        Some(wrapped(self.way(line)?.2.angle() - from).to_degrees())
    }

    /// Whether something holds that says the same kind of thing about the same curves.
    pub fn is_fixed(&self, rule: &Rule) -> bool {
        self.rules.iter().any(|r| r.same_subject(rule))
    }

    /// What is written beside the curves that have a fixed size or angle: where, and what.
    /// Level and upright lines have nothing.
    pub fn notes(&self) -> Vec<(Vec2, String)> {
        let middle = |curve: usize| {
            let points = self.flattened(curve, 0.1);
            // Halfway a line there is no point.
            match points.as_slice() {
                [a, b] => (*a + *b) * 0.5,
                points => points.get(points.len() / 2).copied().unwrap_or_default(),
            }
        };
        let note = |rule: &Rule| match *rule {
            Rule::Size { curve, mm } => {
                let round = matches!(
                    self.curves.get(curve)?.form,
                    Form::Arc { .. } | Form::Circle { .. }
                );
                let radius = if round { "R " } else { "" };
                Some((middle(curve), format!("{radius}{mm:.2}")))
            }
            Rule::Angle {
                line,
                from: None,
                degrees,
            } => {
                let square = (degrees / 90.0).fract().abs() < 1e-9;
                (!square).then(|| (middle(line), format!("{degrees:.1}°")))
            }
            Rule::Angle { from: Some(_), .. } | Rule::Equal { .. } => None,
        };
        self.rules.iter().filter_map(note).collect()
    }

    /// The ends of a line and the way from one to the other.
    fn way(&self, line: usize) -> Option<(usize, usize, Vec2)> {
        match self.curves.get(line)?.form {
            Form::Line { from, to } => Some((from, to, self.points[to] - self.points[from])),
            Form::Arc { .. } | Form::Circle { .. } | Form::Spline { .. } => None,
        }
    }

    fn length(&self, curve: usize) -> Option<Length> {
        match self.curves.get(curve)?.form {
            Form::Line { from, to } => Some(self.distance(from, to)),
            Form::Arc { middle, from, .. } => Some(self.distance(middle, from)),
            Form::Circle { radius, .. } => Some(Length {
                is: radius,
                slopes: vec![(self.points.len() * 2 + curve, 1.0)],
            }),
            Form::Spline { .. } => None,
        }
    }

    fn distance(&self, a: usize, b: usize) -> Length {
        let along = self.points[b] - self.points[a];
        let is = along.length();
        let way = match is {
            0.0 => Vec2::new(1.0, 0.0),
            _ => along * (1.0 / is),
        };
        let slopes = vec![
            (2 * a, -way.x),
            (2 * a + 1, -way.y),
            (2 * b, way.x),
            (2 * b + 1, way.y),
        ];
        Length { is, slopes }
    }

    /// The rules as equations, with one for each arc. Rules about something else than they
    /// can be about say nothing.
    fn equations(&self) -> Vec<Equation> {
        let less = |a: Length, b: Length| {
            let back = b.slopes.into_iter().map(|(i, s)| (i, -s));
            Equation {
                off: a.is - b.is,
                slopes: a.slopes.into_iter().chain(back).collect(),
            }
        };
        let turning = |line: usize, sign: f64| {
            let (from, to, way) = self.way(line)?;
            let by = sign / way.dot(way).max(1e-12);
            let (x, y) = (-way.y * by, way.x * by);
            let slopes = [
                (2 * from, -x),
                (2 * from + 1, -y),
                (2 * to, x),
                (2 * to + 1, y),
            ];
            Some((way.angle(), slopes))
        };
        let rule = |rule: &Rule| -> Option<Equation> {
            Some(match *rule {
                Rule::Size { curve, mm } => {
                    let Length { is, slopes } = self.length(curve)?;
                    let off = is - mm;
                    Equation { off, slopes }
                }
                Rule::Angle {
                    line,
                    from,
                    degrees,
                } => {
                    let (mut angle, slopes) = turning(line, 1.0)?;
                    let mut slopes = slopes.to_vec();
                    if let Some(from) = from {
                        let (start, more) = turning(from, -1.0)?;
                        angle -= start;
                        slopes.extend(more);
                    }
                    let off = wrapped(angle - degrees.to_radians());
                    Equation { off, slopes }
                }
                Rule::Equal { curves: [a, b] } => less(self.length(b)?, self.length(a)?),
            })
        };
        let arc = |form: &Form| match *form {
            Form::Arc { middle, from, to } => {
                Some(less(self.distance(middle, to), self.distance(middle, from)))
            }
            Form::Line { .. } | Form::Circle { .. } | Form::Spline { .. } => None,
        };
        let arcs = self.curves.iter().filter_map(|c| arc(&c.form));
        self.rules.iter().filter_map(rule).chain(arcs).collect()
    }

    /// The sketch with its numbers changed by a share of these steps.
    fn moved(&self, step: &HashMap<usize, f64>, share: f64) -> Self {
        let mut new = self.clone();
        let points = self.points.len();
        for (number, by) in step {
            let by = by * share;
            if let Some(p) = new.points.get_mut(number / 2) {
                match number % 2 {
                    0 => p.x += by,
                    _ => p.y += by,
                }
            } else if let Some(curve) = new.curves.get_mut(number - points * 2) {
                if let Form::Circle { radius, .. } = &mut curve.form {
                    *radius = (*radius + by).max(1e-6);
                }
            }
        }
        new
    }
}

impl Rule {
    /// Whether both can't hold with different numbers.
    pub fn same_subject(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Size { curve: a, .. }, Self::Size { curve: b, .. }) => a == b,
            (
                Self::Angle {
                    line: a, from: b, ..
                },
                Self::Angle {
                    line: c, from: d, ..
                },
            ) => (a, b) == (c, d),
            (Self::Equal { curves: [a, b] }, Self::Equal { curves: [c, d] }) => {
                (a, b) == (c, d) || (a, b) == (d, c)
            }
            (Self::Size { .. } | Self::Angle { .. } | Self::Equal { .. }, _) => false,
        }
    }
}

fn total(equations: &[Equation]) -> f64 {
    equations.iter().map(|e| e.off * e.off).sum()
}

/// The smallest change of the numbers that meets all equations, were they straight lines.
/// Only the numbers that are `free` change.
fn least_step(equations: &[Equation], free: impl Fn(usize) -> bool) -> HashMap<usize, f64> {
    let n = equations.len();
    // With J the slopes, solves (J J') x = -off; the step is J' x.
    let mut by_number: HashMap<usize, Vec<(usize, f64)>> = HashMap::new();
    for (row, equation) in equations.iter().enumerate() {
        for (number, slope) in equation.slopes.iter().filter(|s| free(s.0)) {
            by_number.entry(*number).or_default().push((row, *slope));
        }
    }
    let mut a = vec![vec![0.0; n + 1]; n];
    for rows in by_number.values() {
        for (i, s) in rows {
            for (j, t) in rows {
                a[*i][*j] += s * t;
            }
        }
    }
    let largest = (0..n).map(|i| a[i][i]).fold(0.0, f64::max);
    for (i, row) in a.iter_mut().enumerate() {
        // A little more on the diagonal copes with rules that say the same thing twice.
        row[i] += largest * 1e-12 + f64::MIN_POSITIVE;
        row[n] = -equations[i].off;
    }
    let x = eliminated(a);
    let step = |(number, rows): (&usize, &Vec<(usize, f64)>)| {
        let sum: f64 = rows.iter().map(|(row, slope)| slope * x[*row]).sum();
        (*number, sum)
    };
    by_number.iter().map(step).collect()
}

/// Solves equations given as rows with the outcome in the last column.
fn eliminated(mut a: Vec<Vec<f64>>) -> Vec<f64> {
    let n = a.len();
    for i in 0..n {
        let best = (i..n).max_by(|p, q| a[*p][i].abs().total_cmp(&a[*q][i].abs()));
        a.swap(i, best.unwrap_or(i));
        let (done, rest) = a.split_at_mut(i + 1);
        let pivot = &done[i];
        for row in rest {
            let by = row[i] / pivot[i];
            if by != 0.0 && by.is_finite() {
                row[i..]
                    .iter_mut()
                    .zip(&pivot[i..])
                    .for_each(|(v, p)| *v -= by * p);
            }
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let known: f64 = (i + 1..n).map(|j| a[i][j] * x[j]).sum();
        let value = (a[i][n] - known) / a[i][i];
        x[i] = if value.is_finite() { value } else { 0.0 };
    }
    x
}

#[cfg(test)]
mod tests {
    use super::super::workplane::BasePlane;
    use super::*;

    fn at(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }

    fn blank() -> Sketch {
        let (id, plate) = ("s1".parse().expect("an id"), "p1".parse().expect("an id"));
        Sketch::new(id, plate, BasePlane::Plate.into())
    }

    fn near(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-5
    }

    fn angle(line: usize, from: Option<usize>, degrees: f64) -> Rule {
        Rule::Angle {
            line,
            from,
            degrees,
        }
    }

    #[test]
    fn test_a_length_and_an_angle_move_the_far_end_only() {
        let mut s = blank();
        s.add_path(&[at(1.0, 2.0), at(4.0, 6.0), at(20.0, 6.0)], false);
        s.apply(Rule::Size { curve: 0, mm: 10.0 }, true)
            .expect("met");
        assert!(near(s.points[0], at(1.0, 2.0)) && near(s.points[1], at(7.0, 10.0)));
        s.apply(angle(0, None, 90.0), true).expect("met");
        assert!(near(s.points[1], at(1.0, 12.0)), "{:?}", s.points);
        assert_eq!(s.points[2], at(20.0, 6.0));
        // A right angle between the two lines, once only.
        s.apply(angle(1, Some(0), -90.0), false).expect("met");
        assert_eq!(s.rules.len(), 2);
        let between = s.angle_of(1, Some(0)).expect("lines");
        assert!((between + 90.0).abs() < 1e-3);
        assert!((s.size_of(0).expect("a line") - 10.0).abs() < 1e-5);
    }

    #[test]
    fn test_a_rectangle_stays_one_when_its_side_or_corner_changes() {
        let mut s = blank();
        let sides = s.add_rectangle(at(0.0, 0.0), at(20.0, 10.0));
        let width = Rule::Size {
            curve: sides[0],
            mm: 35.0,
        };
        s.apply(width, true).expect("met");
        let is = |s: &Sketch, corners: [Vec2; 4]| {
            let found = s.points.iter().zip(corners);
            found.into_iter().all(|(p, q)| near(*p, q))
        };
        let wide = [at(0.0, 0.0), at(35.0, 0.0), at(35.0, 10.0), at(0.0, 10.0)];
        assert!(is(&s, wide), "{:?}", s.points);
        s.move_point(2, at(35.0, 18.0));
        s.solve(&[2]).expect("met");
        let tall = [at(0.0, 0.0), at(35.0, 0.0), at(35.0, 18.0), at(0.0, 18.0)];
        assert!(is(&s, tall), "{:?}", s.points);
        // The width is fixed, so the whole of it goes along sideways.
        s.move_point(2, at(40.0, 18.0));
        s.solve(&[2]).expect("met");
        assert!(near(s.points[2], at(40.0, 18.0)));
        assert!((s.points[3].x - 5.0).abs() < 1e-5, "{:?}", s.points);
    }

    #[test]
    fn test_equal_lines_and_circles_follow_each_other() {
        let mut s = blank();
        s.add_path(&[at(0.0, 0.0), at(10.0, 0.0)], false);
        s.add_path(&[at(0.0, 5.0), at(4.0, 5.0)], false);
        for (x, radius) in [(30.0, 3.0), (50.0, 7.0)] {
            let middle = s.point(at(x, 0.0));
            s.add(Form::Circle { middle, radius });
        }
        s.apply(Rule::Size { curve: 0, mm: 10.0 }, true)
            .expect("met");
        s.apply(Rule::Equal { curves: [0, 1] }, true).expect("met");
        s.apply(Rule::Equal { curves: [2, 3] }, true).expect("met");
        s.apply(Rule::Size { curve: 0, mm: 12.0 }, true)
            .expect("met");
        s.apply(Rule::Size { curve: 3, mm: 4.0 }, true)
            .expect("met");
        let sizes = [0, 1, 2, 3].map(|i| s.size_of(i).expect("a size"));
        for (is, want) in sizes.iter().zip([12.0, 12.0, 4.0, 4.0]) {
            assert!((is - want).abs() < 1e-5, "{sizes:?}");
        }
    }

    #[test]
    fn test_polygons_and_arcs_keep_their_form() {
        let mut s = blank();
        s.add_polygon(at(0.0, 0.0), at(10.0, 0.0), 7);
        s.move_point(3, at(-14.0, 9.0));
        s.solve(&[3]).expect("met");
        let middle = s.points.iter().fold(Vec2::default(), |a, p| a + *p) * (1.0 / 7.0);
        let radii: Vec<f64> = s.points.iter().map(|p| (*p - middle).length()).collect();
        assert!(
            radii.iter().all(|r| (r - radii[0]).abs() < 1e-5),
            "{radii:?}"
        );
        assert!(near(s.points[3], at(-14.0, 9.0)));

        let mut s = blank();
        let [middle, from, to] = [at(0.0, 0.0), at(9.0, 0.0), at(0.0, 9.0)].map(|p| s.point(p));
        s.add(Form::Arc { middle, from, to });
        s.add_path(&[at(9.0, 0.0), at(9.0, -20.0)], false);
        s.apply(Rule::Size { curve: 0, mm: 5.0 }, true)
            .expect("met");
        for end in [from, to] {
            let radius = (s.points[end] - s.points[middle]).length();
            assert!((radius - 5.0).abs() < 1e-5, "{radius}");
        }
    }

    #[test]
    fn test_what_contradicts_is_refused_and_changes_nothing() {
        let mut s = blank();
        let sides = s.add_path(&[at(0.0, 0.0), at(10.0, 0.0), at(5.0, 5.0)], true);
        for (curve, mm) in [(sides[0], 10.0), (sides[1], 7.0)] {
            s.apply(Rule::Size { curve, mm }, true).expect("met");
        }
        let before = s.clone();
        let long = Rule::Size {
            curve: sides[2],
            mm: 40.0,
        };
        let refused = s.apply(long, true);
        assert!(refused.is_err_and(|e| e.contains("contradict")));
        assert_eq!(s, before);
        // Saying the same twice is no contradiction.
        let mut s = blank();
        s.add_rectangle(at(0.0, 0.0), at(10.0, 5.0));
        s.apply(angle(1, Some(0), 90.0), true).expect("met already");
        s.apply(Rule::Size { curve: 2, mm: 30.0 }, true)
            .expect("met");
        assert!((s.size_of(0).expect("a line") - 30.0).abs() < 1e-5);
    }
}

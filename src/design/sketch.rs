//! Sketches: lines and curves drawn on a flat sheet, and the closed outlines in them that
//! solids are made from.
//!
//! Curves that share a point are joined there. An arc's middle is a point too, so it can
//! be measured from and moved like any other.

use super::primitive::MAX_SIZE_MM;
use super::underlay::Underlay;
use super::workplane::Workplane;
use super::{BodyId, PlateId, SketchId};
use crate::geometry::Vec3;
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::ops::{Add, Mul, Sub};

/// The most points or curves one sketch may have.
pub const MAX_PARTS: usize = 20_000;
/// How far a flattened curve may be from the true one, in mm, when finding outlines.
pub(super) const FLATTEN_MM: f64 = 0.01;
/// Points nearer to each other than this, in mm, are the same place.
pub(super) const SAME_MM: f64 = 1e-6;

/// A place on the sheet, in mm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// The point this far from the origin in this direction, in radians from X.
    pub fn polar(length: f64, angle: f64) -> Self {
        Self::new(length * angle.cos(), length * angle.sin())
    }

    pub fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    /// Its direction from X, anticlockwise in radians.
    pub fn angle(self) -> f64 {
        self.y.atan2(self.x)
    }

    pub fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y
    }

    /// Twice the area between the two, positive when `o` is to the left.
    pub fn cross(self, o: Self) -> f64 {
        self.x * o.y - self.y * o.x
    }
}

impl Add for Vec2 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}

impl Mul<f64> for Vec2 {
    type Output = Self;
    fn mul(self, by: f64) -> Self {
        Self::new(self.x * by, self.y * by)
    }
}

/// The form of a curve. The numbers name points of the sketch.
#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    Line {
        from: usize,
        to: usize,
    },
    /// Anticlockwise.
    Arc {
        middle: usize,
        from: usize,
        to: usize,
    },
    Circle {
        middle: usize,
        radius: f64,
    },
    /// A smooth curve through these points; closed when the last is the first.
    Spline {
        through: Vec<usize>,
    },
}

impl Form {
    /// The points it uses.
    pub fn points(&self) -> Vec<usize> {
        match self {
            Self::Line { from, to } => vec![*from, *to],
            Self::Arc { middle, from, to } => vec![*middle, *from, *to],
            Self::Circle { middle, .. } => vec![*middle],
            Self::Spline { through } => through.clone(),
        }
    }

    /// The same, to change.
    pub(super) fn points_mut(&mut self) -> Vec<&mut usize> {
        match self {
            Self::Line { from, to } => vec![from, to],
            Self::Arc { middle, from, to } => vec![middle, from, to],
            Self::Circle { middle, .. } => vec![middle],
            Self::Spline { through } => through.iter_mut().collect(),
        }
    }

    /// Where it starts and ends; `None` for one that is closed in itself.
    pub fn ends(&self) -> Option<(usize, usize)> {
        let ends = match self {
            Self::Line { from, to } | Self::Arc { from, to, .. } => (*from, *to),
            Self::Circle { .. } => return None,
            Self::Spline { through } => (*through.first()?, *through.last()?),
        };
        (ends.0 != ends.1).then_some(ends)
    }
}

/// One line or curve.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    pub form: Form,
    /// Only to draw or turn by: it is no part of an outline.
    pub guide: bool,
}

/// Something that stays true when the sketch changes. The numbers name curves or points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    /// The length of a line, or the radius of an arc or circle, in mm.
    Size { curve: usize, mm: f64 },
    /// The angle from one line to another, or from X, anticlockwise in degrees.
    Angle {
        line: usize,
        from: Option<usize>,
        degrees: f64,
    },
    /// Two lines of one length, or two arcs or circles of one radius.
    Equal { curves: [usize; 2] },
}

/// A drawing on a flat sheet.
#[derive(Clone, Debug, PartialEq)]
pub struct Sketch {
    pub id: SketchId,
    pub name: String,
    /// The design plate it belongs to.
    pub plate: PlateId,
    pub plane: Workplane,
    /// The body it was taken out of, which follows what is changed here.
    pub solid: Option<BodyId>,
    pub points: Vec<Vec2>,
    pub curves: Vec<Curve>,
    pub rules: Vec<Rule>,
    /// A picture to draw over.
    pub underlay: Option<Underlay>,
}

/// A closed outline: curves one after the other, each with whether it is walked from its
/// start to its end.
pub type Outline = Vec<(usize, bool)>;

/// An area to make a solid from.
#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub outer: Outline,
    pub holes: Vec<Outline>,
}

impl Sketch {
    pub fn new(id: SketchId, plate: PlateId, plane: Workplane) -> Self {
        Self {
            id,
            name: "Sketch".into(),
            plate,
            plane,
            solid: None,
            points: Vec::new(),
            curves: Vec::new(),
            rules: Vec::new(),
            underlay: None,
        }
    }

    /// Adds a point and returns its number, or that of one already in this place.
    pub fn point(&mut self, at: Vec2) -> usize {
        let same = |p: &Vec2| (*p - at).length() < SAME_MM;
        self.points.iter().position(same).unwrap_or_else(|| {
            self.points.push(at);
            self.points.len() - 1
        })
    }

    /// Adds a curve and returns its number.
    pub fn add(&mut self, form: Form) -> usize {
        self.curves.push(Curve { form, guide: false });
        self.curves.len() - 1
    }

    /// Adds a line through these places, closed or not, and returns the numbers of its
    /// parts.
    pub fn add_path(&mut self, places: &[Vec2], closed: bool) -> Vec<usize> {
        let points: Vec<usize> = places.iter().map(|p| self.point(*p)).collect();
        let ends = points.windows(2).map(|w| (w[0], w[1]));
        let last = points.last().zip(points.first()).filter(|_| closed);
        let ends: Vec<_> = ends.chain(last.map(|(a, b)| (*a, *b))).collect();
        ends.into_iter()
            .filter(|(a, b)| a != b)
            .map(|(from, to)| self.add(Form::Line { from, to }))
            .collect()
    }

    /// Adds a rectangle between two opposite corners. Its sides stay level and upright.
    pub fn add_rectangle(&mut self, a: Vec2, b: Vec2) -> Vec<usize> {
        let corners = [a, Vec2::new(b.x, a.y), b, Vec2::new(a.x, b.y)];
        let sides = self.add_path(&corners, true);
        for line in &sides {
            let degrees = self.angle_of(*line, None).unwrap_or(0.0);
            self.rules.push(Rule::Angle {
                line: *line,
                from: None,
                degrees: (degrees / 90.0).round() * 90.0,
            });
        }
        sides
    }

    /// Adds a polygon with one corner at `corner`. Its sides stay equal, and its angles too.
    pub fn add_polygon(&mut self, middle: Vec2, corner: Vec2, sides: u32) -> Vec<usize> {
        let to = corner - middle;
        let turn = |i: u32| to.angle() + TAU * f64::from(i) / f64::from(sides);
        let at = |i| middle + Vec2::polar(to.length(), turn(i));
        let lines = self.add_path(&(0..sides).map(at).collect::<Vec<_>>(), true);
        let equal = lines.iter().skip(1).map(|line| Rule::Equal {
            curves: [lines[0], *line],
        });
        // The last three follow from the others.
        let turned = lines.windows(2).rev().skip(2).map(|two| Rule::Angle {
            line: two[1],
            from: Some(two[0]),
            degrees: 360.0 / f64::from(sides),
        });
        self.rules.extend(equal.chain(turned));
        lines
    }

    /// Where a place on the sheet is in the design.
    pub fn placed(&self, p: Vec2) -> Vec3 {
        self.plane.point(Vec3::new(p.x as f32, p.y as f32, 0.0))
    }

    /// The place on the sheet straight above or below a point of the design.
    pub fn on_sheet(&self, p: Vec3) -> Vec2 {
        let from = p - self.plane.point(Vec3::default());
        let along = |i| f64::from(from.dot(self.plane.axis(i)));
        Vec2::new(along(0), along(1))
    }

    /// How far an arc turns, in radians, and its radius.
    pub fn arc(&self, middle: usize, from: usize, to: usize) -> (f64, f64) {
        let (a, b) = (
            self.points[from] - self.points[middle],
            self.points[to] - self.points[middle],
        );
        ((b.angle() - a.angle()).rem_euclid(TAU), a.length())
    }

    /// Points along a curve from its start to its end, nowhere further off it than
    /// `within` mm.
    pub fn flattened(&self, curve: usize, within: f64) -> Vec<Vec2> {
        let round = |middle: Vec2, radius: f64, start: f64, turn: f64| -> Vec<Vec2> {
            // A side this long is `within` away from the circle at its middle.
            let step = 2.0 * (1.0 - (within / radius).min(1.0)).acos();
            let count = (turn / step).ceil().clamp(4.0, 1000.0) as u32;
            let at = |i| start + turn * f64::from(i) / f64::from(count);
            (0..=count)
                .map(|i| middle + Vec2::polar(radius, at(i)))
                .collect()
        };
        match &self.curves[curve].form {
            Form::Line { from, to } => vec![self.points[*from], self.points[*to]],
            Form::Arc { middle, from, to } => {
                let (turn, radius) = self.arc(*middle, *from, *to);
                let start = (self.points[*from] - self.points[*middle]).angle();
                let mut points = round(self.points[*middle], radius, start, turn);
                // Exactly where the next curve starts.
                points[0] = self.points[*from];
                if let Some(last) = points.last_mut() {
                    *last = self.points[*to];
                }
                points
            }
            Form::Circle { middle, radius } => round(self.points[*middle], *radius, 0.0, TAU),
            Form::Spline { through } => {
                let places: Vec<Vec2> = through.iter().map(|i| self.points[*i]).collect();
                smooth(&places)
            }
        }
    }

    /// The corners of a closed outline, with its curves in short straight lines.
    pub(super) fn corners(&self, outline: &Outline) -> Vec<Vec2> {
        let part = |(curve, forward): &(usize, bool)| {
            let mut points = self.flattened(*curve, FLATTEN_MM);
            if !forward {
                points.reverse();
            }
            points.pop();
            points
        };
        outline.iter().flat_map(part).collect()
    }

    /// The areas that its closed outlines go round. An outline inside another is a hole
    /// in it, and one inside a hole is an area again.
    pub fn profiles(&self) -> Result<Vec<Profile>, String> {
        let outlines = self.outlines()?;
        if outlines.is_empty() {
            return Err("The sketch has no closed outline.".into());
        }
        let flat: Vec<Vec<Vec2>> = outlines.iter().map(|o| self.corners(o)).collect();
        for (i, a) in flat.iter().enumerate() {
            if touches_itself(a) || flat[..i].iter().any(|b| cross(a, b)) {
                return Err("Two outlines of the sketch cross each other.".into());
            }
        }
        // The outlines that each one lies inside of.
        let around = |i: usize| -> Vec<usize> {
            let inside = |j: &usize| *j != i && contains(&flat[*j], flat[i][0]);
            (0..flat.len()).filter(inside).collect()
        };
        let around: Vec<Vec<usize>> = (0..flat.len()).map(around).collect();
        let areas = (0..flat.len()).filter(|i| around[*i].len().is_multiple_of(2));
        let profile = |i: usize| {
            let hole = |j: &usize| around[*j].len() == around[i].len() + 1;
            let holes = (0..flat.len()).filter(|j| hole(j) && around[*j].contains(&i));
            Profile {
                outer: outlines[i].clone(),
                holes: holes.map(|j| outlines[j].clone()).collect(),
            }
        };
        Ok(areas.map(profile).collect())
    }

    /// The one line through all its curves, from an open end to the other, or all the way
    /// round.
    pub fn path(&self) -> Result<Outline, String> {
        let drawn: Vec<usize> = (0..self.curves.len())
            .filter(|i| !self.curves[*i].guide)
            .collect();
        let ends = |i: usize| self.curves[i].form.ends();
        let meet = |p: usize| {
            let at = |i: &&usize| ends(**i).is_some_and(|(a, b)| a == p || b == p);
            drawn.iter().filter(at).count()
        };
        let all = drawn.iter().filter_map(|i| ends(*i));
        let all: Vec<usize> = all.flat_map(|(a, b)| [a, b]).collect();
        let open = all.iter().copied().find(|p| meet(*p) == 1);
        let mut path = Outline::new();
        match (open.or(all.first().copied()), drawn.as_slice()) {
            (None, [round]) => path.push((*round, true)),
            (None, _) => {}
            (Some(mut at), _) => {
                let mut left = drawn.clone();
                let touches = |i: &usize, at| ends(*i).is_some_and(|(a, b)| a == at || b == at);
                while let Some(next) = left.iter().position(|i| touches(i, at)) {
                    let curve = left.swap_remove(next);
                    let Some((from, to)) = ends(curve) else {
                        break;
                    };
                    path.push((curve, at == from));
                    at = if at == from { to } else { from };
                }
            }
        }
        if path.is_empty() || path.len() < drawn.len() {
            return Err("The path has to be one line without branches or gaps.".into());
        }
        Ok(path)
    }

    /// Follows the curves from point to point into closed outlines.
    fn outlines(&self) -> Result<Vec<Outline>, String> {
        let mut outlines = Vec::new();
        let mut at_point: HashMap<usize, Vec<usize>> = HashMap::new();
        let drawn = self.curves.iter().enumerate().filter(|(_, c)| !c.guide);
        for (i, curve) in drawn {
            match curve.form.ends() {
                Some((from, to)) => {
                    at_point.entry(from).or_default().push(i);
                    at_point.entry(to).or_default().push(i);
                }
                None => outlines.push(vec![(i, true)]),
            }
        }
        let mut starts: Vec<usize> = at_point.keys().copied().collect();
        starts.sort_unstable();
        for point in &starts {
            let place = self.points[*point];
            let place = format!("at {:.2}, {:.2}", place.x, place.y);
            match at_point[point].len() {
                1 => return Err(format!("The outline is open {place}.")),
                2 => {}
                _ => return Err(format!("More than two lines meet {place}.")),
            }
        }
        for start in starts {
            let (mut at, mut outline) = (start, Outline::new());
            while let Some(curve) = at_point.get_mut(&at).and_then(Vec::pop) {
                let Some((from, to)) = self.curves[curve].form.ends() else {
                    break;
                };
                let next = if at == from { to } else { from };
                if let Some(others) = at_point.get_mut(&next) {
                    others.retain(|c| *c != curve);
                }
                outline.push((curve, at == from));
                at = next;
            }
            if !outline.is_empty() {
                outlines.push(outline);
            }
        }
        Ok(outlines)
    }

    /// The curve nearest to a place, and where on it that is.
    pub fn nearest(&self, at: Vec2) -> Option<(usize, Vec2)> {
        let on = |curve: usize| {
            let line = self.flattened(curve, FLATTEN_MM);
            let places = line.windows(2).map(|ends| {
                let along = ends[1] - ends[0];
                let share = (at - ends[0]).dot(along) / along.dot(along).max(SAME_MM * SAME_MM);
                ends[0] + along * share.clamp(0.0, 1.0)
            });
            let off = |p: &Vec2| (*p - at).length();
            let place = places.min_by(|a, b| off(a).total_cmp(&off(b)))?;
            Some((curve, place, off(&place)))
        };
        let all = (0..self.curves.len()).filter_map(on);
        let (curve, place, _) = all.min_by(|a, b| a.2.total_cmp(&b.2))?;
        Some((curve, place))
    }

    /// Moves a point. An arc that ends there keeps how far it turns, and one whose middle it
    /// is keeps its ends.
    pub fn move_point(&mut self, point: usize, to: Vec2) {
        let arcs: Vec<(usize, f64)> = (0..self.curves.len())
            .filter_map(|i| match self.curves[i].form {
                Form::Arc { middle, from, to } if [middle, from, to].contains(&point) => {
                    Some((i, self.arc(middle, from, to).0))
                }
                _ => None,
            })
            .collect();
        self.points[point] = to;
        for (curve, turn) in arcs {
            let Form::Arc { middle, from, to } = self.curves[curve].form else {
                continue;
            };
            let (a, b) = (self.points[from], self.points[to]);
            let half = (b - a) * 0.5;
            let across = Vec2::new(-half.y, half.x);
            // How far the middle is from halfway the ends, in halves of their distance.
            let off = if middle == point {
                (self.points[middle] - a - half).dot(across) / half.dot(half).max(SAME_MM)
            } else {
                1.0 / (turn / 2.0).tan()
            };
            let place = a + half + across * off;
            let used = |c: &Curve| c.form.points().contains(&middle);
            let alone = self.curves.iter().filter(|c| used(c)).count() == 1;
            if alone || middle == point {
                self.points[middle] = place;
            } else {
                let own = self.point(place);
                if let Form::Arc { middle, .. } = &mut self.curves[curve].form {
                    *middle = own;
                }
            }
        }
    }

    /// Makes it larger or smaller from the middle of the sheet.
    pub fn scale(&mut self, by: f64) {
        if by == 1.0 {
            return;
        }
        self.points.iter_mut().for_each(|p| *p = *p * by);
        for curve in &mut self.curves {
            if let Form::Circle { radius, .. } = &mut curve.form {
                *radius *= by;
            }
        }
        for rule in &mut self.rules {
            if let Rule::Size { mm, .. } = rule {
                *mm *= by;
            }
        }
        if let Some(underlay) = &mut self.underlay {
            underlay.width *= by;
            underlay.middle = underlay.middle * by;
        }
    }

    /// Turns it into its mirror image, left to right.
    pub fn mirror(&mut self) {
        self.points.iter_mut().for_each(|p| p.x = -p.x);
        for curve in &mut self.curves {
            if let Form::Arc { from, to, .. } = &mut curve.form {
                std::mem::swap(from, to);
            }
        }
        for rule in &mut self.rules {
            if let Rule::Angle { from, degrees, .. } = rule {
                let straight = if from.is_some() { 0.0 } else { 180.0 };
                *degrees = straight - *degrees;
            }
        }
        if let Some(underlay) = &mut self.underlay {
            underlay.mirror();
        }
    }

    /// Makes a point one with another in the same place, so that what ends there is joined.
    pub fn weld(&mut self, point: usize) {
        let place = self.points[point];
        let same = |i: &usize| *i != point && (self.points[*i] - place).length() < SAME_MM;
        let Some(other) = (0..self.points.len()).find(same) else {
            return;
        };
        let both = |c: &Curve| [point, other].iter().all(|p| c.form.points().contains(p));
        if self.curves.iter().any(both) {
            return;
        }
        let ends = self.curves.iter_mut().flat_map(|c| c.form.points_mut());
        ends.filter(|p| **p == point).for_each(|p| *p = other);
        self.remove(&[]);
    }

    /// Takes curves out, with the points and rules that only they had.
    pub fn remove(&mut self, curves: &[usize]) {
        self.keep(|i, _| !curves.contains(&i));
        let mut used = vec![false; self.points.len()];
        let points = self.curves.iter().flat_map(|c| c.form.points());
        points.for_each(|p| used[p] = true);
        let numbers = numbers(&used);
        let mut stays = used.iter();
        self.points.retain(|_| stays.next() == Some(&true));
        for curve in &mut self.curves {
            for point in curve.form.points_mut() {
                *point = numbers[*point].unwrap_or(0);
            }
        }
    }

    /// Keeps only some of the curves, and of the rules those that still have theirs.
    fn keep(&mut self, stays: impl Fn(usize, &Curve) -> bool) {
        let stay: Vec<bool> = self
            .curves
            .iter()
            .enumerate()
            .map(|(i, c)| stays(i, c))
            .collect();
        let numbers = numbers(&stay);
        let mut stay = stay.iter();
        self.curves.retain(|_| stay.next() == Some(&true));
        let numbered = |c: &mut usize| match numbers.get(*c).copied().flatten() {
            Some(now) => {
                *c = now;
                true
            }
            None => false,
        };
        self.rules.retain_mut(|rule| match rule {
            Rule::Size { curve, .. } => numbered(curve),
            Rule::Angle { line, from, .. } => numbered(line) && from.as_mut().is_none_or(&numbered),
            Rule::Equal { curves: [a, b] } => numbered(a) && numbered(b),
        });
    }

    /// Brings its numbers into their allowed ranges and drops what names a point or curve
    /// that is not there.
    pub fn clamp(&mut self) {
        let most = f64::from(MAX_SIZE_MM);
        let tidy = |v: f64| {
            if v.is_finite() {
                v.clamp(-most, most)
            } else {
                0.0
            }
        };
        self.plane.clamp();
        self.points.truncate(MAX_PARTS);
        for p in &mut self.points {
            *p = Vec2::new(tidy(p.x), tidy(p.y));
        }
        let points = self.points.len();
        self.keep(|i, c| {
            let enough = !matches!(&c.form, Form::Spline { through } if through.len() < 2);
            i < MAX_PARTS && enough && c.form.points().iter().all(|p| *p < points)
        });
        let size = |v: f64| tidy(v).abs().max(SAME_MM);
        for curve in &mut self.curves {
            if let Form::Circle { radius, .. } = &mut curve.form {
                *radius = size(*radius);
            }
        }
        if let Some(underlay) = &mut self.underlay {
            underlay.width = size(underlay.width);
            underlay.middle = Vec2::new(tidy(underlay.middle.x), tidy(underlay.middle.y));
            underlay.opacity = underlay.opacity.clamp(0.0, 1.0);
        }
        self.rules.truncate(MAX_PARTS);
        self.rules.retain_mut(|rule| match rule {
            Rule::Size { mm, .. } => {
                *mm = size(*mm);
                true
            }
            Rule::Angle { degrees, .. } => {
                *degrees = tidy(*degrees) % 360.0;
                true
            }
            Rule::Equal { .. } => true,
        });
    }
}

/// The new number of each thing that stays when the others go.
fn numbers(stay: &[bool]) -> Vec<Option<usize>> {
    let mut next = 0;
    let number = |stays: &bool| {
        next += usize::from(*stays);
        stays.then(|| next - 1)
    };
    stay.iter().map(number).collect()
}

/// Points along a smooth curve through these places (a Catmull-Rom spline).
pub(super) fn smooth(places: &[Vec2]) -> Vec<Vec2> {
    const STEPS: u32 = 16;
    let [first, .., last] = places else {
        return places.to_vec();
    };
    let n = places.len();
    let closed = n > 3 && (*first - *last).length() < SAME_MM;
    // Beyond an open end, it goes on as it came.
    let before = |i: usize| match i {
        0 if closed => places[n - 2],
        0 => *first * 2.0 - places[1],
        _ => places[i - 1],
    };
    let after = |i: usize| match i {
        _ if i + 1 < n => places[i + 1],
        _ if closed => places[1],
        _ => *last * 2.0 - places[n - 2],
    };
    let mut points = vec![*first];
    for i in 0..n - 1 {
        let (a, b, c, d) = (before(i), places[i], places[i + 1], after(i + 1));
        for step in 1..STEPS {
            let t = f64::from(step) / f64::from(STEPS);
            let (t2, t3) = (t * t, t * t * t);
            points.push(
                (b * 2.0
                    + (c - a) * t
                    + (a * 2.0 - b * 5.0 + c * 4.0 - d) * t2
                    + (b * 3.0 - a - c * 3.0 + d) * t3)
                    * 0.5,
            );
        }
        points.push(c);
    }
    points
}

/// The sides of a closed outline given by its corners.
fn sides(outline: &[Vec2]) -> impl Iterator<Item = (Vec2, Vec2)> + Clone + '_ {
    let next = outline.iter().cycle().skip(1);
    outline.iter().copied().zip(next.copied())
}

/// Whether a place is inside a closed outline.
fn contains(outline: &[Vec2], p: Vec2) -> bool {
    let passes = |(a, b): &(Vec2, Vec2)| {
        (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x)
    };
    sides(outline).filter(passes).count() % 2 == 1
}

/// Whether two straight pieces meet anywhere.
fn meet((a, b): (Vec2, Vec2), (c, d): (Vec2, Vec2)) -> bool {
    let apart = |a: f64, b: f64, c: f64, d: f64| a.max(b) < c.min(d) || c.max(d) < a.min(b);
    if apart(a.x, b.x, c.x, d.x) || apart(a.y, b.y, c.y, d.y) {
        return false;
    }
    let side = |a: Vec2, b: Vec2, p: Vec2| (b - a).cross(p - a);
    side(a, b, c) * side(a, b, d) <= 0.0 && side(c, d, a) * side(c, d, b) <= 0.0
}

fn cross(a: &[Vec2], b: &[Vec2]) -> bool {
    sides(a).any(|s| sides(b).any(|t| meet(s, t)))
}

/// Whether sides of an outline that are not neighbours meet.
fn touches_itself(outline: &[Vec2]) -> bool {
    let n = outline.len();
    let all: Vec<(Vec2, Vec2)> = sides(outline).collect();
    let next_to = |i: usize, j: usize| j + 1 == i || (j == 0 && i + 1 == n);
    (0..n).any(|i| (0..i).any(|j| !next_to(i, j) && meet(all[i], all[j])))
}

#[cfg(test)]
mod tests {
    use super::super::workplane::BasePlane;
    use super::*;

    fn at(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }

    fn blank() -> Sketch {
        let id = |id: &str| id.parse().expect("an id");
        Sketch::new(
            id("s1"),
            "p1".parse().expect("an id"),
            BasePlane::Plate.into(),
        )
    }

    fn circle(sketch: &mut Sketch, middle: Vec2, radius: f64) -> usize {
        let middle = sketch.point(middle);
        sketch.add(Form::Circle { middle, radius })
    }

    #[test]
    fn test_outlines_inside_each_other_are_holes_and_areas_in_turn() {
        let mut s = blank();
        s.add_rectangle(at(0.0, 0.0), at(40.0, 30.0));
        let hole = circle(&mut s, at(15.0, 15.0), 10.0);
        s.add_polygon(at(15.0, 15.0), at(18.0, 15.0), 6);
        s.add_rectangle(at(50.0, 0.0), at(60.0, 5.0));
        let profiles = s.profiles().expect("areas");
        assert_eq!(profiles.len(), 3);
        let of = |sides: usize| {
            let found = profiles.iter().filter(|p| p.outer.len() == sides);
            found.map(|p| p.holes.clone()).collect::<Vec<_>>()
        };
        assert_eq!(of(4), [vec![vec![(hole, true)]], vec![]]);
        assert_eq!(of(6), [Vec::<Outline>::new()]);
    }

    #[test]
    fn test_lines_drawn_in_any_order_and_direction_make_an_outline() {
        let mut s = blank();
        let corners = [at(0.0, 0.0), at(10.0, 0.0), at(10.0, 10.0)];
        let [a, b, c] = corners.map(|p| s.point(p));
        s.add(Form::Line { from: a, to: b });
        s.add(Form::Line { from: a, to: c });
        // A quarter circle around the first corner's opposite.
        let middle = s.point(at(0.0, 10.0));
        let mut arc = s.clone();
        s.add(Form::Line { from: c, to: b });
        let profiles = s.profiles().expect("a triangle");
        assert_eq!(profiles[0].outer.len(), 3);
        // Every part starts where the one before ends.
        let ends = |(curve, forward): (usize, bool)| {
            let (from, to) = s.curves[curve].form.ends().expect("a line");
            if forward {
                (from, to)
            } else {
                (to, from)
            }
        };
        let walked: Vec<_> = profiles[0].outer.iter().map(|part| ends(*part)).collect();
        assert!((0..3).all(|i| walked[i].1 == walked[(i + 1) % 3].0));

        arc.curves.clear();
        arc.add(Form::Arc {
            middle,
            from: a,
            to: c,
        });
        arc.add(Form::Line { from: c, to: a });
        let (turn, radius) = arc.arc(middle, a, c);
        assert!((turn - TAU / 4.0).abs() < 1e-9 && (radius - 10.0).abs() < 1e-9);
        assert_eq!(arc.profiles().expect("a piece of a circle").len(), 1);
        let off = |p: &Vec2| ((*p - at(0.0, 10.0)).length() - 10.0).abs();
        assert!(arc.flattened(0, 0.01).iter().all(|p| off(p) < 1e-9));
    }

    #[test]
    fn test_what_is_not_closed_is_reported_with_its_place() {
        let fails = |s: &Sketch, why: &str| {
            let found = s.profiles();
            assert!(found.as_ref().is_err_and(|e| e.contains(why)), "{found:?}");
        };
        let mut s = blank();
        fails(&s, "no closed outline");
        s.add_path(&[at(0.0, 0.0), at(10.0, 0.0), at(10.0, 7.5)], false);
        fails(&s, "open at 0.00, 0.00");
        // A guide is no part of it.
        s.curves.iter_mut().for_each(|c| c.guide = true);
        fails(&s, "no closed outline");
        let mut s = blank();
        s.add_rectangle(at(0.0, 0.0), at(10.0, 10.0));
        s.add_path(&[at(10.0, 10.0), at(20.0, 10.0), at(20.0, 20.0)], true);
        fails(&s, "More than two lines meet at 10.00, 10.00");
        let mut s = blank();
        s.add_rectangle(at(0.0, 0.0), at(10.0, 10.0));
        circle(&mut s, at(10.0, 5.0), 2.0);
        fails(&s, "cross");
        let mut s = blank();
        let bow = [at(0.0, 0.0), at(10.0, 10.0), at(10.0, 0.0), at(0.0, 10.0)];
        s.add_path(&bow, true);
        fails(&s, "cross");
    }

    #[test]
    fn test_a_spline_goes_smoothly_through_its_points() {
        let mut s = blank();
        let places = [at(10.0, 0.0), at(0.0, 10.0), at(-10.0, 0.0), at(0.0, -10.0)];
        let mut through: Vec<usize> = places.iter().map(|p| s.point(*p)).collect();
        through.push(through[0]);
        s.add(Form::Spline { through });
        let points = s.flattened(0, 0.01);
        for p in places {
            assert!(points.iter().any(|q| (*q - p).length() < 1e-9));
        }
        // No sharp corner anywhere, also where it closes.
        let n = points.len() - 1;
        for i in 0..n {
            let (a, b) = (points[(i + n - 1) % n], points[i]);
            let (into, out) = (b - a, points[i + 1] - b);
            let turn = into.cross(out).atan2(into.dot(out)).abs();
            assert!(turn < 0.3, "{i}: {turn}");
        }
        assert_eq!(s.profiles().expect("an area").len(), 1);
    }

    #[test]
    fn test_tidying_drops_what_is_not_there_and_keeps_the_rules_right() {
        let mut s = blank();
        s.add(Form::Line { from: 7, to: 8 });
        let lines = s.add_rectangle(at(0.0, 0.0), at(10.0, f64::NAN));
        s.rules = vec![
            Rule::Size {
                curve: lines[2],
                mm: 10.0,
            },
            Rule::Size { curve: 0, mm: 5.0 },
        ];
        s.clamp();
        assert_eq!(s.curves.len(), lines.len());
        assert!(s.points.iter().all(|p| p.y.is_finite()));
        assert_eq!(s.rules, [Rule::Size { curve: 2, mm: 10.0 }]);
    }

    #[test]
    fn test_removing_curves_takes_their_points_and_rules_along() {
        let mut s = blank();
        let lines = s.add_rectangle(at(0.0, 0.0), at(10.0, 5.0));
        circle(&mut s, at(3.0, 3.0), 1.0);
        let size = |curve, mm| Rule::Size { curve, mm };
        s.rules = vec![size(lines[0], 10.0), size(4, 1.0)];
        s.remove(&lines);
        assert_eq!(s.points, [at(3.0, 3.0)]);
        assert_eq!(s.curves[0].form.points(), [0]);
        assert_eq!(s.rules, [size(0, 1.0)]);
    }

    #[test]
    fn test_a_moved_arc_stays_round() {
        let mut s = blank();
        let [middle, from, to] = [at(0.0, 0.0), at(10.0, 0.0), at(0.0, 10.0)].map(|p| s.point(p));
        s.add(Form::Arc { middle, from, to });
        let radii = |s: &Sketch| [from, to].map(|p| (s.points[p] - s.points[middle]).length());
        s.move_point(to, at(-4.0, 13.0));
        let [a, b] = radii(&s);
        assert!((a - b).abs() < 1e-9 && a > 10.0, "{a} {b}");
        assert!((s.arc(middle, from, to).0 - TAU / 4.0).abs() < 1e-9);
        s.move_point(middle, at(-20.0, -7.0));
        let [a, b] = radii(&s);
        assert!((a - b).abs() < 1e-9 && a > 15.0, "{a} {b}");
        assert_eq!(s.points[from], at(10.0, 0.0));
    }

    #[test]
    fn test_a_sketch_lies_on_its_plane() {
        let mut s = blank();
        s.plane = BasePlane::Front.into();
        s.plane.base = Vec3::new(5.0, 6.0, 7.0);
        let p = s.placed(at(3.0, 4.0));
        assert!((p - Vec3::new(8.0, 6.0, 11.0)).length() < 1e-4, "{p:?}");
        assert!((s.on_sheet(p) - at(3.0, 4.0)).length() < 1e-4);
    }
}

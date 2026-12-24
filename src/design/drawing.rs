//! Drawing in a sketch: what each click adds, where the mouse snaps to, what a typed size
//! means, and trimming.

use super::sketch::{Form, Rule, Sketch, Vec2, FLATTEN_MM, SAME_MM};
use super::units::Units;
use std::f64::consts::TAU;

/// The most corners a polygon is drawn with.
pub const MAX_SIDES: u32 = 100;

/// What the mouse does in a sketch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pen {
    /// Picks curves and drags points.
    Pick,
    #[default]
    Line,
    Arc,
    Rectangle,
    Circle,
    Polygon,
    Spline,
    Trim,
}

impl Pen {
    pub const ALL: [Self; 8] = [
        Self::Pick,
        Self::Line,
        Self::Arc,
        Self::Rectangle,
        Self::Circle,
        Self::Polygon,
        Self::Spline,
        Self::Trim,
    ];

    /// What to call it in the window.
    pub fn label(self) -> &'static str {
        match self {
            Self::Pick => "Pick",
            Self::Line => "Line",
            Self::Arc => "Arc",
            Self::Rectangle => "Rectangle",
            Self::Circle => "Circle",
            Self::Polygon => "Polygon",
            Self::Spline => "Curve",
            Self::Trim => "Trim",
        }
    }

    /// What to do with it.
    pub fn hint(self) -> &'static str {
        match self {
            Self::Pick => "Click lines to pick them, or drag a point to move it.",
            Self::Line => "Click point after point. Enter or a double click ends it.",
            Self::Arc => "Click both ends, then a point in between.",
            Self::Rectangle => "Click two opposite corners.",
            Self::Circle => "Click the middle, then how far it reaches.",
            Self::Polygon => "Click the middle, then a corner.",
            Self::Spline => "Click points to go through. Enter or a double click ends it.",
            Self::Trim => "Click a piece of a line to cut it off where others cross it.",
        }
    }

    /// Whether it adds something to the sketch.
    pub fn draws(self) -> bool {
        !matches!(self, Self::Pick | Self::Trim)
    }
}

/// Something being drawn: the places clicked so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stroke {
    pub pen: Pen,
    /// How many sides a polygon gets.
    pub sides: u32,
    pub places: Vec<Vec2>,
}

impl Stroke {
    /// Takes the next place. What that finishes goes into the sketch; whether it did.
    pub fn place(&mut self, sketch: &mut Sketch, at: Vec2) -> bool {
        let first = self.places.first().copied();
        let again = |p: Option<Vec2>| p.is_some_and(|p| (p - at).length() < SAME_MM);
        if again(self.places.last().copied()) {
            return false;
        }
        self.places.push(at);
        let closed = self.places.len() > 3 && again(first);
        let added = match self.pen {
            Pen::Spline if !closed => false,
            _ => self.add_to(sketch),
        };
        if added {
            match self.pen {
                // The next line starts here, unless this one went back to where it all began.
                Pen::Line if again(first) => self.places.clear(),
                Pen::Line => {}
                _ => self.places.clear(),
            }
        }
        added
    }

    /// Ends a line or curve that takes any number of places; whether that added something.
    pub fn end(&mut self, sketch: &mut Sketch) -> bool {
        let added = self.pen == Pen::Spline && self.places.len() > 1 && self.add_to(sketch);
        self.places.clear();
        added
    }

    /// Adds what the places make, which is only the last piece of a line; whether there are
    /// enough of them.
    fn add_to(&self, sketch: &mut Sketch) -> bool {
        match (self.pen, self.places.as_slice()) {
            (Pen::Line, [.., a, b]) => !sketch.add_path(&[*a, *b], false).is_empty(),
            (Pen::Rectangle, [a, b]) => {
                let flat = (a.x - b.x).abs() < SAME_MM || (a.y - b.y).abs() < SAME_MM;
                !flat && !sketch.add_rectangle(*a, *b).is_empty()
            }
            (Pen::Circle, [middle, edge]) => {
                let radius = (*edge - *middle).length();
                let middle = sketch.point(*middle);
                sketch.add(Form::Circle { middle, radius });
                true
            }
            (Pen::Polygon, [middle, corner]) => {
                let sides = self.sides.clamp(3, MAX_SIDES);
                !sketch.add_polygon(*middle, *corner, sides).is_empty()
            }
            (Pen::Arc, [a, b, on]) => {
                let Some(middle) = middle_of(*a, *b, *on) else {
                    return false;
                };
                let turns_left = (*on - *a).cross(*b - *on) > 0.0;
                let (from, to) = if turns_left { (a, b) } else { (b, a) };
                let [middle, from, to] = [middle, *from, *to].map(|p| sketch.point(p));
                sketch.add(Form::Arc { middle, from, to });
                true
            }
            (Pen::Spline, places @ [_, _, ..]) => {
                let through = places.iter().map(|p| sketch.point(*p)).collect();
                sketch.add(Form::Spline { through });
                true
            }
            _ => false,
        }
    }

    /// What it would look like with the next place at `at`, in an empty sketch on the same
    /// sheet.
    pub fn preview(&self, sketch: &Sketch, at: Vec2) -> Sketch {
        let mut empty = Sketch::new(sketch.id, sketch.plate, sketch.plane);
        let mut next = self.clone();
        next.places.push(at);
        if !next.add_to(&mut empty) {
            empty.add_path(&next.places, false);
        }
        empty
    }

    /// How large it is with the next place at `at`, in words.
    pub fn size(&self, at: Vec2, units: Units) -> Option<String> {
        let written = |length: f64| units.text(length as f32, 2);
        let last = *self.places.last()?;
        let by = at - last;
        Some(match (self.pen, self.places.as_slice()) {
            (Pen::Rectangle, _) => format!("{} x {}", written(by.x.abs()), written(by.y.abs())),
            (Pen::Circle | Pen::Polygon, _) => format!("Radius {}", written(by.length())),
            (Pen::Arc, [a, b]) => {
                let radius = (middle_of(*a, *b, at)? - *a).length();
                format!("Radius {}", written(radius))
            }
            _ => {
                let degrees = by.angle().to_degrees();
                format!("{}, {degrees:.1} degrees", written(by.length()))
            }
        })
    }

    /// What can be typed for the next place.
    pub fn typed_hint(&self) -> &'static str {
        match (self.pen, self.places.len()) {
            (_, 0) => "X, Y",
            (Pen::Rectangle, _) => "width, height",
            (Pen::Circle, _) | (Pen::Arc, 2) => "radius",
            (Pen::Polygon, _) => "radius, angle",
            _ => "length, angle",
        }
    }

    /// The next place for typed numbers: where the first one is, how long and at which
    /// angle a line is, how wide and high a rectangle, or how large the radius. What is left
    /// out follows the mouse, at `at`.
    pub fn typed(&self, text: &str, at: Vec2, units: Units) -> Option<Vec2> {
        // The space in "1 3/8" does not stand between two numbers.
        let apart = |c: char| ",x<".contains(c) || (c == ' ' && !text.contains('/'));
        let mut parts = text.split(apart).map(str::trim).filter(|p| !p.is_empty());
        let first = units.read(parts.next()?)?;
        let two_lengths = self.places.is_empty() || self.pen == Pen::Rectangle;
        let second = match parts.next() {
            Some(part) if two_lengths => Some(units.read(part)?),
            Some(part) => Some(part.parse().ok().filter(|v: &f64| v.is_finite())?),
            None => None,
        };
        let Some(last) = self.places.last().copied() else {
            return Some(Vec2::new(first, second?));
        };
        let by = at - last;
        let side = |v: f64| if v < 0.0 { -1.0 } else { 1.0 };
        match (self.pen, self.places.as_slice()) {
            _ if first <= 0.0 => None,
            (Pen::Rectangle, _) => {
                let height = second.unwrap_or(first);
                let by = Vec2::new(first * side(by.x), height * side(by.y));
                (height > 0.0).then(|| last + by)
            }
            (Pen::Arc, [a, b]) => {
                let half = (*b - *a) * 0.5;
                let across = Vec2::new(-half.y, half.x) * (1.0 / half.length());
                let high = first - (first * first - half.dot(half)).max(0.0).sqrt();
                let possible = first >= half.length() - SAME_MM;
                let way = side((at - *a).dot(across));
                possible.then(|| *a + half + across * (high * way))
            }
            _ => {
                let angle = second.map_or(by.angle(), f64::to_radians);
                Some(last + Vec2::polar(first, angle))
            }
        }
    }
}

/// The middle of the circle through three places, unless they are in line.
fn middle_of(a: Vec2, b: Vec2, c: Vec2) -> Option<Vec2> {
    let (b, c) = (b - a, c - a);
    let twice = 2.0 * b.cross(c);
    if twice.abs() < SAME_MM * b.length().max(c.length()) {
        return None;
    }
    let (bb, cc) = (b.dot(b), c.dot(c));
    let middle = Vec2::new(c.y * bb - b.y * cc, b.x * cc - c.x * bb);
    Some(a + middle * (1.0 / twice))
}

/// Where the mouse means, when it is at `at`: a point there is within `reach`, in line with
/// where the last one was put, on a line, or else on the grid.
pub fn snapped(sketch: &Sketch, places: &[Vec2], at: Vec2, reach: f64, units: Units) -> Vec2 {
    let step = f64::from(units.snap_step(1.0));
    let off = |p: &Vec2| (*p - at).length();
    let points = sketch.points.iter().chain(places).copied();
    let nearest = points.min_by(|a, b| off(a).total_cmp(&off(b)));
    if let Some(point) = nearest.filter(|p| off(p) <= reach) {
        return point;
    }
    let last = places.last().copied();
    let whole = |v: f64, last: Option<f64>| match last {
        Some(last) if (last - v).abs() <= reach * 0.5 => last,
        _ => (v / step).round() * step,
    };
    let grid = Vec2::new(
        whole(at.x, last.map(|p| p.x)),
        whole(at.y, last.map(|p| p.y)),
    );
    match sketch.nearest(at) {
        Some((_, on)) if off(&on) <= reach * 0.5 => match sketch.nearest(grid) {
            Some((_, near)) if off(&near) <= reach => near,
            _ => on,
        },
        _ => grid,
    }
}

/// A curve that can be cut anywhere.
#[derive(Clone, Copy)]
enum Track {
    Line {
        from: Vec2,
        to: Vec2,
    },
    /// Anticlockwise from `start` by `turn`, in radians.
    Round {
        middle: Vec2,
        radius: f64,
        start: f64,
        turn: f64,
    },
}

impl Track {
    /// The parts of a curve; a smooth one is taken as short straight pieces.
    fn all(sketch: &Sketch, curve: usize) -> Vec<Self> {
        let at = |i: usize| sketch.points[i];
        match &sketch.curves[curve].form {
            Form::Line { from, to } => vec![Self::Line {
                from: at(*from),
                to: at(*to),
            }],
            Form::Arc { middle, from, to } => {
                let (turn, radius) = sketch.arc(*middle, *from, *to);
                vec![Self::Round {
                    middle: at(*middle),
                    radius,
                    start: (at(*from) - at(*middle)).angle(),
                    turn,
                }]
            }
            Form::Circle { middle, radius } => vec![Self::Round {
                middle: at(*middle),
                radius: *radius,
                start: 0.0,
                turn: TAU,
            }],
            Form::Spline { .. } => {
                let points = sketch.flattened(curve, FLATTEN_MM);
                let piece = |ends: &[Vec2]| Self::Line {
                    from: ends[0],
                    to: ends[1],
                };
                points.windows(2).map(piece).collect()
            }
        }
    }

    fn length(&self) -> f64 {
        match self {
            Self::Line { from, to } => (*to - *from).length(),
            Self::Round { radius, turn, .. } => radius * turn,
        }
    }

    /// How far along it a place is, from 0 to 1 when it is on it.
    fn share(&self, p: Vec2) -> f64 {
        match self {
            Self::Line { from, to } => {
                let along = *to - *from;
                (p - *from).dot(along) / along.dot(along)
            }
            Self::Round {
                middle,
                start,
                turn,
                ..
            } => {
                let past = ((p - *middle).angle() - start).rem_euclid(TAU);
                // In the gap of an arc, it is before the start when that is nearer.
                let before = past > turn + (TAU - turn) / 2.0;
                (if before { past - TAU } else { past }) / turn
            }
        }
    }

    /// Whether a place on its line or circle is on the piece that is there.
    fn has(&self, p: Vec2) -> bool {
        let slack = SAME_MM / self.length().max(SAME_MM);
        (-slack..=1.0 + slack).contains(&self.share(p))
    }

    /// The places where the two meet.
    fn meets(&self, other: &Self) -> Vec<Vec2> {
        let mut places = match (*self, *other) {
            (Self::Line { from: a, to: b }, Self::Line { from: c, to: d }) => {
                let (u, v) = (b - a, d - c);
                let across = u.cross(v);
                if across.abs() < 1e-9 * u.length() * v.length() {
                    return Vec::new();
                }
                vec![a + u * ((c - a).cross(v) / across)]
            }
            (Self::Line { from, to }, Self::Round { middle, radius, .. })
            | (Self::Round { middle, radius, .. }, Self::Line { from, to }) => {
                let way = (to - from) * (1.0 / (to - from).length());
                let foot = from + way * (middle - from).dot(way);
                either_side(foot, way, radius, (foot - middle).length())
            }
            (
                Self::Round {
                    middle: a,
                    radius: r,
                    ..
                },
                Self::Round {
                    middle: b,
                    radius: s,
                    ..
                },
            ) => {
                let apart = (b - a).length();
                if apart < SAME_MM {
                    return Vec::new();
                }
                let way = (b - a) * (1.0 / apart);
                let along = (apart * apart + r * r - s * s) / (2.0 * apart);
                let across = Vec2::new(-way.y, way.x);
                either_side(a + way * along, across, r, along.abs())
            }
        };
        places.retain(|p| self.has(*p) && other.has(*p));
        places
    }
}

/// The places on a circle in the directions `way` and back from `foot`, which is `off` from
/// its middle; one when the line only touches it.
fn either_side(foot: Vec2, way: Vec2, radius: f64, off: f64) -> Vec<Vec2> {
    if off > radius + SAME_MM {
        return Vec::new();
    }
    let half = (radius * radius - off * off).max(0.0).sqrt();
    if half < SAME_MM {
        return vec![foot];
    }
    vec![foot - way * half, foot + way * half]
}

/// Cuts off the piece of a curve that is at `at`, up to where others cross it on either
/// side. One that nothing crosses goes altogether.
pub fn trim(sketch: &mut Sketch, curve: usize, at: Vec2) -> Result<(), String> {
    let form = sketch.curves[curve].form.clone();
    let track = match (&form, Track::all(sketch, curve).as_slice()) {
        (Form::Spline { .. }, _) | (_, []) => {
            return Err("A smooth curve can't be trimmed, only deleted.".into())
        }
        (_, [track, ..]) => *track,
    };
    let others = (0..sketch.curves.len()).filter(|i| *i != curve);
    let mut cuts: Vec<(f64, Vec2)> = others
        .flat_map(|i| Track::all(sketch, i))
        .flat_map(|other| track.meets(&other))
        .map(|p| (track.share(p), p))
        .collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let least = SAME_MM / track.length();
    cuts.dedup_by(|a, b| a.0 - b.0 < least);
    let here = track.share(at);
    let round = matches!(form, Form::Circle { .. });
    if !round {
        cuts.retain(|(share, _)| (least..=1.0 - least).contains(share));
    }
    let before = cuts.iter().rfind(|c| c.0 <= here).map(|c| c.1);
    let after = cuts.iter().find(|c| c.0 > here).map(|c| c.1);
    let guide = sketch.curves[curve].guide;
    // Its size is no longer what it was.
    let sized = |rule: &Rule| match rule {
        Rule::Size { curve: c, .. } => *c == curve,
        Rule::Equal { curves } => curves.contains(&curve),
        Rule::Angle { .. } => false,
    };
    sketch.rules.retain(|rule| !sized(rule));
    let left: Vec<Form> = match form {
        Form::Circle { middle, .. } => {
            // Round the back, the first cut comes after the last.
            let before = before.or(cuts.last().map(|c| c.1));
            let after = after.or(cuts.first().map(|c| c.1));
            let ends = before.zip(after).filter(|_| cuts.len() > 1);
            let arc = ends.map(|(before, after)| Form::Arc {
                middle,
                from: sketch.point(after),
                to: sketch.point(before),
            });
            arc.into_iter().collect()
        }
        Form::Line { from, to } => {
            let head = before.map(|p| (from, sketch.point(p)));
            let tail = after.map(|p| (sketch.point(p), to));
            let pieces = head.into_iter().chain(tail);
            pieces.map(|(from, to)| Form::Line { from, to }).collect()
        }
        Form::Arc { middle, from, to } => {
            let head = before.map(|p| (from, sketch.point(p)));
            let tail = after.map(|p| (sketch.point(p), to));
            let pieces = head.into_iter().chain(tail);
            pieces
                .map(|(from, to)| Form::Arc { middle, from, to })
                .collect()
        }
        Form::Spline { .. } => Vec::new(),
    };
    let mut left = left.into_iter();
    let Some(first) = left.next() else {
        sketch.remove(&[curve]);
        return Ok(());
    };
    sketch.curves[curve].form = first;
    for form in left {
        let added = sketch.add(form);
        // The other end of a line keeps its direction as well.
        let way = |rule: &Rule| match rule {
            Rule::Angle {
                line,
                from,
                degrees,
            } if *line == curve => Some(Rule::Angle {
                line: added,
                from: *from,
                degrees: *degrees,
            }),
            Rule::Angle { .. } | Rule::Size { .. } | Rule::Equal { .. } => None,
        };
        let ways: Vec<Rule> = sketch.rules.iter().filter_map(way).collect();
        sketch.rules.extend(ways);
        sketch.curves[added].guide = guide;
    }
    // Lets go of points that nothing has any more.
    sketch.remove(&[]);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::workplane::BasePlane;
    use super::*;

    fn at(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }

    const MM: Units = Units::Millimetres;

    fn blank() -> Sketch {
        let (id, plate) = ("s1".parse().expect("an id"), "p1".parse().expect("an id"));
        Sketch::new(id, plate, BasePlane::Plate.into())
    }

    fn near(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-9
    }

    /// Clicks places with a pen; whether the last one finished something.
    fn draw(sketch: &mut Sketch, pen: Pen, places: &[Vec2]) -> bool {
        let mut stroke = Stroke {
            pen,
            sides: 6,
            places: Vec::new(),
        };
        let done = places.iter().map(|p| stroke.place(sketch, *p));
        done.last().unwrap_or(false) || stroke.end(sketch)
    }

    #[test]
    fn test_each_pen_draws_an_outline() {
        let square = [at(0.0, 0.0), at(9.0, 0.0), at(9.0, 9.0), at(0.0, 0.0)];
        for (pen, places, curves) in [
            (Pen::Line, &square[..], 3),
            (Pen::Rectangle, &[at(0.0, 0.0), at(9.0, 5.0)], 4),
            (Pen::Circle, &[at(0.0, 0.0), at(9.0, 5.0)], 1),
            (Pen::Polygon, &[at(0.0, 0.0), at(9.0, 5.0)], 6),
            (Pen::Spline, &square[..], 1),
        ] {
            let mut s = blank();
            assert!(draw(&mut s, pen, places), "{pen:?}");
            assert_eq!(s.curves.len(), curves, "{pen:?}");
            assert_eq!(s.profiles().expect("an area").len(), 1, "{pen:?}");
        }
        let mut s = blank();
        assert!(!draw(&mut s, Pen::Rectangle, &[at(0.0, 0.0), at(9.0, 0.0)]));
        assert!(s.curves.is_empty(), "a flat rectangle");
    }

    #[test]
    fn test_an_arc_goes_through_the_third_place_either_way() {
        for y in [4.0, -4.0] {
            let mut s = blank();
            draw(&mut s, Pen::Arc, &[at(-8.0, 0.0), at(8.0, 0.0), at(0.0, y)]);
            let points = s.flattened(0, 0.001);
            let nearest = |p: &Vec2| (*p - at(0.0, y)).length();
            let off = points.iter().map(nearest).fold(f64::MAX, f64::min);
            assert!(off < 0.3, "{off}");
            assert!(points.iter().all(|p| p.y * y > -1e-9));
        }
    }

    #[test]
    fn test_typed_sizes_are_exact() {
        let stroke = |pen, places: &[Vec2]| Stroke {
            pen,
            sides: 6,
            places: places.to_vec(),
        };
        let start = at(2.0, 3.0);
        let mouse = at(-6.0, 9.0);
        let line = stroke(Pen::Line, &[start]);
        let p = line.typed("25, 90", mouse, MM).expect("a place");
        assert!(near(p, at(2.0, 28.0)));
        let p = line.typed("25<-90", mouse, MM).expect("a place");
        assert!(near(p, at(2.0, -22.0)));
        let p = line.typed("5", mouse, MM).expect("a place");
        assert!(near(p, at(-2.0, 6.0)), "along the mouse");
        assert_eq!(line.typed("0", mouse, MM), None);
        assert_eq!(line.typed("abc", mouse, MM), None);
        let rectangle = stroke(Pen::Rectangle, &[start]);
        let p = rectangle.typed("40x30", mouse, MM).expect("a place");
        assert!(near(p, at(-38.0, 33.0)), "towards the mouse");
        let first = stroke(Pen::Circle, &[]);
        assert_eq!(first.typed("10 -5", mouse, MM), Some(at(10.0, -5.0)));
        let inches = Units::Fractions;
        let p = line.typed("1 1/2, 90", mouse, inches).expect("a place");
        assert!(near(p, at(2.0, 41.1)), "{p:?}");
        let p = rectangle.typed("1/2x1", mouse, inches).expect("a place");
        assert!(near(p, at(-10.7, 28.4)), "{p:?}");
        let ends = [at(-3.0, 0.0), at(3.0, 0.0)];
        let mut arc = stroke(Pen::Arc, &ends);
        assert_eq!(arc.typed("2", mouse, MM), None, "too small to reach");
        let p = arc.typed("5", at(0.0, -9.0), MM).expect("a place");
        assert!(near(p, at(0.0, -1.0)), "{p:?}");
        let mut s = blank();
        assert!(arc.place(&mut s, p));
        let Form::Arc { middle, from, to } = s.curves[0].form else {
            panic!("not an arc");
        };
        assert!((s.arc(middle, from, to).1 - 5.0).abs() < 1e-9);
    }

    #[test]
    fn test_the_mouse_snaps_to_points_lines_and_the_grid() {
        let mut s = blank();
        s.add_path(&[at(0.5, 0.5), at(10.5, 20.5)], false);
        let snap = |p, places: &[Vec2]| snapped(&s, places, p, 0.8, MM);
        assert_eq!(snap(at(1.0, 0.2), &[]), at(0.5, 0.5));
        assert_eq!(snap(at(30.3, 7.8), &[]), at(30.0, 8.0));
        assert_eq!(snap(at(30.3, 7.6), &[at(12.0, 7.25)]), at(30.0, 7.25));
        let on = snap(at(5.6, 10.6), &[]);
        assert!(((on.x - 0.5) * 2.0 - (on.y - 0.5)).abs() < 1e-9, "{on:?}");
    }

    #[test]
    fn test_trimming_leaves_joined_pieces() {
        // Two bars across each other become the outline of one corner.
        let mut s = blank();
        s.add_path(&[at(0.0, 0.0), at(20.0, 0.0)], false);
        s.add_path(&[at(15.0, -5.0), at(15.0, 20.0)], false);
        s.add_path(&[at(20.0, 15.0), at(-5.0, 15.0)], false);
        s.add_path(&[at(0.0, 0.0), at(0.0, 20.0)], false);
        for at in [
            at(18.0, 0.0),
            at(15.0, -3.0),
            at(15.0, 18.0),
            at(18.0, 15.0),
            at(-2.0, 15.0),
            at(0.0, 18.0),
        ] {
            let (curve, on) = s.nearest(at).expect("a line");
            trim(&mut s, curve, on).expect("cut");
        }
        assert_eq!((s.curves.len(), s.points.len()), (4, 4));
        assert_eq!(s.profiles().expect("an area")[0].outer.len(), 4);
    }

    #[test]
    fn test_circles_and_arcs_are_trimmed_where_they_are_crossed() {
        let mut s = blank();
        draw(&mut s, Pen::Circle, &[at(0.0, 0.0), at(10.0, 0.0)]);
        draw(&mut s, Pen::Circle, &[at(12.0, 0.0), at(22.0, 0.0)]);
        trim(&mut s, 0, at(10.0, 0.0)).expect("cut");
        trim(&mut s, 1, at(2.0, 0.0)).expect("cut");
        // What is left is the outside of both.
        let profiles = s.profiles().expect("an area");
        assert_eq!(profiles[0].outer.len(), 2);
        let points = s.flattened(0, 0.01);
        assert!(points.iter().all(|p| p.x < 6.0 + 1e-9));
        // A line across takes a piece out of an arc.
        s.add_path(&[at(-20.0, 5.0), at(0.0, 5.0)], false);
        s.add_path(&[at(-20.0, -5.0), at(0.0, -5.0)], false);
        trim(&mut s, 0, at(-10.0, 0.0)).expect("cut");
        assert_eq!(s.curves.len(), 5);
        assert!(s.nearest(at(-10.0, 0.0)).expect("a curve").1.y.abs() > 4.9);
    }

    #[test]
    fn test_what_nothing_crosses_goes_altogether() {
        let mut s = blank();
        draw(&mut s, Pen::Circle, &[at(0.0, 0.0), at(10.0, 0.0)]);
        draw(
            &mut s,
            Pen::Spline,
            &[at(40.0, 0.0), at(50.0, 0.0), at(60.0, 9.0)],
        );
        assert!(trim(&mut s, 1, at(45.0, 0.0)).is_err());
        trim(&mut s, 0, at(10.0, 0.0)).expect("gone");
        assert_eq!((s.curves.len(), s.points.len()), (1, 3));
    }
}

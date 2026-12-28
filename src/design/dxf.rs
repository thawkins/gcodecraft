//! Reads the lines, arcs, circles, ellipses, splines and polylines of a DXF drawing (the
//! text form), also those in the blocks it inserts. Writing and hatches are left out, and
//! said to be. Writes outlines in the form of release 12, which every program reads.

use super::flat::Outline;
use super::pieces::{as_arc, check_lines, sides, Copies, Drawing, Matrix, Piece, CORRUPT};
use super::sketch::{Vec2, SAME_MM};
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::fmt::Write;

/// How far a line may be from an ellipse, in mm: near enough for the area of small ones too.
const ELLIPSE_MM: f64 = 0.005;
/// How far a line may be from a spline where that is measured, in mm. In between it can be
/// a little more.
const CURVE_MM: f64 = 0.01;
/// The highest degree of a spline, as other programs have it.
const MAX_DEGREE: usize = 25;

/// One entity: its group codes with their values.
struct Entity<'a> {
    kind: &'a str,
    values: Vec<(i32, &'a str)>,
}

impl Entity<'_> {
    fn given(&self, code: i32) -> Option<f64> {
        let found = self.values.iter().find(|(c, _)| *c == code);
        found.and_then(|(_, v)| v.parse().ok())
    }

    fn number(&self, code: i32) -> f64 {
        self.given(code).unwrap_or(0.0)
    }

    /// All numbers with this code.
    fn numbers(&self, code: i32) -> Vec<f64> {
        let found = self.values.iter().filter(|(c, _)| *c == code);
        found.map(|(_, v)| v.parse().unwrap_or(f64::NAN)).collect()
    }

    /// All places with this code.
    fn places(&self, code: i32) -> Vec<Vec2> {
        let (x, y) = (self.numbers(code), self.numbers(code + 10));
        x.into_iter().zip(y).map(|(x, y)| Vec2::new(x, y)).collect()
    }

    /// The name of a block. Capitals make no difference.
    fn name(&self) -> String {
        let found = self.values.iter().find(|(c, _)| *c == 2);
        found.map_or(String::new(), |(_, name)| name.to_uppercase())
    }

    fn place(&self, code: i32) -> Vec2 {
        Vec2::new(self.number(code), self.number(code + 10))
    }

    /// Whether it is drawn on the back of the sheet, where X goes to the left.
    fn is_behind(&self) -> bool {
        self.number(230) < 0.0
    }

    /// The matrix for its places, which are seen from the side it is drawn on.
    fn side(&self, matrix: Matrix) -> Matrix {
        match self.is_behind() {
            true => matrix.after(Matrix::scaled(-1.0, 1.0)),
            false => matrix,
        }
    }

    fn is_closed(&self) -> bool {
        self.number(70) as i64 & 1 == 1
    }
}

/// A corner of a polyline, and how much the line bulges on to the next one: the tangent of
/// a quarter of the angle it turns by, more than 0 when anticlockwise.
type Corner = (Vec2, f64);

/// A part of a drawing that others can insert.
struct Block<'a> {
    /// The place in it that comes to where it is inserted.
    base: Vec2,
    inside: Vec<Entity<'a>>,
}

pub fn read(text: &str) -> Result<Drawing, String> {
    let mut unit = 1.0;
    let mut section = "";
    let mut on_sheet = Vec::new();
    let mut reader = Reader::default();
    let mut block: Option<(String, Block)> = None;
    for entity in entities(text)? {
        match entity.kind {
            "SECTION" => {
                section = entity.values.first().map_or("", |(_, name)| name);
                if section == "HEADER" {
                    unit = unit_of(&entity);
                }
                continue;
            }
            "ENDSEC" => section = "",
            _ => {}
        }
        match (section, entity.kind) {
            ("ENTITIES", _) => on_sheet.push(entity),
            ("BLOCKS", "BLOCK") => {
                let base = entity.place(10);
                let inside = Vec::new();
                // One from another file has nothing in it here.
                let elsewhere = entity.number(70) as i64 & 12 != 0;
                block = (!elsewhere).then(|| (entity.name(), Block { base, inside }));
            }
            ("BLOCKS", "ENDBLK") => reader.blocks.extend(block.take()),
            ("BLOCKS", _) => {
                if let Some((_, block)) = &mut block {
                    block.inside.push(entity);
                }
            }
            _ => {}
        }
    }
    // The frame and title around a drawing on paper are no part of it.
    let on_paper = |e: &Entity| e.number(67) == 1.0;
    if !on_sheet.iter().all(on_paper) {
        let more = |e: &Entity| on_paper(e) && e.kind != "VIEWPORT";
        if on_sheet.iter().any(more) {
            reader.drawing.skipped.insert("paper space".into());
        }
        on_sheet.retain(|e| !on_paper(e));
    }
    reader.add(&on_sheet, Matrix::scaled(unit, unit))?;
    Ok(reader.drawing)
}

/// Draws entities, and the blocks they insert.
#[derive(Default)]
struct Reader<'a> {
    /// By name, in capitals.
    blocks: HashMap<String, Block<'a>>,
    copies: Copies<String>,
    drawing: Drawing,
}

impl Reader<'_> {
    /// Adds what the entities draw. The matrix leads to mm on the sheet.
    fn add(&mut self, entities: &[Entity], matrix: Matrix) -> Result<(), String> {
        self.copies.see(entities.len())?;
        // A polyline of the old kind, with its corners so far.
        let mut open: Option<(&Entity, Vec<Corner>)> = None;
        // Those that are hidden now are kept in the file.
        for entity in entities.iter().filter(|e| e.number(60) != 1.0) {
            // Most places are turned with the sheet.
            let turned = entity.side(matrix);
            match entity.kind {
                "LINE" => {
                    let (from, to) = (entity.place(10), entity.place(11));
                    self.put([Piece::Line { from, to }], matrix);
                }
                "CIRCLE" => {
                    let (middle, radius) = (entity.place(10), entity.number(40));
                    self.put([Piece::Circle { middle, radius }], turned);
                }
                "ARC" => {
                    let (middle, radius) = (entity.place(10), entity.number(40));
                    let at = |code| middle + Vec2::polar(radius, entity.number(code).to_radians());
                    let (from, to) = (at(50), at(51));
                    self.put([Piece::Arc { middle, from, to }], turned);
                }
                "ELLIPSE" => self.drawing.pieces.extend(ellipse(entity, matrix)),
                "SPLINE" => match spline(entity, matrix, self.drawing.pieces.len())? {
                    Some(pieces) => self.drawing.pieces.extend(pieces),
                    None => {
                        self.drawing.skipped.insert("spline".into());
                    }
                },
                "INSERT" => self.insert(entity, turned)?,
                "LWPOLYLINE" => self.put(polyline(&corners(entity), entity.is_closed()), turned),
                "POLYLINE" => open = Some((entity, Vec::new())),
                "VERTEX" => {
                    // The frame of a smoothed line is kept beside the line itself.
                    let is_frame = entity.number(70) as i64 & 16 != 0;
                    if let Some((_, corners)) = open.as_mut().filter(|_| !is_frame) {
                        corners.push((entity.place(10), entity.number(42)));
                    }
                }
                "SEQEND" => {
                    if let Some((line, corners)) = open.take() {
                        self.put(polyline(&corners, line.is_closed()), line.side(matrix));
                    }
                }
                // A place on its own, and a window on the drawing, say nothing about its
                // shape.
                "POINT" | "VIEWPORT" => {}
                other => {
                    self.drawing.skipped.insert(other.to_lowercase());
                }
            }
        }
        Ok(())
    }

    fn put(&mut self, pieces: impl IntoIterator<Item = Piece>, matrix: Matrix) {
        let placed = pieces.into_iter().flat_map(|p| placed(p, matrix));
        self.drawing
            .pieces
            .extend(placed.filter(|p| !p.is_nothing()));
    }

    /// Adds a block where an entity inserts it, in as many rows and columns as it says.
    fn insert(&mut self, entity: &Entity, matrix: Matrix) -> Result<(), String> {
        let name = entity.name();
        // Taken out while it is drawn, and put back after.
        let Some(block) = self.blocks.remove(&name) else {
            let why = match self.copies.is_inside(&name) {
                true => "block inside itself",
                false => "insert",
            };
            self.drawing.skipped.insert(why.into());
            return Ok(());
        };
        let count = |code| entity.number(code).max(1.0) as usize;
        let (columns, rows) = (count(70), count(71));
        self.copies
            .enter(name.clone(), columns.saturating_mul(rows), &self.drawing)?;
        let size = |code| entity.given(code).unwrap_or(1.0);
        let at = entity.place(10);
        let frame = matrix
            .after(Matrix::moved(at.x, at.y))
            .after(Matrix::turned(entity.number(50)));
        let own =
            Matrix::scaled(size(41), size(42)).after(Matrix::moved(-block.base.x, -block.base.y));
        for row in 0..rows {
            for column in 0..columns {
                check_lines(self.drawing.pieces.len())?;
                let along = entity.number(44) * column as f64;
                let up = entity.number(45) * row as f64;
                let place = frame.after(Matrix::moved(along, up));
                self.add(&block.inside, place.after(own))?;
            }
        }
        self.copies.leave();
        self.blocks.insert(name, block);
        Ok(())
    }
}

/// An ellipse or a part of one.
fn ellipse(entity: &Entity, matrix: Matrix) -> Vec<Piece> {
    let (middle, along) = (entity.place(10), entity.place(11));
    // Its angles grow the other way when it is seen from behind.
    let side = if entity.is_behind() { -1.0 } else { 1.0 };
    let up = Vec2::new(-along.y, along.x) * (entity.number(40) * side);
    let start = entity.number(41);
    let turn = entity.given(42).unwrap_or(TAU) - start;
    // The end of a whole one is rounded in the file, or the same as its start.
    let whole = turn == 0.0 || (turn.abs() - TAU).abs() < 1e-6;
    let turn = if whole { TAU } else { turn.rem_euclid(TAU) };
    round(middle, [along, up], start, turn, matrix)
}

/// The part of an ellipse from this angle on, given by its middle and two half axes: an
/// arc or a circle when it is round on the sheet, and short lines otherwise.
fn round(middle: Vec2, axes: [Vec2; 2], start: f64, turn: f64, matrix: Matrix) -> Vec<Piece> {
    let [x, y] = axes;
    // From a circle of radius 1 to the sheet.
    let matrix = matrix.after(Matrix([x.x, x.y, y.x, y.y, middle.x, middle.y]));
    let at = |angle: f64| matrix.place(Vec2::polar(1.0, angle));
    let middle = matrix.place(Vec2::default());
    if let Some(radius) = matrix.even_scale() {
        return vec![match turn >= TAU {
            true => Piece::Circle { middle, radius },
            false => Piece::arc(middle, at(start), at(start + turn), !matrix.turns_over()),
        }];
    }
    let [a, b, c, d, ..] = matrix.0;
    let largest = a.hypot(b).hypot(c.hypot(d));
    let count = sides(largest, turn, ELLIPSE_MM).ceil().clamp(4.0, 2000.0) as u32;
    let points = (0..=count).map(|i| at(start + turn * f64::from(i) / f64::from(count)));
    lines(points.collect())
}

/// Lines from place to place.
fn lines(places: Vec<Vec2>) -> Vec<Piece> {
    let ends = places.windows(2);
    ends.map(|e| Piece::Line {
        from: e[0],
        to: e[1],
    })
    .collect()
}

/// A smooth curve, by its corners with their weights and knots, or else by the places it
/// goes through. None when its numbers don't fit together. `before` is how many lines the
/// drawing has already.
fn spline(entity: &Entity, matrix: Matrix, before: usize) -> Result<Option<Vec<Piece>>, String> {
    let corners = entity.places(10);
    let through = entity.places(11);
    let finite = |p: &Vec2| p.x.is_finite() && p.y.is_finite();
    if !corners.iter().chain(&through).all(finite) {
        return Err(CORRUPT.into());
    }
    let mut pieces = Vec::new();
    if corners.is_empty() {
        for part in smooth_parts(entity, &through) {
            flatten(&|share| matrix.place(part.at(share)), 3, &mut pieces);
            check_lines(before + pieces.len())?;
        }
        return Ok(Some(pieces).filter(|p| !p.is_empty()));
    }
    let (knots, weights) = (entity.numbers(40), entity.numbers(41));
    let degree = entity.given(71).unwrap_or(3.0) as usize;
    let fits = (1..=MAX_DEGREE).contains(&degree)
        && corners.len() > degree
        && knots.len() == corners.len() + degree + 1
        && knots.is_sorted()
        && (weights.is_empty() || weights.len() == corners.len())
        && weights.iter().all(|w| *w > 0.0);
    if !fits {
        return Ok(None);
    }
    // As places with their weight, so that adding them up keeps what is round round.
    let corners: Vec<(Vec2, f64)> = corners
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let weight = weights.get(i).copied().unwrap_or(1.0);
            (matrix.place(*p) * weight, weight)
        })
        .collect();
    for span in degree..corners.len() {
        let (from, to) = (knots[span], knots[span + 1]);
        if from == to {
            continue;
        }
        let at = |share: f64| {
            let near = &corners[span - degree..=span];
            on_spline(near, &knots[span - degree..], from + (to - from) * share)
        };
        flatten(&at, degree, &mut pieces);
        check_lines(before + pieces.len())?;
    }
    Ok(Some(pieces))
}

/// Adds the lines along a curve of this degree, given by its place at each share of the way,
/// or the arc that it is.
fn flatten(at: &impl Fn(f64) -> Vec2, degree: usize, pieces: &mut Vec<Piece>) {
    // Higher ones can bend back and forth.
    if degree < 4 {
        let arc = as_arc([0.0, 0.25, 0.5, 0.75, 1.0].map(at));
        let near = |arc: &Piece| match *arc {
            Piece::Arc { middle, from, .. } => {
                let radius = (from - middle).length();
                let off = |p: Vec2| ((p - middle).length() - radius).abs();
                (0..8).all(|i| off(at((f64::from(i) + 0.5) / 8.0)) < CURVE_MM)
            }
            Piece::Line { .. } | Piece::Circle { .. } => false,
        };
        if let Some(arc) = arc.filter(near) {
            pieces.push(arc);
            return;
        }
    }
    let parts = if degree < 4 { 1 } else { degree as u32 };
    let mut places = vec![at(0.0)];
    for i in 0..parts {
        let [from, to] = [i, i + 1].map(|i| f64::from(i) / f64::from(parts));
        bend(at, (from, at(from)), (to, at(to)), 10, &mut places);
    }
    pieces.extend(lines(places));
}

/// The way from one place to the next on a smooth curve.
struct Part {
    ends: [Vec2; 2],
    /// How it leaves and arrives: the way it would go over the whole part.
    ways: [Vec2; 2],
}

impl Part {
    fn at(&self, t: f64) -> Vec2 {
        let ([a, b], [leave, arrive]) = (self.ends, self.ways);
        let (t2, t3) = (t * t, t * t * t);
        a * (2.0 * t3 - 3.0 * t2 + 1.0)
            + leave * (t3 - 2.0 * t2 + t)
            + b * (3.0 * t2 - 2.0 * t3)
            + arrive * (t3 - t2)
    }
}

/// The curve through places as drawing programs have it: how much it bends never jumps,
/// and an open one is straight at its ends unless the file says which way they go.
fn smooth_parts(entity: &Entity, through: &[Vec2]) -> Vec<Part> {
    /// Places after which a closed curve no longer notices where it was cut open.
    const ROUND: usize = 16;
    let mut places = through.to_vec();
    places.dedup_by(|a, b| (*a - *b).length() < SAME_MM);
    let closed = entity.is_closed() && places.len() > 2;
    let way = |code| {
        let way = entity.place(code);
        let length = way.length();
        (!closed && length > 0.0).then(|| way * (1.0 / length))
    };
    let (mut first, mut count) = (0, places.len().saturating_sub(1));
    if closed {
        if (places[0] - places[count]).length() < SAME_MM {
            places.pop();
        }
        let n = places.len();
        // Once round, with more of the same before and after it.
        let more = (0..=n + 2 * ROUND).map(|i| places[(i + n * ROUND - ROUND) % n]);
        (places, first, count) = (more.collect(), ROUND, n);
    }
    let ways = ways(&places, [way(12), way(13)]);
    let part = |i: usize| {
        let ends = [places[i], places[i + 1]];
        let length = (ends[1] - ends[0]).length();
        let ways = [ways[i] * length, ways[i + 1] * length];
        Part { ends, ways }
    };
    (first..first + count).map(part).collect()
}

/// Which way a smooth curve goes at each of its places, for each mm between them. Every
/// place gives an equation with its neighbours, solved from the first to the last and back.
fn ways(places: &[Vec2], ends: [Option<Vec2>; 2]) -> Vec<Vec2> {
    let last = places.len().saturating_sub(1);
    if last == 0 {
        return Vec::new();
    }
    let step = |i: usize| {
        let by = places[i + 1] - places[i];
        (by, 1.0 / by.length())
    };
    // What is left of the equation before: the share of the next way, and the sum.
    let mut left: Vec<(f64, Vec2)> = Vec::new();
    for i in 0..=last {
        let (before, own, after, sum) = match i {
            0 => match ends[0] {
                Some(way) => (0.0, 1.0, 0.0, way),
                None => (0.0, 2.0, 1.0, step(0).0 * (3.0 * step(0).1)),
            },
            _ if i == last => match ends[1] {
                Some(way) => (0.0, 1.0, 0.0, way),
                None => (1.0, 2.0, 0.0, step(i - 1).0 * (3.0 * step(i - 1).1)),
            },
            _ => {
                let ((a, p), (b, q)) = (step(i - 1), step(i));
                (p, 2.0 * (p + q), q, a * (3.0 * p * p) + b * (3.0 * q * q))
            }
        };
        let (share, rest) = left.last().copied().unwrap_or_default();
        let own = 1.0 / (own - before * share);
        left.push((after * own, (sum - rest * before) * own));
    }
    let mut next = Vec2::default();
    let mut ways: Vec<Vec2> = left
        .iter()
        .rev()
        .map(|(share, sum)| {
            next = *sum - next * *share;
            next
        })
        .collect();
    ways.reverse();
    ways
}

/// The place on a spline at this knot value, by de Boor's way: the corners that matter in
/// its span are drawn together step by step. The knots begin with those of the first one.
fn on_spline(corners: &[(Vec2, f64)], knots: &[f64], at: f64) -> Vec2 {
    let mut near = corners.to_vec();
    let degree = near.len() - 1;
    for step in 1..=degree {
        for i in (step..=degree).rev() {
            let (low, high) = (knots[i], knots[i + degree + 1 - step]);
            let share = (at - low) / (high - low);
            let ((p, v), (q, w)) = (near[i - 1], near[i]);
            near[i] = (p * (1.0 - share) + q * share, v * (1.0 - share) + w * share);
        }
    }
    let (place, weight) = near[degree];
    place * (1.0 / weight)
}

/// Adds places up to `to`, more where the curve is bent, until lines are near enough.
fn bend(
    curve: &impl Fn(f64) -> Vec2,
    from: (f64, Vec2),
    to: (f64, Vec2),
    deepest: u32,
    places: &mut Vec<Vec2>,
) {
    let along = to.1 - from.1;
    let far = |at: Vec2| {
        let share = (at - from.1).dot(along) / along.dot(along).max(f64::MIN_POSITIVE);
        (at - from.1 - along * share.clamp(0.0, 1.0)).length() > CURVE_MM
    };
    let within = |share: f64| from.0 + (to.0 - from.0) * share;
    let half = (within(0.5), curve(within(0.5)));
    // One that bends both ways can cross the line in the middle.
    let bent = far(half.1) || far(curve(within(0.25))) || far(curve(within(0.75)));
    if deepest == 0 || !bent {
        places.push(to.1);
        return;
    }
    bend(curve, from, half, deepest - 1, places);
    bend(curve, half, to, deepest - 1, places);
}

/// The outlines as a DXF file in mm.
pub fn write(outlines: &[Outline]) -> String {
    let mut text = String::new();
    let mut put = |code: i32, value: &str| {
        // INTENTIONAL: writing to a string can't fail.
        let _ = writeln!(text, "{code}\n{value}");
    };
    for (code, value) in [
        (0, "SECTION"),
        (2, "HEADER"),
        (9, "$ACADVER"),
        (1, "AC1009"),
        (9, "$INSUNITS"),
        (70, "4"),
        (0, "ENDSEC"),
        (0, "SECTION"),
        (2, "ENTITIES"),
    ] {
        put(code, value);
    }
    let number = |n: f64| format!("{n:.6}");
    for outline in outlines {
        match outline {
            Outline::Circle { middle, radius } => {
                put(0, "CIRCLE");
                put(8, "0");
                put(10, &number(middle.x));
                put(20, &number(middle.y));
                put(30, "0.0");
                put(40, &number(*radius));
            }
            Outline::Corners(corners) => {
                put(0, "POLYLINE");
                put(8, "0");
                // Corners follow, and the last one is joined to the first.
                put(66, "1");
                put(70, "1");
                put(10, "0.0");
                put(20, "0.0");
                put(30, "0.0");
                for (at, bulge) in corners {
                    put(0, "VERTEX");
                    put(8, "0");
                    put(10, &number(at.x));
                    put(20, &number(at.y));
                    put(30, "0.0");
                    if *bulge != 0.0 {
                        put(42, &format!("{bulge:.9}"));
                    }
                }
                put(0, "SEQEND");
                put(8, "0");
            }
        }
    }
    put(0, "ENDSEC");
    put(0, "EOF");
    text
}

/// The file cut up at each group code 0.
fn entities(text: &str) -> Result<Vec<Entity<'_>>, String> {
    let mut all: Vec<Entity> = Vec::new();
    let mut lines = text.lines().map(str::trim);
    while let (Some(code), Some(value)) = (lines.next(), lines.next()) {
        let Ok(code) = code.parse::<i32>() else {
            return Err("It is not a DXF file in the text form.".into());
        };
        match (code, all.last_mut()) {
            (0, _) => all.push(Entity {
                kind: value,
                values: Vec::new(),
            }),
            (_, Some(entity)) => entity.values.push((code, value)),
            // A remark before the first section.
            (_, None) => {}
        }
    }
    if all.is_empty() {
        return Err("It is not a DXF file in the text form.".into());
    }
    Ok(all)
}

/// The drawing's unit in mm, from its header. A file that says nothing is taken as mm.
fn unit_of(header: &Entity) -> f64 {
    let mut values = header.values.iter();
    let named = values.any(|v| *v == (9, "$INSUNITS"));
    match values.next().filter(|_| named) {
        Some((70, "1")) => 25.4,
        Some((70, "2")) => 304.8,
        Some((70, "5")) => 10.0,
        Some((70, "6")) => 1000.0,
        _ => 1.0,
    }
}

/// The corners of a polyline that has them all in itself.
fn corners(entity: &Entity) -> Vec<Corner> {
    let mut corners: Vec<Corner> = Vec::new();
    for (code, value) in &entity.values {
        let value = || value.parse().unwrap_or(0.0);
        match (code, corners.last_mut()) {
            (10, _) => corners.push((Vec2::new(value(), 0.0), 0.0)),
            (20, Some((at, _))) => at.y = value(),
            (42, Some((_, bulge))) => *bulge = value(),
            _ => {}
        }
    }
    corners
}

/// The sides of a polyline.
pub(super) fn polyline(corners: &[Corner], closed: bool) -> Vec<Piece> {
    let next = corners.iter().cycle().skip(1);
    let count = corners.len().saturating_sub(usize::from(!closed));
    let sides = corners.iter().zip(next).take(count);
    let piece = |(&(from, bulge), &(to, _)): (&Corner, &Corner)| {
        if bulge.abs() < 1e-9 {
            return Piece::Line { from, to };
        }
        let along = to - from;
        let left = Vec2::new(-along.y, along.x);
        let middle = (from + to) * 0.5 + left * ((1.0 - bulge * bulge) / (4.0 * bulge));
        Piece::arc(middle, from, to, bulge > 0.0)
    };
    sides.map(piece).collect()
}

/// The piece on the sheet. What is round and gets stretched becomes short lines.
fn placed(piece: Piece, matrix: Matrix) -> Vec<Piece> {
    let axes = |r: f64| [Vec2::new(r, 0.0), Vec2::new(0.0, r)];
    match piece {
        Piece::Line { from, to } => vec![Piece::Line {
            from: matrix.place(from),
            to: matrix.place(to),
        }],
        Piece::Arc { middle, from, to } if matrix.even_scale().is_some() => {
            let [middle, from, to] = [middle, from, to].map(|p| matrix.place(p));
            vec![Piece::arc(middle, from, to, !matrix.turns_over())]
        }
        Piece::Arc { middle, from, to } => {
            let start = (from - middle).angle();
            let turn = ((to - middle).angle() - start).rem_euclid(TAU);
            round(middle, axes((from - middle).length()), start, turn, matrix)
        }
        Piece::Circle { middle, radius } => round(middle, axes(radius), 0.0, TAU, matrix),
    }
}

#[cfg(test)]
mod tests {
    use super::super::pieces::tests::{assert_square_with_hole, volume};
    use super::*;
    use std::f64::consts::PI;

    /// A file with these entities, each written as "code value, code value".
    fn file(units: u32, entities: &[&str]) -> String {
        let mut text = format!(
            "999\nmade by a test\n0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n\
             70\n{units}\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n"
        );
        for group in entities.iter().flat_map(|e| e.split(", ")) {
            let (code, value) = group.split_once(' ').expect("a code and a value");
            text += &format!("  {code}\r\n{value}\r\n");
        }
        text + "0\nENDSEC\n0\nEOF\n"
    }

    #[test]
    fn test_lines_and_a_circle_make_a_square_with_a_hole() {
        let sides = [
            "0 LINE, 10 100, 20 0, 11 140, 21 0",
            "0 LINE, 10 140, 20 0, 11 140, 21 40",
            "0 LINE, 10 100, 20 40, 11 140, 21 40",
            "0 LINE, 10 100, 20 40, 11 100, 21 0",
            "0 CIRCLE, 10 120, 20 20, 40 10",
        ];
        let drawing = read(&file(4, &sides)).expect("a drawing");
        assert_square_with_hole(&drawing);
        // In cm, as one closed polyline.
        let line = "0 LWPOLYLINE, 90 4, 70 1, 10 0, 20 0, 10 4, 20 0, 10 4, 20 4, 10 0, 20 4";
        let drawing = read(&file(5, &[line, "0 CIRCLE, 10 2, 20 2, 40 1"]));
        assert_square_with_hole(&drawing.expect("a drawing"));
    }

    #[test]
    fn test_the_frame_of_a_smoothed_polyline_is_no_part_of_it() {
        let round = (0..36).map(|i| Vec2::polar(10.0, f64::from(i) * TAU / 36.0));
        let mut line = String::from("0 POLYLINE, 70 5");
        for p in round {
            line += &format!(", 0 VERTEX, 70 8, 10 {}, 20 {}", p.x, p.y);
        }
        for (x, y) in [(20, 20), (-20, 20), (-20, -20), (20, -20)] {
            line += &format!(", 0 VERTEX, 70 16, 10 {x}, 20 {y}");
        }
        let drawing = read(&file(4, &[&(line + ", 0 SEQEND")])).expect("a drawing");
        let (volume, _) = volume(&drawing);
        assert!((volume / (100.0 * PI) - 1.0).abs() < 0.01, "{volume}");
    }

    #[test]
    fn test_copies_of_a_block_that_draws_nothing_end_too() {
        let mut text = String::from("0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nA\n");
        text += &"0\nPOINT\n".repeat(50_000);
        text += "0\nENDBLK\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n";
        text += "0\nINSERT\n2\nA\n70\n90\n71\n90\n0\nENDSEC\n0\nEOF\n";
        assert!(read(&text).is_err_and(|why| why.contains("copies")));
    }

    #[test]
    fn test_bulges_and_arcs_stay_arcs_on_both_sides_of_the_sheet() {
        // A 20 by 10 slot with round ends: one end by a bulge, or as an arc.
        let slot = "0 LWPOLYLINE, 70 1, 10 0, 20 0, 10 20, 20 0, 42 1, 10 20, 20 10, 10 0, 20 10, \
                    42 1";
        let old = "0 POLYLINE, 70 1, 230 -1, 0 VERTEX, 10 0, 20 0, 0 VERTEX, 10 20, 20 0, 42 1, \
                   0 VERTEX, 10 20, 20 10, 0 VERTEX, 10 0, 20 10, 42 1, 0 SEQEND";
        let arcs = [
            "0 LINE, 10 0, 20 0, 11 20, 21 0",
            "0 ARC, 10 20, 20 5, 40 5, 50 270, 51 90",
            "0 LINE, 10 20, 20 10, 11 0, 21 10",
            "0 ARC, 10 0, 20 5, 40 5, 50 90, 51 270",
        ];
        for entities in [&[slot][..], &[old], &arcs] {
            let drawing = read(&file(0, entities)).expect("a drawing");
            let is_arc = |p: &&Piece| matches!(p, Piece::Arc { .. });
            assert_eq!(drawing.pieces.iter().filter(is_arc).count(), 2);
            let (volume, _) = volume(&drawing);
            assert!(
                (volume / (200.0 + PI * 25.0) - 1.0).abs() < 2e-3,
                "{volume}"
            );
        }
        let drawing = read(&file(0, &["0 MTEXT, 1 A", "0 POINT, 10 1"])).expect("read");
        assert!(drawing.pieces.is_empty());
        assert_eq!(drawing.skipped.into_iter().collect::<Vec<_>>(), ["mtext"]);
    }

    /// A file with these blocks, each a name with its entities, and these entities in mm.
    fn with_blocks(blocks: &[(&str, &[&str])], entities: &[&str]) -> String {
        let blocks = blocks.iter().map(|(name, inside)| {
            let end = ["0 ENDBLK"];
            let head = format!("0 BLOCK, 8 0, 2 {name}, 70 0, 10 1, 20 2");
            let all = inside.iter().chain(&end).map(|e| format!(", {e}"));
            head + &all.collect::<String>()
        });
        let mut all = vec!["0 ENDSEC, 0 SECTION, 2 BLOCKS".to_string()];
        all.extend(blocks);
        all.push("0 ENDSEC, 0 SECTION, 2 ENTITIES".into());
        all.extend(entities.iter().map(|e| e.to_string()));
        let all: Vec<&str> = all.iter().map(String::as_str).collect();
        file(4, &all)
    }

    /// A 10 by 10 square at the base point of its block.
    const SQUARE: &str = "0 LWPOLYLINE, 70 1, 10 1, 20 2, 10 11, 20 2, 10 11, 20 12, 10 1, 20 12";

    /// The area of a drawing that has only what can be used, within 0.1 %.
    fn assert_area(text: &str, expected: f64) -> Drawing {
        let drawing = read(text).expect("a drawing");
        assert!(drawing.skipped.is_empty(), "{:?}", drawing.skipped);
        let (area, _) = volume(&drawing);
        assert!((area / expected - 1.0).abs() < 1e-3, "{area} {expected}");
        drawing
    }

    /// The lowest and highest X and Y of the ends of its lines and arcs.
    fn bounds(drawing: &Drawing) -> [f64; 4] {
        let ends = drawing.pieces.iter().flat_map(|p| match *p {
            Piece::Line { from, to } | Piece::Arc { from, to, .. } => [from, to],
            Piece::Circle { middle, radius } => {
                let r = Vec2::new(radius, radius);
                [middle - r, middle + r]
            }
        });
        let far = f64::INFINITY;
        ends.fold([far, far, -far, -far], |[a, b, c, d], p| {
            [a.min(p.x), b.min(p.y), c.max(p.x), d.max(p.y)]
        })
    }

    fn assert_bounds(drawing: &Drawing, expected: [f64; 4]) {
        let found = bounds(drawing);
        let near = found
            .iter()
            .zip(expected)
            .all(|(a, b)| (a - b).abs() < 0.03);
        assert!(near, "{found:?} {expected:?}");
    }

    #[test]
    fn test_a_dxf_ellipse() {
        let whole = "0 ELLIPSE, 10 50, 20 30, 11 20, 21 0, 40 0.5, 41 0, 42 6.283185307179586";
        let drawing = assert_area(&file(4, &[whole]), 200.0 * PI);
        assert_bounds(&drawing, [30.0, 20.0, 70.0, 40.0]);
        // One that is round is a circle, and the end may be written a little too far.
        let round = "0 ELLIPSE, 10 5, 20 3, 11 0, 21 4, 40 1, 41 0, 42 6.2831853072";
        let drawing = read(&file(4, &[round])).expect("a drawing");
        assert!(matches!(drawing.pieces[..], [Piece::Circle { radius, .. }] if radius == 4.0));
        // The upper half, and seen from behind the lower one.
        for (behind, low, high) in [("", 30.0, 40.0), (", 230 -1", 20.0, 30.0)] {
            let half = format!(
                "0 ELLIPSE, 10 50, 20 30, 11 20, 21 0, 40 0.5, 41 0, 42 3.14159265358979{behind}"
            );
            let close = "0 LINE, 10 30, 20 30, 11 70, 21 30";
            let drawing = assert_area(&file(4, &[&half, close]), 100.0 * PI);
            assert_bounds(&drawing, [30.0, low, 70.0, high]);
        }
    }

    /// That the lines of a drawing go through these places.
    fn assert_passes(drawing: &Drawing, places: &[(f64, f64)], within: f64) {
        let mut sketch = super::super::Design::default().blank_sketch();
        sketch.add_in_place(&drawing.pieces);
        let lines: Vec<Vec<Vec2>> = (0..sketch.curves.len())
            .map(|i| sketch.flattened(i, 0.0005))
            .collect();
        for (x, y) in places {
            let at = Vec2::new(*x, *y);
            let far = lines.iter().flat_map(|l| l.windows(2)).map(|ends| {
                let along = ends[1] - ends[0];
                let share = (at - ends[0]).dot(along) / along.dot(along).max(1e-12);
                (ends[0] + along * share.clamp(0.0, 1.0) - at).length()
            });
            let far = far.fold(f64::INFINITY, f64::min);
            assert!(far < within, "{far} from {at:?}");
        }
    }

    /// A spline of one span of degree 3.
    fn bezier(corners: [(f64, f64); 4]) -> String {
        let corners = corners.map(|(x, y)| format!(", 10 {x}, 20 {y}")).concat();
        let knots = ", 40 0, 40 0, 40 0, 40 0, 40 1, 40 1, 40 1, 40 1";
        format!("0 SPLINE, 70 8, 71 3{knots}{corners}")
    }

    #[test]
    fn test_a_dxf_spline() {
        // Two spans of degree 3 that meet at (15, 7.5).
        let spline = "0 SPLINE, 70 8, 71 3, 72 9, 73 5, 74 0, 40 0, 40 0, 40 0, 40 0, 40 1, 40 2, \
                      40 2, 40 2, 40 2, 10 0, 20 0, 10 5, 20 10, 10 15, 20 10, 10 25, 20 0, \
                      10 30, 20 0";
        let drawing = read(&file(4, &[spline])).expect("a drawing");
        assert!(drawing.skipped.is_empty());
        // Worked out by hand, with de Boor's way, at 0, 1/2, 1, 3/2 and 2.
        let on_it = [
            (0.0, 0.0),
            (7.5, 8.4375),
            (15.0, 7.5),
            (22.5, 2.8125),
            (30.0, 0.0),
        ];
        assert_passes(&drawing, &on_it, 0.02);
    }

    #[test]
    fn test_other_dxf_splines() {
        let is_arc = |p: &Piece| matches!(p, Piece::Arc { .. });
        // A circle of radius 10 in four quarters with weights stays round.
        let w = "0.7071067811865476";
        let round = format!(
            "0 SPLINE, 70 13, 71 2, 72 12, 73 9, 40 0, 40 0, 40 0, 40 1, 40 1, 40 2, 40 2, 40 3, \
             40 3, 40 4, 40 4, 40 4, 41 1, 41 {w}, 41 1, 41 {w}, 41 1, 41 {w}, 41 1, 41 {w}, 41 1, \
             10 10, 20 0, 10 10, 20 10, 10 0, 20 10, 10 -10, 20 10, 10 -10, 20 0, 10 -10, 20 -10, \
             10 0, 20 -10, 10 10, 20 -10, 10 10, 20 0"
        );
        let drawing = assert_area(&file(4, &[&round]), 100.0 * PI);
        assert!(drawing.pieces.len() == 4 && drawing.pieces.iter().all(is_arc));
        // One that goes round by itself: it begins where it ends, inside its corners.
        let periodic = "0 SPLINE, 70 11, 71 2, 72 9, 73 6, 40 0, 40 1, 40 2, 40 3, 40 4, 40 5, \
                        40 6, 40 7, 40 8, 10 0, 20 0, 10 10, 20 0, 10 10, 20 10, 10 0, 20 10, \
                        10 0, 20 0, 10 10, 20 0";
        let drawing = read(&file(4, &[periodic])).expect("a drawing");
        let (area, _) = volume(&drawing);
        assert!((area - 250.0 / 3.0).abs() < 0.02 * 33.0, "{area}");
        // Knots that don't fit the points.
        let bad = "0 SPLINE, 70 8, 71 3, 40 0, 40 1, 10 0, 20 0, 10 10, 20 5";
        let drawing = read(&file(4, &[bad])).expect("read");
        assert!(drawing.pieces.is_empty() && drawing.skipped.contains("spline"));
    }

    #[test]
    fn test_a_dxf_block() {
        let blocks: &[(&str, &[&str])] = &[("Square", &[SQUARE])];
        let one = "0 INSERT, 2 SQUARE, 10 100, 20 50";
        let drawing = assert_area(&with_blocks(blocks, &[one]), 100.0);
        assert_bounds(&drawing, [100.0, 50.0, 110.0, 60.0]);
        let two = "0 INSERT, 2 Square, 10 0, 20 0, 41 2, 42 2, 43 2, 50 90";
        let drawing = assert_area(&with_blocks(blocks, &[two]), 400.0);
        assert_bounds(&drawing, [-20.0, 0.0, 0.0, 20.0]);
        assert_area(&with_blocks(blocks, &[one, two]), 500.0);
        // On the back of the sheet, where X goes to the left.
        let behind = "0 INSERT, 2 Square, 10 30, 20 5, 230 -1";
        let drawing = assert_area(&with_blocks(blocks, &[behind]), 100.0);
        assert_bounds(&drawing, [-40.0, 5.0, -30.0, 15.0]);
        // 3 columns and 2 rows, turned with the block but not sized with it.
        let rows = "0 INSERT, 2 Square, 41 0.5, 42 0.5, 50 90, 70 3, 71 2, 44 20, 45 30";
        let drawing = assert_area(&with_blocks(blocks, &[rows]), 150.0);
        assert_bounds(&drawing, [-35.0, 0.0, 0.0, 45.0]);
        // What is missing is named.
        let drawing = read(&with_blocks(blocks, &["0 INSERT, 2 Other"])).expect("read");
        assert!(drawing.skipped.contains("insert"));
        // What a block doesn't show now is left out.
        let hidden = "0 CIRCLE, 60 1, 10 0, 20 0, 40 50";
        assert_area(
            &with_blocks(&[("Square", &[SQUARE, hidden])], &[one]),
            100.0,
        );
    }

    #[test]
    fn test_a_dxf_block_in_a_block_and_round_things_in_it() {
        let round = "0 CIRCLE, 10 1, 20 2, 40 5";
        let bulge = "0 LWPOLYLINE, 70 1, 10 11, 20 2, 42 1, 10 1, 20 2, 42 1";
        let blocks: &[(&str, &[&str])] = &[
            (
                "outer",
                &["0 INSERT, 2 inner, 10 1, 20 2, 41 2, 42 2, 43 2, 50 30"],
            ),
            ("inner", &[round]),
            ("bulge", &[bulge]),
        ];
        let twice = "0 INSERT, 2 outer, 10 7, 20 8, 41 -3, 42 3, 43 3";
        let drawing = read(&with_blocks(blocks, &[twice])).expect("a drawing");
        let [Piece::Circle { middle, radius }] = drawing.pieces[..] else {
            panic!("{:?}", drawing.pieces);
        };
        assert!((middle - Vec2::new(7.0, 8.0)).length() < 1e-9 && (radius - 30.0).abs() < 1e-9);
        // Turned over they stay arcs, and stretched they are ellipses.
        let over = "0 INSERT, 2 bulge, 41 -1";
        let drawing = assert_area(&with_blocks(blocks, &[over]), 25.0 * PI);
        assert_eq!(drawing.pieces.len(), 2);
        for name in ["inner", "bulge"] {
            let stretched = format!("0 INSERT, 2 {name}, 41 -2, 42 1, 50 20");
            assert_area(&with_blocks(blocks, &[&stretched]), 50.0 * PI);
        }
    }

    #[test]
    fn test_a_block_that_inserts_itself_stops() {
        let blocks: &[(&str, &[&str])] = &[
            ("a", &[SQUARE, "0 INSERT, 2 b", "0 INSERT, 2 A"]),
            ("b", &["0 INSERT, 2 a"]),
        ];
        let drawing = read(&with_blocks(blocks, &["0 INSERT, 2 a"])).expect("a drawing");
        assert_eq!(drawing.pieces.len(), 4);
        assert!(drawing.skipped.contains("block inside itself"));
    }

    #[test]
    fn test_too_many_copies_are_refused() {
        let rows = "0 INSERT, 2 a, 70 1000, 71 1000, 44 20, 45 20";
        for inside in [&[SQUARE][..], &[]] {
            let refused = read(&with_blocks(&[("a", inside)], &[rows]));
            assert!(refused.is_err_and(|e| e.contains("too many")));
        }
        // Each block has the next one twice: 2^40 in all, or as deep as 5000 blocks.
        for (count, inserts) in [(40, 2), (5000, 1)] {
            let names: Vec<String> = (0..=count).map(|i| format!("b{i}")).collect();
            let next: Vec<String> = names.iter().map(|n| format!("0 INSERT, 2 {n}")).collect();
            let inside: Vec<Vec<&str>> = (0..count).map(|i| vec![&*next[i + 1]; inserts]).collect();
            let blocks = names.iter().zip(&inside);
            let blocks: Vec<_> = blocks.map(|(n, i)| (n.as_str(), i.as_slice())).collect();
            let read = read(&with_blocks(&blocks, &["0 INSERT, 2 b0"]));
            assert!(read.is_err() || inserts == 1);
        }
    }

    #[test]
    fn test_many_splines_still_fit_in_a_sketch() {
        // As letters turned into curves have them: straight ones are one line each.
        let straight: Vec<String> = (0..1700)
            .map(|i| f64::from(i) * 0.9)
            .map(|x| bezier([0.0, 0.3, 0.6, 0.9].map(|by| (x + by, 0.0))))
            .collect();
        let all: Vec<&str> = straight.iter().map(String::as_str).collect();
        assert_eq!(read(&file(4, &all)).expect("read").pieces.len(), 1700);
        // 50 outlines of 40 mm with 16 corners that lie in and out.
        let knots: String = (0..23).map(|i| format!(", 40 {i}")).collect();
        let corners = (0..19).map(|i| {
            let out = if i % 2 == 0 { 20.0 } else { 15.0 };
            let p = Vec2::polar(out, f64::from(i % 16) * TAU / 16.0);
            format!(", 10 {}, 20 {}", p.x, p.y)
        });
        let one = format!(
            "0 SPLINE, 70 11, 71 3{knots}{}",
            corners.collect::<String>()
        );
        let drawing = read(&file(4, &vec![one.as_str(); 50])).expect("read");
        assert!(
            check_lines(drawing.pieces.len()).is_ok(),
            "{}",
            drawing.pieces.len()
        );
    }

    #[test]
    fn test_a_spline_too_large_to_draw_is_refused_early() {
        let spline = |degree: usize, far: &str| {
            let knots: String = (0..60 + degree + 1).map(|i| format!(", 40 {i}")).collect();
            // Each corner is far from the one before.
            let corners = (0..60).map(|i| format!(", 10 {i}000000, 20 {}", [far, "0"][i % 2]));
            let corners: String = corners.collect();
            file(
                4,
                &[&format!("0 SPLINE, 70 8, 71 {degree}{knots}{corners}")],
            )
        };
        assert!(read(&spline(3, "1e8")).is_err_and(|e| e.contains("too many")));
        assert!(read(&spline(25, "1e12")).is_err_and(|e| e.contains("too many")));
        for broken in ["nan", "inf"] {
            assert!(read(&spline(3, broken)).is_err_and(|e| e.contains("corrupt")));
        }
    }

    #[test]
    fn test_a_spline_that_bends_both_ways_stays_near() {
        let [a, b, c, d] = [(0.0, 0.0), (40.0, 175.0), (80.0, -175.0), (120.0, 0.0)];
        let drawing = read(&file(4, &[&bezier([a, b, c, d])])).expect("a drawing");
        let on_it: Vec<(f64, f64)> = (0..=400)
            .map(|i| f64::from(i) / 400.0)
            .map(|t| {
                let s = 1.0 - t;
                let mix =
                    |a: f64, b, c, d| a * s * s * s + 3.0 * s * t * (b * s + c * t) + d * t * t * t;
                (mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1))
            })
            .collect();
        assert_passes(&drawing, &on_it, 0.02);
    }

    #[test]
    fn test_a_spline_with_only_the_places_it_goes_through() {
        let through = |head: &str, places: &[(f64, f64)]| {
            let places = places.iter().map(|(x, y)| format!(", 11 {x}, 21 {y}"));
            let spline = format!("0 SPLINE, 71 3, {head}{}", places.collect::<String>());
            read(&file(4, &[&spline])).expect("a drawing")
        };
        // Not bent at its ends, as other programs have it: worked out by hand.
        let open = through("70 8", &[(0.0, 0.0), (10.0, 5.0), (20.0, 0.0)]);
        let on_it = [
            (0.0, 0.0),
            (5.0, 3.4375),
            (10.0, 5.0),
            (15.0, 3.4375),
            (20.0, 0.0),
        ];
        assert_passes(&open, &on_it, 0.02);
        let round = |count: u32, over: f64| {
            let at = move |i| Vec2::polar(50.0, over * f64::from(i) / f64::from(count));
            (0..=count).map(at).map(|p| (p.x, p.y)).collect::<Vec<_>>()
        };
        // With the way it leaves and arrives.
        let half = through("70 8, 12 0, 22 1, 13 0, 23 -1", &round(6, PI));
        assert_passes(&half, &round(100, PI), 0.03);
        // Closed, with the first place again at the end or not.
        let mut all = round(16, TAU);
        for _ in 0..2 {
            let closed = through("70 9", &all);
            assert_passes(&closed, &round(100, TAU), 0.03);
            let (area, _) = volume(&closed);
            assert!((area / (2500.0 * PI) - 1.0).abs() < 2e-3, "{area}");
            all.pop();
        }
    }

    #[test]
    fn test_curves_in_blocks_and_other_units() {
        let ellipse = "0 ELLIPSE, 10 1, 20 2, 11 2, 21 0, 40 0.5";
        let hill = bezier([(1.0, 2.0), (2.0, 6.0), (4.0, 6.0), (5.0, 2.0)]);
        let blocks: &[(&str, &[&str])] = &[("e", &[ellipse]), ("s", &[&hill])];
        let cm = |entity: &str| {
            let text = with_blocks(blocks, &[entity]);
            read(&text.replace("$INSUNITS\n70\n4", "$INSUNITS\n70\n5")).expect("a drawing")
        };
        let turned = cm("0 INSERT, 2 e, 10 5, 20 5, 41 2, 42 2, 50 90");
        assert_bounds(&turned, [30.0, 10.0, 70.0, 90.0]);
        // The top is at (2, 3) from the start. Turned over with the block.
        let over = cm("0 INSERT, 2 s, 10 5, 20 5, 41 -1");
        assert_passes(&over, &[(50.0, 50.0), (30.0, 80.0), (10.0, 50.0)], 0.02);
        // An evenly sized part of a circle keeps its side when it is turned over.
        let quarter = "0 ELLIPSE, 11 5, 21 0, 40 1, 41 0, 42 1.5707963267948966";
        let drawing = read(&with_blocks(
            &[("q", &[quarter])],
            &["0 INSERT, 2 q, 10 1, 20 2, 41 -1"],
        ));
        let drawing = drawing.expect("a drawing");
        assert!(matches!(drawing.pieces[..], [Piece::Arc { .. }]));
        // The base of a block is at (1, 2).
        let half = 12.5_f64.sqrt();
        assert_passes(&drawing, &[(2.0 - half, half)], 0.001);
        // The places of these are never turned with the sheet.
        for entity in [hill.as_str(), "0 LINE, 10 1, 20 2, 11 5, 21 2"] {
            let behind = read(&file(4, &[&format!("{entity}, 230 -1")])).expect("a drawing");
            assert_passes(&behind, &[(1.0, 2.0), (5.0, 2.0)], 0.001);
        }
    }

    #[test]
    fn test_what_does_not_belong_to_the_part_is_left_out() {
        let blocks: &[(&str, &[&str])] = &[("frame", &[SQUARE])];
        let frame = "0 INSERT, 67 1, 2 frame, 10 500, 20 0";
        let part = "0 CIRCLE, 10 0, 20 0, 40 5";
        let window = "0 VIEWPORT, 67 1";
        let read = |entities: &[&str]| read(&with_blocks(blocks, entities)).expect("a drawing");
        let drawing = read(&[frame, window, part]);
        assert_eq!(drawing.pieces.len(), 1);
        assert!(drawing.skipped.contains("paper space"));
        assert!(read(&[window, part]).skipped.is_empty());
        // A drawing that is all on the paper is used.
        assert_eq!(read(&[frame, window]).pieces.len(), 4);
        // A block that is in another file.
        let text = with_blocks(&[("far", &[])], &[part, "0 INSERT, 2 far"]);
        let text = text.replace("  70\r\n0\r\n", "  70\r\n4\r\n");
        assert!(super::read(&text).expect("read").skipped.contains("insert"));
        // Some programs write a whole ellipse with the same start and end.
        let same = "0 ELLIPSE, 11 20, 21 0, 40 0.5, 41 0, 42 0";
        assert_area(&file(4, &[same]), 200.0 * PI);
    }
}

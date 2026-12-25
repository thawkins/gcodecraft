//! Reads the lines, arcs, circles, ellipses, splines and polylines of a DXF drawing (the
//! text form), also those in the blocks it inserts. Writing and hatches are left out, and
//! said to be. Writes outlines in the form of release 12, which every program reads.

use super::flat::Outline;
use super::pieces::{as_arc, check_lines, sides, Copies, Drawing, Matrix, Piece};
use super::sketch::{smooth, Vec2};
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::fmt::Write;

/// How far a line may be from an ellipse or a spline, in mm: near enough for the area of
/// small shapes too.
const NEAR_MM: f64 = 0.005;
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
                block = Some((entity.name(), Block { base, inside }));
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
                "SPLINE" => match spline(entity, matrix) {
                    Some(pieces) => self.drawing.pieces.extend(pieces),
                    None => {
                        self.drawing.skipped.insert("spline".into());
                    }
                },
                "INSERT" => self.insert(entity, turned)?,
                "LWPOLYLINE" => self.put(polyline(&corners(entity), entity.is_closed()), turned),
                "POLYLINE" => open = Some((entity, Vec::new())),
                "VERTEX" => {
                    if let Some((_, corners)) = &mut open {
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
    // The end of a whole one is rounded in the file.
    let whole = (turn.abs() - TAU).abs() < 1e-6;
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
    let count = sides(largest, turn, NEAR_MM).ceil().clamp(4.0, 2000.0) as u32;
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

/// A smooth curve, by its corners with their weights and knots. When the file only has
/// places on it, one of our own goes through them. None when its numbers don't fit together.
fn spline(entity: &Entity, matrix: Matrix) -> Option<Vec<Piece>> {
    let corners = entity.places(10);
    if corners.is_empty() {
        let through: Vec<Vec2> = entity.places(11).iter().map(|p| matrix.place(*p)).collect();
        return (through.len() > 1).then(|| lines(smooth(&through)));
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
        return None;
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
    let mut pieces = Vec::new();
    for span in degree..corners.len() {
        let (from, to) = (knots[span], knots[span + 1]);
        if from == to {
            continue;
        }
        let at = |share: f64| {
            let near = &corners[span - degree..=span];
            on_spline(near, &knots[span - degree..], from + (to - from) * share)
        };
        let seen = [0.0, 0.25, 0.5, 0.75, 1.0].map(at);
        if let Some(arc) = as_arc(seen).filter(|_| degree < 4) {
            pieces.push(arc);
            continue;
        }
        let mut places = vec![seen[0]];
        // Cut up first, so that a part does not bend both ways.
        let parts = degree as u32 * 2;
        for i in 0..parts {
            let [from, to] = [i, i + 1].map(|i| f64::from(i) / f64::from(parts));
            bend(&at, (from, at(from)), (to, at(to)), 10, &mut places);
        }
        pieces.extend(lines(places));
    }
    Some(pieces)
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
    let half = (from.0 + to.0) * 0.5;
    let half = (half, curve(half));
    let along = to.1 - from.1;
    let share = (half.1 - from.1).dot(along) / along.dot(along).max(f64::MIN_POSITIVE);
    let off = half.1 - from.1 - along * share.clamp(0.0, 1.0);
    // The farthest place is not always the one in the middle.
    if deepest == 0 || off.length() <= NEAR_MM {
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

    #[test]
    fn test_a_dxf_spline() {
        // Two spans of degree 3 that meet at (15, 7.5).
        let spline = "0 SPLINE, 70 8, 71 3, 72 9, 73 5, 74 0, 40 0, 40 0, 40 0, 40 0, 40 1, 40 2, \
                      40 2, 40 2, 40 2, 10 0, 20 0, 10 5, 20 10, 10 15, 20 10, 10 25, 20 0, \
                      10 30, 20 0";
        let drawing = read(&file(4, &[spline])).expect("a drawing");
        assert!(drawing.skipped.is_empty());
        let mut sketch = super::super::Design::default().blank_sketch();
        sketch.add_in_place(&drawing.pieces);
        let line: Vec<Vec2> = (0..sketch.curves.len())
            .flat_map(|i| sketch.flattened(i, 0.001))
            .collect();
        // Worked out by hand, with de Boor's way, at 0, 1/2, 1, 3/2 and 2.
        for (x, y) in [
            (0.0, 0.0),
            (7.5, 8.4375),
            (15.0, 7.5),
            (22.5, 2.8125),
            (30.0, 0.0),
        ] {
            let at = Vec2::new(x, y);
            let far = line.windows(2).map(|ends| {
                let along = ends[1] - ends[0];
                let share = (at - ends[0]).dot(along) / along.dot(along).max(1e-12);
                (ends[0] + along * share.clamp(0.0, 1.0) - at).length()
            });
            let far = far.fold(f64::INFINITY, f64::min);
            assert!(far < 0.021, "{far} from {at:?}");
        }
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
        assert_area(&file(4, &[periodic]), 250.0 / 3.0);
        // Only the places it goes through are known.
        let through = "0 SPLINE, 70 8, 71 3, 74 3, 11 0, 21 0, 11 10, 21 5, 11 20, 21 0";
        let drawing = read(&file(4, &[through])).expect("a drawing");
        let [low_x, low_y, high_x, high_y] = bounds(&drawing);
        assert!((low_x, low_y, high_x) == (0.0, 0.0, 20.0) && high_y >= 5.0);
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
}

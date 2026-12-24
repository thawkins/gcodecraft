//! Reads the lines, arcs, circles and polylines of a DXF drawing (the text form). Blocks,
//! splines, ellipses and writing are left out, and said to be. Writes outlines in the
//! form of release 12, which every program reads.

use super::flat::Outline;
use super::pieces::{Drawing, Piece};
use super::sketch::Vec2;
use std::fmt::Write;

/// One entity: its group codes with their values.
struct Entity<'a> {
    kind: &'a str,
    values: Vec<(i32, &'a str)>,
}

impl Entity<'_> {
    fn number(&self, code: i32) -> f64 {
        let found = self.values.iter().find(|(c, _)| *c == code);
        found.and_then(|(_, v)| v.parse().ok()).unwrap_or(0.0)
    }

    fn place(&self, code: i32) -> Vec2 {
        Vec2::new(self.number(code), self.number(code + 10))
    }

    /// Whether it is drawn on the back of the sheet, where X goes to the left.
    fn is_behind(&self) -> bool {
        self.number(230) < 0.0
    }

    fn is_closed(&self) -> bool {
        self.number(70) as i64 & 1 == 1
    }
}

/// A corner of a polyline, and how much the line bulges on to the next one: the tangent of
/// a quarter of the angle it turns by, more than 0 when anticlockwise.
type Corner = (Vec2, f64);

pub fn read(text: &str) -> Result<Drawing, String> {
    let mut drawing = Drawing::default();
    let mut unit = 1.0;
    let mut section = "";
    // A polyline of the old kind, with its corners so far.
    let mut open: Option<(Entity, Vec<Corner>)> = None;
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
        if section != "ENTITIES" {
            continue;
        }
        let first = drawing.pieces.len();
        let mut behind = entity.is_behind();
        match entity.kind {
            // Its places are never turned with the sheet.
            "LINE" => {
                behind = false;
                drawing.pieces.push(Piece::Line {
                    from: entity.place(10),
                    to: entity.place(11),
                });
            }
            "CIRCLE" => drawing.pieces.push(Piece::Circle {
                middle: entity.place(10),
                radius: entity.number(40),
            }),
            "ARC" => {
                let middle = entity.place(10);
                let at =
                    |degrees: f64| middle + Vec2::polar(entity.number(40), degrees.to_radians());
                drawing.pieces.push(Piece::Arc {
                    middle,
                    from: at(entity.number(50)),
                    to: at(entity.number(51)),
                });
            }
            "LWPOLYLINE" => {
                let pieces = polyline(&corners(&entity), entity.is_closed());
                drawing.pieces.extend(pieces);
            }
            "POLYLINE" => open = Some((entity, Vec::new())),
            "VERTEX" => {
                if let Some((_, corners)) = &mut open {
                    corners.push((entity.place(10), entity.number(42)));
                }
            }
            "SEQEND" => {
                if let Some((line, corners)) = open.take() {
                    behind = line.is_behind();
                    let pieces = polyline(&corners, line.is_closed());
                    drawing.pieces.extend(pieces);
                }
            }
            // A place on its own, and a window on the drawing, say nothing about its shape.
            "POINT" | "VIEWPORT" => {}
            other => {
                drawing.skipped.insert(other.to_lowercase());
            }
        }
        for piece in &mut drawing.pieces[first..] {
            *piece = scaled(*piece, unit, behind);
        }
    }
    Ok(drawing)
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

/// The piece in mm, seen from the front.
fn scaled(piece: Piece, unit: f64, behind: bool) -> Piece {
    let across = if behind { -unit } else { unit };
    let place = |p: Vec2| Vec2::new(p.x * across, p.y * unit);
    match piece {
        Piece::Line { from, to } => Piece::Line {
            from: place(from),
            to: place(to),
        },
        Piece::Arc { middle, from, to } => {
            Piece::arc(place(middle), place(from), place(to), !behind)
        }
        Piece::Circle { middle, radius } => Piece::Circle {
            middle: place(middle),
            radius: radius * unit,
        },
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
        let drawing = read(&file(0, &["0 SPLINE, 70 8", "0 POINT, 10 1"])).expect("read");
        assert!(drawing.pieces.is_empty());
        assert_eq!(drawing.skipped.into_iter().collect::<Vec<_>>(), ["spline"]);
    }
}

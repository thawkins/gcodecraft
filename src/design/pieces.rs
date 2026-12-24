//! Lines, arcs and circles read from a drawing file, on their way into a sketch.

use super::sketch::{Form, Sketch, Vec2, MAX_PARTS, SAME_MM};
use super::{dxf, svg};
use std::collections::BTreeSet;
use std::path::Path;

/// How far a line may be from a curve that is no arc, in mm.
pub(super) const WITHIN_MM: f64 = 0.02;
/// The endings of drawing files.
pub const DRAWINGS: [&str; 2] = ["svg", "dxf"];

/// One line of a drawing, in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Line {
        from: Vec2,
        to: Vec2,
    },
    /// Anticlockwise.
    Arc {
        middle: Vec2,
        from: Vec2,
        to: Vec2,
    },
    Circle {
        middle: Vec2,
        radius: f64,
    },
}

impl Piece {
    /// The arc from one place to another, whichever way it goes round.
    pub(super) fn arc(middle: Vec2, from: Vec2, to: Vec2, anticlockwise: bool) -> Self {
        match anticlockwise {
            true => Self::Arc { middle, from, to },
            false => Self::Arc {
                middle,
                from: to,
                to: from,
            },
        }
    }

    fn places(&self) -> Vec<Vec2> {
        match *self {
            Self::Line { from, to } => vec![from, to],
            Self::Arc { middle, from, to } => vec![middle, from, to],
            Self::Circle { middle, radius } => vec![middle, Vec2::new(radius, radius)],
        }
    }

    fn is_nothing(&self) -> bool {
        match *self {
            Self::Line { from, to } => (from - to).length() < SAME_MM,
            Self::Arc { middle, from, .. } => (from - middle).length() < SAME_MM,
            Self::Circle { radius, .. } => radius < SAME_MM,
        }
    }
}

/// What a drawing file holds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Drawing {
    pub pieces: Vec<Piece>,
    /// The kinds of things in it that can't be used.
    pub skipped: BTreeSet<String>,
}

/// Reads an SVG or DXF file.
pub fn read(path: &Path) -> Result<Drawing, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("It can't be read: {e}"))?;
    // Old DXF files write names in the letters of their country, which are not needed.
    let text = String::from_utf8_lossy(&bytes);
    let is_svg = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("svg"));
    let drawing = if is_svg {
        svg::read(&text)?
    } else {
        dxf::read(&text)?
    };

    let numbers = drawing.pieces.iter().flat_map(Piece::places);
    if !numbers
        .into_iter()
        .all(|p| p.x.is_finite() && p.y.is_finite())
    {
        return Err("It has corrupt coordinates.".into());
    }
    match drawing.pieces.iter().filter(|p| !p.is_nothing()).count() {
        0 => Err("There are no lines or curves in it.".into()),
        n => check_lines(n).map(|()| drawing),
    }
}

/// Refuses more lines than a sketch can take.
pub(super) fn check_lines(count: usize) -> Result<(), String> {
    match count > MAX_PARTS / 2 {
        true => Err(format!("Its {count} lines are too many for a sketch.")),
        false => Ok(()),
    }
}

impl Sketch {
    /// Adds a drawing where its places are on the sheet.
    pub(super) fn add_in_place(&mut self, pieces: &[Piece]) {
        for piece in pieces.iter().filter(|p| !p.is_nothing()) {
            let form = match *piece {
                Piece::Line { from, to } => Form::Line {
                    from: self.point(from),
                    to: self.point(to),
                },
                Piece::Arc { middle, from, to } => Form::Arc {
                    middle: self.point(middle),
                    from: self.point(from),
                    to: self.point(to),
                },
                Piece::Circle { middle, radius } => Form::Circle {
                    middle: self.point(middle),
                    radius,
                },
            };
            self.add(form);
        }
    }

    /// Adds a drawing with its middle at the middle of the sheet.
    pub fn add_pieces(&mut self, pieces: &[Piece]) {
        let mut own = Self::new(self.id, self.plate, self.plane);
        own.add_in_place(pieces);
        let outlines = (0..own.curves.len()).flat_map(|i| own.flattened(i, WITHIN_MM));
        let far = f64::INFINITY;
        let (low, high) = outlines.fold(
            (Vec2::new(far, far), Vec2::new(-far, -far)),
            |(low, high), p| {
                (
                    Vec2::new(low.x.min(p.x), low.y.min(p.y)),
                    Vec2::new(high.x.max(p.x), high.y.max(p.y)),
                )
            },
        );
        let middle = (low + high) * 0.5;
        let first = self.points.len();
        self.points.extend(own.points.iter().map(|p| *p - middle));
        for mut curve in own.curves {
            let points = curve.form.points_mut();
            points.into_iter().for_each(|p| *p += first);
            self.curves.push(curve);
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::kernel::Kernel;
    use super::super::Design;
    use super::*;
    use std::f64::consts::PI;

    /// The areas of a drawing pulled up by 1 mm, and the sketch.
    pub fn volume(drawing: &Drawing) -> (f64, Sketch) {
        let mut design = Design::default();
        let mut sketch = design.blank_sketch();
        sketch.add_pieces(&drawing.pieces);
        let id = sketch.id;
        design.put_sketch(sketch.clone());
        let body = design.extrude(id, 1.0, false);
        let body = body.expect("closed outlines");
        let body = design.body(body).expect("a body");
        (body.solid().expect("a solid").volume(), sketch)
    }

    /// A 40 by 40 mm square with a round hole of radius 10, as every format should give it.
    pub fn assert_square_with_hole(drawing: &Drawing) {
        assert!(drawing.skipped.is_empty(), "{:?}", drawing.skipped);
        let (volume, sketch) = volume(drawing);
        let expected = 1600.0 - PI * 100.0;
        assert!((volume / expected - 1.0).abs() < 2e-3, "{volume}");
        let circles = sketch.curves.iter().filter_map(|c| match c.form {
            Form::Circle { middle, radius } => Some((sketch.points[middle], radius)),
            _ => None,
        });
        let circles: Vec<_> = circles.collect();
        assert_eq!(circles.len(), 1, "the circle stays one");
        assert!(circles[0].0.length() < 1e-6, "in the middle of the sheet");
        assert!((circles[0].1 - 10.0).abs() < 1e-6);
    }

    #[test]
    fn test_drawings_are_read_from_files_and_bad_ones_refused() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/temp/pieces");
        std::fs::create_dir_all(&dir).expect("a folder");
        let of = |name: &str, text: &str| {
            let path = dir.join(name);
            std::fs::write(&path, text).expect("written");
            read(&path)
        };
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg"><circle r="5"/><text>A</text></svg>"#;
        let drawing = of("a.SVG", svg).expect("a circle");
        assert_eq!(drawing.pieces.len(), 1);
        assert!(drawing.skipped.contains("text"));
        assert!(of("b.svg", "<svg").is_err());
        assert!(of("c.svg", "<svg/>").is_err_and(|e| e.contains("no lines")));
        assert!(of("d.dxf", "no drawing").is_err());
        let nan = "0\nSECTION\n2\nENTITIES\n0\nCIRCLE\n10\nnan\n20\n0\n40\n5\n0\nENDSEC\n0\nEOF\n";
        assert!(of("e.dxf", nan).is_err_and(|e| e.contains("corrupt")));
        // INTENTIONAL: leftovers in target/temp do no harm.
        let _ = std::fs::remove_dir_all(&dir);
    }
}

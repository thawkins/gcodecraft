//! Reads the shapes and paths of an SVG drawing. Curves become arcs where they are round,
//! and otherwise short lines. Writing, pictures and copies (`use`) are left out, and said
//! to be. Writes outlines with true arcs and circles, and line drawings.

use super::flat::Outline;
use super::lineart::Line;
use super::pieces::{Drawing, Piece, WITHIN_MM};
use super::sketch::Vec2;
use roxmltree::{Document, Node, ParsingOptions};
use std::f64::consts::{PI, TAU};
use std::fmt::Write;

/// mm in one CSS pixel, the unit of a file that names none.
const PIXEL_MM: f64 = 25.4 / 96.0;

pub fn read(text: &str) -> Result<Drawing, String> {
    let options = ParsingOptions {
        // Some programs name their own document type.
        allow_dtd: true,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(text, options)
        .map_err(|e| format!("It is not a proper SVG file: {e}"))?;
    let root = document.root_element();
    if root.tag_name().name() != "svg" {
        return Err("It is not an SVG file.".into());
    }
    let mut drawing = Drawing::default();
    for child in root.children() {
        add(child, on_sheet(root), &mut drawing);
    }
    Ok(drawing)
}

/// The outlines as a drawing of this size in mm, at its true size.
pub fn write(outlines: &[Outline], size: Vec2) -> String {
    let mut shapes = String::new();
    // The sheet's Y goes down.
    let at = |p: Vec2| format!("{:.6} {:.6}", p.x, size.y - p.y);
    for outline in outlines {
        // INTENTIONAL: writing to a string can't fail.
        let _ = match outline {
            Outline::Circle { middle, radius } => {
                let (x, y) = (middle.x, size.y - middle.y);
                writeln!(
                    shapes,
                    r#"<circle cx="{x:.6}" cy="{y:.6}" r="{radius:.6}"/>"#
                )
            }
            Outline::Corners(corners) => {
                let mut path = String::new();
                for (i, (from, bulge)) in corners.iter().enumerate() {
                    let to = corners[(i + 1) % corners.len()].0;
                    if i == 0 {
                        path += &format!("M{}", at(*from));
                    }
                    if *bulge == 0.0 {
                        // Closing the path draws the last side.
                        if i + 1 < corners.len() {
                            path += &format!("L{}", at(to));
                        }
                        continue;
                    }
                    let radius = (to - *from).length() * (1.0 + bulge * bulge) / 4.0 / bulge.abs();
                    let large = u8::from(bulge.abs() > 1.0);
                    let sweep = u8::from(*bulge < 0.0);
                    path += &format!("A{radius:.6} {radius:.6} 0 {large} {sweep} {}", at(to));
                }
                writeln!(shapes, r#"<path d="{path}Z"/>"#)
            }
        };
    }
    let Vec2 { x, y } = size;
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{x:.6}mm" height="{y:.6}mm" viewBox="0 0 {x:.6} {y:.6}">
<g fill="none" stroke="black" stroke-width="0.1">
{shapes}</g>
</svg>
"#
    )
}

/// Lines drawn on a sheet of this many pixels.
pub fn write_lines(lines: &[Line], size: [f32; 2]) -> String {
    let mut path = String::new();
    let mut last = String::new();
    for [from, to] in lines {
        let [from, to] = [from, to].map(|p| format!("{:.2} {:.2}", p[0], p[1]));
        if from != last {
            path += &format!("M{from}");
        }
        path += &format!("L{to}");
        last = to;
    }
    let [x, y] = size;
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{x}" height="{y}" viewBox="0 0 {x} {y}">
<path fill="none" stroke="black" stroke-linecap="round" d="{path}"/>
</svg>
"#
    )
}

/// A length with its unit, in mm.
fn length(text: &str) -> Option<f64> {
    let text = text.trim();
    let end = text.find(|c: char| c.is_ascii_alphabetic() && c != 'e' && c != 'E');
    let (number, unit) = text.split_at(end.unwrap_or(text.len()));
    let mm = match unit {
        "mm" => 1.0,
        "cm" => 10.0,
        "in" => 25.4,
        "pt" => 25.4 / 72.0,
        "pc" => 25.4 / 6.0,
        "" | "px" => PIXEL_MM,
        _ => return None,
    };
    Some(number.trim().parse::<f64>().ok()? * mm)
}

/// From the drawing's own units to mm, with Y going up.
fn on_sheet(root: Node) -> Matrix {
    let size = |key: &str| root.attribute(key).and_then(length);
    let view = root.attribute("viewBox").map(numbers).unwrap_or_default();
    let scale = match (view.as_slice(), size("width"), size("height")) {
        (&[_, _, wide, high], Some(w), Some(h)) if wide > 0.0 && high > 0.0 => {
            (w / wide).min(h / high)
        }
        (&[_, _, wide, _], Some(w), None) if wide > 0.0 => w / wide,
        (&[_, _, _, high], None, Some(h)) if high > 0.0 => h / high,
        _ => PIXEL_MM,
    };
    Matrix([scale, 0.0, 0.0, -scale, 0.0, 0.0])
}

/// The numbers in a list with commas, spaces or neither between them.
fn numbers(text: &str) -> Vec<f64> {
    let mut path = PathText(text);
    std::iter::from_fn(|| path.number()).collect()
}

/// `x' = a x + c y + e`, `y' = b x + d y + f`.
#[derive(Clone, Copy, Debug)]
struct Matrix([f64; 6]);

impl Matrix {
    fn place(&self, p: Vec2) -> Vec2 {
        let [a, b, c, d, e, f] = self.0;
        Vec2::new(a * p.x + c * p.y + e, b * p.x + d * p.y + f)
    }

    /// Does `inner` first, then this one.
    fn after(&self, inner: Self) -> Self {
        let at = |x, y| self.place(inner.place(Vec2::new(x, y)));
        let from = at(0.0, 0.0);
        let (x, y) = (at(1.0, 0.0) - from, at(0.0, 1.0) - from);
        Self([x.x, x.y, y.x, y.y, from.x, from.y])
    }

    /// How much larger it makes things, when that is the same every way.
    fn even_scale(&self) -> Option<f64> {
        let [a, b, c, d, ..] = self.0;
        let (x, y) = (Vec2::new(a, b), Vec2::new(c, d));
        let size = x.length();
        let even = (y.length() - size).abs() < 1e-6 * size && x.dot(y).abs() < 1e-6 * size * size;
        even.then_some(size)
    }

    fn turns_over(&self) -> bool {
        let [a, b, c, d, ..] = self.0;
        a * d - b * c < 0.0
    }

    /// The value of a `transform`.
    fn read(text: &str) -> Self {
        let mut all = Self([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        for one in text.split(')') {
            let Some((name, values)) = one.split_once('(') else {
                continue;
            };
            let v = numbers(values);
            let turned = |degrees: f64| {
                let (sin, cos) = degrees.to_radians().sin_cos();
                Self([cos, sin, -sin, cos, 0.0, 0.0])
            };
            let moved = |x, y| Self([1.0, 0.0, 0.0, 1.0, x, y]);
            let slanted = |degrees: f64| degrees.to_radians().tan();
            let next = match (name.trim_matches([' ', ',', '\n', '\t', '\r']), &v[..]) {
                ("matrix", &[a, b, c, d, e, f]) => Self([a, b, c, d, e, f]),
                ("translate", &[x]) => moved(x, 0.0),
                ("translate", &[x, y]) => moved(x, y),
                ("scale", &[s]) => Self([s, 0.0, 0.0, s, 0.0, 0.0]),
                ("scale", &[x, y]) => Self([x, 0.0, 0.0, y, 0.0, 0.0]),
                ("rotate", &[angle]) => turned(angle),
                ("rotate", &[angle, x, y]) => moved(x, y).after(turned(angle)).after(moved(-x, -y)),
                ("skewX", &[angle]) => Self([1.0, 0.0, slanted(angle), 1.0, 0.0, 0.0]),
                ("skewY", &[angle]) => Self([1.0, slanted(angle), 0.0, 1.0, 0.0, 0.0]),
                _ => continue,
            };
            all = all.after(next);
        }
        all
    }
}

/// Adds what an element draws, with all that is in it.
fn add(node: Node, around: Matrix, drawing: &mut Drawing) {
    if !node.is_element() {
        return;
    }
    let style = node.attribute("style").unwrap_or_default();
    let style: String = style.chars().filter(|c| !c.is_whitespace()).collect();
    if node.attribute("display") == Some("none") || style.contains("display:none") {
        return;
    }
    let own = node.attribute("transform").map(Matrix::read);
    let matrix = own.map_or(around, |own| around.after(own));
    // Lengths on the shapes are in the drawing's units, also when a pixel is named.
    let value = |key: &str| {
        let numbers = node.attribute(key).map(numbers);
        numbers.and_then(|n| n.first().copied())
    };
    let get = |key: &str| value(key).unwrap_or(0.0);
    let mut pen = Pen::new(matrix, &mut drawing.pieces);
    match node.tag_name().name() {
        "g" | "a" | "svg" | "switch" => {
            for child in node.children() {
                add(child, matrix, drawing);
            }
        }
        "path" => pen.path(node.attribute("d").unwrap_or_default()),
        "line" => {
            pen.start(Vec2::new(get("x1"), get("y1")));
            pen.line(Vec2::new(get("x2"), get("y2")));
        }
        name @ ("polyline" | "polygon") => {
            let places = numbers(node.attribute("points").unwrap_or_default());
            let mut places = places.as_chunks::<2>().0.iter();
            if let Some([x, y]) = places.next() {
                pen.start(Vec2::new(*x, *y));
                places.for_each(|[x, y]| pen.line(Vec2::new(*x, *y)));
                if name == "polygon" {
                    pen.close();
                }
            }
        }
        "rect" => {
            let (x, y, wide, high) = (get("x"), get("y"), get("width"), get("height"));
            let (rx, ry) = (value("rx"), value("ry"));
            let rx = rx.or(ry).unwrap_or(0.0).clamp(0.0, wide.max(0.0) / 2.0);
            let ry = ry
                .or(value("rx"))
                .unwrap_or(0.0)
                .clamp(0.0, high.max(0.0) / 2.0);
            let (right, low) = (x + wide, y + high);
            let radii = Vec2::new(rx, ry);
            pen.start(Vec2::new(x + rx, y));
            let mut corner = |line: (f64, f64), round: (f64, f64)| {
                pen.line(Vec2::new(line.0, line.1));
                pen.arc(radii, 0.0, false, true, Vec2::new(round.0, round.1));
            };
            corner((right - rx, y), (right, y + ry));
            corner((right, low - ry), (right - rx, low));
            corner((x + rx, low), (x, low - ry));
            corner((x, y + ry), (x + rx, y));
        }
        name @ ("circle" | "ellipse") => {
            let radii = match name {
                "circle" => Vec2::new(get("r"), get("r")),
                _ => Vec2::new(get("rx"), get("ry")),
            };
            pen.ellipse(Vec2::new(get("cx"), get("cy")), radii);
        }
        // Things that draw nothing by themselves.
        "defs" | "clipPath" | "mask" | "symbol" | "pattern" | "marker" | "linearGradient"
        | "radialGradient" | "filter" | "style" | "script" | "title" | "desc" | "metadata"
        | "namedview" => {}
        other => {
            drawing.skipped.insert(other.into());
        }
    }
}

/// Draws in the units of an element and leaves pieces in mm.
struct Pen<'a> {
    matrix: Matrix,
    pieces: &'a mut Vec<Piece>,
    /// Where the outline began, and where the pen is.
    began: Vec2,
    at: Vec2,
}

impl<'a> Pen<'a> {
    fn new(matrix: Matrix, pieces: &'a mut Vec<Piece>) -> Self {
        Self {
            matrix,
            pieces,
            began: Vec2::default(),
            at: Vec2::default(),
        }
    }

    fn start(&mut self, at: Vec2) {
        (self.began, self.at) = (at, at);
    }

    fn line(&mut self, to: Vec2) {
        let [from, end] = [self.at, to].map(|p| self.matrix.place(p));
        self.pieces.push(Piece::Line { from, to: end });
        self.at = to;
    }

    fn close(&mut self) {
        self.line(self.began);
    }

    /// Short lines along a curve, given by its place at each share of the way.
    fn along(&mut self, count: f64, to: Vec2, curve: impl Fn(f64) -> Vec2) {
        let count = count.ceil().clamp(1.0, 500.0) as u32;
        for i in 1..count {
            self.line(curve(f64::from(i) / f64::from(count)));
        }
        self.line(to);
    }

    fn cubic(&mut self, b: Vec2, c: Vec2, to: Vec2) {
        let a = self.at;
        let curve = move |t: f64| {
            let s = 1.0 - t;
            a * (s * s * s) + b * (3.0 * s * s * t) + c * (3.0 * s * t * t) + to * (t * t * t)
        };
        let seen = [0.0, 0.25, 0.5, 0.75, 1.0].map(|t| self.matrix.place(curve(t)));
        if let Some(arc) = as_arc(seen) {
            self.pieces.push(arc);
            self.at = to;
            return;
        }
        let [a, b, c, d] = [a, b, c, to].map(|p| self.matrix.place(p));
        let bend = (a - b * 2.0 + c).length().max((b - c * 2.0 + d).length());
        self.along((0.75 * bend / WITHIN_MM).sqrt(), to, curve);
    }

    fn quadratic(&mut self, b: Vec2, to: Vec2) {
        let third = |end: Vec2| end + (b - end) * (2.0 / 3.0);
        self.cubic(third(self.at), third(to), to);
    }

    fn ellipse(&mut self, middle: Vec2, radii: Vec2) {
        if radii.x <= 0.0 || radii.y <= 0.0 {
            return;
        }
        if let Some(scale) = self.matrix.even_scale().filter(|_| radii.x == radii.y) {
            self.pieces.push(Piece::Circle {
                middle: self.matrix.place(middle),
                radius: radii.x * scale,
            });
            return;
        }
        let right = middle + Vec2::new(radii.x, 0.0);
        let left = middle - Vec2::new(radii.x, 0.0);
        self.start(right);
        self.arc(radii, 0.0, false, true, left);
        self.arc(radii, 0.0, false, true, right);
    }

    /// An arc as a path has it: of an ellipse turned by `tilt` degrees, the long or the
    /// short way round, with the angle growing (`onward`) or not. After the notes on
    /// implementing it in the SVG standard.
    fn arc(&mut self, radii: Vec2, tilt: f64, long: bool, onward: bool, to: Vec2) {
        let (from, radii) = (self.at, Vec2::new(radii.x.abs(), radii.y.abs()));
        if from == to {
            return;
        }
        if radii.x == 0.0 || radii.y == 0.0 {
            return self.line(to);
        }
        let (across, up) = (
            Vec2::polar(1.0, tilt.to_radians()),
            Vec2::polar(1.0, tilt.to_radians() + PI / 2.0),
        );
        // As if the ellipse were a circle of radius 1 that is not turned.
        let round = |p: Vec2| Vec2::new(p.dot(across) / radii.x, p.dot(up) / radii.y);
        let half = round(from - to) * 0.5;
        // Radii that are too small to reach are made large enough.
        let grown = half.length().max(1.0);
        let radii = radii * grown;
        let half = half * (1.0 / grown);
        let off = (1.0 / half.dot(half).max(1e-300) - 1.0).max(0.0).sqrt();
        let side = if long == onward { -1.0 } else { 1.0 };
        let middle = Vec2::new(half.y, -half.x) * (off * side);
        let start = (half - middle).angle();
        let turn = (Vec2::new(-half.x, -half.y) - middle).angle() - start;
        let turn = match onward {
            true => turn.rem_euclid(TAU),
            false => turn.rem_euclid(TAU) - TAU,
        };
        let flat = |p: Vec2| across * (p.x * radii.x) + up * (p.y * radii.y);
        let middle = (from + to) * 0.5 + flat(middle);
        let even = self.matrix.even_scale().is_some();
        if even && (radii.x - radii.y).abs() < 1e-9 * radii.x {
            let [middle, start, end] = [middle, from, to].map(|p| self.matrix.place(p));
            let anticlockwise = onward != self.matrix.turns_over();
            self.pieces
                .push(Piece::arc(middle, start, end, anticlockwise));
            self.at = to;
            return;
        }
        let curve = |t: f64| middle + flat(Vec2::polar(1.0, start + turn * t));
        let [a, b, c, d, ..] = self.matrix.0;
        let radius = radii.x.max(radii.y) * a.hypot(b).max(c.hypot(d));
        let step = 2.0 * (1.0 - (WITHIN_MM / radius).min(1.0)).acos();
        self.along(turn.abs() / step, to, curve);
    }

    /// Follows the `d` of a path. As the standard asks, a mistake in it ends it there.
    fn path(&mut self, d: &str) {
        let mut text = PathText(d);
        let mut command = None;
        // What S and T go on from: the last handle of the curve before.
        let mut handle = None;
        loop {
            if let Some(next) = text.command() {
                command = Some(next);
            }
            let Some(now) = command else { return };
            let from = match now.is_ascii_lowercase() {
                true => self.at,
                false => Vec2::default(),
            };
            let place =
                |text: &mut PathText| Some(from + Vec2::new(text.number()?, text.number()?));
            let onward = handle.take().map_or(self.at, |h| self.at * 2.0 - h);
            let kind = now.to_ascii_uppercase();
            let done = match kind {
                'Z' => {
                    self.close();
                    // Another command has to follow.
                    command = None;
                    Some(())
                }
                'M' => place(&mut text).map(|to| {
                    self.start(to);
                    // More places are lines.
                    command = Some(if now == 'm' { 'l' } else { 'L' });
                }),
                'L' => place(&mut text).map(|to| self.line(to)),
                'H' => text
                    .number()
                    .map(|x| self.line(Vec2::new(from.x + x, self.at.y))),
                'V' => text
                    .number()
                    .map(|y| self.line(Vec2::new(self.at.x, from.y + y))),
                'C' | 'S' => (|| {
                    let b = if kind == 'C' {
                        place(&mut text)?
                    } else {
                        onward
                    };
                    let (c, to) = (place(&mut text)?, place(&mut text)?);
                    handle = Some(c);
                    self.cubic(b, c, to);
                    Some(())
                })(),
                'Q' | 'T' => (|| {
                    let b = if kind == 'Q' {
                        place(&mut text)?
                    } else {
                        onward
                    };
                    let to = place(&mut text)?;
                    handle = Some(b);
                    self.quadratic(b, to);
                    Some(())
                })(),
                'A' => (|| {
                    let radii = Vec2::new(text.number()?, text.number()?);
                    let (tilt, long, sweep) = (text.number()?, text.flag()?, text.flag()?);
                    let to = place(&mut text)?;
                    self.arc(radii, tilt, long, sweep, to);
                    Some(())
                })(),
                _ => None,
            };
            if done.is_none() {
                return;
            }
        }
    }
}

/// The arc through places at even shares of a curve, when it is as good as one.
fn as_arc(seen: [Vec2; 5]) -> Option<Piece> {
    let [from, first, half, second, to] = seen;
    let (a, b) = (half - from, to - from);
    let twice = 2.0 * a.cross(b);
    // Hardly bent: a line does.
    if twice.abs() < 1e-3 * b.dot(b).max(a.dot(a)) {
        return None;
    }
    let (aa, bb) = (a.dot(a), b.dot(b));
    let middle = from + Vec2::new(b.y * aa - a.y * bb, a.x * bb - b.x * aa) * (1.0 / twice);
    let radius = (from - middle).length();
    let near = |p: Vec2| ((p - middle).length() - radius).abs() < WITHIN_MM;
    let on_it = near(first) && near(second);
    // On the same circle, but in turn, not back and forth.
    let in_turn = [(from, first), (first, half), (half, second), (second, to)]
        .iter()
        .all(|(p, q)| (*p - middle).cross(*q - middle) * twice > 0.0);
    (on_it && in_turn).then(|| Piece::arc(middle, from, to, twice > 0.0))
}

/// What is left to read of a path or a list of numbers.
struct PathText<'a>(&'a str);

impl PathText<'_> {
    fn skip_gaps(&mut self) {
        let is_gap = |c: char| c.is_ascii_whitespace() || c == ',';
        self.0 = self.0.trim_start_matches(is_gap);
    }

    fn command(&mut self) -> Option<char> {
        self.skip_gaps();
        let next = self.0.chars().next().filter(char::is_ascii_alphabetic)?;
        self.0 = &self.0[1..];
        Some(next)
    }

    /// The next number. It ends where another can start, as in "1.5.5-3".
    fn number(&mut self) -> Option<f64> {
        self.skip_gaps();
        let (mut dot, mut power, mut last) = (false, false, ' ');
        let ends = |c: char| {
            let fits = match c {
                '0'..='9' => true,
                '+' | '-' => matches!(last, ' ' | 'e' | 'E'),
                '.' => !std::mem::replace(&mut dot, true) && !power,
                'e' | 'E' => last.is_ascii_digit() && !std::mem::replace(&mut power, true),
                _ => false,
            };
            last = c;
            !fits
        };
        let end = self.0.find(ends);
        let (number, rest) = self.0.split_at(end.unwrap_or(self.0.len()));
        let number = number.parse().ok()?;
        self.0 = rest;
        Some(number)
    }

    /// A 0 or 1, which may be right before the next number.
    fn flag(&mut self) -> Option<bool> {
        self.skip_gaps();
        let flag = match self.0.as_bytes().first()? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.0 = &self.0[1..];
        Some(flag)
    }
}

#[cfg(test)]
mod tests {
    use super::super::pieces::tests::{assert_square_with_hole, volume};
    use super::*;

    fn drawing(head: &str, inside: &str) -> Drawing {
        let text = format!(
            r#"<?xml version="1.0"?><!-- <rect/> --><svg {head}
            xmlns="http://www.w3.org/2000/svg">{inside}</svg>"#
        );
        read(&text).expect("a drawing")
    }

    /// A drawing in mm.
    fn mm(inside: &str) -> Drawing {
        drawing(
            r#"width="100mm" height="100mm" viewBox="0 0 100 100""#,
            inside,
        )
    }

    fn is_near(drawing: &Drawing, expected: f64) {
        let (volume, _) = volume(drawing);
        assert!(
            (volume / expected - 1.0).abs() < 2e-3,
            "{volume} {expected}"
        );
    }

    fn arcs(drawing: &Drawing) -> usize {
        let is_arc = |p: &&Piece| matches!(p, Piece::Arc { .. });
        drawing.pieces.iter().filter(is_arc).count()
    }

    #[test]
    fn test_a_square_with_a_hole_in_every_way_to_write_it() {
        let circle = r#"<circle cx="20" cy="20" r="10"/>"#;
        for square in [
            r#"<rect width="40" height="40"/>"#,
            r#"<polygon points="0,0 40,0 40,40 0,40"/>"#,
            r#"<path d="M0 0h40v40H0z"/>"#,
            r#"<path d="m0,0 40,0 0,40-40 0Z"/>"#,
            r#"<g transform="translate(20 20) rotate(90)"><path d="M-20-20L20-20 20 20-20 20z"/></g>"#,
        ] {
            assert_square_with_hole(&mm(&format!("{square}{circle}")));
        }
        // 96 pixels are an inch.
        let inside = r#"<g transform="scale(3.7795275590551)"><rect width="40" height="40"/>
            <circle cx="20" cy="20" r="10"/></g><g style="display: none"><rect width="9" height="9"/></g>
            <defs><circle r="3"/></defs>"#;
        assert_square_with_hole(&drawing("", inside));
    }

    #[test]
    fn test_round_things_stay_arcs() {
        let slot = 200.0 + PI * 25.0;
        for path in [
            "M0 0H20A5 5 0 0 1 20 10H0A5 5 0 0 1 0 0z",
            "M0 10A5 5 0 1 1 0 0H20A5 5 0 1 1 20 10z",
            // Handles as other programs write quarter circles.
            "M0 0H20C22.7614 0 25 2.2386 25 5S22.7614 10 20 10H0C-2.7614 10-5 7.7614-5 5S-2.7614 0 0 0",
        ] {
            let drawing = mm(&format!(r#"<path d="{path}"/>"#));
            assert!(arcs(&drawing) >= 2, "{path}");
            is_near(&drawing, slot);
        }
        let rounded = mm(r#"<rect x="3" y="4" width="30" height="20" rx="5"/>"#);
        assert_eq!((arcs(&rounded), rounded.pieces.len()), (4, 8));
        is_near(&rounded, 600.0 - 100.0 + PI * 25.0);
    }

    #[test]
    fn test_other_curves_become_lines_that_stay_near() {
        let ellipse = mm(r#"<ellipse cx="9" rx="20" ry="8"/>"#);
        assert_eq!(arcs(&ellipse), 0);
        is_near(&ellipse, PI * 160.0);
        let turned = mm(r#"<path d="M-10 0A20 10 30 0 0 10 0A20 10 30 0 0-10 0"/>"#);
        assert!(turned.pieces.len() > 10);
        // A parabola over 30 mm that is 10 mm high, and the same twice with T.
        is_near(&mm(r#"<path d="M0 0Q15 20 30 0z"/>"#), 200.0);
        let wave = mm(r#"<path d="M0 0Q15 20 30 0T60 0V-30H0z"/>"#);
        is_near(&wave, 1800.0);
    }

    #[test]
    fn test_numbers_may_stand_close_together() {
        assert_eq!(numbers("1.5.5-3e1,+2 4"), [1.5, 0.5, -30.0, 2.0, 4.0]);
        assert_eq!(length("2.5cm"), Some(25.0));
        assert_eq!(length("50%"), None);
        let compact = mm(r#"<path d="M0 0a5 5 0 0110 0 5 5 0 01-10 0"/>"#);
        assert_eq!(arcs(&compact), 2);
        is_near(&compact, PI * 25.0);
    }
}

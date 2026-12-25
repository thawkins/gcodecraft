//! Reads the shapes and paths of an SVG drawing. Curves become arcs where they are round,
//! and otherwise short lines. What `use` names is drawn again. Writing and pictures are left
//! out, and said to be. Writes outlines with true arcs and circles, and line drawings.

use super::flat::Outline;
use super::lineart::Line;
use super::pieces::{as_arc, sides, Copies, Drawing, Matrix, Piece, WITHIN_MM};
use super::sketch::Vec2;
use roxmltree::{Document, Node, NodeId, ParsingOptions};
use std::collections::HashMap;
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
    let mut named = HashMap::new();
    for node in document.descendants() {
        if let Some(name) = node.attribute("id") {
            named.entry(name).or_insert(node);
        }
    }
    let mut reader = Reader {
        named,
        sheet: sheet(root),
        deep: 0,
        copies: Copies::default(),
        drawing: Drawing::default(),
    };
    for child in root.children() {
        reader.add(child, on_sheet(root))?;
    }
    Ok(reader.drawing)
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

/// The size of the sheet in the drawing's own units.
fn sheet(root: Node) -> Vec2 {
    let view = root.attribute("viewBox").map(numbers).unwrap_or_default();
    if let &[_, _, wide, high] = view.as_slice() {
        return Vec2::new(wide, high);
    }
    let size = |key: &str| root.attribute(key).and_then(length);
    // What the standard takes when a file names no size.
    let size = |key: &str, other: f64| size(key).map_or(other, |mm| mm / PIXEL_MM);
    Vec2::new(size("width", 300.0), size("height", 150.0))
}

/// The numbers in a list with commas, spaces or neither between them.
fn numbers(text: &str) -> Vec<f64> {
    let mut path = PathText(text);
    std::iter::from_fn(|| path.number()).collect()
}

/// The value of a `transform`.
fn transform(text: &str) -> Matrix {
    let mut all = Matrix::SAME;
    for one in text.split(')') {
        let Some((name, values)) = one.split_once('(') else {
            continue;
        };
        let v = numbers(values);
        let slanted = |degrees: f64| degrees.to_radians().tan();
        let next = match (name.trim_matches([' ', ',', '\n', '\t', '\r']), &v[..]) {
            ("matrix", &[a, b, c, d, e, f]) => Matrix([a, b, c, d, e, f]),
            ("translate", &[x]) => Matrix::moved(x, 0.0),
            ("translate", &[x, y]) => Matrix::moved(x, y),
            ("scale", &[s]) => Matrix::scaled(s, s),
            ("scale", &[x, y]) => Matrix::scaled(x, y),
            ("rotate", &[angle]) => Matrix::turned(angle),
            ("rotate", &[angle, x, y]) => Matrix::moved(x, y)
                .after(Matrix::turned(angle))
                .after(Matrix::moved(-x, -y)),
            ("skewX", &[angle]) => Matrix([1.0, 0.0, slanted(angle), 1.0, 0.0, 0.0]),
            ("skewY", &[angle]) => Matrix([1.0, slanted(angle), 0.0, 1.0, 0.0, 0.0]),
            _ => continue,
        };
        all = all.after(next);
    }
    all
}

/// How many groups may be around something.
const DEEPEST: usize = 1000;

fn is_hidden(node: Node) -> bool {
    let style = node.attribute("style").unwrap_or_default();
    let style: String = style.chars().filter(|c| !c.is_whitespace()).collect();
    node.attribute("display") == Some("none") || style.contains("display:none")
}

/// Draws the elements of a file, and those that `use` names again.
struct Reader<'a, 'input> {
    named: HashMap<&'a str, Node<'a, 'input>>,
    /// The size of the sheet, or of the symbol or drawing in it that is being drawn, in its
    /// own units.
    sheet: Vec2,
    /// How many groups are around what is being drawn.
    deep: usize,
    copies: Copies<NodeId>,
    drawing: Drawing,
}

impl<'a, 'input> Reader<'a, 'input> {
    /// Adds what an element draws, with all that is in it.
    fn add(&mut self, node: Node<'a, 'input>, around: Matrix) -> Result<(), String> {
        self.copies.see(1)?;
        if !node.is_element() {
            return Ok(());
        }
        if is_hidden(node) {
            return Ok(());
        }
        let own = node.attribute("transform").map(transform);
        let matrix = own.map_or(around, |own| around.after(own));
        // Lengths on the shapes are in the drawing's units, also when a pixel is named.
        let sheet = self.sheet;
        let value = |key: &str| length_on(sheet, node, key);
        let get = |key: &str| value(key).unwrap_or(0.0);
        let mut pen = Pen::new(matrix, &mut self.drawing.pieces);
        match node.tag_name().name() {
            "g" | "a" | "switch" => self.add_inside(node, matrix)?,
            "svg" => self.add_framed(node, [None; 2], matrix)?,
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
            "use" => self.add_again(node, matrix)?,
            other => {
                self.drawing.skipped.insert(other.into());
            }
        }
        Ok(())
    }

    /// Adds the element that a `use` names, at the place it says.
    fn add_again(&mut self, node: Node<'a, 'input>, matrix: Matrix) -> Result<(), String> {
        let link = ("http://www.w3.org/1999/xlink", "href");
        let link = node.attribute("href").or_else(|| node.attribute(link));
        let name = link.and_then(|l| l.trim().strip_prefix('#'));
        let Some(&target) = name.and_then(|name| self.named.get(name)) else {
            self.drawing.skipped.insert("use".into());
            return Ok(());
        };
        let around_itself = node.ancestors().any(|n| n == target);
        if around_itself || !self.copies.enter(target.id(), 1, &self.drawing)? {
            self.drawing.skipped.insert("use of itself".into());
            return Ok(());
        }
        let at = |key| self.length(node, key).unwrap_or(0.0);
        let matrix = matrix.after(Matrix::moved(at("x"), at("y")));
        match target.tag_name().name() {
            "symbol" | "svg" if !is_hidden(target) => {
                let size = ["width", "height"].map(|key| self.length(node, key));
                let own = target
                    .attribute("transform")
                    .map_or(Matrix::SAME, transform);
                self.add_framed(target, size, matrix.after(own))?;
            }
            _ => self.add(target, matrix)?,
        }
        self.copies.leave();
        Ok(())
    }

    fn add_inside(&mut self, node: Node<'a, 'input>, matrix: Matrix) -> Result<(), String> {
        self.deep += 1;
        if self.deep > DEEPEST {
            return Err("Its groups lie too deep inside each other.".into());
        }
        for child in node.children() {
            self.add(child, matrix)?;
        }
        self.deep -= 1;
        Ok(())
    }

    /// Adds what is in a symbol or a drawing in the drawing, which has a sheet of its own.
    /// It has the size given, else its own, else that of the sheet around it.
    fn add_framed(
        &mut self,
        frame: Node<'a, 'input>,
        size: [Option<f64>; 2],
        matrix: Matrix,
    ) -> Result<(), String> {
        let own = |size: Option<f64>, key| size.or_else(|| self.length(frame, key));
        let around = self.sheet;
        let size = Vec2::new(
            own(size[0], "width").unwrap_or(around.x),
            own(size[1], "height").unwrap_or(around.y),
        );
        let at = |key| self.length(frame, key).unwrap_or(0.0);
        let matrix = matrix.after(Matrix::moved(at("x"), at("y")));
        let (fit, sheet) = fitted(frame, size);
        self.sheet = sheet;
        self.add_inside(frame, matrix.after(fit))?;
        self.sheet = around;
        Ok(())
    }

    fn length(&self, node: Node, key: &str) -> Option<f64> {
        length_on(self.sheet, node, key)
    }
}

/// A length of an element, which can be a share of the sheet around it.
fn length_on(sheet: Vec2, node: Node, key: &str) -> Option<f64> {
    let text = node.attribute(key)?;
    let number = *numbers(text).first()?;
    let whole = match key {
        "x" | "width" | "cx" | "rx" | "x1" | "x2" => sheet.x,
        // The mean of both sides, as the standard has it.
        "r" => sheet.length() / 2.0f64.sqrt(),
        _ => sheet.y,
    };
    Some(match text.trim_end().ends_with('%') {
        true => number / 100.0 * whole,
        false => number,
    })
}

/// Fits what the `viewBox` of a symbol shows into this size. Also the size of its own sheet.
fn fitted(symbol: Node, size: Vec2) -> (Matrix, Vec2) {
    let view = symbol.attribute("viewBox").map(numbers).unwrap_or_default();
    let &[x, y, wide, high] = view.as_slice() else {
        return (Matrix::SAME, size);
    };
    if wide <= 0.0 || high <= 0.0 {
        return (Matrix::SAME, size);
    }
    let how = symbol.attribute("preserveAspectRatio").unwrap_or_default();
    let full = Vec2::new(size.x / wide, size.y / high);
    let scale = match how {
        _ if how.contains("none") => full,
        _ if how.contains("slice") => Vec2::new(full.x.max(full.y), full.x.max(full.y)),
        _ => Vec2::new(full.x.min(full.y), full.x.min(full.y)),
    };
    // How much of the room that is left goes before it.
    let share = |low: &str, high: &str| match how {
        _ if how.contains(low) => 0.0,
        _ if how.contains(high) => 1.0,
        _ => 0.5,
    };
    let room = Vec2::new(size.x - wide * scale.x, size.y - high * scale.y);
    let at = Vec2::new(
        room.x * share("xMin", "xMax"),
        room.y * share("YMin", "YMax"),
    );
    let matrix = Matrix::moved(at.x, at.y)
        .after(Matrix::scaled(scale.x, scale.y))
        .after(Matrix::moved(-x, -y));
    (matrix, Vec2::new(wide, high))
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
        let line = Piece::Line { from, to: end };
        // Closing an outline that is closed already adds nothing.
        if !line.is_nothing() {
            self.pieces.push(line);
        }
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
        self.along(sides(radius, turn, WITHIN_MM), to, curve);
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
    fn test_shapes_can_be_a_share_of_the_sheet() {
        let head = r#"width="200mm" height="100mm" viewBox="0 0 200 100""#;
        is_near(
            &drawing(head, r#"<rect width="100%" height="50%"/>"#),
            10_000.0,
        );
        let round = drawing(head, r#"<circle cx="50%" cy="50%" r="10"/>"#);
        let [Piece::Circle { middle, .. }] = round.pieces[..] else {
            panic!("a circle: {:?}", round.pieces);
        };
        assert!((middle - Vec2::new(100.0, -50.0)).length() < 1e-9);
        // The share of a radius is of the mean of both sides.
        let whole = (12_500.0f64 * 2.0).sqrt();
        let round = drawing(head, r#"<circle cx="50%" cy="50%" r="10%"/>"#);
        is_near(&round, PI * (whole * 0.1).powi(2));
    }

    #[test]
    fn test_copies_of_a_group_that_draws_nothing_end_too() {
        let group = format!(r#"<g id="a">{}</g>"#, "<title/>".repeat(50_000));
        let text = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg">{group}{}</svg>"##,
            r##"<use href="#a"/>"##.repeat(8000)
        );
        assert!(read(&text).is_err_and(|why| why.contains("copies")));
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

    /// The volume at 1 mm of height and the middle of the whole, in a drawing where all is
    /// used.
    fn all_used(inside: &str) -> (f64, Vec2) {
        let drawing = mm(&format!(
            r#"<g xmlns:xlink="http://www.w3.org/1999/xlink">{inside}</g>"#
        ));
        assert!(drawing.skipped.is_empty(), "{:?}", drawing.skipped);
        let mut sketch = super::super::Design::default().blank_sketch();
        sketch.add_in_place(&drawing.pieces);
        let far = f64::INFINITY;
        let (mut low, mut high) = (Vec2::new(far, far), Vec2::new(-far, -far));
        for p in (0..sketch.curves.len()).flat_map(|i| sketch.flattened(i, 0.001)) {
            low = Vec2::new(low.x.min(p.x), low.y.min(p.y));
            high = Vec2::new(high.x.max(p.x), high.y.max(p.y));
        }
        (volume(&drawing).0, (low + high) * 0.5)
    }

    #[test]
    fn test_svg_use() {
        let rect = r#"<defs><rect id="r" x="1" y="2" width="10" height="4"/></defs>"#;
        let symbol = |more: &str| {
            format!(
                r#"<symbol id="s" viewBox="10 10 20 10" {more}><rect x="10" y="10" width="20"
                height="10"/></symbol>"#
            )
        };
        let fitted = r##"<use href="#s" x="5" y="5" width="40" height="40"/>"##;
        for (inside, area, middle) in [
            (
                format!(r##"{rect}<use href="#r" x="20" y="30"/>"##),
                40.0,
                (26.0, 34.0),
            ),
            // The older way to write it, sized and moved, and before what it uses.
            (
                format!(r##"<use xlink:href="#r" transform="scale(2)" x="3"/>{rect}"##),
                160.0,
                (18.0, 8.0),
            ),
            // One that is drawn itself, in a group that is used with its own transform.
            (
                r##"<g id="g" transform="translate(0 50)"><rect width="4" height="4"/></g>
                <use href="#g" x="10"/>"##
                    .into(),
                32.0,
                (7.0, 52.0),
            ),
            // As large as fits, in the middle.
            (format!("{}{fitted}", symbol("")), 800.0, (25.0, 25.0)),
            (
                format!("{}{fitted}", symbol(r#"preserveAspectRatio="xMidYMin""#)),
                800.0,
                (25.0, 15.0),
            ),
            (
                format!("{}{fitted}", symbol(r#"preserveAspectRatio="none""#)),
                1600.0,
                (25.0, 25.0),
            ),
            // As large as the sheet when no size is given.
            (
                format!(r##"{}<use href="#s"/>"##, symbol("")),
                5000.0,
                (50.0, 50.0),
            ),
            (
                format!(
                    r##"{}<use href="#s" width="50%" height="100%"/>"##,
                    symbol("")
                ),
                1250.0,
                (25.0, 50.0),
            ),
            (
                r##"<symbol id="n"><circle cx="5" cy="5" r="5"/></symbol><use href="#n" x="1"/>"##
                    .into(),
                PI * 25.0,
                (6.0, 5.0),
            ),
            // Shares, and sizes that are left out, are of the symbol around it.
            (
                format!(
                    r##"{}<symbol id="o" viewBox="0 0 20 20"><use href="#s" {}/><use href="#s"
                    x="200%"/></symbol><use href="#o" x="10" width="40" height="40"/>"##,
                    symbol(r#"preserveAspectRatio="xMinYMin""#),
                    r#"width="100%" height="100%""#
                ),
                800.0 + 800.0,
                (70.0, 10.0),
            ),
            // As large as fills it all, or at the far end.
            (
                format!(
                    "{}{fitted}",
                    symbol(r#"preserveAspectRatio="xMaxYMax slice""#)
                ),
                3200.0,
                (5.0, 25.0),
            ),
            (
                symbol(r#"width="20" height="40" transform="translate(3 0)""#)
                    + r##"<use href="#s"/>"##,
                200.0,
                (13.0, 20.0),
            ),
            // A drawing in the drawing, used with another size.
            (
                r##"<defs><svg id="i" x="2" width="8" height="8" viewBox="0 0 24 24"><rect
                width="24" height="24"/></svg></defs><use href="#i" width="12" height="12"/>"##
                    .into(),
                144.0,
                (8.0, 6.0),
            ),
        ] {
            let (volume, at) = all_used(&inside);
            assert!((volume / area - 1.0).abs() < 2e-3, "{volume} {inside}");
            // Y goes up on the sheet.
            let off = at - Vec2::new(middle.0, -middle.1);
            assert!(off.length() < 1e-3, "{at:?} {inside}");
        }
        for missing in ["#none", "other.svg#r", ""] {
            let drawing = mm(&format!(r#"<circle r="1"/><use href="{missing}"/>"#));
            assert_eq!(drawing.pieces.len(), 1);
            assert!(drawing.skipped.contains("use"));
        }
    }

    #[test]
    fn test_svg_use_of_itself_stops() {
        let square = r#"<rect width="4" height="4"/>"#;
        for inside in [
            format!(r##"<g id="a">{square}<use href="#a"/></g>"##),
            format!(
                r##"<defs><g id="a">{square}<use href="#b"/></g><g id="b"><use href="#a"/></g>
                </defs><use href="#a"/>"##
            ),
        ] {
            let drawing = mm(&inside);
            assert_eq!(drawing.pieces.len(), 4, "{inside}");
            assert!(drawing.skipped.contains("use of itself"));
        }
        // Each uses the next one twice.
        let many: String = (0..40)
            .map(|i| {
                let next = format!(r##"<use href="#g{}"/>"##, i + 1);
                format!(r#"<g id="g{i}">{next}{next}</g>"#)
            })
            .collect();
        let text = format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{many}</svg>"#);
        assert!(read(&text).is_err_and(|e| e.contains("too many")));
    }

    #[test]
    fn test_groups_in_groups_without_end_are_refused() {
        let nested = |deep: usize, inside: &str| {
            format!("{}{inside}{}", "<g>".repeat(deep), "</g>".repeat(deep))
        };
        let file =
            |inside: &str| format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{inside}</svg>"#);
        let circle = r#"<circle r="5"/>"#;
        assert_eq!(
            read(&file(&nested(500, circle)))
                .expect("read")
                .pieces
                .len(),
            1
        );
        assert!(read(&file(&nested(3000, circle))).is_err_and(|e| e.contains("deep")));
        let chain: String = (0..60)
            .map(|i| {
                let next = nested(100, &format!(r##"<use href="#g{}"/>"##, i + 1));
                format!(r#"<g id="g{i}">{next}</g>"#)
            })
            .collect();
        assert!(read(&file(&chain)).is_err_and(|e| e.contains("deep")));
    }
}

//! A drawing of solids at their true size, on as many sheets of paper as it takes: front,
//! top and right views in first-angle layout, with hidden edges, sizes and a hole table.

use super::flat::circle;
use super::lineart::{self, Line, Place};
use super::outline::Edges;
use super::sketch::Vec2;
use crate::geometry::{Bounds, Vec3};
use crate::model::Mesh;
use std::cmp::Ordering;

/// The free edge around the border, in mm.
const MARGIN: f64 = 10.0;
/// The height of the strip with the title at the foot of each sheet.
const TITLE_HEIGHT: f64 = 12.0;
/// The space between the views and around them, for the sizes.
const GAP: f64 = 20.0;
/// How far a size's line is from its view.
const SIZE_OFF: f64 = 9.0;
const TEXT_HEIGHT: f64 = 3.0;
const ROW_HEIGHT: f64 = 5.0;
/// The columns of the hole table: their names and widths.
const COLUMNS: [(&str, f64); 6] = [
    ("Hole", 12.0),
    ("View", 14.0),
    ("X", 16.0),
    ("Y", 16.0),
    ("Diameter", 18.0),
    ("Depth", 16.0),
];
/// How far apart holes must be to count as two, in mm.
const SAME_HOLE: f64 = 0.01;

/// A size of paper.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Paper {
    #[default]
    A4,
    A3,
    Letter,
    Tabloid,
}

impl Paper {
    pub const ALL: [Self; 4] = [Self::A4, Self::A3, Self::Letter, Self::Tabloid];

    pub fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::Letter => "Letter",
            Self::Tabloid => "Tabloid",
        }
    }

    /// Its long and short side in mm.
    fn sides(self) -> (f64, f64) {
        match self {
            Self::A4 => (297.0, 210.0),
            Self::A3 => (420.0, 297.0),
            Self::Letter => (279.4, 215.9),
            Self::Tabloid => (431.8, 279.4),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pen {
    /// An edge that can be seen.
    Edge,
    /// An edge behind something, dashed.
    Hidden,
    /// Lines of sizes, tables and the border.
    Thin,
}

/// Something drawn. X goes to the right and Y up, in mm.
#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Line {
        ends: [Vec2; 2],
        pen: Pen,
    },
    /// Text with the middle of its foot at a place, or its left end there.
    Text {
        at: Vec2,
        centred: bool,
        text: String,
    },
}

/// One sheet of paper.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    /// Width and height.
    pub size: Vec2,
    /// The border and the title.
    pub frame: Vec<Item>,
    /// The lower left and upper right corner of what the drawing can take up. Nothing of
    /// `items` is to be drawn outside.
    pub window: [Vec2; 2],
    pub items: Vec<Item>,
}

/// One of the three views.
struct ViewOf {
    name: &'static str,
    /// The way to the right, the way up, and the way to the eye.
    right: Vec3,
    up: Vec3,
    towards: Vec3,
}

const FRONT: ViewOf = ViewOf {
    name: "Front",
    right: Vec3::new(1.0, 0.0, 0.0),
    up: Vec3::new(0.0, 0.0, 1.0),
    towards: Vec3::new(0.0, -1.0, 0.0),
};
const TOP: ViewOf = ViewOf {
    name: "Top",
    right: Vec3::new(1.0, 0.0, 0.0),
    up: Vec3::new(0.0, 1.0, 0.0),
    towards: Vec3::new(0.0, 0.0, 1.0),
};
const RIGHT: ViewOf = ViewOf {
    name: "Right",
    right: Vec3::new(0.0, 1.0, 0.0),
    up: Vec3::new(0.0, 0.0, 1.0),
    towards: Vec3::new(1.0, 0.0, 0.0),
};

impl ViewOf {
    /// A place on the drawing, from this view's own zero.
    fn place(&self, p: Vec3) -> Place {
        [self.right, self.up, self.towards].map(|way| p.dot(way).into())
    }
}

/// A round hole seen from its end.
#[derive(Clone, Debug, PartialEq)]
struct Hole {
    middle: Vec2,
    radius: f64,
    /// The lowest and highest of its rims, along the view.
    rims: [f64; 2],
}

/// The drawing of these meshes on sheets of `paper`.
pub fn drawing(meshes: &[&Mesh], title: &str, paper: Paper) -> Result<Vec<Sheet>, String> {
    let corners = meshes.iter().map(|m| m.bounds());
    let around = Bounds::of(corners.flat_map(|b| [b.min, b.max]));
    if meshes.is_empty() {
        return Err("There is nothing to draw.".into());
    }
    let edges: Vec<Edges> = meshes.iter().map(|m| Edges::of(m)).collect();
    let size = around.size();
    let [w, d, h] = [size.x, size.y, size.z].map(f64::from);
    // In first-angle layout each view is on the side away from where it is seen from.
    let views = [
        (&FRONT, Vec2::new(d + 2.0 * GAP, d + 2.0 * GAP), [w, h]),
        (&TOP, Vec2::new(d + 2.0 * GAP, GAP), [w, d]),
        (&RIGHT, Vec2::new(GAP, d + 2.0 * GAP), [d, h]),
    ];
    let mut items = Vec::new();
    let mut rows = Vec::new();
    for (view, corner, [wide, high]) in views {
        let low = view.place(around.min);
        let shift = corner - Vec2::new(low[0], low[1]);
        let at = |p: Place| Vec2::new(p[0], p[1]) + shift;
        let lines = seen_from(view, meshes, &edges);
        for (lines, pen) in [(lines.hidden, Pen::Hidden), (lines.seen, Pen::Edge)] {
            items.extend(lines.iter().map(|l| Item::Line {
                ends: l.map(at),
                pen,
            }));
        }
        for hole in edges.iter().flat_map(|e| holes(view, e)) {
            let number = rows.len() + 1;
            let place = hole.middle + shift;
            items.push(centred(
                place + Vec2::new(0.0, -TEXT_HEIGHT / 2.0),
                number.to_string(),
            ));
            let from_corner = place - corner;
            let depth = hole.rims[1] - hole.rims[0];
            rows.push([
                number.to_string(),
                view.name.to_string(),
                mm(from_corner.x),
                mm(from_corner.y),
                mm(hole.radius * 2.0),
                if depth > SAME_HOLE {
                    mm(depth)
                } else {
                    "-".into()
                },
            ]);
        }
        // Each size stands once: the width and height at the front, the depth at the top.
        match view.name {
            "Front" => {
                items.extend(size_across(corner, wide));
                items.extend(size_up(corner + Vec2::new(wide, 0.0), high));
            }
            "Top" => items.extend(size_up(corner + Vec2::new(wide, 0.0), high)),
            _ => {}
        }
    }
    let area = Vec2::new(d + w + 3.0 * GAP, d + h + 3.0 * GAP);
    Ok(on_sheets(items, area, &rows, title, paper))
}

fn mm(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

fn centred(at: Vec2, text: String) -> Item {
    Item::Text {
        at,
        centred: true,
        text,
    }
}

fn thin(from: Vec2, to: Vec2) -> Item {
    Item::Line {
        ends: [from, to],
        pen: Pen::Thin,
    }
}

/// All edges in one view, looked at from very far away.
fn seen_from(view: &ViewOf, meshes: &[&Mesh], edges: &[Edges]) -> lineart::Lines {
    const FAR_MM: f32 = 1e5;
    /// How far something must be in front to hide an edge, in mm.
    const IN_FRONT_MM: f64 = 0.01;
    let eye = view.towards * FAR_MM;
    let lines: Vec<Line> = edges
        .iter()
        .flat_map(|e| e.all(eye))
        .map(|ends| ends.map(|p| view.place(p)))
        .filter(|[a, b]| (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-3)
        .collect();
    let triangles = meshes.iter().flat_map(|m| m.triangles());
    let facing = triangles.filter(|t| {
        let normal = (t[1] - t[0]).cross(t[2] - t[0]);
        normal.dot(view.towards) > 0.0
    });
    let triangles: Vec<_> = facing.map(|t| t.map(|p| view.place(p))).collect();
    lineart::cut_up(&lines, &triangles, IN_FRONT_MM)
}

/// The round holes of a shape that run along a view.
fn holes(view: &ViewOf, edges: &Edges) -> Vec<Hole> {
    let mut found: Vec<Hole> = Vec::new();
    for rim in edges.rims(view.towards) {
        let flat = |p: Vec3| {
            let [x, y, _] = view.place(p);
            Vec2::new(x, y)
        };
        let Some((middle, radius)) = circle(rim.iter().map(|e| flat(e.from)).collect()) else {
            continue;
        };
        // Around a hole a wall faces its middle, and around a peg it faces away.
        let outwards = flat(rim[0].from) - middle;
        let is_wall = |n: &Vec3| flat(*n).dot(outwards) / radius < -0.1;
        if !rim[0].normals.iter().any(is_wall) {
            continue;
        }
        let height = view.place(rim[0].from)[2];
        let same = |h: &&mut Hole| {
            (h.middle - middle).length() < SAME_HOLE && (h.radius - radius).abs() < SAME_HOLE
        };
        match found.iter_mut().find(same) {
            Some(hole) => {
                hole.rims = [hole.rims[0].min(height), hole.rims[1].max(height)];
            }
            None => found.push(Hole {
                middle,
                radius,
                rims: [height; 2],
            }),
        }
    }
    let place = |h: &Hole| (h.middle.x, h.middle.y, h.radius);
    found.sort_by(|a, b| place(a).partial_cmp(&place(b)).unwrap_or(Ordering::Equal));
    found
}

/// A short stroke across the end of a size's line.
fn tick(at: Vec2) -> Item {
    let half = Vec2::new(1.0, 1.0);
    thin(at - half, at + half)
}

/// The size of a view from left to right, below its lower left corner.
fn size_across(corner: Vec2, long: f64) -> Vec<Item> {
    let end = corner + Vec2::new(long, 0.0);
    let down = Vec2::new(0.0, -SIZE_OFF);
    let past = Vec2::new(0.0, -SIZE_OFF - 1.5);
    let short = Vec2::new(0.0, -1.0);
    vec![
        thin(corner + short, corner + past),
        thin(end + short, end + past),
        thin(corner + down, end + down),
        tick(corner + down),
        tick(end + down),
        centred((corner + end) * 0.5 + down + Vec2::new(0.0, 1.0), mm(long)),
    ]
}

/// The size of a view upwards, right of its lower right corner.
fn size_up(corner: Vec2, long: f64) -> Vec<Item> {
    let end = corner + Vec2::new(0.0, long);
    let out = Vec2::new(SIZE_OFF, 0.0);
    let past = Vec2::new(SIZE_OFF + 1.5, 0.0);
    let short = Vec2::new(1.0, 0.0);
    vec![
        thin(corner + short, corner + past),
        thin(end + short, end + past),
        thin(corner + out, end + out),
        tick(corner + out),
        tick(end + out),
        Item::Text {
            at: (corner + end) * 0.5 + out + Vec2::new(1.5, -TEXT_HEIGHT / 2.0),
            centred: false,
            text: mm(long),
        },
    ]
}

type Row = [String; 6];

/// The hole table with its upper left corner at `corner`.
fn table(rows: &[Row], corner: Vec2) -> Vec<Item> {
    let mut items = Vec::new();
    let head = COLUMNS.map(|(name, _)| name.to_string());
    let down = |i: usize| corner.y - ROW_HEIGHT * i as f64;
    let wide = table_width();
    for (i, row) in std::iter::once(&head).chain(rows).enumerate() {
        let mut x = corner.x;
        for (cell, (_, width)) in row.iter().zip(COLUMNS) {
            let foot = Vec2::new(x + width / 2.0, down(i + 1) + 1.2);
            items.push(centred(foot, cell.clone()));
            x += width;
        }
    }
    for i in 0..=rows.len() + 1 {
        let left = Vec2::new(corner.x, down(i));
        items.push(thin(left, left + Vec2::new(wide, 0.0)));
    }
    let mut x = corner.x;
    for width in std::iter::once(0.0).chain(COLUMNS.map(|c| c.1)) {
        x += width;
        items.push(thin(
            Vec2::new(x, corner.y),
            Vec2::new(x, down(rows.len() + 1)),
        ));
    }
    items
}

fn table_width() -> f64 {
    COLUMNS.iter().map(|c| c.1).sum()
}

fn table_height(rows: usize) -> f64 {
    ROW_HEIGHT * (rows + 1) as f64
}

/// Lays a drawing of this size out on sheets, whichever way up takes fewer of them. The
/// table goes beside it where there is room, and otherwise on sheets of its own.
fn on_sheets(items: Vec<Item>, area: Vec2, rows: &[Row], title: &str, paper: Paper) -> Vec<Sheet> {
    let (long, short) = paper.sides();
    let room = |size: Vec2| Vec2::new(size.x - 2.0 * MARGIN, size.y - 2.0 * MARGIN - TITLE_HEIGHT);
    let count = |size: Vec2| {
        let room = room(size);
        ((area.x / room.x).ceil(), (area.y / room.y).ceil())
    };
    let sheets = |size: Vec2| count(size).0 * count(size).1;
    let (wide, high) = (Vec2::new(long, short), Vec2::new(short, long));
    let size = if sheets(high) < sheets(wide) {
        high
    } else {
        wide
    };
    let (across, up) = count(size);
    let (across, up) = (across as usize, up as usize);
    let room = room(size);

    let mut pages: Vec<([Vec2; 2], Vec<Item>)> = Vec::new();
    let beside = (across, up) == (1, 1)
        && !rows.is_empty()
        && area.x + table_width() <= room.x
        && table_height(rows.len()) + GAP <= room.y;
    let used = Vec2::new(area.x + if beside { table_width() } else { 0.0 }, area.y);
    let start = Vec2::new(
        (used.x - room.x * across as f64) / 2.0,
        (used.y - room.y * up as f64) / 2.0,
    );
    // From the upper left sheet on, as one reads.
    for row in (0..up).rev() {
        for column in 0..across {
            let low = start + Vec2::new(room.x * column as f64, room.y * row as f64);
            let window = [low, low + room];
            let on_it: Vec<Item> = items.iter().filter(|i| i.is_in(window)).cloned().collect();
            if !on_it.is_empty() {
                pages.push((window, on_it));
            }
        }
    }
    if beside {
        if let Some(([_, high], items)) = pages.first_mut() {
            items.extend(table(rows, Vec2::new(area.x, high.y - GAP / 2.0)));
        }
    } else {
        let most = ((room.y / ROW_HEIGHT) as usize).saturating_sub(4).max(1);
        for rows in rows.chunks(most) {
            let corner = Vec2::new(GAP / 2.0, room.y - GAP / 2.0);
            pages.push(([Vec2::default(), room], table(rows, corner)));
        }
    }
    let count = pages.len();
    let sheet = |(i, (window, items)): (usize, _)| Sheet {
        size,
        frame: frame(size, title, paper, i + 1, count),
        window,
        items,
    };
    pages.into_iter().enumerate().map(sheet).collect()
}

/// The border, and the strip with the title.
fn frame(size: Vec2, title: &str, paper: Paper, number: usize, count: usize) -> Vec<Item> {
    let (left, low) = (MARGIN, MARGIN);
    let (right, high) = (size.x - MARGIN, size.y - MARGIN);
    let strip = low + TITLE_HEIGHT;
    let line = |a: (f64, f64), b: (f64, f64)| thin(Vec2::new(a.0, a.1), Vec2::new(b.0, b.1));
    let mut items = vec![
        line((left, low), (right, low)),
        line((right, low), (right, high)),
        line((right, high), (left, high)),
        line((left, high), (left, low)),
        line((left, strip), (right, strip)),
    ];
    let cells = [
        (28.0, format!("Sheet {number} of {count}")),
        (20.0, paper.label().to_string()),
        (24.0, "Sizes in mm".to_string()),
        (24.0, "Scale 1:1".to_string()),
        (44.0, "First-angle projection".to_string()),
    ];
    let mut x = right;
    for (width, text) in cells {
        x -= width;
        items.push(line((x, low), (x, strip)));
        items.push(centred(Vec2::new(x + width / 2.0, low + 4.5), text));
    }
    // As much of the title as fits.
    let most = ((x - left) / (TEXT_HEIGHT * 0.65)) as usize;
    items.push(Item::Text {
        at: Vec2::new(left + 3.0, low + 4.5),
        centred: false,
        text: title.chars().take(most).collect(),
    });
    items
}

impl Item {
    /// Whether some of it may be in a window.
    fn is_in(&self, [low, high]: [Vec2; 2]) -> bool {
        let ends = match self {
            Self::Line { ends, .. } => *ends,
            Self::Text { at, .. } => [*at; 2],
        };
        let [a, b] = ends;
        a.x.max(b.x) >= low.x
            && a.x.min(b.x) <= high.x
            && a.y.max(b.y) >= low.y
            && a.y.min(b.y) <= high.y
    }
}

/// The look of a pen: how wide it is, and its dashes and gaps, in mm.
fn look(pen: Pen) -> (f64, Option<[f64; 2]>) {
    match pen {
        Pen::Edge => (0.35, None),
        Pen::Hidden => (0.18, Some([2.0, 1.0])),
        Pen::Thin => (0.13, None),
    }
}

/// The sheets as one SVG file, one below the other, at their true size.
pub fn to_svg(sheets: &[Sheet]) -> String {
    let wide = sheets.iter().map(|s| s.size.x).fold(0.0, f64::max);
    let high: f64 = sheets.iter().map(|s| s.size.y).sum();
    let mut text = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{wide}mm\" height=\"{high}mm\" \
         viewBox=\"0 0 {wide} {high}\" font-family=\"Helvetica, Arial, sans-serif\" \
         font-size=\"{TEXT_HEIGHT}\">\n"
    );
    let mut top = 0.0;
    for sheet in sheets {
        let Vec2 { x: wide, y: high } = sheet.size;
        text += &format!("<svg y=\"{top}\" width=\"{wide}\" height=\"{high}\">\n");
        text += &format!("<rect width=\"{wide}\" height=\"{high}\" fill=\"white\"/>\n");
        text += &svg_items(&sheet.frame, |p| Vec2::new(p.x, high - p.y));
        let [low, up] = sheet.window;
        let room = up - low;
        // The inner drawing cuts off what is outside the window.
        text += &format!(
            "<svg x=\"{MARGIN}\" y=\"{MARGIN}\" width=\"{:.3}\" height=\"{:.3}\">\n",
            room.x, room.y
        );
        text += &svg_items(&sheet.items, |p| Vec2::new(p.x - low.x, up.y - p.y));
        text += "</svg>\n</svg>\n";
        top += high;
    }
    text + "</svg>\n"
}

fn svg_items(items: &[Item], place: impl Fn(Vec2) -> Vec2) -> String {
    let mut out = String::new();
    for pen in [Pen::Hidden, Pen::Thin, Pen::Edge] {
        let mut path = String::new();
        for item in items {
            match item {
                Item::Line { ends, pen: own } if *own == pen => {
                    let [a, b] = ends.map(&place);
                    path += &format!("M{:.3} {:.3}L{:.3} {:.3}", a.x, a.y, b.x, b.y);
                }
                Item::Line { .. } | Item::Text { .. } => {}
            }
        }
        let (width, dashes) = look(pen);
        let dashes = dashes.map(|[dash, gap]| format!(" stroke-dasharray=\"{dash} {gap}\""));
        if !path.is_empty() {
            out += &format!(
                "<path fill=\"none\" stroke=\"black\" stroke-width=\"{width}\"{} d=\"{path}\"/>\n",
                dashes.unwrap_or_default()
            );
        }
    }
    for item in items {
        match item {
            Item::Text { at, centred, text } => {
                let at = place(*at);
                let anchor = if *centred {
                    " text-anchor=\"middle\""
                } else {
                    ""
                };
                let text = text.replace('&', "&amp;").replace('<', "&lt;");
                out += &format!(
                    "<text x=\"{:.3}\" y=\"{:.3}\"{anchor}>{text}</text>\n",
                    at.x, at.y
                );
            }
            Item::Line { .. } => {}
        }
    }
    out
}

/// The sheets as a PDF file, one on each page.
pub fn to_pdf(sheets: &[Sheet]) -> Vec<u8> {
    let count = sheets.len();
    // The catalog is object 1, the list of pages 2 and the font 3. Then each sheet has two:
    // its page and what is on it.
    let pages: Vec<String> = (0..count).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    let mut objects: Vec<Vec<u8>> = vec![
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        format!(
            "<< /Type /Pages /Count {count} /Kids [{}] >>",
            pages.join(" ")
        )
        .into(),
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    ];
    for (i, sheet) in sheets.iter().enumerate() {
        let (wide, high) = (sheet.size.x * POINTS, sheet.size.y * POINTS);
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {wide:.3} {high:.3}] \
             /Resources << /Font << /F 3 0 R >> >> /Contents {} 0 R >>",
            5 + 2 * i
        );
        objects.push(page.into());
        let [low, up] = sheet.window;
        let room = up - low;
        let foot = MARGIN + TITLE_HEIGHT;
        // Everything is in mm from here on.
        let mut drawn = format!("{POINTS:.6} 0 0 {POINTS:.6} 0 0 cm\n").into_bytes();
        drawn.extend(pdf_items(&sheet.frame, |p| p));
        let window = format!("{MARGIN} {foot} {:.3} {:.3} re W n\n", room.x, room.y);
        drawn.extend(window.bytes());
        drawn.extend(pdf_items(&sheet.items, |p| {
            p - low + Vec2::new(MARGIN, foot)
        }));
        let mut content = format!("<< /Length {} >>\nstream\n", drawn.len()).into_bytes();
        content.extend(drawn);
        content.extend(b"\nendstream");
        objects.push(content);
    }
    let mut file = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut starts = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        starts.push(file.len());
        file.extend(format!("{} 0 obj\n", i + 1).bytes());
        file.extend(object);
        file.extend(b"\nendobj\n");
    }
    let table = file.len();
    file.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).bytes());
    for start in starts {
        file.extend(format!("{start:010} 00000 n \n").bytes());
    }
    let size = objects.len() + 1;
    file.extend(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n").bytes(),
    );
    file
}

/// PDF points in a mm.
const POINTS: f64 = 72.0 / 25.4;

fn pdf_items(items: &[Item], place: impl Fn(Vec2) -> Vec2) -> Vec<u8> {
    let mut out = Vec::new();
    for pen in [Pen::Hidden, Pen::Thin, Pen::Edge] {
        let (width, dashes) = look(pen);
        let dashes = dashes.map(|[dash, gap]| format!("{dash} {gap}"));
        out.extend(format!("{width} w 1 J [{}] 0 d\n", dashes.unwrap_or_default()).bytes());
        for item in items {
            match item {
                Item::Line { ends, pen: own } if *own == pen => {
                    let [a, b] = ends.map(&place);
                    let line = format!("{:.3} {:.3} m {:.3} {:.3} l S\n", a.x, a.y, b.x, b.y);
                    out.extend(line.bytes());
                }
                Item::Line { .. } | Item::Text { .. } => {}
            }
        }
    }
    for item in items {
        match item {
            Item::Text { at, centred, text } => {
                let mut at = place(*at);
                if *centred {
                    at.x -= text.chars().map(width_of).sum::<f64>() * TEXT_HEIGHT / 2.0;
                }
                let start = format!("BT /F {TEXT_HEIGHT} Tf {:.3} {:.3} Td (", at.x, at.y);
                out.extend(start.bytes());
                for letter in text.chars() {
                    // The font has no other letters than these.
                    let code = match u32::from(letter) {
                        code @ (0x20..=0x7e | 0xa0..=0xff) => code as u8,
                        _ => b'?',
                    };
                    if matches!(code, b'(' | b')' | b'\\') {
                        out.push(b'\\');
                    }
                    out.push(code);
                }
                out.extend(b") Tj ET\n");
            }
            Item::Line { .. } => {}
        }
    }
    out
}

/// About how wide a letter of Helvetica is, as a share of the text's height.
fn width_of(letter: char) -> f64 {
    match letter {
        '0'..='9' => 0.556,
        ' ' | '.' | ',' | ':' | 'i' | 'l' | 't' | 'f' | 'I' | '-' => 0.28,
        'A'..='Z' | 'm' | 'w' => 0.7,
        _ => 0.52,
    }
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::super::kernel::{Kernel, RustManifold};
    use super::super::Design;
    use super::*;

    /// A plate 60 by 40 by 10 mm with a hole 8 mm wide right through and one 5 mm deep.
    fn plate(long: f32) -> Mesh {
        let solid = |mesh: &Mesh| RustManifold::from_mesh(mesh).expect("closed");
        let drill = |radius: f32, x: f64, z: f64| {
            let shape = super::super::primitive::Primitive::Cylinder {
                radius,
                height: 20.0,
                sides: 64,
            };
            solid(&shape.mesh()).moved(x, 0.0, z)
        };
        let block = solid(&Mesh::cube(Vec3::new(long, 40.0, 10.0)));
        let holes = drill(4.0, -10.0, 5.0).union(&drill(3.0, 15.0, 15.0));
        block.difference(&holes).to_mesh()
    }

    fn texts(sheets: &[Sheet]) -> Vec<&str> {
        let items = sheets.iter().flat_map(|s| &s.items);
        items
            .filter_map(|i| match i {
                Item::Text { text, .. } => Some(text.as_str()),
                Item::Line { .. } => None,
            })
            .collect()
    }

    fn bounds(sheet: &Sheet, pen: Pen) -> (Vec2, Vec2) {
        let far = f64::INFINITY;
        let mut around = (Vec2::new(far, far), Vec2::new(-far, -far));
        for item in &sheet.items {
            match item {
                Item::Line { ends, pen: own } if *own == pen => {
                    for p in ends {
                        around.0 = Vec2::new(around.0.x.min(p.x), around.0.y.min(p.y));
                        around.1 = Vec2::new(around.1.x.max(p.x), around.1.y.max(p.y));
                    }
                }
                Item::Line { .. } | Item::Text { .. } => {}
            }
        }
        around
    }

    #[test]
    fn test_views_are_at_true_size_with_sizes_and_a_hole_table() {
        let mesh = plate(60.0);
        let sheets = drawing(&[&mesh], "Plate", Paper::A4).expect("a drawing");
        assert_eq!(sheets.len(), 1);
        let (low, high) = bounds(&sheets[0], Pen::Edge);
        // The right view, a gap for sizes on both sides, and the front.
        let wide = 40.0 + 20.0 + 60.0;
        let tall = 40.0 + 20.0 + 10.0;
        assert!((high - low - Vec2::new(wide, tall)).length() < 1e-3);
        let texts = texts(&sheets);
        for size in ["60", "40", "10"] {
            assert!(texts.contains(&size), "{size} in {texts:?}");
        }
        let row = |cells: [&str; 6]| texts.windows(6).any(|w| w == cells);
        assert!(row(["1", "Top", "20", "20", "8", "10"]), "{texts:?}");
        assert!(row(["2", "Top", "45", "20", "6", "5"]), "{texts:?}");
        // The holes can't be seen from the front, but are drawn dashed.
        let hidden = bounds(&sheets[0], Pen::Hidden);
        assert!(hidden.1.y > low.y + 60.0);
    }

    #[test]
    fn test_a_large_drawing_takes_several_sheets_and_smaller_paper_more() {
        let mesh = plate(500.0);
        let count = |paper| drawing(&[&mesh], "Long", paper).expect("sheets").len();
        let (a4, a3) = (count(Paper::A4), count(Paper::A3));
        assert!(a4 > a3 && a3 > 1, "{a4} and {a3}");
        let sheets = drawing(&[&mesh], "Long", Paper::A4).expect("sheets");
        for sheet in &sheets {
            let [low, high] = sheet.window;
            assert!(high.x - low.x < sheet.size.x && high.y - low.y < sheet.size.y);
        }
        assert!(drawing(&[], "None", Paper::A4).is_err());
    }

    #[test]
    fn test_the_files_have_every_sheet() {
        let mesh = plate(500.0);
        let sheets = drawing(&[&mesh], "A <b> & (c)", Paper::Letter).expect("sheets");
        let svg = to_svg(&sheets);
        let document = roxmltree::Document::parse(&svg).expect("proper SVG");
        let own = |n: &roxmltree::Node| n.has_tag_name("svg");
        let inner = document.root_element().children().filter(own).count();
        assert_eq!(inner, sheets.len());
        assert!(svg.contains("279.4") && svg.contains("A &lt;b> &amp; (c)"));

        let pdf = to_pdf(&sheets);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains(&format!("/Count {}", sheets.len())));
        assert!(text.contains("(A <b> & \\(c\\))"));
        // The place of the table of objects, and of the first object in it.
        let end = text.rfind("startxref").expect("an end");
        let table: usize = text[end..]
            .lines()
            .nth(1)
            .and_then(|n| n.parse().ok())
            .expect("a place");
        assert!(pdf[table..].starts_with(b"xref\n0 "));
    }

    #[test]
    fn test_each_view_lists_the_holes_that_run_along_it() {
        let mut design = Design::default();
        fixture::named("bracket").expect("a fixture")(&mut design);
        let mesh = design.bodies[0].placed_mesh();
        let sheets = drawing(&[&mesh], "Bracket", Paper::A4).expect("a drawing");
        let texts = texts(&sheets);
        let row = |cells: [&str; 6]| texts.windows(6).any(|w| w == cells);
        assert!(row(["2", "Top", "42", "30", "5", "6"]), "{texts:?}");
        assert!(row(["3", "Right", "20", "26", "5", "6"]), "{texts:?}");
    }
}

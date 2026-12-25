//! Writing as solids: text in lines or around a circle, and name tags. The letters come
//! from the fonts that the window itself uses, or from an installed one.

use super::super::fonts;
use super::super::kernel::Kernel;
use super::super::section::Section;
use super::super::sketch::Vec2;
use super::plates::tag;
use super::shaping::{corners, raised};
use super::{mm, Field, Sort, Values, What};
use crate::model::Mesh;
use skrifa::instance::{Location, LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::{FontRef, MetadataProvider};
use std::f64::consts::TAU;

const FAMILY: &str = "Text, springs, vases and more";
/// The most letters in one text.
const MOST_LETTERS: usize = 200;
/// From one line of a text to the next, in letter heights.
const LINES: f64 = 1.4;

const FONT: Field = Field {
    key: "font",
    label: "Font",
    what: What::Choice(&["Ubuntu", "Hack"]),
    new: 0.0,
};
/// When it is not on this computer, the text is in the font above.
const INSTALLED: Field = Field {
    key: "family",
    label: "Installed font",
    what: What::Family,
    new: 0.0,
};
const BOLD: Field = no_or_yes("bold", "Bold");
const ITALIC: Field = no_or_yes("italic", "Italic");
const HEIGHT: Field = mm("height", "Letter height", 2.0, 500.0, 10.0);
/// The fonts are light, and thin strokes print badly.
const BOLDER: Field = mm("bolder", "Thicker by", 0.0, 10.0, 0.4);

/// Something an installed font can have.
const fn no_or_yes(key: &'static str, label: &'static str) -> Field {
    Field {
        key,
        label,
        what: What::Choice(&["No", "Yes"]),
        new: 0.0,
    }
}

/// Collects a letter's outline, with its curves as short lines.
#[derive(Default)]
struct Pen {
    outlines: Vec<Vec<Vec2>>,
}

impl Pen {
    /// How many lines stand for a curve.
    const STEPS: u32 = 6;

    fn add(&mut self, x: f64, y: f64) {
        if let Some(line) = self.outlines.last_mut() {
            line.push(Vec2::new(x, y));
        }
    }

    fn curve(&mut self, at: impl Fn(Vec2, f64) -> Vec2) {
        let from = self.outlines.last().and_then(|line| line.last()).copied();
        let Some(from) = from else { return };
        for i in 1..=Self::STEPS {
            let p = at(from, f64::from(i) / f64::from(Self::STEPS));
            self.add(p.x, p.y);
        }
    }
}

fn spot(x: f32, y: f32) -> Vec2 {
    Vec2::new(x.into(), y.into())
}

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.outlines.push(vec![spot(x, y)]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.add(x.into(), y.into());
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let (c, to) = (spot(cx, cy), spot(x, y));
        self.curve(|from, t| {
            let s = 1.0 - t;
            from * (s * s) + c * (2.0 * s * t) + to * (t * t)
        });
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        let (a, b, to) = (spot(ax, ay), spot(bx, by), spot(x, y));
        self.curve(|from, t| {
            let s = 1.0 - t;
            let near = from * (s * s * s) + a * (3.0 * s * s * t);
            near + b * (3.0 * s * t * t) + to * (t * t * t)
        });
    }

    fn close(&mut self) {}
}

/// The middle of a letter along its line, and its outlines around that.
type Letter = (f64, Vec<Vec<Vec2>>);

/// The lines of the text, without the spaces around them.
fn rows(v: &Values) -> Result<Vec<&str>, String> {
    let text = v.text().trim();
    if text.is_empty() {
        return Err("Type some text.".into());
    }
    if text.chars().count() > MOST_LETTERS {
        return Err(format!("The text can have {MOST_LETTERS} letters at most."));
    }
    Ok(text.lines().map(str::trim).collect())
}

/// All pieces of a letter, now anticlockwise around material. One kind of font draws them
/// that way, another clockwise, and a few mix both.
fn all_pieces(outlines: &[Vec<Vec2>]) -> Vec<Vec<Vec2>> {
    let back = |line: &Vec<Vec2>| line.iter().rev().copied().collect();
    let back: Vec<Vec<Vec2>> = outlines.iter().map(back).collect();
    Section::all_of(&[Section::filled(outlines), Section::filled(&back)]).outlines()
}

/// A font to take letters from.
struct Source<'a> {
    font: FontRef<'a>,
    /// Where it stands between the styles that are in the one font.
    place: Location,
}

impl<'a> Source<'a> {
    fn of(bytes: &'a [u8], face: u32, bold: bool, italic: bool) -> Option<Self> {
        let font = FontRef::from_index(bytes, face).ok()?;
        // Some fonts have all their weights in one, and some their slant too.
        let place = font.axes().location([
            ("wght", if bold { 700.0 } else { 400.0 }),
            ("ital", if italic { 1.0 } else { 0.0 }),
            ("slnt", if italic { -10.0 } else { 0.0 }),
        ]);
        Some(Self { font, place })
    }

    fn has(&self, letter: char) -> bool {
        let id = self.font.charmap().map(letter);
        id.is_some_and(|id| self.font.outline_glyphs().get(id).is_some())
    }

    /// The width of a letter and its outlines, `height` mm for a capital one; `None` when
    /// the font does not have it.
    fn letter(&self, letter: char, height: f64) -> Option<(f64, Vec<Vec<Vec2>>)> {
        // In the font's own units.
        let (size, place) = (Size::unscaled(), LocationRef::from(&self.place));
        let metrics = self.font.metrics(size, place);
        let capital = metrics.cap_height.filter(|high| *high > 0.0);
        let capital = capital.unwrap_or(0.7 * f32::from(metrics.units_per_em));
        let scale = height / f64::from(capital);
        let id = self.font.charmap().map(letter)?;
        let wide = self.font.glyph_metrics(size, place).advance_width(id);
        let mut pen = Pen::default();
        let outline = self.font.outline_glyphs().get(id)?;
        let settings = DrawSettings::unhinted(size, place);
        outline.draw(settings, &mut pen).ok()?;
        let sized = |line: Vec<Vec2>| line.into_iter().map(|p| p * scale).collect();
        let outlines: Vec<_> = pen.outlines.into_iter().map(sized).collect();
        Some((
            f64::from(wide.unwrap_or_default()) * scale,
            all_pieces(&outlines),
        ))
    }
}

/// The installed font that is asked for, when it is here.
fn installed(v: &Values) -> Option<fonts::Font> {
    let family = Some(v.family()).filter(|name| !name.is_empty())?;
    fonts::data(family, v.get("bold") > 0.0, v.get("italic") > 0.0)
}

/// The fonts to look for a letter in, the one asked for first.
fn sources<'a>(v: &Values, installed: Option<&'a fonts::Font>) -> Vec<Source<'a>> {
    let (bold, italic) = (v.get("bold") > 0.0, v.get("italic") > 0.0);
    let installed = installed.and_then(|(bytes, face)| Source::of(bytes, *face, bold, italic));
    let mut own = [
        epaint_default_fonts::UBUNTU_LIGHT,
        epaint_default_fonts::HACK_REGULAR,
    ];
    if v.get("font") > 0.0 {
        own.reverse();
    }
    let own = own
        .into_iter()
        .filter_map(|b| Source::of(b, 0, false, false));
    installed.into_iter().chain(own).collect()
}

/// A space or the like, which has no shape.
fn is_blank(letter: char) -> bool {
    letter.is_whitespace() || letter.is_control() || is_invisible(letter)
}

/// A sign that shows nothing and takes no room, such as a joiner or a mark of direction.
fn is_invisible(letter: char) -> bool {
    matches!(letter, '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{fe00}'..='\u{fe0f}' | '\u{feff}')
}

/// What stands in for a letter that no font has, so that a text can always be built: a
/// design with one in it has to open on every computer.
fn stand_in(letter: char, height: f64) -> (f64, Vec<Vec<Vec2>>) {
    if is_invisible(letter) {
        return (0.0, Vec::new());
    }
    if is_blank(letter) {
        return (0.4 * height, Vec::new());
    }
    let (left, right, thick) = (0.1 * height, 0.7 * height, 0.1 * height);
    let around = |by: f64| {
        let (left, right, low, high) = (left + by, right - by, by, height - by);
        corners(&[(left, low), (right, low), (right, high), (left, high)])
    };
    let mut hole = around(thick);
    hole.reverse();
    (0.8 * height, vec![around(0.0), hole])
}

/// What is wrong with the font of a text, to tell the user: it is not here, or lacks some
/// of the letters.
pub(super) fn font_problem(v: &Values) -> Option<String> {
    let installed = installed(v);
    if installed.is_none() && !v.family().is_empty() {
        return Some("This font is not installed here".into());
    }
    let sources = sources(v, installed.as_ref());
    let font = sources.first()?;
    let mut lacks: Vec<char> = Vec::new();
    for letter in v.text().chars().filter(|c| !is_blank(*c)) {
        if !lacks.contains(&letter) && !font.has(letter) {
            lacks.push(letter);
        }
    }
    let lacks: Vec<String> = lacks.iter().map(char::to_string).collect();
    (!lacks.is_empty()).then(|| format!("Not in this font: {}", lacks.join(" ")))
}

/// The letters of a line of text in a row, `height` mm for a capital letter. One that the
/// font lacks is taken from the program's own fonts, or is a box.
fn letters(v: &Values, text: &str) -> Vec<Letter> {
    let (installed, height) = (installed(v), v.get("height"));
    let sources = sources(v, installed.as_ref());
    let mut x = 0.0;
    let mut row = Vec::new();
    for letter in text.chars() {
        let found = sources.iter().find_map(|s| s.letter(letter, height));
        let (wide, outlines) = found.unwrap_or_else(|| stand_in(letter, height));
        let put = |p: Vec2| Vec2::new(p.x - wide / 2.0, p.y);
        let around = |line: Vec<Vec2>| line.into_iter().map(put).collect();
        row.push((x + wide / 2.0, outlines.into_iter().map(around).collect()));
        x += wide;
    }
    // The middle of the line is at 0.
    row.iter_mut().for_each(|(at, _)| *at -= x / 2.0);
    row
}

/// Thickens the strokes.
fn finished(outlines: &[Vec<Vec2>], v: &Values) -> Result<Section, String> {
    let text = Section::filled(outlines).grown(v.get("bolder") / 2.0);
    if text.area() <= 0.0 {
        return Err("This font has no shapes for this text.".into());
    }
    Ok(text)
}

/// The text in straight lines, one under the other around the same middle.
fn straight(v: &Values) -> Result<Section, String> {
    let mut outlines = Vec::new();
    for (i, row) in rows(v)?.into_iter().enumerate() {
        let down = i as f64 * LINES * v.get("height");
        for (at, letter) in letters(v, row) {
            let by = Vec2::new(at, -down);
            let moved = |line: Vec<Vec2>| line.into_iter().map(|p| p + by).collect();
            outlines.extend(letter.into_iter().map(moved));
        }
    }
    finished(&outlines, v)
}

pub(super) static TEXT: Sort = Sort {
    id: "text",
    label: "Text",
    family: FAMILY,
    hole: false,
    fields: &[
        Field {
            key: "text",
            label: "Text",
            what: What::Text("Text"),
            new: 0.0,
        },
        FONT,
        INSTALLED,
        BOLD,
        ITALIC,
        HEIGHT,
        mm("depth", "Thickness", 0.2, 500.0, 2.0),
        BOLDER,
        Field {
            key: "along",
            label: "Along",
            what: What::Choice(&["A line", "Over a circle", "Under a circle"]),
            new: 0.0,
        },
        mm("circle", "Circle", 5.0, 2000.0, 60.0),
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("depth"),
    build: |v| {
        let along = v.get("along");
        let text = if along == 0.0 {
            straight(v)?
        } else {
            // Over a circle the letters stand on it; under it they hang inside its lower
            // edge, still upright to read.
            let radius = v.get("circle") / 2.0;
            let turn = if along == 1.0 { -1.0 } else { 1.0 };
            let rows = rows(v)?;
            let [row] = rows.as_slice() else {
                return Err("Only one line of text can go round a circle.".into());
            };
            let mut row = letters(v, row);
            let long = row.last().map_or(0.0, |(at, _)| *at) * 2.0;
            if long > TAU * radius {
                if v.family().is_empty() || installed(v).is_some() {
                    return Err("The text is too long for this circle.".into());
                }
                // It may well fit in its own font, which is not here.
                let closer = TAU * radius / long;
                row.iter_mut().for_each(|(at, _)| *at *= closer);
            }
            let bent = row.into_iter().flat_map(|(at, letter)| {
                let angle = turn * at / radius;
                let foot = Vec2::new(0.0, -turn * radius);
                letter.into_iter().map(move |line| {
                    let put = |p: Vec2| {
                        let p = p + foot;
                        Vec2::polar(p.length(), p.angle() + angle)
                    };
                    line.into_iter().map(put).collect()
                })
            });
            finished(&bent.collect::<Vec<_>>(), v)?
        };
        Ok(raised(&text, 0.0, v.get("depth")).to_mesh())
    },
};

pub(super) static NAME_TAG: Sort = Sort {
    id: "name-tag",
    label: "Name tag",
    family: FAMILY,
    hole: false,
    fields: &[
        Field {
            key: "text",
            label: "Text",
            what: What::Text("Name"),
            new: 0.0,
        },
        FONT,
        INSTALLED,
        BOLD,
        ITALIC,
        HEIGHT,
        BOLDER,
        Field {
            key: "letters",
            label: "Letters",
            what: What::Choice(&["Raised", "Cut in"]),
            new: 0.0,
        },
        mm("depth", "Their depth", 0.2, 50.0, 1.0),
        mm("plate", "Plate", 0.4, 50.0, 2.0),
        mm("margin", "Margin", 0.5, 100.0, 4.0),
        mm("radius", "Corners", 0.0, 100.0, 4.0),
        mm("ring", "Ring hole", 0.0, 50.0, 4.0),
    ],
    preset_keys: &[],
    presets: &[],
    tall: Some("plate"),
    build: |v| -> Result<Mesh, String> {
        let text = straight(v)?;
        let (low, high) = text.bounds();
        let (plate, depth) = (v.get("plate"), v.get("depth"));
        let made = tag(low, high, v)?;
        if v.get("letters") == 0.0 {
            let text = raised(&text, plate - 0.05, plate + depth);
            return Ok(made.union(&text).to_mesh());
        }
        if depth > plate - 0.2 {
            return Err("The letters would go through the plate.".into());
        }
        let text = raised(&text, plate - depth, plate + 1.0);
        Ok(made.difference(&text).to_mesh())
    },
};

#[cfg(test)]
mod tests {
    use super::super::shaping::Solid;
    use super::*;

    fn text(sort: &'static Sort, text: &str, changes: &[(&str, f64)]) -> Result<Mesh, String> {
        let mut values = Values::new(sort);
        values.set_text(text);
        changes.iter().for_each(|(key, v)| values.set(key, *v));
        (sort.build)(&values)
    }

    #[test]
    fn test_letters_have_their_height_and_holes() {
        let plain = [("bolder", 0.0)];
        let h = text(&TEXT, "H", &plain).expect("a letter").bounds().size();
        assert!(
            (h.y - 10.0).abs() < 0.05 && (h.z - 2.0).abs() < 1e-4,
            "{h:?}"
        );
        let bold = text(&TEXT, "H", &[("bolder", 1.0)]).expect("a letter");
        assert!((bold.bounds().size().y - 11.0).abs() < 0.05);
        // An o is a ring: it has no material in its middle.
        let o = text(&TEXT, "o", &plain).expect("a letter");
        let middle = o.bounds().center();
        let near = |t: &[crate::geometry::Vec3; 3]| {
            t.iter()
                .any(|p| (p.x - middle.x).hypot(p.y - middle.y) < 1.0)
        };
        assert!(!o.triangles().iter().any(near));
        let wide = |t: &str| text(&TEXT, t, &plain).expect("text").bounds().size().x;
        assert!(wide("HH") > 1.9 * wide("H"));
        for wrong in ["", "  "] {
            assert!(text(&TEXT, wrong, &[]).is_err(), "{wrong}");
        }
    }

    #[test]
    fn test_text_goes_over_and_under_a_circle() {
        let radii = |along: f64| {
            let changes = [("along", along), ("bolder", 0.0)];
            let mesh = text(&TEXT, "HEHEHE", &changes).expect("text");
            let all = mesh.triangles().iter().flatten().map(|p| p.x.hypot(p.y));
            let far = all.clone().fold(0.0, f32::max);
            (all.fold(f32::MAX, f32::min), far, mesh.bounds().center().y)
        };
        let (near, far, up) = radii(1.0);
        assert!((29.9..30.3).contains(&near) && (39.9..41.0).contains(&far) && up > 0.0);
        let (near, far, up) = radii(2.0);
        assert!((19.9..20.3).contains(&near) && (29.9..31.0).contains(&far) && up < 0.0);
        assert!(text(&TEXT, &"H".repeat(40), &[("along", 1.0)]).is_err());
    }

    /// The volume and the size of a text in this font.
    fn in_font(family: &str, changes: &[(&str, f64)]) -> (f64, crate::geometry::Vec3) {
        let mut values = Values::new(&TEXT);
        values.set_family(family);
        changes.iter().for_each(|(key, v)| values.set(key, *v));
        let mesh = (TEXT.build)(&values).expect("a text");
        let solid = Solid::from_mesh(&mesh).expect("a closed solid");
        (solid.volume(), mesh.bounds().size())
    }

    #[test]
    fn test_a_missing_family_uses_the_built_in_font() {
        let mut values = Values::new(&TEXT);
        values.set_family("No Such Font");
        assert_eq!(values.family(), "No Such Font");
        let slanted = [("bold", 1.0), ("italic", 1.0)];
        assert_eq!(in_font("No Such Font", &slanted), in_font("", &[]));
    }

    #[test]
    fn test_two_lines() {
        let plain = [("bolder", 0.0)];
        let made = |t: &str| {
            let mesh = text(&TEXT, t, &plain).expect("text");
            let solid = Solid::from_mesh(&mesh).expect("a closed solid");
            (solid.volume(), mesh.bounds().size())
        };
        let (one, two) = (made("A"), made("A\nA"));
        assert!((two.1.y - one.1.y - 14.0).abs() < 0.01, "{two:?}");
        assert!((two.0 / one.0 - 2.0).abs() < 1e-6);
        // Lines from Windows, with an empty one between, and spaces that would shift them.
        let three = made("A \r\n\r\n  A\n");
        assert!((three.1.y - one.1.y - 28.0).abs() < 0.01, "{three:?}");
        assert!((three.1.x - one.1.x).abs() < 1e-4);
        assert!(text(&NAME_TAG, "Kai\nTak", &[]).is_ok());
    }

    #[test]
    fn test_lines_round_a_circle_are_refused() {
        for along in [1.0, 2.0] {
            let made = text(&TEXT, "a\nb", &[("along", along)]);
            assert!(made.is_err_and(|why| why.contains("one line")));
            assert!(text(&TEXT, "a\n", &[("along", along)]).is_ok());
        }
    }

    #[test]
    fn test_a_letter_keeps_all_its_pieces_whichever_way_they_are_drawn() {
        let square = |x: f64, half: f64| {
            corners(&[
                (x - half, -half),
                (x + half, -half),
                (x + half, half),
                (x - half, half),
            ])
        };
        let back = |line: Vec<Vec2>| line.into_iter().rev().collect::<Vec<_>>();
        // An o: a square with a hole that goes the other way. Beside it a dot.
        for drawn in [
            vec![square(0.0, 2.0), back(square(0.0, 1.0)), square(5.0, 0.5)],
            vec![back(square(0.0, 2.0)), square(0.0, 1.0), square(5.0, 0.5)],
        ] {
            let area = Section::filled(&all_pieces(&drawn)).area();
            assert!((area - 13.0).abs() < 1e-6, "{area}");
        }
    }

    #[test]
    fn test_a_letter_the_font_lacks_is_a_box_and_told_of() {
        let mut values = Values::new(&TEXT);
        // Thai, which the program's own fonts lack.
        values.set_text("a\u{e01}\tb\u{e01}\u{e02}");
        assert!((TEXT.build)(&values).is_ok());
        assert_eq!(
            font_problem(&values),
            Some("Not in this font: \u{e01} \u{e02}".into())
        );
        values.set_text("\u{e01}");
        values.set("bolder", 0.0);
        let mesh = (TEXT.build)(&values).expect("a box");
        assert!((mesh.bounds().size().y - 10.0).abs() < 1e-3);
        values.set_text("plain");
        assert_eq!(font_problem(&values), None);
        // Signs that show nothing, as often come along with copied text.
        let plain = (TEXT.build)(&values).expect("a text").bounds();
        values.set_text("pl\u{200b}ain\u{fe0f}\u{2060}");
        assert_eq!(font_problem(&values), None);
        let copied = (TEXT.build)(&values).expect("a text").bounds();
        assert!((copied.size() - plain.size()).length() < 1e-3);
        values.set_family("No Such Font");
        let why = font_problem(&values).expect("a problem");
        assert!(why.contains("not installed here"));
    }

    #[test]
    fn test_a_text_in_a_missing_font_always_fits_its_circle() {
        let mut values = Values::new(&TEXT);
        values.set_text(&"H".repeat(40));
        values.set("along", 1.0);
        assert!((TEXT.build)(&values).is_err());
        // Its own font may be narrower, and the design has to open without it.
        values.set_family("No Such Font");
        assert!((TEXT.build)(&values).is_ok());
    }

    #[test]
    fn test_every_installed_family_gives_a_solid_or_a_reason() {
        for family in fonts::families().iter().take(5) {
            for bold in [0.0, 1.0] {
                let mut values = Values::new(&TEXT);
                values.set_family(family);
                values.set("bold", bold);
                values.set("italic", 1.0);
                match (TEXT.build)(&values) {
                    Ok(mesh) => assert!(Solid::from_mesh(&mesh).is_ok(), "{family}"),
                    Err(why) => assert!(!why.is_empty()),
                }
            }
        }
    }

    #[test]
    fn test_a_name_tag_holds_its_letters() {
        let tag = |letters: f64| text(&NAME_TAG, "Kai", &[("letters", letters)]).expect("a tag");
        let (raised, cut) = (tag(0.0).bounds().size(), tag(1.0).bounds().size());
        assert!((raised.z - 3.0).abs() < 1e-4 && (cut.z - 2.0).abs() < 1e-4);
        assert!((raised.x - cut.x).abs() < 1e-4);
        assert!(text(&NAME_TAG, "Kai", &[("letters", 1.0), ("depth", 1.9)]).is_err());
    }
}

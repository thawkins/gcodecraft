//! Writing as solids: text in lines or around a circle, and name tags. The letters come
//! from the fonts that the window itself uses, or from an installed one.

use super::super::fonts;
use super::super::kernel::Kernel;
use super::super::section::Section;
use super::super::sketch::Vec2;
use super::plates::tag;
use super::shaping::raised;
use super::{mm, Field, Sort, Values, What};
use crate::model::Mesh;
use skrifa::instance::{LocationRef, Size};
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

/// The outlines of a letter, turned round if needed to go anticlockwise around material:
/// one kind of font draws them that way, another clockwise.
fn anticlockwise(mut outlines: Vec<Vec<Vec2>>) -> Vec<Vec<Vec2>> {
    let twice_the_area = |line: &Vec<Vec2>| -> f64 {
        let ends = line.iter().zip(line.iter().cycle().skip(1));
        ends.map(|(a, b)| a.x * b.y - a.y * b.x).sum()
    };
    // Holes go the other way, and are smaller than what is around them.
    if outlines.iter().map(twice_the_area).sum::<f64>() < 0.0 {
        outlines.iter_mut().for_each(|line| line.reverse());
    }
    outlines
}

/// The letters of a line of text in a row, `height` mm for a capital letter.
fn letters(v: &Values, text: &str) -> Result<Vec<Letter>, String> {
    let (bold, italic) = (v.get("bold") > 0.0, v.get("italic") > 0.0);
    let installed = Some(v.family()).filter(|name| !name.is_empty());
    let installed = installed.and_then(|name| fonts::data(name, bold, italic));
    let (bytes, face) = match (&installed, v.get("font") as u32) {
        (Some((bytes, face)), _) => (bytes.as_slice(), *face),
        (None, 0) => (epaint_default_fonts::UBUNTU_LIGHT, 0),
        (None, _) => (epaint_default_fonts::HACK_REGULAR, 0),
    };
    let font = FontRef::from_index(bytes, face);
    let font = font.map_err(|e| format!("The font can't be read: {e}"))?;
    // Some fonts have all their weights in one, and some their slant too.
    let style = [
        ("wght", if bold { 700.0 } else { 400.0 }),
        ("ital", if italic { 1.0 } else { 0.0 }),
        ("slnt", if italic { -10.0 } else { 0.0 }),
    ];
    let place = font.axes().location(style);
    // In the font's own units.
    let (size, place) = (Size::unscaled(), LocationRef::from(&place));
    let metrics = font.metrics(size, place);
    let capital = metrics.cap_height.filter(|high| *high > 0.0);
    let capital = capital.unwrap_or(0.7 * f32::from(metrics.units_per_em));
    let scale = v.get("height") / f64::from(capital);
    let (outlines, widths) = (font.outline_glyphs(), font.glyph_metrics(size, place));
    let mut x = 0.0;
    let mut row = Vec::new();
    for letter in text.chars() {
        let id = font.charmap().map(letter);
        let id = id.ok_or_else(|| format!("This font has no \"{letter}\"."))?;
        let wide = f64::from(widths.advance_width(id).unwrap_or_default());
        let mut pen = Pen::default();
        if let Some(outline) = outlines.get(id) {
            let settings = DrawSettings::unhinted(size, place);
            let drawn = outline.draw(settings, &mut pen);
            drawn.map_err(|e| format!("\"{letter}\" can't be drawn: {e}"))?;
        }
        let put = |p: Vec2| Vec2::new(p.x - wide / 2.0, p.y) * scale;
        let around = |line: Vec<Vec2>| line.into_iter().map(put).collect();
        let outlines = anticlockwise(pen.outlines).into_iter().map(around);
        row.push(((x + wide / 2.0) * scale, outlines.collect()));
        x += wide;
    }
    // The middle of the line is at 0.
    let half = x * scale / 2.0;
    row.iter_mut().for_each(|(at, _)| *at -= half);
    Ok(row)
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
        for (at, letter) in letters(v, row)? {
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
            let row = letters(v, row)?;
            let long = row.last().map_or(0.0, |(at, _)| *at) * 2.0;
            if long > TAU * radius {
                return Err("The text is too long for this circle.".into());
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
    use super::super::shaping::{corners, Solid};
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
        assert!(!o.triangles.iter().any(near));
        let wide = |t: &str| text(&TEXT, t, &plain).expect("text").bounds().size().x;
        assert!(wide("HH") > 1.9 * wide("H"));
        for wrong in ["", "  ", "\u{e01}"] {
            assert!(text(&TEXT, wrong, &[]).is_err(), "{wrong}");
        }
    }

    #[test]
    fn test_text_goes_over_and_under_a_circle() {
        let radii = |along: f64| {
            let changes = [("along", along), ("bolder", 0.0)];
            let mesh = text(&TEXT, "HEHEHE", &changes).expect("text");
            let all = mesh.triangles.iter().flatten().map(|p| p.x.hypot(p.y));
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
    fn test_letters_go_anticlockwise_whichever_way_the_font_draws_them() {
        let square =
            |half: f64| corners(&[(-half, -half), (half, -half), (half, half), (-half, half)]);
        let back = |line: Vec<Vec2>| line.into_iter().rev().collect::<Vec<_>>();
        // An o: a square with a hole that goes the other way.
        let postscript = vec![square(2.0), back(square(1.0))];
        let true_type = vec![back(square(2.0)), square(1.0)];
        for drawn in [postscript, true_type] {
            let area = Section::filled(&anticlockwise(drawn)).area();
            assert!((area - 12.0).abs() < 1e-6, "{area}");
        }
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

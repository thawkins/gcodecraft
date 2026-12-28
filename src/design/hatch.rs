//! Parallel lines that fill the closed areas of a sketch.

use super::kernel::{Kernel, RustManifold};
use super::primitive::{within, MAX_SIZE_MM, MIN_SIZE_MM};
use super::section::Section;
use super::sketch::{Sketch, Vec2};
use super::solid::signed_size;
use crate::geometry::Vec3;
use crate::model::Mesh;

/// The most lines a hatch can have.
const MOST_LINES: f64 = 2000.0;
const MM_PER_INCH: f32 = 25.4;
/// The widest and the densest spacing, in lines per inch.
pub const PER_INCH: [f32; 2] = [MM_PER_INCH / MAX_SIZE_MM, MM_PER_INCH / MIN_SIZE_MM];

/// How a sketch is filled with lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hatch {
    /// How far the lines rise from the sheet in mm, or go down when it is negative.
    pub height: f32,
    /// How wide each line is, in mm.
    pub line: f32,
    /// How many lines there are to an inch.
    pub per_inch: f32,
    /// Whether the lines go along the sheet's Y instead of its X.
    pub upright: bool,
}

impl Default for Hatch {
    fn default() -> Self {
        const LINE: f32 = 0.8;
        Self {
            height: 0.6,
            line: LINE,
            per_inch: MM_PER_INCH / (2.0 * LINE),
            upright: false,
        }
    }
}

impl Hatch {
    /// From the middle of a line to the middle of the next, in mm.
    pub fn spacing(&self) -> f32 {
        MM_PER_INCH / self.per_inch
    }

    /// Brings its numbers into their allowed ranges.
    pub(super) fn clamp(&mut self) {
        let new = Self::default();
        self.height = signed_size(self.height, MAX_SIZE_MM, MIN_SIZE_MM);
        self.line = within(self.line, MIN_SIZE_MM, MAX_SIZE_MM, new.line);
        self.per_inch = within(self.per_inch, PER_INCH[0], PER_INCH[1], new.per_inch);
    }

    /// Whether `clamp` would change its lines.
    pub(super) fn is_out_of_range(&self) -> bool {
        let mut clamped = *self;
        clamped.clamp();
        let far = |a: f32, b: f32| (a - b).abs() > 1e-3 * b;
        far(self.line, clamped.line) || far(self.per_inch, clamped.per_inch)
    }

    /// The hatch whose lines are as wide and as far apart as these are once the sheet is
    /// stretched by these factors. The height stays.
    pub(super) fn stretched(self, by: Vec3) -> Self {
        let across = if self.upright { by.x } else { by.y };
        Self {
            line: self.line * across,
            per_inch: self.per_inch / across,
            ..self
        }
    }

    /// The lines in the closed areas of a sketch, on the sheet it was drawn on, or the
    /// reason why there can be none.
    pub(super) fn mesh(&self, sketch: &Sketch) -> Result<Mesh, String> {
        let (line, spacing) = (f64::from(self.line), f64::from(self.spacing()));
        if spacing - line < f64::from(MIN_SIZE_MM) {
            return Err(
                "The lines are as wide as they are apart. Make them narrower, or fewer to an inch."
                    .into(),
            );
        }
        let mut outlines = Vec::new();
        for area in sketch.profiles()? {
            outlines.push(going(sketch.corners(&area.outer), true));
            let holes = area.holes.iter();
            outlines.extend(holes.map(|hole| going(sketch.corners(hole), false)));
        }
        let area = Section::filled(&outlines);
        let lines = self.lines(area.bounds(), line, spacing)?;
        let filled = area.common(&Section::filled(&lines));
        if filled.area() <= 0.0 {
            return Err("No line meets the outline. Put more of them to an inch.".into());
        }
        let height = f64::from(self.height);
        let solid = RustManifold::raised(&filled, height.abs());
        Ok(solid.moved(0.0, 0.0, height.min(0.0)).to_mesh())
    }

    /// Lines across this whole box, with as much room left before the first one as after
    /// the last. That way the mirror image of a hatch is the hatch of the mirror image.
    fn lines(
        &self,
        (low, high): (Vec2, Vec2),
        line: f64,
        spacing: f64,
    ) -> Result<Vec<Vec<Vec2>>, String> {
        /// How far they go past the box, so that no end lies on an edge of the area.
        const PAST_MM: f64 = 1.0;
        let turned = |p: Vec2| match self.upright {
            true => Vec2::new(p.y, p.x),
            false => p,
        };
        let (low, high) = (turned(low), turned(high));
        let room = high.y - low.y;
        let gaps = ((room - line) / spacing + 1e-6).floor().max(0.0);
        if gaps + 1.0 > MOST_LINES {
            return Err(format!(
                "That takes {:.0} lines, and a hatch has at most {MOST_LINES} lines. Put fewer of \
                 them to an inch.",
                gaps + 1.0
            ));
        }
        let first = low.y + (room - gaps * spacing - line) / 2.0;
        let one = |i: u32| {
            let from = first + f64::from(i) * spacing;
            let (left, right) = (low.x - PAST_MM, high.x + PAST_MM);
            let corners = [
                (left, from),
                (right, from),
                (right, from + line),
                (left, from + line),
            ];
            going(corners.map(|(x, y)| turned(Vec2::new(x, y))).to_vec(), true)
        };
        Ok((0..=gaps as u32).map(one).collect())
    }
}

/// The outline going anticlockwise, or clockwise.
fn going(mut outline: Vec<Vec2>, anticlockwise: bool) -> Vec<Vec2> {
    let next = outline.iter().cycle().skip(1);
    let twice: f64 = outline.iter().zip(next).map(|(a, b)| a.cross(*b)).sum();
    if (twice > 0.0) != anticlockwise {
        outline.reverse();
    }
    outline
}

#[cfg(test)]
mod tests {
    use super::super::body::BodyKind;
    use super::super::sketch::{Form, Sketch, Vec2};
    use super::super::solid::Making;
    use super::super::{file, BodyId, Design, SketchId};
    use super::*;
    use crate::geometry::Vec3;

    const LINES: Hatch = Hatch {
        height: 0.5,
        line: 1.0,
        per_inch: 12.7,
        upright: false,
    };

    fn draw(design: &mut Design, lines: impl Fn(&mut Sketch)) -> SketchId {
        let mut sketch = design.blank_sketch();
        lines(&mut sketch);
        let id = sketch.id;
        design.put_sketch(sketch);
        id
    }

    fn rectangle(x: f64, y: f64) -> impl Fn(&mut Sketch) {
        move |s| {
            s.add_rectangle(Vec2::new(0.0, 0.0), Vec2::new(x, y));
        }
    }

    fn circle(sketch: &mut Sketch, radius: f64) {
        let middle = sketch.point(Vec2::new(0.0, 0.0));
        sketch.add(Form::Circle { middle, radius });
    }

    fn hatched(lines: impl Fn(&mut Sketch), hatch: Hatch) -> Result<(Design, BodyId), String> {
        let mut design = Design::default();
        let sketch = draw(&mut design, lines);
        let id = design.hatch(sketch, hatch)?;
        assert!(design.sketches.is_empty(), "it goes into the body");
        Ok((design, id))
    }

    /// How much of the sheet is covered.
    fn area(design: &Design, id: BodyId) -> f64 {
        let body = design.body(id).expect("a body");
        let solid = body.solid().expect("a closed solid");
        solid.volume() / f64::from(body.kind.size().z)
    }

    fn seen(design: &Design, id: BodyId) -> Hatch {
        let BodyKind::Sketch(solid) = &design.body(id).expect("a body").kind else {
            panic!("not made from a sketch");
        };
        let Making::Hatch(hatch) = solid.seen_making() else {
            panic!("no hatch");
        };
        hatch
    }

    #[test]
    fn test_hatch_fills_a_square() {
        let (design, id) = hatched(rectangle(20.0, 20.0), LINES).expect("a hatch");
        let covered = area(&design, id);
        assert!((covered / 200.0 - 1.0).abs() < 0.05, "{covered}");
        let body = design.body(id).expect("a body");
        assert_eq!(body.kind.label(), "Hatch");
        let around = body.bounds();
        assert!(around.min.x > -1e-3 && around.min.y > -1e-3);
        assert!(around.max.x < 20.001 && around.max.y < 20.001);
        assert!(around.min.z.abs() < 1e-5 && (around.max.z - 0.5).abs() < 1e-5);
        // Grooves go down from the sheet.
        let down = Hatch {
            height: -0.5,
            ..LINES
        };
        let (design, id) = hatched(rectangle(20.0, 20.0), down).expect("a hatch");
        let around = design.body(id).expect("a body").bounds();
        assert!((around.min.z + 0.5).abs() < 1e-5 && around.max.z.abs() < 1e-5);
    }

    #[test]
    fn test_hatch_leaves_holes_empty() {
        let ring = |s: &mut Sketch| {
            circle(s, 10.0);
            circle(s, 6.0);
            circle(s, 2.0);
        };
        let (design, id) = hatched(ring, LINES).expect("a hatch");
        let mesh = design.body(id).expect("a body").placed_mesh();
        let far = |p: Vec3| p.x.hypot(p.y);
        let mut inside = 0;
        for [a, b, c] in mesh.triangles() {
            let middle = far((*a + *b + *c) * (1.0 / 3.0));
            assert!(!(2.05..5.9).contains(&middle) && middle < 10.01, "{middle}");
            inside += usize::from(middle < 2.05);
        }
        assert!(inside > 0, "what lies in the hole is filled again");
        let half = std::f64::consts::PI * (100.0 - 36.0 + 4.0) / 2.0;
        let covered = area(&design, id);
        assert!((covered / half - 1.0).abs() < 0.05, "{covered} {half}");
    }

    #[test]
    fn test_hatch_direction() {
        for upright in [false, true] {
            // Two lines, with a gap between them.
            let hatch = Hatch { upright, ..LINES };
            let (design, id) = hatched(rectangle(3.0, 3.0), hatch).expect("a hatch");
            let mesh = design.body(id).expect("a body").placed_mesh();
            let on_gap = mesh.triangles().iter().any(|t| {
                let across = t.map(|p| if upright { p.x } else { p.y });
                across.iter().any(|v| *v < 1.4) && across.iter().any(|v| *v > 1.6)
            });
            assert!(!on_gap, "upright {upright}");
            let along = line_length(mesh.triangles(), upright);
            assert!((along - 3.0).abs() < 1e-3, "upright {upright}: {along}");
        }
    }

    /// How long the lines are.
    fn line_length(triangles: &[crate::model::Triangle], upright: bool) -> f32 {
        let along = triangles.iter().flatten();
        let along = along.map(|p| if upright { p.y } else { p.x });
        let (low, high) = along.fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)));
        high - low
    }

    #[test]
    fn test_hatch_limits() {
        let made = |x: f64, change: &dyn Fn(&mut Hatch)| {
            let mut hatch = LINES;
            change(&mut hatch);
            hatched(rectangle(10.0, x), hatch).map(|_| ())
        };
        let why = |r: Result<(), String>| r.expect_err("refused");
        assert!(why(made(10.0, &|h| h.line = 2.0)).contains("wide"));
        assert!(why(made(10.0, &|h| h.line = 3.0)).contains("wide"));
        // One mm from line to line.
        let fine = |h: &mut Hatch| (h.line, h.per_inch) = (0.4, 25.4);
        assert!(why(made(2010.0, &fine)).contains("2000 lines"));
        made(1999.0, &fine).expect("just few enough");
        // Numbers out of a damaged file.
        for bad in [f32::NAN, f32::INFINITY, -1.0, 0.0] {
            let mut design = Design::default();
            let sketch = draw(&mut design, rectangle(10.0, 10.0));
            let bad = Hatch {
                height: bad,
                line: bad,
                per_inch: bad,
                upright: true,
            };
            if let Ok(id) = design.hatch(sketch, bad) {
                assert!(area(&design, id).is_finite());
            }
        }
    }

    #[test]
    fn test_hatch_of_an_open_line_is_refused() {
        let open = |s: &mut Sketch| {
            s.add_path(&[Vec2::new(0.0, 0.0), Vec2::new(9.0, 4.0)], false);
        };
        let mut design = Design::default();
        let sketch = draw(&mut design, open);
        let plain = design.extrude(sketch, 1.0, false).expect_err("refused");
        assert_eq!(design.hatch(sketch, LINES), Err(plain));
        assert_eq!(design.sketches.len(), 1);
    }

    #[test]
    fn test_a_hatch_follows_its_sketch_and_file() {
        let (mut design, id) = hatched(rectangle(20.0, 20.0), LINES).expect("a hatch");
        let sketch = design.edit_sketch_of(id).expect("its sketch");
        let mut wider = design.sketches[0].clone();
        assert_eq!(wider.id, sketch);
        for p in &mut wider.points {
            p.x *= 2.0;
        }
        design.put_sketch(wider);
        design.follow_sketch(sketch).expect("a wider hatch");
        design.put_sketches_away();
        assert!((area(&design, id) / 400.0 - 1.0).abs() < 0.05);
        let back = file::from_json(&file::to_json(&design)).expect("a design");
        assert_eq!(file::to_json(&back), file::to_json(&design));
        assert_eq!(seen(&back, id), LINES);
        assert!((area(&back, id) - area(&design, id)).abs() < 1e-3);
    }

    #[test]
    fn test_a_stretched_hatch_shows_and_keeps_its_true_numbers() {
        let (mut design, id) = hatched(rectangle(20.0, 20.0), LINES).expect("a hatch");
        let near = |a: Hatch, b: Hatch| {
            let far = [
                a.height - b.height,
                a.line - b.line,
                a.per_inch - b.per_inch,
            ];
            assert!(far.iter().all(|d| d.abs() < 1e-3), "{a:?} {b:?}");
            assert_eq!(a.upright, b.upright);
        };
        let body = design.body_mut(id).expect("a body");
        let size = body.kind.size();
        body.resize(Vec3::new(size.x * 3.0, size.y * 2.0, 0.8));
        // The lines lie along X, so only Y makes them wider.
        let wide = Hatch {
            height: 0.8,
            line: 2.0,
            per_inch: 6.35,
            upright: false,
        };
        near(seen(&design, id), wide);
        let turned = Hatch {
            upright: true,
            line: 1.5,
            ..wide
        };
        let body = design.body_mut(id).expect("a body");
        body.set_making(Making::Hatch(turned)).expect("a hatch");
        near(seen(&design, id), turned);
        // 1.5 mm of every 4 mm are covered.
        let covered = area(&design, id);
        assert!(
            (covered / (60.0 * 40.0 * 0.375) - 1.0).abs() < 0.06,
            "{covered}"
        );
        // Scaled alike and laid out as a sketch, the lines stay as they are.
        let body = design.body_mut(id).expect("a body");
        body.kind = {
            let (small, id) = hatched(rectangle(20.0, 20.0), LINES).expect("a hatch");
            small.body(id).expect("a body").kind.clone()
        };
        let size = body.kind.size() * 2.0;
        body.resize(Vec3::new(size.x, size.y, 0.5));
        let before = area(&design, id);
        let big = seen(&design, id);
        design.edit_sketch_of(id).expect("its sketch");
        near(seen(&design, id), big);
        assert!((area(&design, id) / before - 1.0).abs() < 1e-2);
    }

    #[test]
    fn test_lines_too_narrow_for_a_stretched_hatch_are_refused() {
        let (mut design, id) = hatched(rectangle(20.0, 20.0), LINES).expect("a hatch");
        let body = design.body_mut(id).expect("the hatch");
        body.resize(Vec3::new(2000.0, 2000.0, 1.0));
        let was = body.kind.clone();
        let mut narrow = LINES;
        (narrow.line, narrow.per_inch) = (0.8, 1.0);
        let why = body
            .set_making(Making::Hatch(narrow))
            .expect_err("too narrow");
        assert!(why.contains("stretched"), "{why}");
        assert!(body.kind == was);
    }

    #[test]
    fn test_a_mirrored_hatch_is_what_its_mirrored_sketch_makes() {
        let corner = |s: &mut Sketch| {
            let at = [(0.0, 0.0), (17.3, 0.0), (0.0, 11.1)].map(|(x, y)| Vec2::new(x, y));
            s.add_path(&at, true);
        };
        for upright in [false, true] {
            let hatch = Hatch { upright, ..LINES };
            let (mut design, id) = hatched(corner, hatch).expect("a hatch");
            let body = design.body_mut(id).expect("a body");
            body.mirror(0, 0.0);
            let (seen, volume) = (body.bounds(), body.solid().expect("closed").volume());
            body.set_making(Making::Hatch(hatch)).expect("a hatch");
            let again = body.bounds();
            assert!((again.min - seen.min).length() + (again.max - seen.max).length() < 1e-3);
            let now = body.solid().expect("closed").volume();
            assert!((now / volume - 1.0).abs() < 1e-4, "{now} {volume}");
        }
    }

    #[test]
    fn test_a_hatch_is_not_rounded_until_it_is_made_exact() {
        let (mut design, id) = hatched(rectangle(5.0, 5.0), LINES).expect("a hatch");
        let body = design.body(id).expect("a body");
        assert!(body.kind.is_inexact());
        let mut rounded = body.clone();
        rounded.features = vec![super::super::feature::Feature::Fillet {
            radius: 0.1,
            edges: Vec::new(),
        }];
        assert!(rounded.solid().is_err_and(|why| why.contains("Make exact")));
        let before = area(&design, id);
        design.make_exact(id).expect("few faces");
        assert!(!design.body(id).expect("a body").kind.is_inexact());
        assert!((area(&design, id) - before).abs() < 1e-2);
    }
}

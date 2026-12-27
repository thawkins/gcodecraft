//! Moving the edge of a layer's whole area inwards or outwards, for walls, infill areas
//! and brims.
//!
//! The area is moved as one: where two edges meet on the way (a narrow neck, or two holes
//! close to each other) they are joined, and what is left narrower than the move is gone.
//! Moving each loop by itself instead would let loops cross themselves and each other, and
//! throw corners far outside the part.

use super::Polygon;
use crate::design::section::Section;
use crate::design::sketch::Vec2;
use crate::geometry::Point2;

/// Loops smaller than this (mm2) are left out: too small to print.
const LEAST_AREA: f32 = 0.05;
/// How much farther (mm) a wall counts as covering than it does, so that rounding leaves
/// no slivers beside it.
const COVER_MARGIN: f32 = 0.005;

/// The area inside a layer's outlines, or a part of it.
pub(super) struct Area(Section);

impl Area {
    /// The area inside `loops`, anticlockwise round material and clockwise round holes.
    pub(super) fn of(loops: &[Polygon]) -> Self {
        let corner = |p: &Point2| Vec2::new(f64::from(p.x), f64::from(p.y));
        let outline = |l: &Polygon| l.iter().map(corner).collect();
        Self(Section::filled(
            &loops.iter().map(outline).collect::<Vec<_>>(),
        ))
    }

    /// Its loops, going round as in `of`.
    pub(super) fn loops(&self) -> Vec<Polygon> {
        let corner = |p: &Vec2| Point2::new(p.x as f32, p.y as f32);
        let outlines = self.0.outlines();
        outlines
            .iter()
            .map(|l| l.iter().map(corner).collect::<Polygon>())
            .filter(|l| super::area(l).abs() > LEAST_AREA)
            .collect()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The area with its edge moved `by` mm into the material, or outwards when `by` is
    /// negative.
    pub(super) fn inset(&self, by: f32) -> Self {
        Self(self.0.grown_sharp(-f64::from(by)))
    }

    /// Where the area is too narrow for a line `width` wide along its edge.
    pub(super) fn too_narrow_for(&self, width: f32) -> Vec<Self> {
        let half = width * 0.5;
        let covered = self.inset(half).inset(-half - COVER_MARGIN);
        let left = self.0.without(&covered.0);
        left.pieces().into_iter().map(Self).collect()
    }

    /// The area drawn in by `by` mm. Separate parts too small for that stay as they are.
    pub(super) fn drawn_in(&self, by: f32) -> Self {
        let parts = self.0.pieces().into_iter().map(|part| {
            let part = Self(part);
            let smaller = part.inset(by);
            if smaller.is_empty() {
                part.0
            } else {
                smaller.0
            }
        });
        Self(Section::all_of(&parts.collect::<Vec<_>>()))
    }

    /// The area with each hole `by` mm larger all round. What stands in a hole stays.
    pub(super) fn with_larger_holes(&self, by: f32) -> Self {
        let holes = self.loops().into_iter().filter(|l| super::area(l) < 0.0);
        let rims = holes.map(|mut hole| {
            hole.reverse();
            let hole = Self::of(&[hole]);
            hole.inset(-by).0.without(&hole.0)
        });
        Self(self.0.without(&Section::all_of(&rims.collect::<Vec<_>>())))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        adhesion_paths, distance_to_loop, gap_fill_paths, layer_outline, orient_by_nesting, slice,
        wall_paths, PathKind, SliceResult, ToolPath,
    };
    use super::*;
    use crate::design::parts::{Values, SORTS};
    use crate::design::relief::{self, Relief, Settings};
    use crate::geometry::Point2;
    use crate::gyroid::AreaTest;
    use crate::model::Triangle;
    use crate::profiles::{Adhesion, InfillPattern, PrintSettings, SolidPattern};
    use std::sync::Arc;

    const LW: f32 = 0.42;

    /// A picture relief with soft shapes, hard edges and fine grain, like a photo's.
    fn photo_relief() -> Vec<Triangle> {
        let picture = relief::tests::picture(60, 60, |x, y| {
            let (u, v) = (x as f32 / 60.0, y as f32 / 60.0);
            let face = 70.0 * ((u * 9.0).sin() * (v * 7.0).cos() + 1.0);
            let beam = if (u + v - 1.0).abs() < 0.05 {
                90.0
            } else {
                0.0
            };
            // A fixed scramble of the pixel's place.
            let grain = (x * 7919 + y * 104_729 + x * y * 31) % 97;
            (face + beam + grain as f32 * 0.25) as u8
        });
        let settings = Settings {
            x: 24.0,
            ppi: 63.5,
            ..Settings::default()
        };
        let mesh = Relief::of(Arc::new(picture), settings).mesh();
        let foot = mesh.bounds().min.z;
        let up = |t: &Triangle| t.map(|v| crate::geometry::Vec3 { z: v.z - foot, ..v });
        mesh.triangles().iter().map(up).collect()
    }

    /// A round base with letters cut out of it that nearly touch.
    fn close_letters() -> Vec<Polygon> {
        let sort = SORTS.iter().find(|s| s.id == "text").expect("text");
        let mut text = Values::new(sort);
        text.set_text("Alan");
        let letters = text.outline().expect("letters");
        let to_f32 = |l: &Vec<crate::design::sketch::Vec2>| -> Polygon {
            l.iter()
                .map(|p| Point2::new(p.x as f32, p.y as f32))
                .collect()
        };
        let mut loops: Vec<Polygon> = letters.iter().map(to_f32).collect();
        let far = loops.iter().flatten().map(|p| p.x.hypot(p.y));
        let radius = far.fold(0.0, f32::max) + 3.0;
        let round = (0..90).map(|i| (i as f32 * 4.0).to_radians().sin_cos());
        loops.push(
            round
                .map(|(s, c)| Point2::new(radius * c, radius * s))
                .collect(),
        );
        orient_by_nesting(loops)
    }

    /// The straight pieces of `paths`.
    fn pieces(paths: &[&ToolPath]) -> Vec<(Point2, Point2)> {
        let mut out = Vec::new();
        for p in paths {
            out.extend(p.points.windows(2).map(|w| (w[0], w[1])));
            if p.closed {
                out.push((p.points[p.points.len() - 1], p.points[0]));
            }
        }
        out
    }

    /// How many pairs of `pieces` cross each other in their middles.
    fn crossings(pieces: &[(Point2, Point2)]) -> usize {
        let side =
            |a: Point2, b: Point2, p: Point2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
        let mut sorted: Vec<_> = pieces.to_vec();
        sorted.sort_by(|a, b| a.0.x.min(a.1.x).total_cmp(&b.0.x.min(b.1.x)));
        let mut count = 0;
        for (i, &(a, b)) in sorted.iter().enumerate() {
            for &(c, d) in &sorted[i + 1..] {
                if c.x.min(d.x) > a.x.max(b.x) {
                    break;
                }
                let (e, f) = (side(a, b, c), side(a, b, d));
                let (g, h) = (side(c, d, a), side(c, d, b));
                let clear = [e, f, g, h].iter().all(|v| v.abs() > 1e-4);
                count += usize::from(clear && (e > 0.0) != (f > 0.0) && (g > 0.0) != (h > 0.0));
            }
        }
        count
    }

    /// The farthest that the middle of any line of `paths` is outside `outline`, in mm.
    fn sticks_out(outline: &[Polygon], paths: &[&ToolPath]) -> f32 {
        let area = AreaTest::new(outline);
        let mut most = 0.0f32;
        for (a, b) in pieces(paths) {
            let steps = (a.distance(b) / 0.2).ceil().max(1.0) as usize;
            for k in 0..=steps {
                let t = k as f32 / steps as f32;
                let p = Point2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
                if !area.contains(p) {
                    let near = outline.iter().map(|l| distance_to_loop(p, l));
                    most = most.max(near.fold(f32::MAX, f32::min));
                }
            }
        }
        most
    }

    fn is_solid(p: &&ToolPath) -> bool {
        matches!(
            p.kind,
            PathKind::OuterWall
                | PathKind::InnerWall
                | PathKind::GapFill
                | PathKind::TopSurface
                | PathKind::SolidInfill
        )
    }

    /// Fails unless every line of the model is inside it, and no walls or solid lines cross.
    fn assert_clean(tris: &[Triangle], r: &SliceResult) {
        for (i, layer) in r.layers.iter().enumerate() {
            let outline = layer_outline(tris, layer.z - layer.height / 2.0);
            let model: Vec<&ToolPath> = layer
                .paths
                .iter()
                .filter(|p| p.kind != PathKind::Skirt)
                .collect();
            let out = sticks_out(&outline, &model);
            assert!(out < 0.03, "layer {i}: a line is {out} mm outside");
            let solid: Vec<&ToolPath> = model.into_iter().filter(is_solid).collect();
            assert_eq!(crossings(&pieces(&solid)), 0, "layer {i}: lines cross");
        }
    }

    #[test]
    fn test_a_picture_relief_has_no_lines_outside_it_and_no_crossing_walls() {
        let tris = photo_relief();
        let settings = PrintSettings {
            layer_height: 0.24,
            walls: 3,
            infill_percent: 25.0,
            infill_pattern: InfillPattern::Gyroid,
            elephant_foot: 0.0,
            ..PrintSettings::default()
        };
        for top_pattern in [SolidPattern::Lines, SolidPattern::Concentric] {
            let settings = PrintSettings {
                top_pattern,
                solid_pattern: top_pattern,
                ..settings.clone()
            };
            assert_clean(&tris, &slice(&tris, &settings, LW, &|_| {}));
        }
    }

    #[test]
    fn test_walls_round_close_letters_do_not_cross() {
        let outline = close_letters();
        let walls = wall_paths(&Area::of(&outline), 0, 3, LW, &PrintSettings::default());
        let walls: Vec<&ToolPath> = walls.iter().collect();
        assert_eq!(crossings(&pieces(&walls)), 0);
        assert!(sticks_out(&outline, &walls) < 0.001);
    }

    #[test]
    fn test_brims_of_close_parts_keep_off_each_other_and_the_parts() {
        let letters: Vec<Polygon> = close_letters()
            .into_iter()
            .filter(|l| super::super::area(l) < 0.0)
            .map(|l| l.into_iter().rev().collect())
            .collect();
        let brim = adhesion_paths(&letters, Adhesion::Brim, LW);
        let brim: Vec<&ToolPath> = brim.iter().collect();
        assert!(!brim.is_empty());
        assert_eq!(crossings(&pieces(&brim)), 0);
        let on_parts = brim
            .iter()
            .flat_map(|p| &p.points)
            .filter(|p| letters.iter().any(|l| super::super::contains(l, **p)));
        assert_eq!(on_parts.count(), 0);
    }

    fn block(x0: f32, y0: f32, x1: f32, y1: f32) -> Polygon {
        [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
            .map(|(x, y)| Point2::new(x, y))
            .to_vec()
    }

    #[test]
    fn test_a_neck_too_narrow_for_a_wall_is_filled_with_one_line() {
        // Two blocks joined by a bar 0.35 mm wide: both keep their own walls, and one line
        // as wide as the bar joins them.
        let bar = [
            block(-10.0, -5.0, -4.0, 5.0),
            block(-4.0, -0.175, 4.0, 0.175),
            block(4.0, -5.0, 10.0, 5.0),
        ];
        let area = Area::of(&bar);
        assert_eq!(area.loops().len(), 1, "one part");
        assert_eq!(
            area.inset(LW / 2.0).loops().len(),
            2,
            "a wall round each block"
        );
        let gaps = gap_fill_paths(&area, 2, LW);
        let across: Vec<&ToolPath> = gaps
            .iter()
            .filter(|g| {
                g.points
                    .windows(2)
                    .any(|w| w[0].x.min(w[1].x) < 0.0 && w[0].x.max(w[1].x) > 0.0)
            })
            .collect();
        let long: f32 = gaps
            .iter()
            .flat_map(|g| g.points.windows(2))
            .map(|w| w[0].distance(w[1]))
            .sum();
        assert!(!across.is_empty() && long > 7.0, "{gaps:?}");
        for g in &gaps {
            assert!((g.width.expect("a width") - 0.35).abs() < 0.08, "{g:?}");
            assert!(g.points.iter().all(|p| p.y.abs() < 0.1), "{g:?}");
        }
    }

    #[test]
    fn test_larger_holes_join_and_small_parts_survive_drawing_in() {
        let mut holes = [
            block(-3.0, -1.0, -0.1, 1.0),
            block(0.1, -1.0, 3.0, 1.0),
            // Stands in the first hole.
            block(-2.0, -0.5, -1.0, 0.5),
        ];
        holes[0].reverse();
        holes[1].reverse();
        let mut plate = vec![block(-10.0, -10.0, 10.0, 10.0)];
        plate.extend(holes);
        let grown = Area::of(&plate).with_larger_holes(0.2).loops();
        let areas: Vec<f32> = grown.iter().map(|l| super::super::area(l)).collect();
        assert_eq!(areas.iter().filter(|a| **a < 0.0).count(), 1, "{areas:?}");
        let sum: f32 = areas.iter().sum();
        // 400 less a hole of 6.4 x 2.4 mm, and the block of 1 mm2 in it.
        assert!((sum - (400.0 - 15.36 + 1.0)).abs() < 0.01, "{sum}");

        let two = [block(0.0, 0.0, 10.0, 10.0), block(20.0, 0.0, 20.3, 10.0)];
        let drawn = Area::of(&two).drawn_in(0.2).loops();
        let mut areas: Vec<f32> = drawn.iter().map(|l| super::super::area(l)).collect();
        areas.sort_by(f32::total_cmp);
        assert!((areas[0] - 3.0).abs() < 0.01, "kept as it was: {areas:?}");
        assert!((areas[1] - 9.6 * 9.6).abs() < 0.01, "{areas:?}");
    }
}

//! Small line drawings of the basic shapes, made from the shapes' own meshes.

use super::outline::Edges;
use super::primitive::Primitive;
use crate::geometry::Vec3;
use crate::model::PlacedObject;
use crate::view3d::{Camera, View};
use eframe::egui::{Painter, Pos2, Rect, Stroke, Vec2};

/// The square the lines are first drawn in.
const CANVAS: f32 = 100.0;
/// The part of an icon's square that the drawing fills.
const FILL: f32 = 0.84;

/// A shape's drawing: lines around the middle of a square with sides of 1.
#[derive(Clone, Debug)]
pub struct ShapeIcon(Vec<[Vec2; 2]>);

impl ShapeIcon {
    /// Draws `shape` as seen from the front, a little to the right and from above.
    pub fn of(shape: Primitive) -> Self {
        let camera = Camera {
            yaw: 28.0,
            pitch: 32.0,
            distance: shape.size().length() * 4.0,
            target: Vec3::default(),
        };
        let canvas = Rect::from_min_size(Pos2::ZERO, Vec2::splat(CANVAS));
        let view = View::new(&camera, canvas);
        let mesh = shape.mesh();
        // Lines behind the shape itself, such as the far side of a tube's inside, are left
        // out. The slack keeps lines that lie on the shape.
        let in_sight = |[a, b]: &[Vec3; 2]| {
            let to_line = (*a + *b) * 0.5 - view.eye;
            PlacedObject::face_hit_triangles(mesh.triangles(), view.eye, to_line)
                .is_none_or(|(_, along)| along > 0.99)
        };
        let lines: Vec<[Pos2; 2]> = Edges::of(&mesh)
            .drawing(view.eye)
            .into_iter()
            .filter(in_sight)
            .filter_map(|[a, b]| Some([view.project(a)?.0, view.project(b)?.0]))
            .collect();
        let mut bounds = Rect::NOTHING;
        lines.iter().flatten().for_each(|p| bounds.extend_with(*p));
        let scale = FILL / bounds.width().max(bounds.height());
        let lines = lines
            .into_iter()
            .map(|line| line.map(|p| (p - bounds.center()) * scale))
            .collect();
        Self(lines)
    }

    /// Draws the icon in the middle of `rect`.
    pub fn draw(&self, painter: &Painter, rect: Rect, stroke: Stroke) {
        let side = rect.width().min(rect.height());
        for line in &self.0 {
            painter.line_segment(line.map(|p| rect.center() + p * side), stroke);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_every_shape_has_a_drawing_that_fits_its_square() {
        for shape in Primitive::DEFAULTS {
            let icon = ShapeIcon::of(shape);
            let points = || icon.0.iter().flatten();
            assert!(icon.0.len() >= 5, "{shape:?}");
            let widest = points().fold(0.0f32, |m, p| m.max(p.x.abs()).max(p.y.abs()));
            assert!((widest - FILL / 2.0).abs() < 1e-3, "{shape:?}: {widest}");
        }
    }

    #[test]
    fn test_a_box_is_drawn_with_its_nine_visible_edges() {
        assert_eq!(ShapeIcon::of(Primitive::DEFAULTS[0]).0.len(), 9);
    }
}

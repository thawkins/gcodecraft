//! Line icons for the selection tool strip (Move, Scale, Rotate, Face, Workplane, Align, Measure), drawn with the
//! painter so they stay sharp at any size and need no image files. Original drawings using
//! common symbols: a four-way arrow, a small box growing into a large one, a curved arrow,
//! a tilted face with an arrow down to a plate line, a sheet of squares, two boxes
//! meeting at a line, and a ruler.

use crate::gizmo::Tool;
use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, Vec2};

/// Draws `tool`'s icon centred in `rect`.
pub fn draw(painter: &egui::Painter, rect: Rect, tool: Tool, color: Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let stroke = Stroke::new((s * 0.06).max(1.5), color);
    let head = s * 0.16;
    match tool {
        Tool::Move => {
            let l = s * 0.36;
            for d in [
                Vec2::new(1.0, 0.0),
                Vec2::new(-1.0, 0.0),
                Vec2::new(0.0, 1.0),
                Vec2::new(0.0, -1.0),
            ] {
                let tip = c + d * l;
                painter.line_segment([c, tip - d * head * 0.8], stroke);
                arrow_head(painter, tip, d, head, color);
            }
            painter.rect_filled(Rect::from_center_size(c, Vec2::splat(s * 0.14)), 1.0, color);
        }
        Tool::Scale => {
            let outer = Rect::from_center_size(c, Vec2::splat(s * 0.7));
            dashed_rect(painter, outer, stroke);
            let inner = Rect::from_min_size(
                Pos2::new(outer.left(), outer.bottom() - s * 0.32),
                Vec2::splat(s * 0.32),
            );
            painter.rect_stroke(inner, 1.0, stroke, egui::StrokeKind::Middle);
            let from = inner.right_top() + Vec2::new(s * 0.06, -s * 0.06);
            let tip = outer.right_top() + Vec2::new(-s * 0.04, s * 0.04);
            let d = (tip - from).normalized();
            painter.line_segment([from, tip - d * head * 0.8], stroke);
            arrow_head(painter, tip, d, head, color);
        }
        Tool::Rotate => {
            let r = s * 0.3;
            // Three quarters of a circle, opening at the top right, ending in an arrow.
            let (start, end) = (-0.15_f32, -0.15 + 1.5 * std::f32::consts::PI);
            let at = |a: f32| c + Vec2::new(a.cos(), -a.sin()) * r;
            let pts: Vec<Pos2> = (0..=32)
                .map(|i| at(start + (end - start) * i as f32 / 32.0))
                .collect();
            painter.add(Shape::line(pts, stroke));
            // Tangent direction at the end, going the way the arc was drawn (anticlockwise).
            let d = Vec2::new(-end.sin(), -end.cos());
            arrow_head(painter, at(end) + d * head * 0.6, d, head, color);
            painter.circle_filled(c, s * 0.06, color);
        }
        Tool::Face => {
            // A tilted face with an arrow down to the plate line.
            let face = [
                c + Vec2::new(-s * 0.32, -s * 0.12),
                c + Vec2::new(s * 0.08, -s * 0.36),
                c + Vec2::new(s * 0.34, -s * 0.16),
                c + Vec2::new(-s * 0.06, s * 0.08),
            ];
            painter.add(Shape::closed_line(face.to_vec(), stroke));
            let plate = c.y + s * 0.36;
            painter.line_segment(
                [
                    Pos2::new(c.x - s * 0.36, plate),
                    Pos2::new(c.x + s * 0.36, plate),
                ],
                stroke,
            );
            let d = Vec2::new(0.0, 1.0);
            let tip = Pos2::new(c.x + s * 0.02, plate - s * 0.06);
            painter.line_segment(
                [Pos2::new(tip.x, c.y + s * 0.02), tip - d * head * 0.8],
                stroke,
            );
            arrow_head(painter, tip, d, head, color);
        }
        Tool::Edges => {
            // A box corner whose upper edge is rounded, with that edge drawn heavily.
            let at = |x: f32, y: f32| c + Vec2::new(x, y) * s;
            let round: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let a = std::f32::consts::FRAC_PI_2 * i as f32 / 12.0;
                    at(0.02 + 0.3 * a.sin(), -0.02 - 0.3 * a.cos())
                })
                .collect();
            painter.line_segment([at(-0.34, -0.32), round[0]], stroke);
            painter.line_segment([round[12], at(0.32, 0.34)], stroke);
            painter.line_segment([at(-0.34, -0.32), at(-0.34, 0.34)], stroke);
            painter.line_segment([at(-0.34, 0.34), at(0.32, 0.34)], stroke);
            painter.add(Shape::line(round, Stroke::new(stroke.width * 2.0, color)));
        }
        Tool::Sketch => {
            // A pencil on the end of a line it draws.
            let at = |x: f32, y: f32| c + Vec2::new(x, y) * s;
            let tip = at(-0.14, 0.14);
            let pencil = [
                tip,
                at(-0.08, -0.04),
                at(0.24, -0.36),
                at(0.36, -0.24),
                at(0.04, 0.08),
            ];
            painter.add(Shape::closed_line(pencil.to_vec(), stroke));
            painter.line_segment([at(-0.08, -0.04), at(0.04, 0.08)], stroke);
            let drawn = [tip, at(-0.36, 0.14), at(-0.36, 0.36), at(0.34, 0.36)];
            painter.add(Shape::line(drawn.to_vec(), stroke));
        }
        Tool::Draw => {
            // A rectangle with an arrow from the corner where it began to the other one.
            let at = |x: f32, y: f32| c + Vec2::new(x, y) * s;
            let (from, to) = (at(-0.34, -0.26), at(0.34, 0.26));
            painter.rect_stroke(
                Rect::from_two_pos(from, to),
                1.0,
                stroke,
                egui::StrokeKind::Middle,
            );
            painter.circle_filled(from, s * 0.07, color);
            let d = (to - from).normalized();
            let tip = to - d * s * 0.08;
            painter.line_segment([from, tip - d * head * 0.8], stroke);
            arrow_head(painter, tip, d, head, color);
        }
        Tool::Paint => {
            // A drop of paint with a shine in it.
            let at = |x: f32, y: f32| c + Vec2::new(x, y) * s;
            let mut drop = vec![at(0.0, -0.4)];
            drop.extend((0..=20).map(|i| {
                let a = -0.45 + (std::f32::consts::PI + 0.9) * i as f32 / 20.0;
                at(0.27 * a.cos(), 0.1 + 0.27 * a.sin())
            }));
            painter.add(Shape::closed_line(drop, stroke));
            let shine = (0..=8).map(|i| {
                let a = std::f32::consts::FRAC_PI_2 * (1.0 + i as f32 / 8.0);
                at(0.15 * a.cos(), 0.1 + 0.15 * a.sin())
            });
            painter.add(Shape::line(shine.collect(), stroke));
        }
        Tool::Measure => {
            // A ruler from corner to corner, with marks along one side.
            let (along, across) = (Vec2::new(0.72, -0.7) * s, Vec2::new(0.7, 0.72) * s);
            let at = |a: f32, b: f32| c + along * (a - 0.5) * 0.9 + across * (b - 0.5) * 0.36;
            let edge = [at(0.0, 0.0), at(1.0, 0.0), at(1.0, 1.0), at(0.0, 1.0)];
            painter.add(Shape::closed_line(edge.to_vec(), stroke));
            for i in 1..6 {
                let (a, deep) = (i as f32 / 6.0, if i % 2 == 0 { 0.6 } else { 0.4 });
                painter.line_segment([at(a, 0.0), at(a, deep)], stroke);
            }
        }
        Tool::Align => {
            // Two boxes against the line where they meet.
            let x = c.x + s * 0.04;
            let line = [c.y - s * 0.38, c.y + s * 0.38].map(|y| Pos2::new(x, y));
            painter.extend(Shape::dashed_line(&line, stroke, s * 0.1, s * 0.07));
            for (left, half_height) in [(x - s * 0.38, 0.2), (x + s * 0.06, 0.3)] {
                let box_ = Rect::from_min_max(
                    Pos2::new(left, c.y - s * half_height),
                    Pos2::new(left + s * 0.32, c.y + s * half_height),
                );
                painter.rect_stroke(box_, 1.0, stroke, egui::StrokeKind::Middle);
            }
        }
        Tool::Workplane => {
            // A sheet lying flat, with lines across it.
            let sheet = |across: f32, deep: f32| {
                c + Vec2::new((across + deep * 0.35) * s * 0.36, -deep * s * 0.24)
            };
            let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
            let edge = corners.map(|(x, y)| sheet(x, y)).to_vec();
            painter.add(Shape::closed_line(edge, stroke));
            let thin = Stroke::new(stroke.width * 0.6, color);
            for at in [-0.33, 0.33] {
                painter.line_segment([sheet(at, -1.0), sheet(at, 1.0)], thin);
                painter.line_segment([sheet(-1.0, at), sheet(1.0, at)], thin);
            }
        }
    }
}

fn arrow_head(painter: &egui::Painter, tip: Pos2, dir: Vec2, size: f32, color: Color32) {
    let side = Vec2::new(-dir.y, dir.x) * size * 0.6;
    let back = tip - dir * size;
    painter.add(Shape::convex_polygon(
        vec![tip, back + side, back - side],
        color,
        Stroke::NONE,
    ));
}

fn dashed_rect(painter: &egui::Painter, r: Rect, stroke: Stroke) {
    let pts = vec![
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    let dash = r.width() / 7.0;
    painter.extend(Shape::dashed_line(&pts, stroke, dash, dash * 0.6));
}

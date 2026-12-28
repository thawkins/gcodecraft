//! The measure tools in the window: picking points, the lines over the view, and the
//! Measure card.

use super::*;
use crate::design::measure::{meant, measure, Measurement, Ruler};

/// How near a corner or an edge, in points, the mouse picks it.
const REACH_POINTS: f32 = 10.0;

/// What is being measured.
#[derive(Default)]
pub(super) struct Measuring {
    ruler: Ruler,
    points: Vec<Vec3>,
}

impl Measuring {
    /// Lets go of the points picked so far.
    pub(super) fn start_over(&mut self) {
        self.points.clear();
    }
}

impl DesignTab {
    /// The point under the mouse: a corner or an edge when one is near, or else where the
    /// mouse is on a shape or the plate. Alt takes the place itself.
    fn measured_point(
        &self,
        cam: &Camera,
        rect: egui::Rect,
        at: egui::Pos2,
        keys: egui::Modifiers,
    ) -> Option<Vec3> {
        let hit = |at| view::pick(cam, rect, &self.doc, &self.scene, at);
        let meant = |hit: Hit| {
            let reach = REACH_POINTS * cam.world_per_pixel(hit.point, rect);
            let shape = self.scene.body(hit.body)?;
            Some(meant(&shape.edges, hit.point, reach))
        };
        match hit(at) {
            Some(hit) if keys.alt => Some(hit.point),
            Some(hit) => meant(hit),
            None if keys.alt => cam.plate_point(at, rect),
            None => {
                // Just beside a shape, its corner or edge is meant, not the plate behind it.
                let off = |p: Vec3| cam.project(p, rect).map(|(p, _)| p.distance(at));
                let around = (0..8).filter_map(|i| {
                    let turn = egui::Vec2::angled(std::f32::consts::FRAC_PI_4 * i as f32);
                    let point = meant(hit(at + turn * REACH_POINTS)?)?;
                    Some((point, off(point)?))
                });
                around
                    .filter(|(_, off)| *off <= REACH_POINTS)
                    .min_by(|a, b| a.1.total_cmp(&b.1))
                    .map(|(point, _)| point)
                    .or_else(|| cam.plate_point(at, rect))
            }
        }
    }

    /// With the Measure tool: draws the measurement up to the point under the mouse, and
    /// keeps that point on a click. Gives the result to show in the status bar.
    pub(super) fn measure_in_view(
        &mut self,
        painter: &egui::Painter,
        cam: &Camera,
        rect: egui::Rect,
        mouse: Option<egui::Pos2>,
        clicked: bool,
        keys: egui::Modifiers,
    ) -> Option<String> {
        if self.tool != Tool::Measure {
            return None;
        }
        let needed = self.measuring.ruler.points();
        let under = mouse.and_then(|at| self.measured_point(cam, rect, at, keys));
        if let Some(point) = under.filter(|_| clicked) {
            if self.measuring.points.len() == needed {
                self.measuring.points.clear();
            }
            self.measuring.points.push(point);
        }
        let mut points = self.measuring.points.clone();
        let finished = points.len() == needed;
        if !finished {
            points.extend(under);
        }
        let made = measure(self.measuring.ruler, &points, self.grid.units);
        view::draw_measurement(painter, cam, rect, &made, &points);
        made.text.filter(|_| finished && clicked)
    }

    /// The Measure card, shown with its tool.
    pub(super) fn measure_card(&mut self, ui: &mut Ui) {
        let now = &mut self.measuring;
        ui.horizontal(|ui| {
            for ruler in Ruler::ALL {
                let on = now.ruler == ruler;
                if ui.selectable_label(on, ruler.label()).clicked() {
                    *now = Measuring {
                        ruler,
                        points: Vec::new(),
                    };
                }
            }
        });
        let Measurement { text, .. } = measure(now.ruler, &now.points, self.grid.units);
        match text {
            Some(text) => drop(ui.label(text)),
            None => dim(ui, now.ruler.hint()),
        }
        dim(ui, "It picks corners and edges; hold Alt for any place.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_corners_are_picked_and_alt_leaves_them() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.scene.settle(&tab.doc);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        let cam = Camera::for_plate(220.0, 220.0);
        let point = |near: Vec3, keys| {
            let at = cam.project(near, rect).expect("in view").0;
            tab.measured_point(&cam, rect, at, keys).expect("a point")
        };
        let near = Vec3::new(9.0, -9.2, 20.0);
        let corner = Vec3::new(10.0, -10.0, 20.0);
        assert!((point(near, egui::Modifiers::NONE) - corner).length() < 1e-3);
        assert!((point(near, egui::Modifiers::ALT) - near).length() < 0.05);
        // A few points off the silhouette still means the corner.
        let at = cam.project(corner, rect).expect("in view").0 + egui::vec2(6.0, -3.0);
        let beside = tab.measured_point(&cam, rect, at, egui::Modifiers::NONE);
        assert!((beside.expect("a point") - corner).length() < 1e-3);
        let plate = Vec3::new(60.0, 20.0, 0.0);
        assert!((point(plate, egui::Modifiers::NONE) - plate).length() < 0.05);
    }
}

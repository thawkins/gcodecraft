//! The point the selected body turns about: dragging it in the view, and its fields.

use super::marks::GRAB_POINTS;
use super::properties::mm_field;
use super::*;
use crate::design::marks::landmark;
use crate::design::primitive::MAX_SIZE_MM;

/// How near a corner or a middle, in points, the pivot goes to it.
const REACH_POINTS: f32 = 12.0;

impl DesignTab {
    /// The body whose pivot can be set: the one selected, with the Rotate tool.
    pub(super) fn pivot(&self) -> Option<&Body> {
        let [id] = self.selection.ids() else {
            return None;
        };
        let body = self.doc.design().body(*id)?;
        (self.tool == Tool::Rotate && !body.locked && body.visible).then_some(body)
    }

    /// Takes hold of the pivot when it is at `at`.
    pub(super) fn begin_pivot_drag(
        &mut self,
        cam: &Camera,
        rect: egui::Rect,
        at: egui::Pos2,
    ) -> bool {
        let point = self.pivot().map(Body::pivot_point);
        let shown = point.and_then(|p| cam.project(p, rect));
        if shown.is_some_and(|(p, _)| p.distance(at) <= GRAB_POINTS) {
            self.settle();
            self.pivot_drag = true;
        }
        self.pivot_drag
    }

    /// Puts the pivot where the mouse is on a shape, or on the corner or middle near it.
    /// Alt takes the place itself.
    pub(super) fn drag_pivot_to(
        &mut self,
        cam: &Camera,
        rect: egui::Rect,
        at: egui::Pos2,
        keys: egui::Modifiers,
    ) {
        let place = || {
            let hit = view::pick(cam, rect, &self.doc, &self.scene, at)?;
            if keys.alt {
                return Some(hit.point);
            }
            let shape = self.scene.body(hit.body)?;
            let face = Face::of(shape.mesh.triangles(), hit.triangle)?;
            let reach = REACH_POINTS * cam.world_per_pixel(hit.point, rect);
            Some(landmark(&shape.edges.straight(), &face, hit.point, reach))
        };
        if let Some(place) = place() {
            self.put_pivot(|b| b.set_pivot_point(place));
        }
    }

    fn put_pivot(&mut self, put: impl FnOnce(&mut Body)) {
        let Some(id) = self.pivot().map(|b| b.id) else {
            return;
        };
        self.change(|d| d.body_mut(id).map(put));
    }

    /// Where the pivot is, to type, shown with the Rotate tool. `bed` is the plate's size.
    pub(super) fn pivot_fields(&mut self, ui: &mut Ui, bed: (f32, f32)) {
        let Some(body) = self.pivot() else {
            return;
        };
        let offset = Vec3::new(bed.0 / 2.0, bed.1 / 2.0, 0.0);
        let mut shown = body.pivot_point() + offset;
        let mut moved = false;
        settings_grid(ui, "design_pivot", |ui| {
            moved |= mm_field(ui, "Pivot X", &mut shown.x, -MAX_SIZE_MM);
            moved |= mm_field(ui, "Pivot Y", &mut shown.y, -MAX_SIZE_MM);
            moved |= mm_field(ui, "Pivot Z", &mut shown.z, -MAX_SIZE_MM);
        });
        if moved {
            self.put_pivot(|b| b.set_pivot_point(shown - offset));
        }
        if ui.button("Pivot to the middle").clicked() {
            self.settle();
            self.put_pivot(|b| b.pivot = Vec3::default());
            self.settle();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_the_pivot_goes_to_a_corner_and_the_body_turns_about_it() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.scene.settle(&tab.doc);
        let cam = Camera::for_plate(220.0, 220.0);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        let at = |p: Vec3| cam.project(p, rect).expect("in view").0;
        let middle = Vec3::new(0.0, 0.0, 10.0);
        assert!(
            !tab.begin_pivot_drag(&cam, rect, at(middle)),
            "only with its tool"
        );
        tab.pick_tool(Tool::Rotate);
        assert!(tab.begin_pivot_drag(&cam, rect, at(middle)));
        let corner = Vec3::new(10.0, -10.0, 20.0);
        let near_it = at(corner - Vec3::new(0.7, -0.7, 0.0));
        tab.drag_pivot_to(&cam, rect, near_it, egui::Modifiers::NONE);
        assert!(!tab.can_undo(), "not in the middle of a drag");
        tab.pivot_drag = false;
        tab.settle();
        assert_eq!(tab.undo_name().as_deref(), Some("Moved the pivot of Box"));
        let pivot = |tab: &DesignTab| tab.doc.design().bodies[0].pivot_point();
        assert!((pivot(&tab) - corner).length() < 1e-3);
        // The ring now goes around that corner.
        let frame = tools::frame(
            Tool::Rotate,
            &tab.doc.design().bodies[0],
            &tab.scene
                .body(tab.selection.ids()[0])
                .expect("a shape")
                .bounds,
            false,
        );
        assert!((frame.pivot - corner).length() < 1e-3);
        tab.undo();
        assert!((pivot(&tab) - middle).length() < 1e-3);
    }
}

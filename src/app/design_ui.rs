//! The Design screen's layout: the design's bodies on a plate in the 3D view, with cards
//! for its objects, properties and shapes on the right.
//!
//! Nothing can be built here yet; docs/DESIGN_TAB_PLAN.md lists the steps that follow.

use super::*;
use crate::design::scene::Scene;
use crate::design::view::{self, DesignView, ViewCache};
use crate::design::{BodyId, DesignDoc, Selection};

/// The right-hand cards, top to bottom, with what each says while it is empty.
const CARDS: [(&str, &str); 3] = [
    ("Objects", "The design has no objects."),
    ("Properties", "Nothing is selected."),
    ("Shapes", "There are no shapes to add yet."),
];

/// What the Design screen works with.
#[derive(Default)]
pub(super) struct DesignTab {
    doc: DesignDoc,
    scene: Scene,
    selection: Selection,
    view_cache: ViewCache,
}

impl DesignTab {
    /// Selects the clicked body alone (or nothing); with `extend`, adds it to the
    /// selection or takes it out, and a click on nothing changes nothing.
    fn click(&mut self, body: Option<BodyId>, extend: bool) {
        match body {
            Some(id) if extend => self.selection.toggle(id),
            None if extend => {}
            _ => self.selection.set(body),
        }
    }
}

impl GcodeCraftApp {
    /// The panel to the right of the Design view.
    pub(super) fn design_panel(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            for (title, empty) in CARDS {
                card(ui, title, |ui| {
                    ui.label(RichText::new(empty).color(theme::TEXT_DIM));
                });
            }
        });
    }

    /// The Design 3D view: the plate and the design's bodies. It shares the camera with
    /// Prepare and turns, pans and zooms the same way, but never shows or touches
    /// Prepare's models.
    pub(super) fn design_viewport(&mut self, ui: &mut Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        paint_background(&painter, rect);
        view3d::draw_plate(
            &painter,
            &self.camera,
            rect,
            self.printer.bed_x,
            self.printer.bed_y,
            self.printer.max_z,
        );
        let tab = &mut self.design;
        tab.scene.update(&tab.doc);
        if tab.scene.progress().is_some() {
            ui.ctx().request_repaint();
        }
        let hovered = response
            .hover_pos()
            .filter(|_| !response.dragged())
            .and_then(|at| view::pick(&self.camera, rect, &tab.doc, &tab.scene, at));
        if response.clicked() {
            tab.click(
                hovered,
                ui.input(|i| i.modifiers.command || i.modifiers.shift),
            );
        }
        let shown = DesignView {
            doc: &tab.doc,
            scene: &tab.scene,
            selection: &tab.selection,
            hovered,
        };
        view::draw(&painter, &self.camera, rect, &shown, &mut tab.view_cache);
        if response.dragged_by(egui::PointerButton::Primary) {
            self.camera.orbit(response.drag_delta());
        } else if response.dragged() {
            self.camera.pan(response.drag_delta(), rect);
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.camera.zoom(scroll);
            }
        }
        self.view_buttons(ui, rect, 0.0);
        view_hint(
            ui,
            rect,
            rect.right(),
            "Drag to turn the view, right-drag to pan, scroll to zoom",
        );
    }
}

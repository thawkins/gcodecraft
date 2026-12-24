//! The Design screen's layout: the design's bodies on a plate in the 3D view, with cards
//! for its objects, properties and shapes on the right.
//!
//! Nothing can be added here yet; docs/DESIGN_TAB_PLAN.md lists the steps that follow.

use super::*;
use crate::design::fixture::Build;
use crate::design::scene::Scene;
use crate::design::view::{self, DesignView, ViewCache};
use crate::design::{BodyId, DesignDoc, Selection};

/// What the Design screen works with.
#[derive(Default)]
pub(super) struct DesignTab {
    doc: DesignDoc,
    scene: Scene,
    selection: Selection,
    view_cache: ViewCache,
}

impl DesignTab {
    /// Fills the empty design with a demo and selects its bodies.
    pub(super) fn open_fixture(&mut self, build: Build) {
        if let Err(e) = self.doc.edit(build) {
            eprintln!("Could not open the demo design: {e}");
        }
        for body in &self.doc.design().bodies {
            self.selection.toggle(body.id);
        }
    }

    /// Whether shapes are still being worked out.
    pub(super) fn is_working(&self) -> bool {
        self.scene.progress().is_some()
    }

    /// The objects' names, the selected ones highlighted, with any that failed marked.
    fn object_list(&self, ui: &mut Ui) {
        let bodies = &self.doc.design().bodies;
        if bodies.is_empty() {
            dim(ui, "The design has no objects.");
        }
        for body in bodies {
            let name = RichText::new(&body.name);
            ui.label(if self.selection.contains(body.id) {
                name.strong().color(theme::OBJECT_SELECTED)
            } else {
                name
            });
            if let Some(why) = self.scene.error(body.id) {
                ui.label(RichText::new(why).color(theme::WARNING));
            }
        }
    }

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

/// A card's quiet text, for when it has nothing to show.
fn dim(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(theme::TEXT_DIM));
}

impl GcodeCraftApp {
    /// The panel to the right of the Design view.
    pub(super) fn design_panel(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            card(ui, "Objects", |ui| self.design.object_list(ui));
            card(ui, "Properties", |ui| match self.design.selection.ids() {
                [] => dim(ui, "Nothing is selected."),
                _ => dim(ui, "There are no properties to change yet."),
            });
            card(ui, "Shapes", |ui| {
                dim(ui, "There are no shapes to add yet.")
            });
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
        if tab.is_working() {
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

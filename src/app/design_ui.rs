//! The Design screen's layout: the design's bodies on a plate in the 3D view, with cards
//! for its objects, properties and shapes on the right.
//!
//! Bodies can't be moved or changed yet; docs/DESIGN_TAB_PLAN.md lists what follows.

use super::*;
use crate::design::fixture::Build;
use crate::design::primitive::Primitive;
use crate::design::scene::Scene;
use crate::design::shape_icon::ShapeIcon;
use crate::design::view::{self, DesignView, ViewCache};
use crate::design::{BodyId, DesignDoc, DesignError, Selection};
use crate::history::History;

/// What the Design screen works with.
pub(super) struct DesignTab {
    doc: DesignDoc,
    scene: Scene,
    selection: Selection,
    view_cache: ViewCache,
    /// The design as it was before each change.
    history: History<DesignDoc>,
    /// The Shapes card's buttons.
    shapes: [(Primitive, ShapeIcon); Primitive::DEFAULTS.len()],
}

impl Default for DesignTab {
    fn default() -> Self {
        Self {
            doc: DesignDoc::default(),
            scene: Scene::default(),
            selection: Selection::default(),
            view_cache: ViewCache::default(),
            history: History::new(UNDO_STEPS),
            shapes: Primitive::DEFAULTS.map(|shape| (shape, ShapeIcon::of(shape))),
        }
    }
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

    /// Adds a body of this shape at the middle of the plate and selects it, as one undo
    /// step.
    fn add_shape(&mut self, shape: Primitive) -> Result<(), DesignError> {
        let before = self.doc.clone();
        let id = self.doc.edit(|d| d.add_primitive(shape))?;
        self.history.record(before);
        self.selection.set(Some(id));
        Ok(())
    }

    pub(super) fn can_undo(&self) -> bool {
        self.history.can_undo()
    }

    pub(super) fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    /// Goes back one step.
    pub(super) fn undo(&mut self) {
        if let Some(back) = self.history.undo(self.doc.clone()) {
            self.restore(back);
        }
    }

    /// Goes forward again one undone step.
    pub(super) fn redo(&mut self) {
        if let Some(forward) = self.history.redo(self.doc.clone()) {
            self.restore(forward);
        }
    }

    fn restore(&mut self, doc: DesignDoc) {
        self.selection.keep_existing(doc.design());
        self.doc = doc;
    }

    /// The Shapes card: a button for each shape. Gives the one that was clicked.
    fn shape_buttons(&self, ui: &mut Ui) -> Option<Primitive> {
        const COLUMNS: usize = 3;
        const HEIGHT: f32 = 76.0;
        let mut clicked = None;
        for shapes in self.shapes.chunks(COLUMNS) {
            ui.columns(COLUMNS, |columns| {
                for (ui, (shape, icon)) in columns.iter_mut().zip(shapes) {
                    if shape_button(ui, *shape, icon, HEIGHT).clicked() {
                        clicked = Some(*shape);
                    }
                }
            });
        }
        clicked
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

/// A button showing a shape's drawing above its name.
fn shape_button(ui: &mut Ui, shape: Primitive, icon: &ShapeIcon, height: f32) -> egui::Response {
    const NAME_HEIGHT: f32 = 20.0;
    let size = egui::vec2(ui.available_width(), height);
    let response = ui.add_sized(size, egui::Button::new(""));
    let color = if response.hovered() {
        Color32::WHITE
    } else {
        theme::TEXT
    };
    let (mut above, mut below) = (response.rect.shrink(6.0), response.rect.shrink(4.0));
    above.max.y -= NAME_HEIGHT;
    below.min.y = above.max.y;
    icon.draw(ui.painter(), above, egui::Stroke::new(1.5, color));
    ui.painter().text(
        below.center(),
        egui::Align2::CENTER_CENTER,
        shape.label(),
        egui::FontId::proportional(13.0),
        color,
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), shape.label())
    });
    response.on_hover_text(format!(
        "Add a {} in the middle of the plate",
        shape.label().to_lowercase()
    ))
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
                if let Some(shape) = self.design.shape_buttons(ui) {
                    self.add_shape(shape);
                }
            });
        });
    }

    /// Adds a shape to the design, or says why it can't be.
    pub(super) fn add_shape(&mut self, shape: Primitive) {
        self.status = match self.design.add_shape(shape) {
            Ok(()) => format!("{} added to the design.", shape.label()),
            Err(why) => why.to_string(),
        };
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
            "Click a shape to select it, drag to turn the view, right-drag to pan, scroll to zoom",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_adding_a_shape_selects_it_and_undo_removes_it() {
        let mut tab = DesignTab::default();
        let names = |tab: &DesignTab| -> Vec<String> {
            let bodies = &tab.doc.design().bodies;
            bodies.iter().map(|b| b.name.clone()).collect()
        };
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.add_shape(Primitive::DEFAULTS[3]).expect("valid");
        assert_eq!(names(&tab), ["Box", "Sphere"]);
        let sphere = tab.doc.design().bodies[1].id;
        assert_eq!(tab.selection.ids(), [sphere]);
        tab.undo();
        assert_eq!(names(&tab), ["Box"]);
        assert!(tab.selection.ids().is_empty());
        tab.redo();
        assert_eq!(names(&tab), ["Box", "Sphere"]);
        tab.undo();
        tab.undo();
        assert!(names(&tab).is_empty() && !tab.can_undo());
    }

    #[test]
    fn test_a_refused_shape_leaves_no_undo_step() {
        let mut tab = DesignTab::default();
        let shape = Primitive::DEFAULTS[0];
        let fill = |d: &mut crate::design::Design| {
            for _ in 0..crate::design::MAX_BODIES {
                d.add_primitive(shape);
            }
        };
        tab.doc.edit(fill).expect("just within the limit");
        assert!(tab.add_shape(shape).is_err());
        assert!(!tab.can_undo());
    }
}

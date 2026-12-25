//! The Paint tool: colours on faces and whole shapes, and which filament prints each
//! colour.

use super::properties::colour_button;
use super::*;
use crate::design::paint::{self, Colour, Paint, MAX_FILAMENT};
use crate::model::Triangle;

/// What the Paint tool works with.
pub(super) struct Painting {
    colour: Colour,
    /// Whether to stop where the surface bends.
    flat: bool,
    /// What a click would paint, kept while the mouse is on the same triangle.
    under: Option<(Under, Vec<Triangle>)>,
}

/// The triangle under the mouse, how it would be painted, and the shapes' version.
#[derive(Clone, Copy, PartialEq)]
struct Under {
    body: BodyId,
    triangle: usize,
    flat: bool,
    version: u64,
}

impl Default for Painting {
    fn default() -> Self {
        Self {
            colour: theme::DESIGN_SWATCHES[1],
            flat: false,
            under: None,
        }
    }
}

impl DesignTab {
    /// With the Paint tool: shows what a click would paint, and paints it. Why it can't be,
    /// if so.
    pub(super) fn paint_in_view(
        &mut self,
        painter: &egui::Painter,
        cam: &Camera,
        rect: egui::Rect,
        mouse: Option<egui::Pos2>,
        clicked: bool,
    ) -> Option<String> {
        let hit = mouse.filter(|_| self.tool == Tool::Paint);
        let hit = hit.and_then(|at| view::pick(cam, rect, &self.doc, &self.scene, at));
        let solid = |hit: &Hit| self.doc.design().body(hit.body).is_some_and(|b| !b.hole);
        let Some(hit) = hit.filter(solid) else {
            self.painting.under = None;
            return None;
        };
        let under = Under {
            body: hit.body,
            triangle: hit.triangle,
            flat: self.painting.flat,
            version: self.scene.version(),
        };
        let shape = self.scene.body(hit.body)?;
        if self.painting.under.as_ref().map(|(u, _)| *u) != Some(under) {
            let region = paint::region(&shape.mesh, hit.triangle, under.flat);
            self.painting.under = Some((under, region));
        }
        if let Some((_, region)) = &self.painting.under {
            view::draw_face(painter, cam, rect, region, true);
        }
        clicked.then(|| self.paint_at(&hit))?
    }

    /// Paints the place that was clicked, as one undo step.
    fn paint_at(&mut self, hit: &Hit) -> Option<String> {
        if self.is_locked(hit.body) {
            return Some("This shape is locked.".into());
        }
        if !self.scene.is_current(&self.doc) {
            return Some("The design is still being worked out. Try again in a moment.".into());
        }
        let mesh = self.scene.body(hit.body)?.mesh.clone();
        let [a, b, c] = *mesh.triangles().get(hit.triangle)?;
        let new = Paint {
            at: hit.point,
            normal: (b - a).cross(c - a).normalized(),
            flat: self.painting.flat,
            colour: self.painting.colour,
        };
        self.settle();
        self.change(|d| {
            if let Some(body) = d.body_mut(hit.body) {
                body.paint(new, &mesh);
            }
        });
        self.settle();
        None
    }

    fn is_locked(&self, id: BodyId) -> bool {
        self.doc.design().body(id).is_some_and(|b| b.locked)
    }

    /// The Paint card, shown with its tool.
    pub(super) fn paint_card(&mut self, ui: &mut Ui) {
        dim(ui, "Click a face to colour it, up to the next sharp edge.");
        ui.horizontal_wrapped(|ui| {
            let now = &mut self.painting.colour;
            for swatch in theme::DESIGN_SWATCHES {
                if colour_button(ui, swatch, *now == swatch).clicked() {
                    *now = swatch;
                }
            }
            let own = ui.color_edit_button_srgb(now);
            own.on_hover_text("Choose any colour");
        });
        ui.checkbox(&mut self.painting.flat, "Only the flat part");
        let any = !self.selection.ids().is_empty();
        ui.horizontal_wrapped(|ui| {
            let mut button = |name: &str, hint: &str| {
                let button = ui.add_enabled(any, egui::Button::new(name));
                button.on_hover_text(hint).clicked()
            };
            let colour = self.painting.colour;
            if button(
                "Whole shape",
                "Give the selected shapes this colour all over",
            ) {
                self.settle();
                self.change_selected(|b| {
                    b.colour = colour;
                    b.paint.clear();
                });
                self.settle();
            }
            if button(
                "Take paint off",
                "Leave the selected shapes their own colour only",
            ) {
                self.settle();
                self.change_selected(|b| b.paint.clear());
                self.settle();
            }
        });
        let design = self.doc.design();
        let filaments = design.filaments(design.active_plate);
        if filaments.is_empty() {
            return;
        }
        ui.add_space(6.0);
        ui.label("Filaments")
            .on_hover_text("The number each colour gets in a 3MF file, for slicers");
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            for (colour, mut number) in filaments {
                if colour_button(ui, colour, false)
                    .on_hover_text("Paint with this colour")
                    .clicked()
                {
                    self.painting.colour = colour;
                }
                let field = egui::DragValue::new(&mut number)
                    .speed(0.05)
                    .range(1..=MAX_FILAMENT);
                if ui.add(field).changed() {
                    chosen = Some((colour, number));
                }
            }
        });
        if let Some((colour, number)) = chosen {
            self.change(|d| d.set_filament(colour, number));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_click_paints_a_face_as_one_undo_step() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("added");
        tab.pick_tool(Tool::Paint);
        tab.scene.settle(&tab.doc);
        let cam = Camera::for_plate(220.0, 220.0);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let at = cam
            .project(Vec3::new(0.0, 0.0, 20.0), rect)
            .expect("in view")
            .0;
        let hit = view::pick(&cam, rect, &tab.doc, &tab.scene, at).expect("the box");
        assert_eq!(tab.paint_at(&hit), None);
        assert_eq!(tab.doc.design().bodies[0].paint.len(), 1);
        assert_eq!(tab.undo_name().as_deref(), Some("Painted Box"));
        // The shape is the same, so it is not worked out again.
        tab.scene.update(&tab.doc);
        assert!(!tab.is_working());
        tab.change(|d| d.bodies[0].locked = true);
        assert!(tab.paint_at(&hit).is_some());
        tab.undo();
        tab.undo();
        assert!(tab.doc.design().bodies[0].paint.is_empty());
    }
}

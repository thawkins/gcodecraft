//! The Properties card: exact numbers for the selected body, and what can be done with the
//! whole selection.

use super::*;
use crate::design::primitive::{Measure, MAX_SIZE_MM, MIN_SIZE_MM};

/// The gap left between a body and its copy, in mm.
const COPY_GAP: f32 = 5.0;

/// Which point of a body its position is given for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum MeasuredFrom {
    #[default]
    Middle,
    /// The left, front and bottom edges of the box around it.
    Edges,
}

/// A length field in mm: dragging it changes the value live, typing on Enter.
fn mm_field(ui: &mut Ui, label: &str, value: &mut f32, min: f32) -> bool {
    let field = egui::DragValue::new(value)
        .speed(0.5)
        .max_decimals(2)
        .range(min..=MAX_SIZE_MM)
        .update_while_editing(false)
        .suffix(" mm");
    ui.label(label);
    let changed = ui.add(field).changed();
    ui.end_row();
    changed
}

/// The fields of one body. `bed` is the plate's size: like Prepare's, positions are shown
/// from its front left corner.
fn body_fields(ui: &mut Ui, body: &mut Body, from: &mut MeasuredFrom, bed: (f32, f32)) {
    settings_grid(ui, "design_body", |ui| {
        ui.label("Name");
        ui.add(egui::TextEdit::singleline(&mut body.name).desired_width(180.0));
        ui.end_row();

        ui.label("Position of");
        ui.horizontal(|ui| {
            ui.selectable_value(from, MeasuredFrom::Middle, "Middle");
            ui.selectable_value(from, MeasuredFrom::Edges, "Left, front, bottom");
        });
        ui.end_row();
        let edge = match from {
            MeasuredFrom::Middle => Vec3::default(),
            MeasuredFrom::Edges => body.bounds().min - body.position,
        };
        let offset = edge + Vec3::new(bed.0 / 2.0, bed.1 / 2.0, 0.0);
        let mut shown = body.position + offset;
        let mut moved = mm_field(ui, "Position X", &mut shown.x, -MAX_SIZE_MM);
        moved |= mm_field(ui, "Position Y", &mut shown.y, -MAX_SIZE_MM);
        moved |= mm_field(ui, "Position Z", &mut shown.z, -MAX_SIZE_MM);
        if moved {
            body.position = shown - offset;
        }

        let BodyKind::Primitive(shape) = &mut body.kind;
        let mut size = shape.size();
        let mut resized = mm_field(ui, "Size X", &mut size.x, MIN_SIZE_MM);
        resized |= mm_field(ui, "Size Y", &mut size.y, MIN_SIZE_MM);
        resized |= mm_field(ui, "Size Z", &mut size.z, MIN_SIZE_MM);
        for (label, measure) in shape.other_measures() {
            match measure {
                Measure::Length(value) => {
                    mm_field(ui, label, value, 0.0);
                }
                Measure::Sides(count) => {
                    ui.label(label);
                    ui.add(
                        egui::DragValue::new(count)
                            .speed(0.1)
                            .range(crate::design::primitive::SIDES)
                            .update_while_editing(false),
                    );
                    ui.end_row();
                }
            }
        }
        if resized {
            body.resize(size);
        }

        for (label, angle) in [
            ("Rotate X", &mut body.rotation.x),
            ("Rotate Y", &mut body.rotation.y),
            ("Rotate Z", &mut body.rotation.z),
        ] {
            ui.label(label);
            ui.add(
                egui::DragValue::new(angle)
                    .speed(1.0)
                    .max_decimals(1)
                    .range(-360.0..=360.0)
                    .update_while_editing(false)
                    .suffix("°"),
            );
            ui.end_row();
        }

        ui.label("Colour");
        ui.horizontal_wrapped(|ui| {
            for swatch in theme::DESIGN_SWATCHES {
                if colour_button(ui, swatch, body.colour == swatch).clicked() {
                    body.colour = swatch;
                }
            }
        });
        ui.end_row();

        ui.label("Hole");
        ui.checkbox(&mut body.hole, "Cuts instead of adding (H)");
        ui.end_row();
    });
}

fn colour_button(ui: &mut Ui, [r, g, b]: [u8; 3], selected: bool) -> egui::Response {
    let ring = if selected {
        egui::Stroke::new(2.0, Color32::WHITE)
    } else {
        egui::Stroke::new(1.0, theme::PANEL)
    };
    ui.add(
        egui::Button::new("")
            .fill(Color32::from_rgb(r, g, b))
            .stroke(ring)
            .min_size(egui::vec2(20.0, 20.0)),
    )
}

impl DesignTab {
    /// The Properties card.
    pub(super) fn properties(&mut self, ui: &mut Ui, bed: (f32, f32)) {
        match self.selection.ids() {
            [] => return dim(ui, "Nothing is selected."),
            [id] => {
                let Some(body) = self.doc.design().body(*id) else {
                    return;
                };
                let (id, mut new, locked) = (*id, body.clone(), body.locked);
                ui.add_enabled_ui(!locked, |ui| {
                    body_fields(ui, &mut new, &mut self.measured_from, bed)
                });
                if self.doc.design().body(id) != Some(&new) {
                    self.change(|d| {
                        if let Some(body) = d.body_mut(id) {
                            *body = new;
                        }
                    });
                }
            }
            ids => dim(ui, &format!("{} objects are selected.", ids.len())),
        }
        ui.add_space(6.0);
        self.selection_buttons(ui);
    }

    /// Whether every selected body passes `test`.
    fn all_selected(&self, test: impl Fn(&Body) -> bool) -> bool {
        let design = self.doc.design();
        let mut bodies = self
            .selection
            .ids()
            .iter()
            .filter_map(|id| design.body(*id));
        bodies.all(test)
    }

    fn selection_buttons(&mut self, ui: &mut Ui) {
        let hidden = self.all_selected(|b| !b.visible);
        let locked = self.all_selected(|b| b.locked);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Duplicate").on_hover_text("Ctrl+D").clicked() {
                self.duplicate_selected();
            }
            if ui
                .add_enabled(!locked, egui::Button::new("Delete"))
                .on_hover_text("Del")
                .clicked()
            {
                self.delete_selected();
            }
            if ui.button(if hidden { "Show" } else { "Hide" }).clicked() {
                self.change_selected(|b| b.visible = hidden);
            }
            if ui.button(if locked { "Unlock" } else { "Lock" }).clicked() {
                self.change_selected(|b| b.locked = !locked);
            }
        });
    }

    /// Makes a change to every selected body, as one undo step.
    fn change_selected(&mut self, change: impl Fn(&mut Body)) {
        self.settle();
        let ids = self.selection.ids().to_vec();
        self.change(|d| {
            for id in ids {
                if let Some(body) = d.body_mut(id) {
                    change(body);
                }
            }
        });
        self.settle();
    }

    /// Turns the selected bodies into holes, or back when they all are holes already.
    /// Locked ones are left alone.
    pub(in crate::app) fn toggle_hole(&mut self) {
        let hole = !self.all_selected(|b| b.hole);
        self.change_selected(|b| {
            if !b.locked {
                b.hole = hole;
            }
        });
    }

    /// Deletes the selected bodies that are not locked.
    pub(in crate::app) fn delete_selected(&mut self) {
        self.settle();
        let selection = self.selection.clone();
        self.change(|d| d.bodies.retain(|b| b.locked || !selection.contains(b.id)));
        self.settle();
        self.selection.keep_existing(self.doc.design());
    }

    /// Adds copies of the selected bodies to the right of them, and selects the copies.
    pub(in crate::app) fn duplicate_selected(&mut self) {
        self.settle();
        let ids = self.selection.ids().to_vec();
        let copies = self.change(|d| copy_beside(d, &ids));
        self.settle();
        if let Some(copies) = copies {
            self.selection.set(None);
            copies.into_iter().for_each(|id| self.selection.toggle(id));
        }
    }
}

/// Copies bodies, moved right together until they clear the originals.
fn copy_beside(design: &mut Design, ids: &[BodyId]) -> Vec<BodyId> {
    let mut around = Bounds::empty();
    for body in ids.iter().filter_map(|id| design.body(*id)) {
        let b = body.bounds();
        around.include(b.min);
        around.include(b.max);
    }
    let step = around.size().x + COPY_GAP;
    let copy = |id: &BodyId| {
        let new = design.duplicate(*id)?;
        design.body_mut(new)?.position.x += step;
        Some(new)
    };
    ids.iter().filter_map(copy).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_shapes(count: usize) -> DesignTab {
        let mut tab = DesignTab::default();
        for shape in &Primitive::DEFAULTS[..count] {
            tab.add_shape(*shape).expect("valid");
        }
        tab
    }

    fn select_all(tab: &mut DesignTab) {
        tab.selection.set(None);
        let ids: Vec<BodyId> = tab.doc.design().bodies.iter().map(|b| b.id).collect();
        ids.into_iter().for_each(|id| tab.selection.toggle(id));
    }

    #[test]
    fn test_a_typed_value_is_one_undo_step_and_out_of_range_values_are_clamped() {
        let mut tab = with_shapes(1);
        for size in [30.0, 35.0, -5.0] {
            tab.change(|d| d.bodies[0].resize(Vec3::new(size, 20.0, 20.0)));
        }
        tab.settle();
        let bounds = tab.doc.design().bodies[0].bounds();
        assert!((bounds.size().x - MIN_SIZE_MM).abs() < 1e-4);
        tab.undo();
        assert_eq!(tab.doc.design().bodies[0].bounds().size().x, 20.0);
        tab.undo();
        assert!(tab.doc.design().bodies.is_empty());
    }

    #[test]
    fn test_copies_stand_beside_the_originals_and_are_selected() {
        let mut tab = with_shapes(2);
        select_all(&mut tab);
        tab.duplicate_selected();
        let bodies = &tab.doc.design().bodies;
        assert_eq!(bodies.len(), 4);
        assert_eq!(tab.selection.ids(), [bodies[2].id, bodies[3].id]);
        assert!(bodies[2].bounds().min.x > bodies[0].bounds().max.x);
        tab.undo();
        assert_eq!(tab.doc.design().bodies.len(), 2);
        assert!(tab.selection.ids().is_empty());
    }

    #[test]
    fn test_locked_bodies_are_neither_deleted_nor_turned_into_holes() {
        let mut tab = with_shapes(2);
        tab.change_selected(|b| b.locked = true);
        select_all(&mut tab);
        tab.toggle_hole();
        let holes: Vec<bool> = tab.doc.design().bodies.iter().map(|b| b.hole).collect();
        assert_eq!(holes, [true, false]);
        tab.delete_selected();
        assert_eq!(tab.doc.design().bodies.len(), 1);
        assert!(tab.doc.design().bodies[0].locked);
        assert_eq!(tab.selection.ids().len(), 1);
    }

    #[test]
    fn test_the_card_changes_nothing_by_itself() {
        let mut tab = with_shapes(9);
        let ids: Vec<BodyId> = tab.doc.design().bodies.iter().map(|b| b.id).collect();
        tab.change(|d| d.bodies.iter_mut().for_each(|b| b.position.x = 0.1));
        tab.settle();
        let before = tab.doc.revision();
        let ctx = egui::Context::default();
        for from in [MeasuredFrom::Middle, MeasuredFrom::Edges] {
            tab.measured_from = from;
            for id in &ids {
                tab.selection.set(Some(*id));
                let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
                    tab.properties(ui, (220.0, 220.0));
                });
                frame.textures_delta.clear();
            }
        }
        assert_eq!(tab.doc.revision(), before);
    }
}

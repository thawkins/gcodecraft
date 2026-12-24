//! Notes in the window: drawing them in the view, and the Notes card.

use super::*;
use crate::design::notes::{Anchor, Note, MAX_LETTERS};
use crate::design::NoteId;

impl DesignTab {
    /// The notes on the active plate with their places, unless they are switched off or
    /// their body is hidden.
    fn notes_shown(&self) -> impl Iterator<Item = (&Note, Vec3)> {
        let design = self.doc.design();
        let notes = design.notes.iter().filter(|_| self.show_notes);
        notes.filter_map(|note| {
            let (plate, at) = design.note_place(note)?;
            let hidden = match note.anchor {
                Anchor::Body { id, .. } => design.body(id).is_some_and(|b| !b.visible),
                Anchor::Place { .. } => false,
            };
            (plate == design.active_plate && !hidden).then_some((note, at))
        })
    }

    /// Adds a note, as one undo step.
    pub(super) fn add_note(&mut self, anchor: Anchor) {
        self.settle();
        self.change(|d| d.add_note(anchor, "Note"));
        self.settle();
        self.show_notes = true;
    }

    pub(super) fn draw_notes(&self, painter: &egui::Painter, cam: &Camera, rect: egui::Rect) {
        for (note, at) in self.notes_shown() {
            if let Some((at, _)) = cam.project(at, rect) {
                view::draw_pinned(painter, at, &note.text);
            }
        }
    }

    /// The Notes card: the texts of the active plate's notes, to change.
    pub(super) fn note_list(&mut self, ui: &mut Ui) {
        let design = self.doc.design();
        let on_plate = |n: &&Note| {
            let place = design.note_place(n);
            place.is_some_and(|(plate, _)| plate == design.active_plate)
        };
        let notes: Vec<(NoteId, String)> = design
            .notes
            .iter()
            .filter(on_plate)
            .map(|n| (n.id, n.text.clone()))
            .collect();
        if notes.is_empty() {
            dim(ui, "Right-click a shape or the plate to add a note.");
            return;
        }
        ui.checkbox(&mut self.show_notes, "Show in the view");
        for (id, mut text) in notes {
            ui.push_id(id, |ui| {
                ui.horizontal(|ui| {
                    let field = egui::TextEdit::multiline(&mut text)
                        .desired_rows(1)
                        .desired_width(270.0)
                        .char_limit(MAX_LETTERS);
                    let field = ui.add(field);
                    if field.changed() {
                        self.change(|d| {
                            if let Some(note) = d.notes.iter_mut().find(|n| n.id == id) {
                                note.text = text;
                            }
                        });
                    }
                    if field.lost_focus() {
                        self.settle();
                    }
                    if ui.button("Delete").clicked() {
                        self.settle();
                        self.change(|d| d.notes.retain(|n| n.id != id));
                        self.settle();
                    }
                });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_notes_can_be_switched_off_and_hide_with_their_shape() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        let body = &tab.doc.design().bodies[0];
        let anchor = Anchor::on(body, body.position);
        tab.show_notes = false;
        tab.add_note(anchor);
        assert_eq!(tab.undo_name().as_deref(), Some("Added a note"));
        assert_eq!(tab.notes_shown().count(), 1, "a new note is shown");
        tab.show_notes = false;
        assert_eq!(tab.notes_shown().count(), 0);
        tab.show_notes = true;
        tab.change(|d| d.bodies[0].visible = false);
        assert_eq!(tab.notes_shown().count(), 0);
        assert_eq!(tab.doc.design().notes.len(), 1);
    }
}

//! The Parts card, and the measurements of a selected part.

use super::*;
use crate::design::parts::{Sort, What, SORTS};

impl DesignTab {
    /// The Parts card: a button for each sort of part, under the heading of its family.
    /// Says why the one clicked could not be added.
    pub(super) fn part_buttons(&mut self, ui: &mut Ui) -> Option<String> {
        let mut clicked: Option<&'static Sort> = None;
        for family in SORTS.chunk_by(|a, b| a.family == b.family) {
            let Some(first) = family.first() else {
                continue;
            };
            let heading = egui::CollapsingHeader::new(first.family);
            heading.show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for sort in family {
                        if ui.button(sort.label).clicked() {
                            clicked = Some(sort);
                        }
                    }
                });
            });
        }
        self.add_part(clicked?).err()
    }

    /// Adds a part as one undo step and selects it.
    fn add_part(&mut self, sort: &'static Sort) -> Result<(), String> {
        self.settle();
        let added = self.try_change(|d| d.add_part(sort));
        self.settle();
        let id = added.map_err(|e| e.to_string())??;
        self.selection.set(Some(id));
        Ok(())
    }
}

/// The measurements of a part, to change. Says why they can't be as typed.
pub(super) fn part_fields(ui: &mut Ui, body: &mut Body) -> Option<String> {
    let BodyKind::Part(part) = &body.kind else {
        return None;
    };
    let mut values = part.values().clone();
    let sort = values.sort();
    let mut typed = None;
    let now_text = values.text().to_owned();
    settings_grid(ui, "design_part", |ui| {
        if !sort.presets.is_empty() {
            ui.label("Size");
            let now = values.preset().map_or("Own", |p| p.name);
            egui::ComboBox::from_id_salt("part_size")
                .selected_text(now)
                .show_ui(ui, |ui| {
                    for preset in sort.presets {
                        if ui
                            .selectable_label(now == preset.name, preset.name)
                            .clicked()
                        {
                            values.take(preset);
                        }
                    }
                });
            ui.end_row();
        }
        for (field, value) in values.fields_mut() {
            ui.label(field.label);
            match field.what {
                What::Length(least, most) => {
                    let number = egui::DragValue::new(value).speed(0.05).max_decimals(3);
                    let number = number.range(least..=most).suffix(" mm");
                    ui.add(number.update_while_editing(false));
                }
                What::Count(least, most) => {
                    let number = egui::DragValue::new(value).speed(0.1).max_decimals(0);
                    let number = number.range(least..=most);
                    ui.add(number.update_while_editing(false));
                }
                What::Angle(least, most) => {
                    let number = egui::DragValue::new(value).speed(0.5).max_decimals(1);
                    let number = number.range(least..=most).suffix("°");
                    ui.add(number.update_while_editing(false));
                }
                What::Text(_) => typed = typed_text(ui, &now_text, body.id),
                What::Choice(names) => {
                    let mut choice = *value as usize;
                    egui::ComboBox::from_id_salt(field.key).show_index(
                        ui,
                        &mut choice,
                        names.len(),
                        |i| names[i],
                    );
                    *value = choice as f64;
                }
            }
            ui.end_row();
        }
    });
    if let Some(text) = typed {
        values.set_text(&text);
    }
    if values == *part.values() {
        return None;
    }
    body.set_part(values).err()
}

/// A field for text. Gives what was typed once Enter is pressed or another place clicked,
/// so that a part is not built for each letter.
fn typed_text(ui: &mut Ui, now: &str, body: BodyId) -> Option<String> {
    let id = ui.id().with(("part_text", body));
    let typed = ui.data(|d| d.get_temp::<String>(id));
    let mut text = typed.unwrap_or_else(|| now.to_owned());
    let field = ui.add(egui::TextEdit::singleline(&mut text).desired_width(160.0));
    if field.has_focus() {
        ui.data_mut(|d| d.insert_temp(id, text));
        return None;
    }
    if field.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        return (text != now).then_some(text);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_a_part_is_added_selected_and_undone() {
        let mut tab = DesignTab::default();
        let hole = SORTS.iter().find(|s| s.hole).expect("a hole");
        tab.add_part(hole).expect("a part");
        let [body] = tab.doc.design().bodies.as_slice() else {
            panic!("one body");
        };
        assert!(body.hole && tab.selection.contains(body.id));
        let name = format!("Added {}", hole.label);
        assert_eq!(tab.undo_name(), Some(name));
        tab.undo();
        assert!(tab.doc.design().bodies.is_empty());
    }
}

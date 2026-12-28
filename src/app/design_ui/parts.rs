//! The Parts card, and the measurements of a selected part.

use super::*;
use crate::design::fonts;
use crate::design::parts::{Field, Sort, What, SORTS};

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
    pub(super) fn add_part(&mut self, sort: &'static Sort) -> Result<(), String> {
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
    let (mut typed, mut picked) = (None, None);
    let now_text = values.text().to_owned();
    let now_family = values.family().to_owned();
    let font_problem = values.font_problem();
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
                What::Length(..) | What::Count(..) | What::Angle(..) | What::Choice(_) => {
                    number_field(ui, field, value);
                }
                What::Text(_) => typed = typed_text(ui, &now_text, ""),
                What::Family => {
                    ui.vertical(|ui| {
                        picked = family_choice(ui, &now_family);
                        if let Some(why) = &font_problem {
                            ui.colored_label(theme::WARNING, why);
                        }
                    });
                }
            }
            ui.end_row();
        }
    });
    if let Some(text) = typed {
        values.set_text(&text);
    }
    if let Some(family) = picked {
        values.set_family(&family);
    }
    if values == *part.values() {
        return None;
    }
    body.set_part(values).err()
}

/// A field for a number of a part, without its label. Does nothing for a text or a font.
pub(super) fn number_field(ui: &mut Ui, field: &Field, value: &mut f64) {
    match field.what {
        What::Length(least, most) => {
            length_value(ui, value, 0.05, 3, least..=most);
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
        What::Choice(names) => {
            let mut choice = *value as usize;
            let list = egui::ComboBox::from_id_salt(field.key);
            list.show_index(ui, &mut choice, names.len(), |i| names[i]);
            *value = choice as f64;
        }
        What::Text(_) | What::Family => {}
    }
}

/// A list of the installed fonts. Gives the one that was picked, empty for none of them.
pub(super) fn family_choice(ui: &mut Ui, now: &str) -> Option<String> {
    const NONE: &str = "None";
    let mut picked = None;
    let shown = if now.is_empty() { NONE } else { now };
    egui::ComboBox::from_id_salt("family")
        .selected_text(shown)
        .width(160.0)
        .truncate()
        .show_ui(ui, |ui| {
            if ui.selectable_label(now.is_empty(), NONE).clicked() {
                picked = Some(String::new());
            }
            for name in fonts::families() {
                if ui.selectable_label(now == name, name).clicked() {
                    picked = Some(name.clone());
                }
            }
        });
    picked
}

/// A field for text. Gives what was typed once Enter is pressed or another place clicked,
/// so that a part is not built for each letter. Shift and Enter start a new line. `hint` is
/// shown while it is empty.
pub(super) fn typed_text(ui: &mut Ui, now: &str, hint: &str) -> Option<String> {
    let id = ui.id().with("part_text");
    let typed = ui.data(|d| d.get_temp::<String>(id));
    let mut text = typed.unwrap_or_else(|| now.to_owned());
    let new_line = egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Enter);
    let field = egui::TextEdit::multiline(&mut text)
        .desired_width(160.0)
        .desired_rows(1)
        .hint_text(hint)
        .return_key(new_line);
    let field = ui.add(field).on_hover_text("Shift+Enter starts a new line");
    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
    if field.has_focus() && enter {
        field.surrender_focus();
        ui.data_mut(|d| d.remove::<String>(id));
        return (text != now).then_some(text);
    }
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
    fn test_enter_ends_the_typing_and_with_shift_starts_a_line() {
        let ctx = egui::Context::default();
        let frame = |events: Vec<egui::Event>, focus: bool| {
            let mut typed = None;
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                if focus {
                    ui.memory_mut(|m| m.move_focus(egui::FocusDirection::Next));
                }
                typed = typed_text(ui, "", "").or(typed.take());
            });
            out.textures_delta.clear();
            typed
        };
        let enter = |modifiers| {
            let key = egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            };
            vec![egui::Event::ModifiersChanged(modifiers), key]
        };
        assert_eq!(frame(vec![], true), None);
        assert_eq!(frame(vec![], false), None);
        assert_eq!(frame(vec![egui::Event::Text("a".into())], false), None);
        assert_eq!(frame(enter(egui::Modifiers::SHIFT), false), None);
        assert_eq!(frame(vec![egui::Event::Text("b".into())], false), None);
        let done = frame(enter(egui::Modifiers::NONE), false);
        assert_eq!(done.as_deref(), Some("a\nb"));
        assert_eq!(frame(vec![], false), None);
    }

    /// A tab with a text in a font that no computer has.
    fn with_a_text() -> (DesignTab, BodyId) {
        let mut tab = DesignTab::default();
        let text = SORTS.iter().find(|s| s.id == "text").expect("text");
        tab.add_part(text).expect("a part");
        let id = tab.doc.design().bodies[0].id;
        tab.change(|d| {
            let body = d.body_mut(id).expect("a body");
            let BodyKind::Part(part) = &body.kind else {
                panic!("a part");
            };
            let mut values = part.values().clone();
            values.set_family("No Such Font");
            body.set_part(values).expect("a text");
        });
        (tab, id)
    }

    #[test]
    fn test_a_font_that_is_not_installed_is_told_and_kept() {
        let (mut tab, _) = with_a_text();
        tab.settle();
        let before = tab.doc.revision();
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            tab.properties(ui, (220.0, 220.0));
        });
        out.textures_delta.clear();
        let said = |shape: &egui::epaint::ClippedShape| match &shape.shape {
            egui::Shape::Text(text) => text.galley.text().contains("not installed here"),
            _ => false,
        };
        assert!(out.shapes.iter().any(said));
        assert_eq!(tab.doc.revision(), before);
    }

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

//! The tabs above the Design view, one for each plate of the design, and moving shapes
//! between plates.

use super::*;

/// What was done with the tabs.
enum Done {
    Show(PlateId),
    Add,
    Remove(PlateId),
    Arrange,
}

impl DesignTab {
    /// Shows another plate. This is not an undo step, and nothing to save.
    fn show_plate(&mut self, plate: PlateId) {
        self.settle();
        let was_saved = !self.is_changed();
        // INTENTIONAL: a plate that is not there is not shown.
        let _ = self.doc.edit(|d| d.active_plate = plate);
        if was_saved {
            self.mark_saved();
        }
        self.after_switch();
    }

    /// Lets go of what is on a plate that is no longer shown.
    fn after_switch(&mut self) {
        self.selection.keep_existing(self.doc.design());
        self.first_face = None;
        self.measuring.start_over();
        self.sketching.let_go();
    }

    /// Changes the plates, as one undo step.
    fn change_plates<T>(&mut self, change: impl FnOnce(&mut Design) -> T) -> Option<T> {
        self.settle();
        let done = self.change(change);
        self.settle();
        self.after_switch();
        done
    }

    /// Lays out the plate's shapes and says what came of it.
    fn arrange(&mut self, bed: (f32, f32)) -> String {
        if !self.scene.is_current(&self.doc) {
            return "The design is still being worked out. Try again in a moment.".into();
        }
        let shown = self.scene.shown(self.doc.design());
        let finished = shown.map(|(body, shape)| (body.id, shape.bounds)).collect();
        match self.change_plates(|d| d.arrange(&finished, bed)) {
            None | Some(0) => "Arranged the plate.".into(),
            Some(1) => "Arranged the shapes, with a new plate for the rest.".into(),
            Some(n) => format!("Arranged the shapes, with {n} new plates for the rest."),
        }
    }

    /// Which plate the selected shapes are on, to move them to another.
    pub(super) fn plate_field(&mut self, ui: &mut Ui) {
        let design = self.doc.design();
        if design.plates.len() < 2 || self.selection.ids().is_empty() {
            return;
        }
        let now = design.active_plate;
        let locked = |id: &BodyId| design.body(*id).is_some_and(|b| b.locked);
        let free = !self.selection.ids().iter().any(locked);
        let mut to = None;
        ui.horizontal(|ui| {
            ui.label("Plate");
            ui.add_enabled_ui(free, |ui| {
                let name = design.plates.iter().find(|p| p.id == now);
                egui::ComboBox::from_id_salt("body_plate")
                    .selected_text(name.map_or("", |p| p.name.as_str()))
                    .show_ui(ui, |ui| {
                        for plate in &design.plates {
                            let on = plate.id == now;
                            if ui.selectable_label(on, &plate.name).clicked() && !on {
                                to = Some(plate.id);
                            }
                        }
                    });
            });
        });
        if let Some(plate) = to {
            let ids = self.selection.ids().to_vec();
            self.change_plates(|d| d.put_on_plate(&ids, plate));
        }
    }

    /// The tabs: one for each plate with its number of shapes, a "+" to add one, and a
    /// cross to remove an empty one. A right click changes the name. Gives a line for the
    /// status bar.
    fn plate_tabs(&mut self, ui: &mut Ui, bed: (f32, f32)) -> Option<String> {
        let design = self.doc.design();
        let mut done = None;
        let mut renamed = None;
        ui.horizontal_wrapped(|ui| {
            for plate in &design.plates {
                let on = plate.id == design.active_plate;
                let label = match design.bodies.iter().filter(|b| b.plate == plate.id).count() {
                    0 => plate.name.clone(),
                    n => format!("{} ({n})", plate.name),
                };
                let tab = ui.selectable_label(on, label);
                if tab.clicked() {
                    done = Some(Done::Show(plate.id));
                }
                tab.context_menu(|ui| {
                    let mut name = plate.name.clone();
                    ui.label("Name");
                    if ui.text_edit_singleline(&mut name).changed() {
                        renamed = Some((plate.id, name));
                    }
                });
                if on && design.plates.len() > 1 {
                    let empty = design.plate_is_empty(plate.id);
                    let cross = ui.add_enabled(empty, egui::Button::new("×").small());
                    let cross = cross
                        .on_hover_text("Remove this plate")
                        .on_disabled_hover_text("Clear the plate first to remove it");
                    if cross.clicked() {
                        done = Some(Done::Remove(plate.id));
                    }
                }
            }
            let add = ui.small_button("+");
            if add.on_hover_text("Add a plate to the design").clicked() {
                done = Some(Done::Add);
            }
            let hint = "Lay the plate's shapes out side by side, on new plates too when one is \
                        not enough. Locked shapes stay.";
            let any = design.bodies.iter().any(|b| b.plate == design.active_plate);
            let arrange = ui.add_enabled(any, egui::Button::new("Arrange").small());
            if arrange.on_hover_text(hint).clicked() {
                done = Some(Done::Arrange);
            }
        });
        if let Some((id, name)) = renamed {
            self.change(|d| {
                if let Some(plate) = d.plates.iter_mut().find(|p| p.id == id) {
                    plate.name = name;
                }
            });
        }
        match done? {
            Done::Show(plate) => self.show_plate(plate),
            Done::Add => {
                self.change_plates(Design::add_plate);
            }
            Done::Remove(plate) => {
                self.change_plates(|d| d.remove_plate(plate));
            }
            Done::Arrange => return Some(self.arrange(bed)),
        }
        None
    }
}

impl GcodeCraftApp {
    /// Draws the plates' tabs at the top of the view.
    pub(super) fn design_plate_tabs(&mut self, ui: &mut Ui, rect: egui::Rect) {
        let bed = (self.printer.bed_x, self.printer.bed_y);
        let tabs = egui::Rect::from_min_max(
            rect.min + egui::vec2(10.0, 10.0),
            egui::pos2(rect.right() - VIEW_BUTTONS_ROOM, rect.top() + 38.0),
        );
        let layout = egui::UiBuilder::new().max_rect(tabs);
        let said = ui.scope_builder(layout, |ui| self.design.plate_tabs(ui, bed));
        if let Some(text) = said.inner {
            self.status = text;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_showing_a_plate_is_no_change_and_moving_a_shape_is_one() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("added");
        tab.change_plates(Design::add_plate);
        assert_eq!(tab.undo_name().as_deref(), Some("Added a plate"));
        assert!(tab.selection.ids().is_empty(), "it is on the other plate");
        let [first, second] = [0, 1].map(|i| tab.doc.design().plates[i].id);
        tab.mark_saved();
        tab.show_plate(first);
        assert_eq!(tab.doc.design().active_plate, first);
        assert!(!tab.is_changed());
        assert_eq!(tab.undo_name().as_deref(), Some("Added a plate"));
        let id = tab.doc.design().bodies[0].id;
        tab.change_plates(|d| d.put_on_plate(&[id], second));
        let name = tab.undo_name();
        assert_eq!(name.as_deref(), Some("Moved to another plate: Box"));
        assert!(tab.is_changed());
        tab.undo();
        assert_eq!(tab.doc.design().bodies[0].plate, first);
    }

    #[test]
    fn test_every_plate_goes_to_its_own_in_prepare() {
        let mut app = GcodeCraftApp::for_tests();
        app.design.add_shape(Primitive::DEFAULTS[0]).expect("added");
        // The second one stays empty.
        app.design.change_plates(Design::add_plate);
        app.design.change_plates(Design::add_plate);
        app.design.add_shape(Primitive::DEFAULTS[3]).expect("added");
        app.design.scene.settle(&app.design.doc);
        assert!(app.send_design(true), "{}", app.status);
        let names = |app: &GcodeCraftApp| -> Vec<Vec<String>> {
            let plates = app.all_plates().into_iter();
            plates
                .map(|p| p.into_iter().map(|o| o.name).collect())
                .collect()
        };
        let all = [vec!["Box".to_string()], vec![], vec!["Sphere".to_string()]];
        assert_eq!(names(&app), all);
        assert_eq!(app.active_plate, 2);
        // Again it replaces them, and one alone leaves the others.
        assert!(app.send_design(true));
        assert!(app.send_design(false));
        assert_eq!(names(&app), all);
    }
}

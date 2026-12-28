//! The My shapes card: saving what is selected, to add it again in any design.

use super::*;

impl GcodeCraftApp {
    /// Saves what is selected under the name of its first shape.
    pub(super) fn save_own_shape(&mut self) {
        let design = self.design.doc.design();
        let ids = self.design.selection.ids();
        let Some(first) = ids.first().and_then(|id| design.body(*id)) else {
            return;
        };
        let saved = self.own_shapes.save(&first.name, &design.excerpt(ids));
        self.status = match saved {
            Ok(name) => format!("\"{name}\" is under My shapes now."),
            Err(why) => why,
        };
    }

    /// Adds a saved shape to the design, as one undo step, and selects it.
    pub(super) fn add_own_shape(&mut self, name: &str) {
        let saved = match self.own_shapes.read(name) {
            Ok(saved) => saved,
            Err(why) => {
                self.status = why;
                return;
            }
        };
        let tab = &mut self.design;
        tab.settle();
        let added = tab.try_change(|d| d.insert(saved));
        tab.settle();
        self.status = match added {
            Ok(ids) => {
                tab.selection.set(None);
                ids.into_iter().for_each(|id| tab.selection.toggle(id));
                format!("{name} added to the design.")
            }
            Err(why) => why.to_string(),
        };
    }

    /// The My shapes card.
    pub(super) fn own_shapes_card(&mut self, ui: &mut Ui) {
        let (mut add, mut remove) = (None, None);
        ui.horizontal_wrapped(|ui| {
            for name in self.own_shapes.names() {
                let button = ui.button(name);
                let button = button.on_hover_text("Click to add it; right-click to delete it");
                if button.clicked() {
                    add = Some(name.clone());
                }
                button.context_menu(|ui| {
                    if ui.button("Delete from My shapes").clicked() {
                        remove = Some(name.clone());
                        ui.close();
                    }
                });
            }
        });
        let any = !self.design.selection.ids().is_empty();
        let save = ui.add_enabled(any, egui::Button::new("Save what is selected"));
        if save
            .on_hover_text("Under the name of the first shape selected, to add it to any design")
            .clicked()
        {
            self.save_own_shape();
        }
        if let Some(name) = add {
            self.add_own_shape(&name);
        }
        if let Some(name) = remove {
            self.status = match self.own_shapes.remove(&name) {
                Ok(()) => format!("\"{name}\" was deleted from My shapes."),
                Err(why) => why,
            };
        }
    }
}

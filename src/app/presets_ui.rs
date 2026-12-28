//! The person's own presets in the Prepare panel: save the current filament or process
//! settings under a name, pick them again from the same lists as the built-in ones,
//! delete them, and import or export them as a JSON file (`crate::presets`).

use super::dialogs::Picked;
use super::*;
use crate::presets::ProcessPreset;

/// Which kind of preset is being named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PresetKind {
    Filament,
    Process,
}

/// The file extension for exported presets.
const EXTENSION: &str = "json";

impl GcodeCraftApp {
    /// The filament list: the built-in filaments, then the person's own.
    pub(super) fn refresh_filaments(&mut self) {
        let mut list = Filament::presets();
        list.extend(self.presets.filaments.iter().cloned());
        self.filaments = list;
    }

    /// The person's own process preset in use: the one that was picked, also once its
    /// settings have been edited, or else one whose settings are the current ones.
    pub(super) fn current_process_preset(&self) -> Option<&ProcessPreset> {
        let own = &self.presets.processes;
        let picked = self.process_preset.as_ref();
        picked
            .and_then(|name| own.iter().find(|p| p.name == *name))
            .or_else(|| {
                let same = own.iter().find(|p| p.settings == self.settings);
                same.filter(|_| self.quality.is_none())
            })
    }

    /// Whether the settings differ from the person's own preset they started from.
    pub(super) fn process_preset_is_edited(&self) -> bool {
        self.current_process_preset()
            .is_some_and(|p| p.settings != self.settings)
    }

    /// The name shown for the process settings: a preset, marked when it was edited, a
    /// quality, or "Custom".
    pub(super) fn process_shown(&self) -> String {
        match (self.current_process_preset(), self.quality) {
            (Some(p), _) if p.settings != self.settings => format!("{} (edited)", p.name),
            (Some(p), _) => p.name.clone(),
            (None, Some(q)) => q.label().to_string(),
            (None, None) => "Custom".to_string(),
        }
    }

    /// Changes the print settings. A preset of the person's own stays selected; a quality
    /// stays only while the settings are still its own.
    pub(super) fn edit_settings(&mut self, change: impl FnOnce(&mut PrintSettings)) {
        let own = self.current_process_preset().map(|p| p.name.clone());
        let before = self.settings.clone();
        change(&mut self.settings);
        if self.settings != before {
            self.process_preset = own;
            self.quality = Quality::ALL.into_iter().find(|q| q.matches(&self.settings));
        }
    }

    /// Puts a built-in quality in place.
    pub(super) fn pick_quality(&mut self, quality: Quality) {
        quality.apply(&mut self.settings);
        self.quality = Some(quality);
        self.process_preset = None;
    }

    /// Puts the process preset `name`'s settings in place.
    pub(super) fn apply_process_preset(&mut self, name: &str) {
        if let Some(p) = self.presets.processes.iter().find(|p| p.name == name) {
            self.settings = p.settings.clone();
            self.quality = Quality::ALL.into_iter().find(|q| q.matches(&self.settings));
            self.process_preset = Some(name.to_string());
        }
    }

    /// Keeps the edits in the preset they were made to.
    fn save_preset_changes(&mut self) {
        if let Some(name) = self.current_process_preset().map(|p| p.name.clone()) {
            self.save_preset(PresetKind::Process, &name);
        }
    }

    /// Goes back to the preset as it was saved.
    fn undo_preset_changes(&mut self) {
        if let Some(name) = self.current_process_preset().map(|p| p.name.clone()) {
            self.apply_process_preset(&name);
        }
    }

    /// Deletes the named preset; the settings in use stay as they are.
    fn delete_preset(&mut self, kind: PresetKind, name: &str) {
        let result = match kind {
            PresetKind::Filament => self.presets.delete_filament(name),
            PresetKind::Process => {
                self.process_preset = None;
                self.presets.delete_process(name)
            }
        };
        self.status = match result {
            Ok(()) => format!("Deleted the preset \"{name}\"."),
            Err(e) => e,
        };
        self.refresh_filaments();
    }

    /// Whether the selected filament is one of the person's own.
    fn filament_is_own(&self) -> bool {
        self.presets
            .filaments
            .iter()
            .any(|f| f.name == self.filament.name)
    }

    /// Saves the named preset; problems go to the status line.
    pub(super) fn save_preset(&mut self, kind: PresetKind, name: &str) {
        let result = match kind {
            PresetKind::Filament => {
                let f = Filament {
                    name: name.to_string(),
                    ..self.filament.clone()
                };
                self.presets.save_filament(&f).map(|()| {
                    self.filament.name = name.trim().to_string();
                })
            }
            PresetKind::Process => self.presets.save_process(name, &self.settings).map(|()| {
                self.process_preset = Some(name.trim().to_string());
            }),
        };
        self.status = match result {
            Ok(()) => format!("Saved the preset \"{}\".", name.trim()),
            Err(e) => e,
        };
        self.refresh_filaments();
    }

    /// "Save as…" and "Delete" under a preset list, or the name box while naming one.
    pub(super) fn preset_buttons(&mut self, ui: &mut Ui, kind: PresetKind) {
        if let Some((k, name)) = &mut self.naming {
            if *k == kind {
                let mut done = None;
                ui.horizontal(|ui| {
                    let edit = ui.add(
                        egui::TextEdit::singleline(name)
                            .hint_text("Preset name")
                            .desired_width(140.0),
                    );
                    edit.request_focus();
                    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.button("Save").clicked() || enter {
                        done = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        done = Some(false);
                    }
                });
                if let Some(save) = done {
                    let name = name.clone();
                    self.naming = None;
                    if save {
                        self.save_preset(kind, &name);
                    }
                }
                return;
            }
        }
        if kind == PresetKind::Process && self.process_preset_is_edited() {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .small_button("Save changes")
                    .on_hover_text("Keep the changed settings in this preset")
                    .clicked()
                {
                    self.save_preset_changes();
                }
                if ui
                    .small_button("Undo changes")
                    .on_hover_text("Go back to this preset as it was saved")
                    .clicked()
                {
                    self.undo_preset_changes();
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .small_button("Save as preset…")
                .on_hover_text("Keep these settings under a name of your own")
                .clicked()
            {
                self.naming = Some((kind, String::new()));
            }
            let own = match kind {
                PresetKind::Filament => self.filament_is_own().then(|| self.filament.name.clone()),
                PresetKind::Process => self.current_process_preset().map(|p| p.name.clone()),
            };
            if let Some(name) = own {
                if ui
                    .small_button("Delete preset")
                    .on_hover_text(format!("Remove your preset \"{name}\""))
                    .clicked()
                {
                    self.delete_preset(kind, &name);
                }
            }
            if kind == PresetKind::Process {
                if ui
                    .small_button("Import…")
                    .on_hover_text("Add presets from a file exported by GcodeCraft")
                    .clicked()
                    && self.screenshot.is_none()
                {
                    self.ask_file(|| {
                        rfd::FileDialog::new()
                            .add_filter("GcodeCraft presets", &[EXTENSION])
                            .pick_file()
                            .map(Picked::ImportPresets)
                    });
                }
                let any = !self.presets.filaments.is_empty() || !self.presets.processes.is_empty();
                if ui
                    .add_enabled(any, egui::Button::new("Export…").small())
                    .on_hover_text("Save all your filament and process presets to a file")
                    .clicked()
                    && self.screenshot.is_none()
                {
                    let text = self.presets.export_json();
                    self.ask_file(move || {
                        let path = rfd::FileDialog::new()
                            .add_filter("GcodeCraft presets", &[EXTENSION])
                            .set_file_name("gcodecraft-presets.json")
                            .save_file()?;
                        Some(Picked::ExportPresets { path, text })
                    });
                }
            }
        });
    }

    /// Adds the presets in the file at `path`.
    pub(super) fn import_presets(&mut self, path: &Path) {
        let result = std::fs::read_to_string(path)
            .map_err(|e| format!("Could not read the presets file: {e}"))
            .and_then(|text| self.presets.import_json(&text))
            .and_then(|taken| self.presets.save().map(|()| taken));
        self.status = match result {
            Ok((f, p)) => format!("Imported {f} filament and {p} process preset(s)."),
            Err(e) => e,
        };
        self.refresh_filaments();
    }

    /// Writes exported presets to `path`.
    pub(super) fn write_presets(&mut self, path: &Path, text: &str) {
        self.status = match crate::fsutil::write_atomically(path, text.as_bytes()) {
            Ok(()) => format!("Exported the presets to {}.", path.display()),
            Err(e) => format!("Could not export the presets: {e}"),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_presets_ui_saved_presets_join_the_lists_and_apply() {
        let mut app = GcodeCraftApp::for_tests();
        let built_in = app.filaments.len();
        app.filament.nozzle_temp = 218;
        app.save_preset(PresetKind::Filament, " Silk PLA ");
        assert_eq!(app.filaments.len(), built_in + 1);
        assert_eq!(app.filaments[built_in].name, "Silk PLA");
        assert_eq!(app.filaments[built_in].nozzle_temp, 218);
        assert_eq!(
            app.filament.name, "Silk PLA",
            "the saved preset is selected"
        );
        assert!(app.filament_is_own());

        app.settings.walls = 5;
        app.save_preset(PresetKind::Process, "Strong");
        assert_eq!(
            app.current_process_preset().map(|p| p.name.as_str()),
            Some("Strong")
        );
        app.pick_quality(Quality::Standard);
        assert!(app.current_process_preset().is_none());
        app.apply_process_preset("Strong");
        assert_eq!(app.settings.walls, 5);
        assert_eq!(app.quality, None, "a preset of its own, not a quality");

        // A built-in name is refused with a message.
        app.save_preset(PresetKind::Filament, "PETG");
        assert!(app.status.contains("built-in"), "{}", app.status);
        assert_eq!(app.filaments.len(), built_in + 1);
    }

    /// The text drawn by one frame of the process part of the Prepare panel.
    fn process_panel_texts(app: &mut GcodeCraftApp) -> Vec<String> {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.process_profile_picker(ui);
        });
        out.textures_delta.clear();
        let texts = out.shapes.iter().filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
            _ => None,
        });
        texts.collect()
    }

    #[test]
    fn test_editing_a_saved_process_preset_keeps_it_selected() {
        let mut app = GcodeCraftApp::for_tests();
        app.settings.walls = 5;
        app.save_preset(PresetKind::Process, "PLA_Wood");
        app.edit_settings(|s| s.walls = 7);
        let shown = process_panel_texts(&mut app);
        assert!(
            shown.contains(&"PLA_Wood (edited)".to_string()),
            "{shown:?}"
        );
        assert!(shown.contains(&"Save changes".to_string()), "{shown:?}");
        // The saved preset itself changes only when asked to.
        assert_eq!(app.presets.processes[0].settings.walls, 5);

        app.undo_preset_changes();
        assert_eq!(app.settings.walls, 5);
        let shown = process_panel_texts(&mut app);
        assert!(shown.contains(&"PLA_Wood".to_string()), "{shown:?}");
        assert!(!shown.contains(&"Save changes".to_string()), "{shown:?}");

        app.edit_settings(|s| s.walls = 7);
        app.save_preset_changes();
        assert_eq!(app.presets.processes[0].settings.walls, 7);
        assert_eq!(app.presets.processes.len(), 1);
        let shown = process_panel_texts(&mut app);
        assert!(shown.contains(&"PLA_Wood".to_string()), "{shown:?}");
    }

    #[test]
    fn test_an_edited_preset_stays_when_it_happens_to_match_a_quality() {
        let mut app = GcodeCraftApp::for_tests();
        app.settings.walls = 5;
        app.save_preset(PresetKind::Process, "Strong");
        app.edit_settings(|s| *s = Quality::Draft.settings());
        assert_eq!(app.process_shown(), "Strong (edited)");
    }

    #[test]
    fn test_custom_is_shown_only_without_a_saved_preset() {
        let mut app = GcodeCraftApp::for_tests();
        assert_eq!(app.process_shown(), Quality::Standard.label());
        app.edit_settings(|s| s.walls = 7);
        assert_eq!(app.process_shown(), "Custom");
        app.save_preset(PresetKind::Process, "Strong");
        assert_eq!(app.process_shown(), "Strong");
        app.edit_settings(|s| s.walls = 8);
        app.delete_preset(PresetKind::Process, "Strong");
        assert_eq!(app.process_shown(), "Custom");
    }

    #[test]
    fn test_undo_and_projects_remember_the_edited_preset() {
        let mut app = GcodeCraftApp::for_tests();
        app.settings.walls = 5;
        app.save_preset(PresetKind::Process, "Strong");
        app.edit_settings(|s| s.walls = 7);
        let (state, project) = (app.capture(), app.current_project());
        app.pick_quality(Quality::Fine);
        assert_eq!(app.process_shown(), Quality::Fine.label());
        app.restore(state);
        assert_eq!(app.process_shown(), "Strong (edited)");
        app.pick_quality(Quality::Fine);
        app.apply_project(project.clone());
        assert_eq!(app.process_shown(), "Strong (edited)");
        // On a computer without that preset there is no name to show.
        app.presets.processes.clear();
        app.apply_project(project);
        assert_eq!(app.process_shown(), "Custom");
    }
}

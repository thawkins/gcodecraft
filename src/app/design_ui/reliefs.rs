//! Reliefs made from pictures: asking for the picture, and what can be set on one.

use super::viewing::units_of;
use super::*;
use crate::design::relief::{Dither, Relief, Settings, LEAST_HEIGHT, MOST_MM, PPI};
use crate::design::underlay::Picture;

impl GcodeCraftApp {
    /// Asks for a picture to make a relief of.
    pub(super) fn ask_relief(&mut self) {
        self.ask_file(|| {
            let path = rfd::FileDialog::new()
                .add_filter(
                    "Pictures (PNG, JPEG)",
                    &["png", "PNG", "jpg", "JPG", "jpeg", "JPEG"],
                )
                .pick_file()?;
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            Some(match Picture::read(&path) {
                Ok(picture) => {
                    let relief = Relief::of(picture.into(), Settings::default());
                    dialogs::Picked::Relief(name.into(), relief)
                }
                Err(why) => dialogs::Picked::Failed(format!("Could not use {name}: {why}")),
            })
        });
    }

    /// Adds a relief to the design, as one undo step, and selects it.
    pub(in crate::app) fn add_relief(&mut self, name: String, relief: Relief) {
        let tab = &mut self.design;
        if tab.unread.is_some() {
            self.status = "Start a new design first: this one could not be read.".into();
            return;
        }
        tab.settle();
        let added = tab.try_change(|d| d.add_relief(name.clone(), relief));
        tab.settle();
        self.status = match added {
            Ok(id) => {
                tab.selection.set(Some(id));
                format!("{name} is a relief now.")
            }
            Err(why) => why.to_string(),
        };
    }
}

/// What can be set on a relief. `nozzle` is how wide the printer's lines are.
pub(super) fn relief_fields(ui: &mut Ui, body: &mut Body, nozzle: f32) {
    let BodyKind::Relief(relief) = &body.kind else {
        return;
    };
    let mut new = *relief.settings();
    settings_grid(ui, "design_relief", |ui| {
        ui.label("Minimum height");
        length_value(ui, &mut new.low, 0.05, 2, LEAST_HEIGHT..=MOST_MM);
        ui.end_row();
        ui.label("Maximum height");
        length_value(ui, &mut new.high, 0.05, 2, new.low..=MOST_MM);
        ui.end_row();
        ui.label("Invert");
        ui.checkbox(&mut new.invert, "Light places are high")
            .on_hover_text("Off, dark places are, and the print shows the picture against light");
        ui.end_row();
        ui.label("Resolution");
        ui.add(
            egui::DragValue::new(&mut new.ppi)
                .speed(0.5)
                .max_decimals(1)
                .range(PPI[0]..=PPI[1])
                .update_while_editing(false)
                .suffix(" PPI"),
        )
        .on_hover_text("Samples to an inch");
        ui.end_row();
        ui.label("Dithering");
        egui::ComboBox::from_id_salt("relief_dither")
            .selected_text(new.dither.label())
            .show_ui(ui, |ui| {
                for dither in Dither::ALL {
                    ui.selectable_value(&mut new.dither, dither, dither.label());
                }
            })
            .response
            .on_hover_text("Makes greys of dots with only the two heights");
        ui.end_row();
        if new.dither == Dither::Threshold {
            ui.label("Threshold");
            let field = egui::DragValue::new(&mut new.threshold).speed(0.5);
            ui.add(field.update_while_editing(false))
                .on_hover_text("What is darker than this, from 0 to 255, is high");
            ui.end_row();
        }
    });
    let spacing = relief.spacing();
    if relief.is_reduced() {
        let apart = units_of(ui.ctx()).text(spacing as f32, 2);
        let why = format!("That is too fine for this size: its samples are {apart} apart.");
        ui.colored_label(theme::WARNING, why);
    }
    if relief.settings().dither != Dither::None && spacing < f64::from(nozzle) {
        let why = "The dots are smaller than the nozzle can print. Lower the resolution.";
        ui.colored_label(theme::WARNING, why);
    }
    if new != *relief.settings() {
        body.set_relief(relief.with(new));
    }
}

#[cfg(test)]
mod tests {
    use super::super::several::tests::Whole;
    use super::*;
    use crate::design::relief::tests::picture;

    const TOO_SMALL: &str = "The dots are smaller than the nozzle can print. Lower the resolution.";

    fn whole() -> Whole {
        let mut app = GcodeCraftApp::for_tests();
        let slope = picture(40, 20, |x, _| (x * 6) as u8);
        let relief = Relief::of(slope.into(), Settings::default());
        app.add_relief("Slope".into(), relief);
        assert_eq!(app.status, "Slope is a relief now.");
        Whole::new(app.design)
    }

    fn settings(whole: &Whole) -> Settings {
        let BodyKind::Relief(relief) = &whole.app.design.doc.design().bodies[0].kind else {
            panic!("no relief");
        };
        *relief.settings()
    }

    fn type_in(whole: &mut Whole, label: &str, text: &str) {
        whole.write(label, text);
        let key = |pressed| egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        whole.frame(vec![key(true), key(false)]);
        whole.frame(Vec::new());
        whole.frame(Vec::new());
    }

    #[test]
    fn test_the_card_sets_a_relief() {
        let mut whole = whole();
        type_in(&mut whole, "Maximum height", "5");
        assert_eq!(settings(&whole).high, 5.0);
        type_in(&mut whole, "Minimum height", "1.5");
        assert_eq!(settings(&whole).low, 1.5);
        type_in(&mut whole, "Resolution", "20");
        assert_eq!(settings(&whole).ppi, 20.0);
        let design = whole.app.design.doc.design();
        assert!(design.bodies[0].bounds().min.z.abs() < 1e-5);
        // Each is one step to undo.
        whole.app.design.undo();
        assert_eq!(settings(&whole).ppi, 63.5);
    }

    #[test]
    fn test_the_card_warns_of_dots_that_are_too_small() {
        let mut whole = whole();
        let seen = |whole: &mut Whole, dither, ppi| {
            whole.app.design.change(|d| {
                let body = &mut d.bodies[0];
                let BodyKind::Relief(relief) = &body.kind else {
                    panic!("no relief");
                };
                let new = Settings {
                    dither,
                    ppi,
                    ..*relief.settings()
                };
                let new = relief.with(new);
                body.set_relief(new);
            });
            whole.frame(Vec::new());
            whole.frame(Vec::new());
            whole.has(TOO_SMALL)
        };
        assert!(!seen(&mut whole, Dither::None, 200.0));
        assert!(seen(&mut whole, Dither::Atkinson, 200.0));
        assert!(!seen(&mut whole, Dither::Atkinson, 40.0));
        whole.app.printer.nozzle_diameter = 0.8;
        assert!(seen(&mut whole, Dither::Atkinson, 40.0));
        assert!(!whole.has("That is too fine for this size: its samples are 0.14 mm apart."));
        seen(&mut whole, Dither::None, 1000.0);
        assert!(whole.has("That is too fine for this size: its samples are 0.14 mm apart."));
    }
}

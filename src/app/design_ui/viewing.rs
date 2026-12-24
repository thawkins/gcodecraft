//! How the Design view shows and moves things: the units of lengths, and which axes a
//! dragged shape follows.

use super::*;
use crate::design::units::Units;
use eframe::emath::Numeric;
use std::ops::RangeInclusive;

/// Held down, it swaps between the plate's axes and a shape's own.
const OWN_AXES_KEY: egui::Key = egui::Key::J;

/// The units of the fields being drawn.
fn units_of(ctx: &egui::Context) -> Units {
    ctx.data(|d| d.get_temp(units_id())).unwrap_or_default()
}

fn units_id() -> egui::Id {
    egui::Id::new("design units")
}

/// A length to drag or type, kept in mm but shown and typed in the person's units. The
/// speed and the range are in mm; `decimals` is how many to show of a mm.
pub(super) fn length_value<N: Numeric>(
    ui: &mut Ui,
    value: &mut N,
    speed: f64,
    decimals: usize,
    range: RangeInclusive<N>,
) -> egui::Response {
    let units = units_of(ui.ctx());
    let (least, most) = (range.start().to_f64(), range.end().to_f64());
    if units == Units::Millimetres {
        let field = egui::DragValue::new(value).speed(speed).range(range);
        let field = field.max_decimals(decimals).suffix(units.suffix());
        let field = field.custom_parser(move |typed| units.read(typed));
        return ui.add(field.update_while_editing(false));
    }
    // An inch needs more decimals than a mm for the same length.
    let decimals = decimals + 1;
    let now = value.to_f64();
    let written = units.number(now, decimals);
    let mut shown = units.shown(now);
    let field = egui::DragValue::new(&mut shown)
        .speed(units.shown(speed))
        .range(units.shown(least)..=units.shown(most))
        .max_decimals(decimals + 1)
        .suffix(units.suffix())
        .custom_formatter(|shown, _| units.number(units.in_mm(shown), decimals))
        // Going into the field and out again must not round the length to what it shows.
        .custom_parser(|typed| match typed.trim() == written {
            true => Some(units.shown(now)),
            false => units.read(typed).map(|mm| units.shown(mm)),
        })
        .update_while_editing(false);
    let response = ui.add(field);
    if response.changed() {
        let mm = units.in_mm(shown);
        let mm = if response.dragged() {
            units.rounded(mm)
        } else {
            mm
        };
        *value = N::from_f64(mm.clamp(least, most));
    }
    response
}

impl GcodeCraftApp {
    /// Hands the person's settings to the Design page, before it is drawn.
    pub(in crate::app) fn follow_design_settings(&mut self) {
        let units = self.design_settings.units;
        self.design.grid = snap::Grid {
            units,
            corner: Vec3::new(-self.printer.bed_x / 2.0, -self.printer.bed_y / 2.0, 0.0),
        };
        self.egui_ctx.data_mut(|d| d.insert_temp(units_id(), units));
        let typing = self.egui_ctx.memory(|m| m.focused().is_some());
        let held = !typing && self.egui_ctx.input(|i| i.key_down(OWN_AXES_KEY));
        self.design.own_axes = self.design_settings.own_axes != held;
    }

    /// Keeps the settings for next time.
    fn save_design_settings(&mut self) {
        if let Err(why) = self.design_settings.save() {
            self.status = why;
        }
    }

    /// The View card.
    pub(super) fn view_settings(&mut self, ui: &mut Ui) {
        let before = self.design_settings.clone();
        let now = &mut self.design_settings;
        settings_grid(ui, "design_view", |ui| {
            ui.label("Lengths in");
            egui::ComboBox::from_id_salt("units")
                .selected_text(now.units.label())
                .show_ui(ui, |ui| {
                    for units in Units::ALL {
                        ui.selectable_value(&mut now.units, units, units.label());
                    }
                })
                .response
                .on_hover_text("The design itself stays in mm, as do files and slicing");
            ui.end_row();
        });
        ui.checkbox(&mut now.own_axes, "Move along a shape's own axes")
            .on_hover_text("Hold J to do the other for as long as you hold it");
        if self.design_settings != before {
            self.save_design_settings();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Types into a length field; gives the length after it.
    fn typed(units: Units, start: f32, text: Option<&str>) -> f32 {
        let ctx = egui::Context::default();
        ctx.data_mut(|d| d.insert_temp(units_id(), units));
        let mut value = start;
        let mut place = egui::Rect::NOTHING;
        let mut frame = |events: Vec<egui::Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut drawn = ctx.run_ui(input, |ui| {
                place = length_value(ui, &mut value, 0.5, 2, 0.0..=1000.0).rect;
            });
            drawn.textures_delta.clear();
            place.center()
        };
        let at = frame(Vec::new());
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        frame(vec![egui::Event::PointerMoved(at)]);
        frame(vec![button(true)]);
        frame(vec![button(false)]);
        frame(Vec::new());
        if let Some(text) = text {
            frame(vec![egui::Event::Text(text.into())]);
        }
        let enter = |pressed| egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Default::default(),
        };
        frame(vec![enter(true)]);
        frame(vec![enter(false)]);
        value
    }

    #[test]
    fn test_lengths_are_typed_in_the_chosen_units() {
        assert_eq!(typed(Units::Millimetres, 20.0, Some("12.5")), 12.5);
        assert_eq!(typed(Units::Inches, 20.0, Some("0.5")), 12.7);
        assert_eq!(typed(Units::Fractions, 20.0, Some("1 1/2")), 38.1);
        assert_eq!(typed(Units::Fractions, 20.0, Some("30 mm")), 30.0);
        // Only looking at the field leaves the length exactly as it was.
        for units in Units::ALL {
            assert_eq!(typed(units, 20.0, None), 20.0, "{units:?}");
        }
    }
}

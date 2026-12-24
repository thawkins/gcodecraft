//! How the Design view shows and moves things: the units of lengths, which axes a dragged
//! shape follows, how many aids are drawn, and which panels there are around it.

use super::*;
use crate::design::settings::{Aid, Detail};
use crate::design::units::Units;
use eframe::emath::Numeric;
use std::ops::RangeInclusive;

/// Held down, it swaps between the plate's axes and a shape's own.
const OWN_AXES_KEY: egui::Key = egui::Key::J;
/// Held down, it shows all aids.
const PEEK_KEY: egui::Key = egui::Key::Q;

/// What is around the Design view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::app) enum Screen {
    #[default]
    All,
    /// Without the panel on the right.
    Focus,
    /// Only the shapes, with a small bar.
    Presentation,
}

/// The units of the fields being drawn.
pub(super) fn units_of(ctx: &egui::Context) -> Units {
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
        let held = |key| !typing && self.egui_ctx.input(|i| i.key_down(key));
        self.design.own_axes = self.design_settings.own_axes != held(OWN_AXES_KEY);
        self.design.detail = match self.design.screen {
            Screen::Presentation => Detail::new(0),
            Screen::All | Screen::Focus if held(PEEK_KEY) => Detail::default(),
            Screen::All | Screen::Focus => self.design_settings.detail,
        };
    }

    /// Keeps the settings for next time.
    pub(super) fn save_design_settings(&mut self) {
        if let Err(why) = self.design_settings.save() {
            self.status = why;
        }
    }

    /// Shows more or less in the view.
    pub(super) fn change_detail(&mut self, by: i8) {
        let level = self.design_settings.detail.level();
        self.design_settings.detail = Detail::new(level.saturating_add_signed(by));
        let label = self.design_settings.detail.label();
        self.status = format!("{label}.");
        self.save_design_settings();
    }

    /// Whether the panels around the Design view are there.
    pub(in crate::app) fn design_screen(&self) -> Screen {
        match self.mode {
            Mode::Design => self.design.screen,
            Mode::Prepare | Mode::Preview | Mode::Printer => Screen::All,
        }
    }

    /// Esc: from an earlier state to the latest, or else back to all panels.
    pub(in crate::app) fn leave_design_screen(&mut self) {
        if self.design.is_looking_back() {
            self.design.stop_looking();
        } else {
            self.design.screen = Screen::All;
        }
    }

    /// The Design view as a picture to turn, with a small bar to leave it.
    pub(super) fn present(&mut self, ui: &mut Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        paint_background(&painter, rect);
        let bed = &self.printer;
        let (x, y, z) = (bed.bed_x, bed.bed_y, bed.max_z);
        view3d::draw_plate(&painter, &self.camera, rect, x, y, z, None);
        if response.dragged_by(egui::PointerButton::Primary) {
            self.camera.orbit(response.drag_delta(), -89.0);
        } else if response.dragged() {
            self.camera.pan(response.drag_delta(), rect);
        }
        if response.hovered() {
            self.camera.zoom(ui.input(|i| i.smooth_scroll_delta.y));
        }
        let tab = &mut self.design;
        tab.scene.update(&tab.doc);
        if tab.is_working() {
            ui.ctx().request_repaint();
        }
        let shown = DesignView {
            doc: &tab.doc,
            scene: &tab.scene,
            selection: &Selection::default(),
            hovered: None,
            opened: None,
            hatch: None,
        };
        view::draw(&painter, &self.camera, rect, &shown, &mut tab.view_cache);
        self.view_buttons(ui, rect, 0.0);
        let bar = egui::Rect::from_center_size(
            egui::pos2(rect.center().x, rect.bottom() - 30.0),
            egui::vec2(170.0, 30.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
            let button = egui::Button::new("Back to editing (Esc)").min_size(bar.size());
            if ui.add(button).clicked() {
                self.design.screen = Screen::All;
            }
        });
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
            ui.label("Detail");
            ui.vertical(|ui| {
                let mut level = now.detail.level();
                let slider = egui::Slider::new(&mut level, 0..=Detail::MOST).show_value(false);
                ui.add(slider)
                    .on_hover_text("Hides one kind of aid after the other; hold Q to see all");
                now.detail = Detail::new(level);
                dim(ui, &now.detail.label());
            });
            ui.end_row();
        });
        ui.checkbox(&mut now.own_axes, "Move along a shape's own axes")
            .on_hover_text("Hold J to do the other for as long as you hold it");
        if self.design_settings != before {
            self.save_design_settings();
        }
    }
}

impl DesignTab {
    pub(super) fn shows(&self, aid: Aid) -> bool {
        self.detail.shows(aid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_presentation_hides_the_panels_and_esc_brings_them_back() {
        let mut app = GcodeCraftApp::for_tests();
        app.mode = Mode::Design;
        app.design_settings.detail = Detail::new(4);
        app.follow_design_settings();
        assert!(app.design.shows(Aid::Sizes) && !app.design.shows(Aid::Labels));
        app.design.screen = Screen::Presentation;
        app.follow_design_settings();
        assert!(!app.design.shows(Aid::Grid));
        assert_eq!(app.design_screen(), Screen::Presentation);
        app.mode = Mode::Prepare;
        assert_eq!(app.design_screen(), Screen::All, "only on the Design page");
        app.mode = Mode::Design;
        app.leave_design_screen();
        assert_eq!(app.design_screen(), Screen::All);
        app.change_detail(-1);
        assert_eq!(app.design_settings.detail.level(), 3);
    }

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

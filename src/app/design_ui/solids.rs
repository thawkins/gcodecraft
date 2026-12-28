//! Making solids from sketches in the window, and changing them.

use super::viewing::units_of;
use super::*;
use crate::design::hatch::{Hatch, PER_INCH};
use crate::design::primitive::{MAX_SIZE_MM, MIN_SIZE_MM};
use crate::design::solid::{Making, Spindle};
use crate::design::SketchId;

/// How the next solid will be made.
pub(super) struct Solids {
    height: f32,
    both: bool,
    about: Spindle,
    degrees: f32,
    straight: bool,
    hatch: Hatch,
    /// The sketches to sweep along or loft through.
    pub(super) with: Vec<SketchId>,
}

impl Default for Solids {
    fn default() -> Self {
        Self {
            height: 10.0,
            both: false,
            about: Spindle::default(),
            degrees: 360.0,
            straight: false,
            hatch: Hatch::default(),
            with: Vec::new(),
        }
    }
}

fn height_field(ui: &mut Ui, height: &mut f32, both: &mut bool) {
    length_value(ui, height, 0.2, 2, -MAX_SIZE_MM..=MAX_SIZE_MM)
        .on_hover_text("Below zero it goes down from the sheet");
    ui.checkbox(both, "Both ways")
        .on_hover_text("Half of it above the sheet and half below");
}

fn turn_fields(ui: &mut Ui, about: &mut Spindle, degrees: &mut f32) {
    let field = egui::DragValue::new(degrees).speed(1.0).max_decimals(1);
    let field = field.range(-360.0..=360.0).suffix("°");
    ui.add(field.update_while_editing(false));
    ui.label("about");
    for spindle in Spindle::ALL {
        ui.selectable_value(about, spindle, spindle.label());
    }
}

fn hatch_fields(ui: &mut Ui, hatch: &mut Hatch) {
    length_value(ui, &mut hatch.height, 0.05, 2, -MAX_SIZE_MM..=MAX_SIZE_MM)
        .on_hover_text("How high the lines are. Below zero they go down from the sheet");
    ui.label("high");
    length_value(ui, &mut hatch.line, 0.02, 2, MIN_SIZE_MM..=MAX_SIZE_MM)
        .on_hover_text("How wide each line is");
    ui.label("wide");
    let field = egui::DragValue::new(&mut hatch.per_inch).speed(0.1);
    let field = field.range(PER_INCH[0]..=PER_INCH[1]).max_decimals(3);
    ui.add(field.update_while_editing(false).suffix(" per inch"))
        .on_hover_text("How many lines there are to an inch");
    let apart = units_of(ui.ctx()).text(hatch.spacing(), 3);
    dim(ui, &format!("{apart} apart"));
    for (upright, name) in [(false, "Horizontal"), (true, "Vertical")] {
        ui.selectable_value(&mut hatch.upright, upright, name);
    }
}

impl DesignTab {
    /// The buttons that make a solid of the open sketch.
    pub(super) fn solid_buttons(&mut self, ui: &mut Ui, sketch: SketchId) {
        let sketches = &self.doc.design().sketches;
        self.solids.with.retain(|id| {
            let there = sketches.iter().any(|s| s.id == *id);
            there && *id != sketch
        });
        let with = self.solids.with.clone();
        let now = &mut self.solids;
        let (mut extrude, mut hatch) = (false, false);
        let (mut revolve, mut sweep, mut loft) = (false, false, false);
        ui.horizontal_wrapped(|ui| {
            let button = ui.button("Extrude");
            extrude = button
                .on_hover_text("Pull the outline up into a solid")
                .clicked();
            height_field(ui, &mut now.height, &mut now.both);
        });
        ui.horizontal_wrapped(|ui| {
            let hint = "Fill the outline with parallel lines";
            hatch = ui.button("Hatch").on_hover_text(hint).clicked();
            hatch_fields(ui, &mut now.hatch);
        });
        ui.horizontal_wrapped(|ui| {
            let hint = "Turn the outline about a line of its sheet";
            revolve = ui.button("Revolve").on_hover_text(hint).clicked();
            turn_fields(ui, &mut now.about, &mut now.degrees);
        });
        ui.horizontal_wrapped(|ui| {
            let button = egui::Button::new("Sweep");
            let hint = "Lead the outline along the line in the sketch ticked below";
            let one = with.len() == 1;
            sweep = ui.add_enabled(one, button).on_hover_text(hint).clicked();
            let button = egui::Button::new("Loft");
            let hint = "Stretch the outline on through the sketches ticked below";
            let any = !with.is_empty();
            loft = ui.add_enabled(any, button).on_hover_text(hint).clicked();
            ui.checkbox(&mut now.straight, "Straight")
                .on_hover_text("A loft goes straight from sketch to sketch");
        });
        let (height, both, about, degrees) = (now.height, now.both, now.about, now.degrees);
        let (straight, lines) = (now.straight, now.hatch);
        if extrude {
            self.make_solid(|d| d.extrude(sketch, height, both));
        } else if hatch {
            self.make_solid(|d| d.hatch(sketch, lines));
        } else if revolve {
            self.make_solid(|d| d.revolve(sketch, about, degrees));
        } else if sweep {
            self.make_solid(|d| d.sweep(sketch, with[0]));
        } else if loft {
            self.make_solid(|d| d.loft(sketch, &with, straight));
        }
    }

    /// Makes a solid as one undo step, selects it and goes back to the Move tool.
    fn make_solid(&mut self, make: impl FnOnce(&mut Design) -> Result<BodyId, String>) {
        self.settle();
        let made = self.try_change(|d| make(d).map(|id| vec![id]));
        let done = matches!(made, Ok(Ok(_)));
        self.select_made(made);
        if done {
            self.pick_tool(Tool::Move);
        }
    }

    /// Buttons to go back to the sketch that the selected body was made from.
    pub(super) fn sketch_buttons(&mut self, ui: &mut Ui) {
        let &[id] = self.selection.ids() else {
            return;
        };
        let body = self.doc.design().body(id).filter(|b| !b.locked);
        if !matches!(body.map(|b| &b.kind), Some(BodyKind::Sketch(_))) {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let button = ui.button("Edit sketch");
            let hint = "Change the outline; the shape follows";
            if button.on_hover_text(hint).clicked() {
                self.settle();
                let made = self.try_change(|d| d.edit_sketch_of(id));
                self.settle();
                match made.map_err(|e| e.to_string()).and_then(|made| made) {
                    Ok(sketch) => self.open_sketch(Some(sketch)),
                    Err(why) => self.refuse(why),
                }
            }
            let button = ui.button("Back to sketches");
            let hint = "Take the shape apart into the sketches it was made from";
            if button.on_hover_text(hint).clicked() {
                self.settle();
                let made = self.try_change(|d| d.back_to_sketches(id));
                self.settle();
                self.selection.keep_existing(self.doc.design());
                match made.map_err(|e| e.to_string()).and_then(|made| made) {
                    Ok(sketches) => self.open_sketch(sketches.first().copied()),
                    Err(why) => self.refuse(why),
                }
            }
        });
    }
}

/// How a body was made from its sketch, to adjust. Gives the reason when it can't be made
/// with the new numbers; it stays as it was then.
pub(super) fn making_fields(ui: &mut Ui, body: &mut Body) -> Option<String> {
    let BodyKind::Sketch(solid) = &body.kind else {
        return None;
    };
    let now = solid.seen_making();
    let mut making = now.clone();
    ui.horizontal_wrapped(|ui| match &mut making {
        Making::Extrude { height, both } => {
            ui.label("Pulled up by");
            height_field(ui, height, both);
        }
        Making::Revolve { about, degrees } => {
            ui.label("Turned by");
            turn_fields(ui, about, degrees);
        }
        Making::Sweep { .. } => {}
        Making::Loft { straight, .. } => {
            ui.checkbox(straight, "Straight from sketch to sketch");
        }
        Making::Hatch(hatch) => hatch_fields(ui, hatch),
    });
    match making == now {
        true => None,
        false => body.set_making(making).err(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::drawing::Pen;
    use crate::design::sketch::{Form, Sketch, Vec2};

    fn draw(tab: &mut DesignTab, lines: impl Fn(&mut Sketch)) -> SketchId {
        let mut sketch = tab.doc.design().blank_sketch();
        lines(&mut sketch);
        let id = sketch.id;
        tab.settle();
        tab.change(|d| d.put_sketch(sketch));
        tab.settle();
        id
    }

    /// The spec's acceptance scenario A4.
    #[test]
    fn test_a_drilled_plate_and_a_ring_are_made_from_sketches() {
        let mut tab = DesignTab::default();
        let plate = draw(&mut tab, |s| {
            s.add_rectangle(Vec2::new(-30.0, -20.0), Vec2::new(30.0, 20.0));
            let middle = s.point(Vec2::new(5.0, 0.0));
            s.add(Form::Circle {
                middle,
                radius: 8.0,
            });
        });
        tab.make_solid(|d| d.extrude(plate, 6.0, false));
        assert_eq!(tab.undo_name().as_deref(), Some("Added Extrusion"));
        tab.put_workplane(Some(Face {
            triangles: Vec::new(),
            normal: Vec3::new(0.0, -1.0, 0.0),
            middle: Vec3::new(80.0, 0.0, 0.0),
        }));
        let ring = draw(&mut tab, |s| {
            s.add_rectangle(Vec2::new(10.0, 0.0), Vec2::new(14.0, 5.0));
        });
        tab.make_solid(|d| d.revolve(ring, Spindle::Y, 360.0));
        let saved = tab.to_save().expect("a design");
        let mut back = DesignTab::open(Some(saved.clone()));
        assert_eq!(back.to_save(), Some(saved));
        back.scene.settle(&back.doc);
        let volume = |i: usize| {
            let id = back.doc.design().bodies[i].id;
            back.scene.body(id).expect("a shape").volume
        };
        let pi = std::f64::consts::PI;
        let plate = (2400.0 - 64.0 * pi) * 6.0;
        assert!((volume(0) / plate - 1.0).abs() < 5e-3);
        assert!((volume(1) / (96.0 * pi * 5.0) - 1.0).abs() < 5e-3);
    }

    #[test]
    fn test_a_hatch_is_made_as_one_step_and_says_why_it_cannot_be() {
        let mut tab = DesignTab::default();
        let sketch = draw(&mut tab, |s| {
            s.add_rectangle(Vec2::new(0.0, 0.0), Vec2::new(30.0, 20.0));
        });
        let solid = Hatch {
            line: 1.6,
            ..Hatch::default()
        };
        tab.make_solid(|d| d.hatch(sketch, solid));
        let why = tab.take_refusal().expect("a reason");
        assert!(why.contains("wide"), "{why}");
        assert_eq!(tab.doc.design().sketches.len(), 1);
        let lines = tab.solids.hatch;
        assert!((lines.height, lines.line, lines.spacing()) == (0.6, 0.8, 1.6));
        tab.make_solid(|d| d.hatch(sketch, lines));
        assert_eq!(tab.undo_name().as_deref(), Some("Added Hatch"));
        tab.undo();
        assert!(tab.doc.design().bodies.is_empty());
        assert_eq!(tab.doc.design().sketches.len(), 1);
    }

    #[test]
    fn test_the_shape_follows_its_sketch_and_undo_goes_step_by_step() {
        let mut tab = DesignTab::default();
        let sketch = draw(&mut tab, |s| {
            s.add_rectangle(Vec2::new(0.0, 0.0), Vec2::new(30.0, 20.0));
        });
        tab.make_solid(|d| d.extrude(sketch, 6.0, false));
        let id = tab.doc.design().bodies[0].id;
        let size = |tab: &DesignTab| tab.doc.design().bodies[0].kind.size();
        let edited = tab.change(|d| d.edit_sketch_of(id)).expect("valid");
        tab.settle();
        tab.open_sketch(edited.ok());
        assert_eq!(tab.sketching.pen(), Pen::Pick);
        let cam = Camera::for_plate(220.0, 220.0);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        let at = |x: f32, y: f32| cam.project(Vec3::new(x, y, 0.0), rect).expect("in view").0;
        tab.begin_point_drag(&cam, rect, at(30.0, 20.0));
        tab.drag_point_to(&cam, rect, at(40.0, 25.0), egui::Modifiers::NONE);
        tab.end_point_drag();
        assert_eq!(size(&tab), Vec3::new(40.0, 25.0, 6.0));
        assert_eq!(tab.undo_name().as_deref(), Some("Reshaped Extrusion"));
        tab.pick_tool(Tool::Move);
        assert!(tab.doc.design().sketches.is_empty(), "put away");
        tab.undo();
        tab.undo();
        assert_eq!(size(&tab), Vec3::new(30.0, 20.0, 6.0));
        tab.redo();
        assert_eq!(size(&tab), Vec3::new(40.0, 25.0, 6.0));
    }
}

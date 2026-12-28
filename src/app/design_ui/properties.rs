//! The Properties card: exact numbers for the selected body, and what can be done with the
//! whole selection.

use super::super::settings_ui::{apply_override_edit, overrides_editor};
use super::viewing::units_of;
use super::*;
use crate::design::array::{Pattern, MAX_COPIES, MAX_GRID};
use crate::design::clipboard::Clipboard;
use crate::design::group::{combine, Combined, GroupOp};
use crate::design::place::Part;
use crate::design::primitive::{Measure, MAX_SIZE_MM, MIN_SIZE_MM};
use crate::design::sketch::Vec2;
use crate::design::snap::Axis;
use crate::design::units::Units;
use crate::overrides::{Overrides, PER_OBJECT};
use std::sync::mpsc::{Receiver, TryRecvError};

/// The gap left between a body and its copy, in mm.
const COPY_GAP: f32 = 5.0;

/// A group whose shape is being worked out on a thread.
pub(super) struct Grouping {
    ids: Vec<BodyId>,
    /// The design it was started from.
    revision: u64,
    rx: Receiver<Result<Combined, String>>,
}

/// Which point of a body its position is given for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum MeasuredFrom {
    #[default]
    Middle,
    /// The left, front and bottom edges of the box around it.
    Edges,
}

impl MeasuredFrom {
    /// The row to choose it.
    pub(super) fn choice(&mut self, ui: &mut Ui) {
        ui.label("Position of");
        ui.horizontal(|ui| {
            ui.selectable_value(self, Self::Middle, "Middle");
            ui.selectable_value(self, Self::Edges, "Left, front, bottom");
        });
        ui.end_row();
    }
}

/// A size of which X or Y was changed, with the other one changed in proportion. Both stay
/// in the range sizes are allowed in.
pub(super) fn in_step(was: Vec3, new: Vec3) -> Vec3 {
    let by = if new.x != was.x {
        new.x / was.x
    } else {
        new.y / was.y
    };
    let (least, most) = (was.x.min(was.y), was.x.max(was.y));
    let by = by.min(MAX_SIZE_MM / most).max(MIN_SIZE_MM / least);
    Vec3::new(was.x * by, was.y * by, new.z)
}

/// A row with a length: dragging it changes the value live, typing on Enter.
pub(super) fn mm_field(ui: &mut Ui, label: &str, value: &mut f32, min: f32) -> bool {
    ui.label(label);
    let changed = length_value(ui, value, 0.5, 2, min..=MAX_SIZE_MM).changed();
    ui.end_row();
    changed
}

/// The axes with their colours. The blue is lighter than on the plate, to be read on a card.
const AXES: [(&str, Color32); 3] = [
    ("X", crate::gizmo::RED),
    ("Y", crate::gizmo::GREEN),
    ("Z", Color32::from_rgb(90, 140, 255)),
];

/// What the fields in a row for X, Y and Z are.
#[derive(Clone, Copy, Debug)]
pub(super) enum AxisValue {
    /// Lengths, not below the `least`, in mm.
    Length { least: f32 },
    /// Degrees.
    Angle,
}

/// Lengths that can be on either side of zero.
pub(super) const PLACE: AxisValue = AxisValue::Length {
    least: -MAX_SIZE_MM,
};

impl AxisValue {
    const DECIMALS: usize = 2;

    /// About what the field shows, to know how wide it has to be.
    fn text(self, ui: &Ui, value: f32) -> String {
        let units = units_of(ui.ctx());
        match self {
            Self::Length { .. } if units == Units::Millimetres => {
                let decimals = 1..=Self::DECIMALS;
                egui::emath::format_with_decimals_in_range(f64::from(value), decimals)
                    + units.suffix()
            }
            Self::Length { .. } => units.text(value, Self::DECIMALS),
            Self::Angle => format!("{value:.1}\u{b0}"),
        }
    }

    fn field(self, ui: &mut Ui, value: &mut f32) -> egui::Response {
        match self {
            Self::Length { least } => {
                length_value(ui, value, 0.5, Self::DECIMALS, least..=MAX_SIZE_MM)
            }
            Self::Angle => ui.add(
                egui::DragValue::new(value)
                    .speed(1.0)
                    .max_decimals(1)
                    .range(-360.0..=360.0)
                    .update_while_editing(false)
                    .suffix("\u{b0}"),
            ),
        }
    }
}

/// A row with a field for each of X, Y and Z. Whether one was changed.
pub(super) fn xyz_field(ui: &mut Ui, label: &str, value: &mut Vec3, what: AxisValue) -> bool {
    let Vec3 { x, y, z } = value;
    axis_fields(ui, label, &mut [x, y, z], what)
}

/// A row with a field for X, for Y, and for Z if there is a third value, each with its axis
/// in front. They go on below each other when there is no room for all. Whether one was
/// changed.
fn axis_fields(ui: &mut Ui, label: &str, values: &mut [&mut f32], what: AxisValue) -> bool {
    const LETTER: f32 = 10.0;
    const GAP: f32 = 5.0;
    // How wide a field is when there is room.
    const WIDE: f32 = 78.0;
    // Less than elsewhere, for three to fit.
    const PADDING: f32 = 4.0;
    ui.label(label);
    let row = ui.id().with(("axes", label));
    let font = egui::TextStyle::Button.resolve(ui.style());
    let wide = |text: String| {
        let galley = ui.painter().layout_no_wrap(text, font.clone(), theme::TEXT);
        galley.size() + 2.0 * egui::vec2(PADDING, ui.spacing().button_padding.y)
    };
    // As long as most get, so that the row looks the same with all of those, or longer when
    // there is a longer one.
    let usual = wide(match what {
        AxisValue::Length { .. } => what.text(ui, 299.87),
        AxisValue::Angle => what.text(ui, -359.5),
    });
    let height = usual.y.max(ui.spacing().interact_size.y);
    let texts = values.iter().map(|v| wide(what.text(ui, **v)).x);
    let least = texts.fold(usual.x, f32::max).ceil();
    // Each takes its letter, its field and the gaps behind them; there is none at the end.
    let room = ui.available_width() + GAP;
    let around = LETTER + 2.0 * GAP;
    let fit = ((room / (around + least)).max(1.0) as usize).min(AXES.len());
    // Nothing moves away from the mouse or from where it is typed.
    let field = |axis: &str| row.with(axis);
    let busy = ui.input(|i| i.pointer.any_down())
        || ui.memory(|m| m.focused()).is_some_and(|id| {
            let ids: Option<[egui::Id; 3]> = ui.data(|d| d.get_temp(row.with("fields")));
            ids.is_some_and(|ids| ids.contains(&id))
        });
    let held: Option<(f32, usize)> = ui.data(|d| d.get_temp(row));
    let held = held.filter(|(was, _)| busy && (was - room).abs() < 1.0);
    let beside = held.map_or(fit, |(_, beside)| beside);
    ui.data_mut(|d| d.insert_temp(row, (room, beside)));
    let width = (room / AXES.len() as f32 - around).min(WIDE.max(least));
    let width = width.max(if beside < AXES.len() { least } else { 0.0 });
    let mut changed = false;
    let mut ids = [row; 3];
    ui.vertical(|ui| {
        let mut axes = AXES.into_iter().zip(&mut ids);
        for values in values.chunks_mut(beside) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                ui.spacing_mut().button_padding.x = PADDING;
                // As wide while it is typed in, unless the text gets longer.
                ui.spacing_mut().interact_size.x = width.floor();
                for value in values {
                    let Some(((axis, colour), id)) = axes.next() else {
                        return;
                    };
                    let name = egui::Label::new(egui::RichText::new(axis).color(colour));
                    let name = ui.add_sized([LETTER, height], name);
                    // Its own id, whichever line it is on.
                    let own = egui::UiBuilder::new().id(field(axis));
                    let shown = ui.scope_builder(own, |ui| what.field(ui, value)).inner;
                    changed |= shown.changed();
                    *id = shown.labelled_by(name.id).id;
                }
            });
        }
    });
    ui.data_mut(|d| d.insert_temp(row.with("fields"), ids));
    ui.end_row();
    changed
}

/// The fields of one body. `bed` is the plate's size: like Prepare's, positions are shown
/// from its front left corner.
fn body_fields(
    ui: &mut Ui,
    body: &mut Body,
    from: &mut MeasuredFrom,
    lock: &mut bool,
    bed: (f32, f32),
) {
    settings_grid(ui, "design_body", |ui| {
        ui.label("Name");
        ui.add(egui::TextEdit::singleline(&mut body.name).desired_width(180.0));
        ui.end_row();

        from.choice(ui);
        let edge = match from {
            MeasuredFrom::Middle => Vec3::default(),
            MeasuredFrom::Edges => body.bounds().min - body.position,
        };
        let offset = edge + Vec3::new(bed.0 / 2.0, bed.1 / 2.0, 0.0);
        let mut shown = body.position + offset;
        if xyz_field(ui, "Position", &mut shown, PLACE) {
            body.position = shown - offset;
        }

        let was = body.kind.size();
        let mut size = was;
        let sizes = AxisValue::Length { least: MIN_SIZE_MM };
        let resized = xyz_field(ui, "Size", &mut size, sizes);
        if *lock && (size.x, size.y) != (was.x, was.y) {
            size = in_step(was, size);
        }
        ui.label("");
        let hint = "Typing one of them changes the other in proportion";
        if let BodyKind::Relief(_) = body.kind {
            // The picture sets the proportion.
            ui.add_enabled(false, egui::Checkbox::new(&mut true, "Lock X to Y"))
                .on_disabled_hover_text(hint);
        } else {
            ui.checkbox(lock, "Lock X to Y").on_hover_text(hint);
        }
        ui.end_row();
        let others = match &mut body.kind {
            BodyKind::Primitive(shape) => shape.other_measures(),
            BodyKind::Mesh(_)
            | BodyKind::Group(_)
            | BodyKind::Sketch(_)
            | BodyKind::Part(_)
            | BodyKind::Relief(_) => Vec::new(),
        };
        for (label, measure) in others {
            match measure {
                Measure::Length(value) => {
                    mm_field(ui, label, value, 0.0);
                }
                Measure::Sides(count) => {
                    ui.label(label);
                    ui.add(
                        egui::DragValue::new(count)
                            .speed(0.1)
                            .range(crate::design::primitive::SIDES)
                            .update_while_editing(false),
                    );
                    ui.end_row();
                }
            }
        }
        if resized {
            body.resize(size);
        }

        let mut turned = body.rotation;
        xyz_field(ui, "Rotate", &mut turned, AxisValue::Angle);
        if turned != body.rotation {
            body.turn_to(turned);
        }

        ui.label("Colour");
        ui.horizontal_wrapped(|ui| {
            for swatch in theme::DESIGN_SWATCHES {
                if colour_button(ui, swatch, body.colour == swatch).clicked() {
                    body.colour = swatch;
                }
            }
        });
        ui.end_row();

        ui.label("Hole");
        ui.checkbox(&mut body.hole, "Cuts instead of adding (H)");
        ui.end_row();
    });
}

/// The print settings of its own, as in "Settings for this object" in Prepare. `open` is the
/// body whose settings are shown although it has none yet.
fn print_fields(ui: &mut Ui, body: &mut Body, open: &mut Option<BodyId>, plate: &PrintSettings) {
    if body.hole {
        // Nothing of it is printed.
        return;
    }
    let mut from_plate = body.print.is_empty() && *open != Some(body.id);
    settings_grid(ui, "design_print", |ui| {
        ui.label("Print");
        let hint = "Untick it to print this shape with settings of its own, such as its infill";
        let ticked = ui.checkbox(&mut from_plate, "Use plate settings");
        if ticked.on_hover_text(hint).changed() {
            *open = (!from_plate).then_some(body.id);
            if from_plate {
                body.print = Overrides::default();
            }
        }
        ui.end_row();
    });
    if from_plate {
        return;
    }
    if let BodyKind::Group(_) = body.kind {
        dim(
            ui,
            "A group prints with these, not with those of the shapes in it.",
        );
    }
    let edit = overrides_editor(ui, "design", &body.print, &PER_OBJECT, plate, "the plate's");
    if let Some(edit) = edit {
        apply_override_edit(&mut body.print, edit, plate);
        // The list stays when the last one is removed, to choose another.
        *open = Some(body.id);
    }
}

/// The fields of an array: how many copies, and how far apart.
fn array_fields(ui: &mut Ui, body: &mut Body) {
    let Some(pattern) = body.pattern() else {
        return;
    };
    let count = |ui: &mut Ui, label: &str, count: &mut u32, most: u32| {
        ui.label(label);
        let field = egui::DragValue::new(count).speed(0.1).range(1..=most);
        ui.add(field.update_while_editing(false));
        ui.end_row();
    };
    let mut new = pattern;
    settings_grid(ui, "design_array", |ui| match &mut new {
        Pattern::Line { count: n, step } => {
            count(ui, "Copies", n, MAX_COPIES);
            xyz_field(ui, "Step", step, PLACE);
        }
        Pattern::Grid { counts, steps } => {
            let ([across, back], [x, y]) = (counts, steps);
            count(ui, "Copies across", across, MAX_GRID);
            count(ui, "Copies back", back, MAX_GRID);
            axis_fields(ui, "Step", &mut [x, y], PLACE);
        }
        Pattern::Circle {
            count: n,
            radius,
            angle,
        } => {
            count(ui, "Copies", n, MAX_COPIES);
            mm_field(ui, "Radius", radius, -MAX_SIZE_MM);
            ui.label("Angle");
            let field = egui::DragValue::new(angle).speed(1.0).range(-360.0..=360.0);
            ui.add(
                field
                    .update_while_editing(false)
                    .max_decimals(1)
                    .suffix("°"),
            );
            ui.end_row();
        }
    });
    if new != pattern {
        // INTENTIONAL: an array that would be too large stays as it was.
        let _ = body.set_pattern(new);
    }
}

pub(super) fn colour_button(ui: &mut Ui, [r, g, b]: [u8; 3], selected: bool) -> egui::Response {
    let ring = if selected {
        egui::Stroke::new(2.0, Color32::WHITE)
    } else {
        egui::Stroke::new(1.0, theme::PANEL)
    };
    ui.add(
        egui::Button::new("")
            .fill(Color32::from_rgb(r, g, b))
            .stroke(ring)
            .min_size(egui::vec2(20.0, 20.0)),
    )
}

impl DesignTab {
    /// The Properties card.
    pub(super) fn properties(&mut self, ui: &mut Ui, bed: (f32, f32)) {
        let ids = self.card.show(self.doc.design(), self.selection.ids());
        if ids.is_empty() {
            self.card.drawn(ui.ctx());
            return dim(ui, "Nothing is selected.");
        }
        // Each has its own fields, or what was typed for one could go to another.
        ui.push_id(&ids, |ui| self.fields_of(ui, &ids, bed));
        self.card.drawn(ui.ctx());
        self.pivot_fields(ui, bed);
        ui.add_space(6.0);
        self.selection_buttons(ui);
        self.cut_fields(ui);
    }

    /// The fields of these bodies.
    fn fields_of(&mut self, ui: &mut Ui, ids: &[BodyId], bed: (f32, f32)) {
        self.own_print = self.own_print.filter(|id| ids == [*id]);
        match ids {
            [id] => {
                let Some(body) = self.doc.design().body(*id) else {
                    return;
                };
                let (id, mut new, locked) = (*id, body.clone(), body.locked);
                let mut refused = None;
                ui.add_enabled_ui(!locked, |ui| {
                    body_fields(
                        ui,
                        &mut new,
                        &mut self.measured_from,
                        &mut self.lock_x_to_y,
                        bed,
                    );
                    array_fields(ui, &mut new);
                    super::cutting::amount_field(ui, &mut new);
                    refused = super::solids::making_fields(ui, &mut new);
                    refused = super::parts::part_fields(ui, &mut new).or(refused.take());
                    super::reliefs::relief_fields(ui, &mut new, self.nozzle);
                    super::edges::feature_fields(ui, &mut new);
                    print_fields(ui, &mut new, &mut self.own_print, &self.plate_settings);
                });
                if let Some(why) = refused {
                    self.refuse(why);
                }
                if let Some(why) = self.scene.error(id) {
                    ui.colored_label(theme::WARNING, why);
                }
                if self.doc.design().body(id) != Some(&new) {
                    self.change(|d| {
                        if let Some(body) = d.body_mut(id) {
                            *body = new;
                        }
                    });
                }
                self.sketch_buttons(ui);
                self.plate_field(ui);
            }
            ids => {
                dim(ui, &format!("{} objects are selected.", ids.len()));
                self.bundle_name(ui, ids);
                self.several(ui, ids, bed);
            }
        }
    }

    /// The Workplane card: the planes to put it on, and how far it is lifted off.
    pub(super) fn workplane_fields(&mut self, ui: &mut Ui) {
        let now = self.doc.design().workplane;
        let mut new = now;
        ui.horizontal(|ui| {
            for plane in BasePlane::ALL {
                let on = Workplane::from(plane);
                let same = now.map_or(plane == BasePlane::Plate, |p| {
                    (p.base, p.rotation) == (on.base, on.rotation)
                });
                if ui.selectable_label(same, plane.label()).clicked() {
                    new = (plane != BasePlane::Plate).then_some(on);
                }
            }
            if ui
                .button("On a face...")
                .on_hover_text("Then click the face of a shape (W)")
                .clicked()
            {
                self.tool = Tool::Workplane;
            }
        });
        settings_grid(ui, "design_workplane", |ui| {
            let mut offset = new.map_or(0.0, |p| p.offset);
            if mm_field(ui, "Offset", &mut offset, -MAX_SIZE_MM) {
                let plane = new.unwrap_or(BasePlane::Plate.into());
                new = Some(Workplane { offset, ..plane });
            }
        });
        // On the plate and not lifted, it is the plate.
        let new = new.filter(|p| *p != BasePlane::Plate.into());
        if new != now {
            self.change(|d| d.workplane = new);
        }
    }

    /// Whether every selected body passes `test`.
    pub(super) fn all_selected(&self, test: impl Fn(&Body) -> bool) -> bool {
        let design = self.doc.design();
        let mut bodies = self
            .selection
            .ids()
            .iter()
            .filter_map(|id| design.body(*id));
        bodies.all(test)
    }

    fn selection_buttons(&mut self, ui: &mut Ui) {
        let hidden = self.all_selected(|b| !b.visible);
        let locked = self.all_selected(|b| b.locked);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Duplicate").on_hover_text("Ctrl+D").clicked() {
                self.duplicate_selected();
            }
            if ui
                .add_enabled(!locked, egui::Button::new("Delete"))
                .on_hover_text("Del")
                .clicked()
            {
                self.delete_selected();
            }
            if ui.button(if hidden { "Show" } else { "Hide" }).clicked() {
                self.change_selected(|b| b.visible = hidden);
            }
            if ui.button(if locked { "Unlock" } else { "Lock" }).clicked() {
                self.change_selected(|b| b.locked = !locked);
            }
        });
        let free = self.all_selected(|b| !b.locked);
        ui.add_enabled_ui(free, |ui| {
            self.group_buttons(ui);
            self.mirror_buttons(ui);
            self.array_buttons(ui);
            self.align_buttons(ui);
        });
    }

    fn group_buttons(&mut self, ui: &mut Ui) {
        let several = self.selection.ids().len() > 1;
        let button = |ui: &mut Ui, on: bool, name: &str, hint: &str| {
            let button = ui.add_enabled(on, egui::Button::new(name));
            button.on_hover_text(hint).clicked()
        };
        let any = !self.selected_groups().is_empty();
        ui.horizontal_wrapped(|ui| {
            let hint = "Join the shapes into one and cut the holes out of it (G)";
            if button(ui, several, "Group", hint) {
                self.group_selected(GroupOp::Join);
            }
            let hint = "Keep only the space that all the shapes share";
            if button(ui, several, "Intersect", hint) {
                self.group_selected(GroupOp::Intersect);
            }
            let hint = "Wrap the shapes in the smallest one that has no hollows";
            if button(ui, several, "Hull", hint) {
                self.group_selected(GroupOp::Hull);
            }
            let hint = "Join two shapes, one above the other, by a piece from face to face";
            if button(ui, self.selection.ids().len() == 2, "Adapter", hint) {
                self.group_selected(GroupOp::Adapter);
            }
            let hint = "Cut the shapes selected later right through the first one";
            if button(ui, several, "Punch", hint) {
                self.punch_selected();
            }
            let hint = "Keep the shapes together without joining them; a double click picks one";
            let bundles = self.doc.design().whole_bundles(self.selection.ids());
            if button(
                ui,
                several && self.bundle_of(self.selection.ids()).is_none(),
                "Bundle",
                hint,
            ) {
                self.bundle_selected();
            }
            let hint = "Take the group or bundle apart again (Ctrl+Shift+G)";
            if button(ui, any || !bundles.is_empty(), "Ungroup", hint) {
                self.ungroup_selected();
            }
            let hint = "Keep the group's shape as one object and drop its parts";
            if button(ui, any, "Merge", hint) {
                self.merge_selected();
            }
            let hint = "Turn a mesh or a ready-made part with few faces into a shape that can be \
                        rounded and hollowed. Its sizes stay as they are, and round places become \
                        flat pieces";
            if button(ui, self.inexact().is_some(), "Make exact", hint) {
                self.make_exact();
            }
        });
    }

    fn mirror_buttons(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("Mirror");
            for (axis, (name, hint)) in [
                ("X", "Left to right"),
                ("Y", "Front to back"),
                ("Z", "Top to bottom"),
            ]
            .into_iter()
            .enumerate()
            {
                if ui.button(name).on_hover_text(hint).clicked() {
                    self.mirror_selected(axis);
                }
            }
            ui.checkbox(&mut self.mirror_copy, "Keep the original")
                .on_hover_text("Puts the mirror image against the original");
        });
    }

    /// Buttons that repeat the one selected body.
    fn array_buttons(&mut self, ui: &mut Ui) {
        let [id] = *self.selection.ids() else {
            return;
        };
        let Some(size) = self.scene.body(id).map(|shape| shape.bounds.size()) else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.label("Repeat in a");
            for pattern in Pattern::starting(size, COPY_GAP) {
                let hint = "Copies that stay together; their number and spacing can be changed";
                let button = ui.button(pattern.label().to_lowercase());
                if button.on_hover_text(hint).clicked() {
                    self.repeat_selected(pattern);
                }
            }
        });
    }

    /// Makes the one selected body into an array, as one undo step, and selects that.
    pub(super) fn repeat_selected(&mut self, pattern: Pattern) {
        let [id] = *self.selection.ids() else {
            return;
        };
        self.settle();
        if let Some(Some(array)) = self.change(|d| d.repeat(id, pattern)) {
            self.selection.set(Some(array));
        }
        self.settle();
    }

    /// Brings several bodies in line with the first one, or sets what the Align tool does.
    fn align_buttons(&mut self, ui: &mut Ui) {
        if self.tool == Tool::Align {
            settings_grid(ui, "design_align", |ui| {
                mm_field(ui, "Gap", &mut self.align_gap, -MAX_SIZE_MM);
            });
            ui.checkbox(&mut self.align_centred, "Bring the middles together");
        }
        let design = self.doc.design();
        let [first, _, ..] = self.selection.ids() else {
            return;
        };
        let name = design.body(*first).map_or("", Body::title);
        dim(ui, &format!("Align with {name}, which stays:"));
        let mut wanted = None;
        settings_grid(ui, "design_align_parts", |ui| {
            for (axis, label, low, high) in [
                (Axis::X, "Left to right", "Left", "Right"),
                (Axis::Y, "Front to back", "Front", "Back"),
                (Axis::Z, "Height", "Bottom", "Top"),
            ] {
                ui.label(label);
                ui.horizontal(|ui| {
                    let parts = [
                        (low, Part::Low),
                        ("Middle", Part::Middle),
                        (high, Part::High),
                    ];
                    for (name, part) in parts {
                        if ui.button(name).clicked() {
                            wanted = Some((axis, part));
                        }
                    }
                });
                ui.end_row();
            }
        });
        if let Some((axis, part)) = wanted {
            self.align_selected(axis, part);
        }
    }

    /// Brings the selected bodies in line with the one selected first, as one undo step.
    pub(super) fn align_selected(&mut self, axis: Axis, part: Part) {
        self.settle();
        let bounds = |id: &BodyId| Some((*id, self.scene.body(*id)?.bounds));
        let boxes: Vec<(BodyId, Bounds)> = self.selection.ids().iter().filter_map(bounds).collect();
        let [(_, first), others @ ..] = &boxes[..] else {
            return;
        };
        self.change(|d| {
            for (id, bounds) in others {
                if let Some(body) = d.body_mut(*id).filter(|b| !b.locked) {
                    body.position = body.position + place::align(bounds, first, axis, part);
                }
            }
        });
        self.settle();
    }

    /// The groups among the selected bodies that are not locked.
    fn selected_groups(&self) -> Vec<BodyId> {
        let is_group = |id: &BodyId| {
            let body = self.doc.design().body(*id);
            body.is_some_and(|b| !b.locked && matches!(b.kind, BodyKind::Group(_)))
        };
        self.selection
            .ids()
            .iter()
            .copied()
            .filter(is_group)
            .collect()
    }

    /// Starts working out one shape from the selected bodies. `take_group` puts it in the
    /// design when it is ready. Does nothing with fewer than two bodies or a locked one.
    pub(in crate::app) fn group_selected(&mut self, op: GroupOp) {
        self.settle();
        let ids = self.selection.ids().to_vec();
        if ids.len() < 2 || !self.all_selected(|b| !b.locked) {
            return;
        }
        // In the design's order, so that the result does not depend on that of the clicks.
        let design = self.doc.design();
        let bodies = design.bodies.iter().filter(|b| ids.contains(&b.id));
        let bodies: Vec<Body> = bodies.cloned().collect();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            // No one is listening when another group was started since.
            let _ = tx.send(combine(op, &bodies));
        });
        self.grouping = Some(Grouping {
            ids,
            revision: self.doc.revision(),
            rx,
        });
    }

    /// Puts a group in the design once its shape has been worked out, as one undo step.
    /// Gives the reason when there will be no group.
    pub(super) fn take_group(&mut self) -> Option<String> {
        let made = match self.grouping.as_ref()?.rx.try_recv() {
            Err(TryRecvError::Empty) => return None,
            Ok(made) => made,
            Err(TryRecvError::Disconnected) => Err("The shape could not be worked out.".into()),
        };
        let Grouping { ids, revision, .. } = self.grouping.take()?;
        let made = match made {
            Ok(made) => made,
            Err(why) => return Some(why),
        };
        if revision != self.doc.revision() {
            return Some("The design changed meanwhile, so nothing was grouped.".into());
        }
        self.settle();
        match self.try_change(|d| d.group(&ids, made)) {
            Ok(id) => self.selection.set(id),
            Err(why) => return Some(why.to_string()),
        }
        self.settle();
        None
    }

    /// The bundle that these are, when they are all of it and nothing else.
    fn bundle_of(&self, ids: &[BodyId]) -> Option<BundleId> {
        let design = self.doc.design();
        let bundles = design.whole_bundles(ids);
        let all = |b: &BundleId| design.bundled(*b).len() == ids.len();
        bundles.into_iter().find(all)
    }

    /// The name of the bundle that these are, to change.
    fn bundle_name(&mut self, ui: &mut Ui, ids: &[BodyId]) {
        let Some(id) = self.bundle_of(ids) else {
            return;
        };
        let bundles = &self.doc.design().bundles;
        let Some(at) = bundles.iter().position(|b| b.id == id) else {
            return;
        };
        let mut name = bundles[at].name.clone();
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut name).desired_width(180.0));
        });
        if name != self.doc.design().bundles[at].name {
            self.change(|d| d.bundles[at].name = name);
        }
    }

    /// Puts the selected bodies in a bundle, as one undo step.
    pub(super) fn bundle_selected(&mut self) {
        self.settle();
        let ids = self.selection.ids().to_vec();
        self.change(|d| d.bundle(&ids));
        self.settle();
    }

    /// Takes the selected bundles apart, or else the selected groups, and selects what was
    /// in them.
    pub(in crate::app) fn ungroup_selected(&mut self) {
        self.settle();
        let bundles = self.doc.design().whole_bundles(self.selection.ids());
        if !bundles.is_empty() {
            self.change(|d| bundles.into_iter().for_each(|id| d.unbundle(id)));
            return self.settle();
        }
        for id in self.selected_groups() {
            if let Some(Some(parts)) = self.change(|d| d.ungroup(id)) {
                self.selection.toggle(id);
                parts.into_iter().for_each(|id| self.selection.toggle(id));
            }
        }
        self.settle();
    }

    /// The one selected body, if it could be made exact.
    fn inexact(&self) -> Option<BodyId> {
        let [id] = *self.selection.ids() else {
            return None;
        };
        let body = self.doc.design().body(id)?;
        body.kind.is_inexact().then_some(id)
    }

    pub(super) fn make_exact(&mut self) {
        self.settle();
        let Some(id) = self.inexact() else { return };
        if let Some(Err(why)) = self.change(|d| d.make_exact(id)) {
            self.refuse(why);
        }
        self.settle();
    }

    /// Makes the selected groups plain solids.
    pub(super) fn merge_selected(&mut self) {
        self.settle();
        let ids = self.selected_groups();
        self.change(|d| ids.into_iter().for_each(|id| d.bake(id)));
        self.settle();
    }

    /// Mirrors the selected bodies about their common middle, or adds a mirrored copy
    /// against their right, back or top side and selects that.
    pub(super) fn mirror_selected(&mut self, axis: usize) {
        self.settle();
        let (ids, copy) = (self.selection.ids().to_vec(), self.mirror_copy);
        let mirrored = self.change(|d| {
            let around = bounds_of(d, &ids);
            let middle = around.center();
            let plane = if copy { around.max } else { middle };
            let at = [plane.x, plane.y, plane.z][axis];
            let mut mirrored = Vec::new();
            let ids = if copy { d.duplicate(&ids) } else { ids };
            for id in ids {
                if let Some(body) = d.body_mut(id) {
                    body.mirror(axis, at);
                    mirrored.push(body.id);
                }
            }
            mirrored
        });
        self.settle();
        if let Some(ids) = mirrored {
            self.selection.set(None);
            ids.into_iter().for_each(|id| self.selection.toggle(id));
        }
    }

    /// Makes a change to every selected body, as one undo step.
    pub(super) fn change_selected(&mut self, change: impl Fn(&mut Body)) {
        self.settle();
        let ids = self.selection.ids().to_vec();
        self.change(|d| {
            for id in ids {
                if let Some(body) = d.body_mut(id) {
                    change(body);
                }
            }
        });
        self.settle();
    }

    /// Turns the selected bodies into holes, or back when they all are holes already.
    /// Locked ones are left alone.
    pub(in crate::app) fn toggle_hole(&mut self) {
        let hole = !self.all_selected(|b| b.hole);
        self.change_selected(|b| {
            if !b.locked {
                b.hole = hole;
            }
        });
    }

    /// Deletes the selected bodies that are not locked.
    pub(in crate::app) fn delete_selected(&mut self) {
        if self.tool == Tool::Sketch {
            return self.delete_curves();
        }
        self.remove_selected();
    }

    /// Takes the selected bodies out, except locked ones.
    pub(super) fn remove_selected(&mut self) {
        self.settle();
        let selection = self.selection.clone();
        self.change(|d| d.bodies.retain(|b| b.locked || !selection.contains(b.id)));
        self.settle();
        self.selection.keep_existing(self.doc.design());
    }

    /// Adds copied bodies as one undo step, and selects them.
    pub(super) fn paste(
        &mut self,
        from: &Clipboard,
        middle: Option<Vec2>,
    ) -> Result<(), DesignError> {
        self.settle();
        let pasted = self.try_change(|d| d.paste(from, middle));
        self.settle();
        let ids = pasted?;
        self.selection.set(None);
        ids.iter().for_each(|id| self.selection.toggle(*id));
        Ok(())
    }

    /// Turns the selected bodies together, as one undo step.
    pub(super) fn turn_selected(&mut self, degrees: f32) {
        self.settle();
        let ids = self.selection.ids().to_vec();
        self.change(|d| d.turn_together(&ids, degrees));
        self.settle();
    }

    /// Adds copies of the selected bodies to the right of them, and selects the copies.
    pub(in crate::app) fn duplicate_selected(&mut self) {
        self.settle();
        let ids = self.selection.ids().to_vec();
        let copies = self.change(|d| copy_beside(d, &ids));
        self.settle();
        if let Some(copies) = copies {
            self.selection.set(None);
            copies.into_iter().for_each(|id| self.selection.toggle(id));
        }
    }
}

/// The box around all of these bodies.
pub(super) fn bounds_of(design: &Design, ids: &[BodyId]) -> Bounds {
    let bodies = ids.iter().filter_map(|id| design.body(*id));
    Bounds::of(bodies.map(Body::bounds).flat_map(|b| [b.min, b.max]))
}

/// Copies bodies, moved right together until they clear the originals.
fn copy_beside(design: &mut Design, ids: &[BodyId]) -> Vec<BodyId> {
    let step = bounds_of(design, ids).size().x + COPY_GAP;
    let copies = design.duplicate(ids);
    for id in &copies {
        if let Some(copy) = design.body_mut(*id) {
            copy.position.x += step;
        }
    }
    copies
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_shapes(count: usize) -> DesignTab {
        let mut tab = DesignTab::default();
        for shape in &Primitive::DEFAULTS[..count] {
            tab.add_shape(*shape).expect("valid");
        }
        tab
    }

    fn select_all(tab: &mut DesignTab) {
        tab.selection.set(None);
        let ids: Vec<BodyId> = tab.doc.design().bodies.iter().map(|b| b.id).collect();
        ids.into_iter().for_each(|id| tab.selection.toggle(id));
    }

    #[test]
    fn test_the_selection_lines_up_with_the_first_one_in_one_step() {
        let mut tab = with_shapes(3);
        tab.change(|d| {
            d.bodies[1].position = Vec3::new(50.0, 30.0, 25.0);
            d.bodies[2].position = Vec3::new(-60.0, 7.0, 10.0);
            d.bodies[2].locked = true;
        });
        tab.settle();
        tab.scene.settle(&tab.doc);
        select_all(&mut tab);
        tab.align_selected(Axis::Z, Part::High);
        let places = |tab: &DesignTab| -> Vec<Vec3> {
            let bodies = &tab.doc.design().bodies;
            bodies.iter().map(|b| b.position).collect()
        };
        let [first, moved, locked] = places(&tab)[..] else {
            panic!("three shapes");
        };
        assert_eq!(first, Vec3::new(0.0, 0.0, 10.0));
        assert!((moved - Vec3::new(50.0, 30.0, 10.0)).length() < 1e-3);
        assert_eq!(locked, Vec3::new(-60.0, 7.0, 10.0));
        tab.undo();
        assert_eq!(places(&tab)[1].z, 25.0);
    }

    #[test]
    fn test_a_typed_value_is_one_undo_step_and_out_of_range_values_are_clamped() {
        let mut tab = with_shapes(1);
        for size in [30.0, 35.0, -5.0] {
            tab.change(|d| d.bodies[0].resize(Vec3::new(size, 20.0, 20.0)));
        }
        tab.settle();
        let bounds = tab.doc.design().bodies[0].bounds();
        assert!((bounds.size().x - MIN_SIZE_MM).abs() < 1e-4);
        tab.undo();
        assert_eq!(tab.doc.design().bodies[0].bounds().size().x, 20.0);
        tab.undo();
        assert!(tab.doc.design().bodies.is_empty());
    }

    #[test]
    fn test_copies_stand_beside_the_originals_and_are_selected() {
        let mut tab = with_shapes(2);
        select_all(&mut tab);
        tab.duplicate_selected();
        let bodies = &tab.doc.design().bodies;
        assert_eq!(bodies.len(), 4);
        assert_eq!(tab.selection.ids(), [bodies[2].id, bodies[3].id]);
        assert!(bodies[2].bounds().min.x > bodies[0].bounds().max.x);
        tab.undo();
        assert_eq!(tab.doc.design().bodies.len(), 2);
        assert!(tab.selection.ids().is_empty());
    }

    #[test]
    fn test_locked_bodies_are_neither_deleted_nor_turned_into_holes() {
        let mut tab = with_shapes(2);
        tab.change_selected(|b| b.locked = true);
        select_all(&mut tab);
        tab.toggle_hole();
        let holes: Vec<bool> = tab.doc.design().bodies.iter().map(|b| b.hole).collect();
        assert_eq!(holes, [true, false]);
        tab.delete_selected();
        assert_eq!(tab.doc.design().bodies.len(), 1);
        assert!(tab.doc.design().bodies[0].locked);
        assert_eq!(tab.selection.ids().len(), 1);
    }

    /// Waits for the group being worked out.
    fn finish_group(tab: &mut DesignTab) -> Option<String> {
        let start = std::time::Instant::now();
        while tab.grouping.is_some() {
            if let Some(why) = tab.take_group() {
                return Some(why);
            }
            assert!(start.elapsed().as_secs() < 20, "still working");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        None
    }

    #[test]
    fn test_group_and_ungroup_are_one_undo_step_each() {
        let mut tab = with_shapes(2);
        tab.change(|d| d.bodies[1].hole = true);
        select_all(&mut tab);
        let parts = tab.selection.ids().to_vec();
        tab.group_selected(GroupOp::Join);
        assert_eq!(finish_group(&mut tab), None);
        assert_eq!(tab.doc.design().bodies.len(), 1);
        assert_eq!(tab.selection.ids(), [tab.doc.design().bodies[0].id]);
        tab.ungroup_selected();
        assert_eq!(tab.selection.ids(), parts);
        tab.undo();
        assert_eq!(tab.doc.design().bodies.len(), 1);
        tab.undo();
        assert_eq!(tab.doc.design().bodies.len(), 2);
    }

    #[test]
    fn test_a_group_is_dropped_when_the_design_changed_or_nothing_is_left() {
        let mut tab = with_shapes(2);
        select_all(&mut tab);
        tab.group_selected(GroupOp::Join);
        tab.change(|d| d.bodies[0].position.x = 3.0);
        assert!(finish_group(&mut tab).is_some());
        assert_eq!(tab.doc.design().bodies.len(), 2);
        tab.change(|d| d.bodies[0].position.x = 300.0);
        tab.group_selected(GroupOp::Intersect);
        assert!(finish_group(&mut tab).is_some());
        assert_eq!(tab.doc.design().bodies.len(), 2);
        // Locked bodies are left alone.
        tab.change(|d| d.bodies[0].locked = true);
        tab.group_selected(GroupOp::Join);
        assert!(tab.grouping.is_none());
    }

    #[test]
    fn test_mirroring_stays_in_place_or_adds_a_copy_against_the_original() {
        let mut tab = with_shapes(2);
        tab.change(|d| d.bodies[1].position.x = 30.0);
        select_all(&mut tab);
        tab.mirror_selected(0);
        let xs = |tab: &DesignTab| -> Vec<f32> {
            let bodies = tab.doc.design().bodies.iter();
            bodies.map(|b| b.position.x.round()).collect()
        };
        assert_eq!(xs(&tab), [30.0, 0.0]);
        tab.mirror_copy = true;
        tab.mirror_selected(0);
        assert_eq!(xs(&tab), [30.0, 0.0, 50.0, 80.0]);
        assert_eq!(tab.selection.ids().len(), 2);
        tab.undo();
        assert_eq!(xs(&tab), [30.0, 0.0]);
    }

    #[test]
    fn test_repeating_is_one_undo_step_and_ungroup_gives_the_copies() {
        let mut tab = with_shapes(1);
        let box_id = tab.selection.ids()[0];
        let [line, ..] = Pattern::starting(Vec3::new(20.0, 20.0, 20.0), COPY_GAP);
        tab.repeat_selected(line);
        assert_eq!(tab.undo_name().as_deref(), Some("Repeated Box"));
        let array = tab.selection.ids()[0];
        assert_eq!(tab.doc.design().bodies.len(), 1);
        assert_eq!(
            tab.doc.design().body(array).and_then(Body::pattern),
            Some(line)
        );
        tab.ungroup_selected();
        assert_eq!(tab.selection.ids().len(), 3);
        assert_eq!(tab.selection.ids()[0], box_id);
        let xs = tab.doc.design().bodies.iter().map(|b| b.position.x);
        assert_eq!(xs.collect::<Vec<_>>(), [0.0, 25.0, 50.0]);
        tab.undo();
        tab.undo();
        assert_eq!(tab.doc.design().bodies[0].id, box_id);
    }

    #[test]
    fn test_the_card_changes_nothing_by_itself() {
        let mut tab = with_shapes(9);
        let ids: Vec<BodyId> = tab.doc.design().bodies.iter().map(|b| b.id).collect();
        tab.change(|d| d.bodies.iter_mut().for_each(|b| b.position.x = 0.1));
        tab.settle();
        let before = tab.doc.revision();
        let ctx = egui::Context::default();
        for from in [MeasuredFrom::Middle, MeasuredFrom::Edges] {
            tab.measured_from = from;
            for id in &ids {
                tab.selection.set(Some(*id));
                let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
                    tab.properties(ui, (220.0, 220.0));
                });
                frame.textures_delta.clear();
            }
        }
        assert_eq!(tab.doc.revision(), before);
    }
}

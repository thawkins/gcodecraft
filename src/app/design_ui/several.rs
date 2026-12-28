//! The Properties card for several shapes at once, and which shapes the card is about.

use super::parts::{family_choice, number_field, typed_text};
use super::properties::{colour_button, xyz_field, PLACE};
use super::viewing::units_of;
use super::*;
use crate::design::parts::{Field, Values, What};

/// Shown for a value that is not the same for all.
const DIFFERS: &str = "---";
const TURNS_ALL: &str = "Their angles differ: this turns all of them by as much";

/// Which shapes the Properties card shows. A number is only taken in after its field was
/// left, which can be by a click on another shape, so the card stays with the shapes it
/// was typed for until then.
#[derive(Debug, Default)]
pub(super) struct Card {
    ids: Vec<BodyId>,
    /// More than 0 while a field is typed in, and for a frame after it.
    typing: u8,
    /// For how many frames it has shown other shapes than the selected ones.
    held: u8,
    /// Several shapes as they were before they were turned, and the design's revision
    /// since.
    turn: Option<(u64, Vec<Body>)>,
    /// The box around several shapes, and the design's revision it is for: finding it
    /// takes long for large models.
    around: Option<(u64, Bounds)>,
}

impl Card {
    /// The shapes to show now, when these are selected.
    pub(super) fn show(&mut self, design: &Design, selected: &[BodyId]) -> Vec<BodyId> {
        const LONGEST: u8 = 3;
        let there = self.ids.iter().all(|id| design.body(*id).is_some());
        if self.ids != selected && self.typing > 0 && self.held < LONGEST && there {
            self.held += 1;
        } else {
            if self.ids != selected {
                self.turn = None;
                self.around = None;
            }
            self.ids = selected.to_vec();
            self.held = 0;
        }
        self.ids.clone()
    }

    /// Takes note of whether a field is being typed in, after the card was drawn.
    pub(super) fn drawn(&mut self, ctx: &egui::Context) {
        self.typing = match ctx.memory(|m| m.focused().is_some()) {
            true => 2,
            false => self.typing.saturating_sub(1),
        };
        if self.held > 0 {
            ctx.request_repaint();
        }
    }
}

/// The value that all of these have; `None` when they differ.
pub(super) fn shared<T: PartialEq + Copy>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.all(|v| v == first).then_some(first)
}

/// The measurements of a part.
fn values(body: &Body) -> Option<&Values> {
    match &body.kind {
        BodyKind::Part(part) => Some(part.values()),
        BodyKind::Primitive(_)
        | BodyKind::Mesh(_)
        | BodyKind::Group(_)
        | BodyKind::Sketch(_)
        | BodyKind::Relief(_) => None,
    }
}

/// The fields that every one of these parts has, each with the range that all of them
/// allow; none when one is not a part.
fn common_fields(bodies: &[Body]) -> Vec<Field> {
    let both = |a: What, b: What| match (a, b) {
        (What::Length(a, b), What::Length(c, d)) if a.max(c) <= b.min(d) => {
            Some(What::Length(a.max(c), b.min(d)))
        }
        (What::Angle(a, b), What::Angle(c, d)) if a.max(c) <= b.min(d) => {
            Some(What::Angle(a.max(c), b.min(d)))
        }
        (What::Count(a, b), What::Count(c, d)) if a.max(c) <= b.min(d) => {
            Some(What::Count(a.max(c), b.min(d)))
        }
        (What::Choice(names), What::Choice(others)) if names == others => Some(a),
        (What::Text(_), What::Text(_)) | (What::Family, What::Family) => Some(a),
        (What::Length(..) | What::Angle(..) | What::Count(..), _)
        | (What::Choice(_) | What::Text(_) | What::Family, _) => None,
    };
    let with = |field: Field, body: &Body| {
        let mut fields = values(body)?.sort().fields.iter();
        let same = fields.find(|f| f.key == field.key && f.label == field.label)?;
        let what = both(field.what, same.what)?;
        Some(Field { what, ..field })
    };
    let first = bodies.first().and_then(values);
    let fields = first.map_or(&[][..], |v| v.sort().fields).iter();
    let common = |field: &Field| bodies.iter().try_fold(*field, with);
    fields.filter_map(common).collect()
}

/// A field for a number that is not the same for all, with a hint for the mouse over it.
/// Gives what was typed.
fn differing(ui: &mut Ui, field: &Field, hint: Option<&str>) -> Option<f64> {
    if let What::Choice(names) = field.what {
        let mut picked = None;
        egui::ComboBox::from_id_salt(field.key)
            .selected_text(DIFFERS)
            .show_ui(ui, |ui| {
                for (i, name) in names.iter().enumerate() {
                    if ui.selectable_label(false, *name).clicked() {
                        picked = Some(i as f64);
                    }
                }
            });
        return picked;
    }
    let (least, most) = match field.what {
        What::Length(least, most) | What::Angle(least, most) => (least, most),
        What::Count(least, most) => (least.into(), most.into()),
        What::Choice(_) | What::Text(_) | What::Family => return None,
    };
    let units = units_of(ui.ctx());
    let is_length = matches!(field.what, What::Length(..));
    let read = move |typed: &str| match is_length {
        true => units.read(typed),
        false => typed.trim().trim_end_matches('\u{b0}').parse().ok(),
    };
    // No one can type this, so that any number that is typed counts as a change.
    const NONE: f64 = -1e12;
    let mut value = NONE;
    let number = egui::DragValue::new(&mut value)
        // There is no number to drag on from.
        .speed(0.0)
        .range(least..=most)
        .clamp_existing_to_range(false)
        .max_decimals(6)
        .custom_formatter(|_, _| DIFFERS.into())
        .custom_parser(read)
        .update_while_editing(false);
    let response = ui.add(number);
    if let Some(hint) = hint {
        response.on_hover_text(hint);
    }
    (value != NONE).then_some(value)
}

/// Gives a field of all these parts a new number, or says why one of them can't have it
/// and leaves all as they were.
fn change_parts(bodies: &mut [Body], change: impl Fn(&mut Values)) -> Result<(), String> {
    let mut new = bodies.to_vec();
    for body in &mut new {
        if let Some(mut values) = values(body).cloned() {
            change(&mut values);
            body.set_part(values)?;
        }
    }
    bodies.clone_from_slice(&new);
    Ok(())
}

/// The bodies as they were at the `start`, turned together about an upright line through
/// the middle of the box around them.
fn turn_to(bodies: &mut [Body], start: &[Body], degrees: f32) {
    let middle = box_around(start).center();
    for (body, start) in bodies.iter_mut().zip(start) {
        (body.position, body.rotation) = (start.position, start.rotation);
        body.turn_about(middle, degrees);
    }
}

/// The rows for the measurements that all of these parts have. Says why they can't be as
/// typed.
fn part_rows(ui: &mut Ui, bodies: &mut [Body]) -> Option<String> {
    let mut changed = Ok(());
    for field in common_fields(bodies) {
        ui.label(field.label);
        let parts: Vec<&Values> = bodies.iter().filter_map(values).collect();
        match field.what {
            What::Text(_) => {
                let now = shared(parts.iter().map(|v| v.text())).map(str::to_owned);
                let hint = if now.is_none() { DIFFERS } else { "" };
                let now = now.unwrap_or_default();
                if let Some(text) = typed_text(ui, &now, hint) {
                    changed = change_parts(bodies, |v| v.set_text(&text));
                }
            }
            What::Family => {
                let now = shared(parts.iter().map(|v| v.family())).map(str::to_owned);
                let why = parts.iter().find_map(|v| v.font_problem());
                ui.vertical(|ui| {
                    if let Some(family) = family_choice(ui, now.as_deref().unwrap_or(DIFFERS)) {
                        changed = change_parts(bodies, |v| v.set_family(&family));
                    }
                    if let Some(why) = why {
                        ui.colored_label(theme::WARNING, why);
                    }
                });
            }
            What::Length(..) | What::Count(..) | What::Angle(..) | What::Choice(_) => {
                let number = |v: &&Values| {
                    let mut fields = v.fields();
                    fields.find(|(f, _)| f.key == field.key).map(|(_, n)| n)
                };
                let now = shared(parts.iter().filter_map(number));
                let new = match now {
                    Some(now) => {
                        let mut new = now;
                        number_field(ui, &field, &mut new);
                        (new != now).then_some(new)
                    }
                    None => differing(ui, &field, None),
                };
                if let Some(new) = new {
                    changed = change_parts(bodies, |v| v.set(field.key, new));
                }
            }
        }
        ui.end_row();
    }
    changed.err()
}

/// The row that turns all of them. `start` is how they were before the turn going on now.
/// Whether that turn goes on.
fn turn_row(ui: &mut Ui, bodies: &mut [Body], start: &[Body]) -> bool {
    const ANGLE: Field = Field {
        key: "turn",
        label: "Rotate Z",
        what: What::Angle(-360.0, 360.0),
        new: 0.0,
    };
    ui.label(ANGLE.label);
    let first = bodies.first().map_or(0.0, |b| b.rotation.z);
    // 180 and -180 degrees are the same.
    let same = |b: &Body| {
        let apart = (b.rotation.z - first).rem_euclid(360.0);
        apart.min(360.0 - apart) < 1e-3
    };
    let turns = match bodies.iter().all(same).then_some(first) {
        Some(now) => {
            let mut new = f64::from(now);
            number_field(ui, &ANGLE, &mut new);
            let began = start.first().map_or(0.0, |b| b.rotation.z);
            let turned = new as f32 != now;
            if turned {
                turn_to(bodies, start, new as f32 - began);
            }
            turned
        }
        None => {
            if let Some(by) = differing(ui, &ANGLE, Some(TURNS_ALL)) {
                let now = bodies.to_vec();
                turn_to(bodies, &now, by as f32);
            }
            false
        }
    };
    ui.end_row();
    turns
}

fn box_around(bodies: &[Body]) -> Bounds {
    let bounds = bodies.iter().map(Body::bounds);
    Bounds::of(bounds.flat_map(|b| [b.min, b.max]))
}

/// The fields of several bodies. `start` is how they were before the turn going on now.
/// Gives whether that goes on, and why a part can't be as typed. `around` is the box around
/// them. `bed` is the plate's size: positions are shown from its front left corner.
fn several_fields(
    ui: &mut Ui,
    bodies: &mut [Body],
    start: &[Body],
    around: Bounds,
    from: &mut MeasuredFrom,
    bed: (f32, f32),
) -> (bool, Option<String>) {
    let (mut turns, mut refused) = (false, None);
    settings_grid(ui, "design_several", |ui| {
        from.choice(ui);
        let point = match from {
            MeasuredFrom::Middle => around.center(),
            MeasuredFrom::Edges => around.min,
        };
        let shown = point + Vec3::new(bed.0 / 2.0, bed.1 / 2.0, 0.0);
        let mut new = shown;
        if xyz_field(ui, "Position", &mut new, PLACE) {
            for body in &mut *bodies {
                body.position = body.position + (new - shown);
            }
        }
        turns = turn_row(ui, bodies, start);
        ui.label("Colour");
        ui.horizontal_wrapped(|ui| {
            let now = shared(bodies.iter().map(|b| b.colour));
            for swatch in theme::DESIGN_SWATCHES {
                if colour_button(ui, swatch, now == Some(swatch)).clicked() {
                    bodies.iter_mut().for_each(|b| b.colour = swatch);
                }
            }
        });
        ui.end_row();
        ui.label("Hole");
        let hole = shared(bodies.iter().map(|b| b.hole));
        let mut new = hole.unwrap_or_default();
        let button = egui::Checkbox::new(&mut new, "Cuts instead of adding (H)");
        if ui.add(button.indeterminate(hole.is_none())).changed() {
            bodies.iter_mut().for_each(|b| b.hole = new);
        }
        ui.end_row();
        refused = part_rows(ui, bodies);
    });
    (turns, refused)
}

impl DesignTab {
    /// The fields of several bodies, whose changes go to all of them as one undo step.
    pub(super) fn several(&mut self, ui: &mut Ui, ids: &[BodyId], bed: (f32, f32)) {
        let of = |design: &Design| -> Vec<Body> {
            let bodies = ids.iter().filter_map(|id| design.body(*id));
            bodies.cloned().collect()
        };
        let now = of(self.doc.design());
        // Turned from the start again at each step of a drag, or the middle would wander.
        let revision = self.doc.revision();
        let turning = self.before.is_some();
        let start = self.card.turn.take();
        let start = start.filter(|(at, _)| turning && *at == revision);
        let start = start.map_or_else(|| now.clone(), |(_, start)| start);
        let free = now.iter().all(|b| !b.locked);
        let mut new = now.clone();
        let known = self.card.around.filter(|(at, _)| *at == revision);
        let around = known.map_or_else(|| box_around(&now), |(_, around)| around);
        self.card.around = Some((revision, around));
        let from = &mut self.measured_from;
        let fields = ui.add_enabled_ui(free, |ui| {
            several_fields(ui, &mut new, &start, around, from, bed)
        });
        let (turns, refused) = fields.inner;
        if let Some(why) = refused {
            self.refuse(why);
        }
        if new != now {
            self.change(|d| {
                for new in new {
                    if let Some(body) = d.body_mut(new.id) {
                        *body = new;
                    }
                }
            });
        }
        if turns || revision == self.doc.revision() {
            self.card.turn = Some((self.doc.revision(), start));
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::properties::{bounds_of, in_step};
    use super::*;
    use crate::design::parts::{flat_sorts, SORTS};
    use crate::design::primitive::MAX_SIZE_MM;

    /// A tab with these flat shapes, all selected.
    fn with_parts(labels: &[&str]) -> DesignTab {
        let mut tab = DesignTab::default();
        for label in labels {
            let sort = flat_sorts().find(|s| s.label == *label).expect("a sort");
            tab.add_part(sort).expect("a part");
        }
        select_all(&mut tab);
        tab
    }

    pub fn select_all(tab: &mut DesignTab) {
        tab.selection.set(None);
        let ids: Vec<BodyId> = tab.doc.design().bodies.iter().map(|b| b.id).collect();
        ids.into_iter().for_each(|id| tab.selection.toggle(id));
    }

    fn set(tab: &mut DesignTab, at: usize, key: &str, value: f64) {
        tab.change(|d| {
            let mut values = values(&d.bodies[at]).expect("a part").clone();
            values.set(key, value);
            d.bodies[at].set_part(values)
        });
        tab.settle();
    }

    fn numbers(tab: &DesignTab, key: &str) -> Vec<f64> {
        let number = |b: &Body| {
            let mut fields = values(b).expect("a part").fields();
            fields.find(|(f, _)| f.key == key).expect("a field").1
        };
        tab.doc.design().bodies.iter().map(number).collect()
    }

    fn take_texts(shape: &egui::Shape, texts: &mut Vec<(String, egui::Pos2)>) {
        match shape {
            egui::Shape::Text(text) => {
                let middle = text.visual_bounding_rect().center();
                texts.push((text.galley.text().into(), middle));
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| take_texts(s, texts)),
            _ => {}
        }
    }

    /// The place of the field with this label, which is that of its row, or of the row and
    /// the axis: "Position X".
    fn field_in(texts: &[(String, egui::Pos2)], label: &str) -> egui::Pos2 {
        let place = |text: &str| texts.iter().find(|(t, _)| t == text).map(|t| t.1);
        let level = |p: &egui::Pos2, q: egui::Pos2| (p.y - q.y).abs() < 6.0 && p.x > q.x + 5.0;
        if let Some(row) = place(label) {
            let mut fields = texts.iter().map(|(_, p)| *p).filter(|p| level(p, row));
            return fields.next().expect("a field");
        }
        let (row, axis) = label.rsplit_once(' ').expect("a row and an axis");
        let row = place(row).unwrap_or_else(|| panic!("no {label}"));
        let letters = texts.iter().filter(|(t, _)| t == axis).map(|t| t.1);
        // The label is level with the middle of a row that goes on below.
        let letter = letters
            .filter(|p| p.x > row.x)
            .min_by(|p, q| (p.y - row.y).abs().total_cmp(&(q.y - row.y).abs()))
            .unwrap_or_else(|| panic!("no {label}"));
        let fields = texts.iter().map(|(_, p)| *p).filter(|p| level(p, letter));
        fields.min_by(|p, q| p.x.total_cmp(&q.x)).expect("a field")
    }

    /// The Properties card with a mouse and keys.
    pub struct Card {
        ctx: egui::Context,
        pub tab: DesignTab,
        width: f32,
        /// How far to the right anything on it reaches.
        right: f32,
        /// The texts on it, with their places.
        texts: Vec<(String, egui::Pos2)>,
    }

    impl Card {
        pub fn new(tab: DesignTab) -> Self {
            let (ctx, texts) = (egui::Context::default(), Vec::new());
            // As in the app.
            theme::apply(&ctx);
            ctx.options_mut(|o| {
                o.input_options.surrender_focus_on = egui::SurrenderFocusOn::Presses;
            });
            let mut card = Self {
                ctx,
                tab,
                width: 600.0,
                right: 0.0,
                texts,
            };
            card.frame(Vec::new());
            card.frame(Vec::new());
            card
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            let size = egui::vec2(self.width, 1500.0);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            };
            let tab = &mut self.tab;
            let mut drawn = self
                .ctx
                .run_ui(input, |ui| tab.properties(ui, (220.0, 220.0)));
            drawn.textures_delta.clear();
            self.texts.clear();
            self.right = 0.0;
            for clipped in &drawn.shapes {
                take_texts(&clipped.shape, &mut self.texts);
                self.right = self.right.max(clipped.shape.visual_bounding_rect().right());
            }
            // As the app does.
            let typing = self.ctx.memory(|m| m.focused().is_some());
            if !typing && !self.ctx.input(|i| i.pointer.any_down()) {
                self.tab.settle();
            }
        }

        /// The place of the field in the row with this label.
        fn field(&self, label: &str) -> egui::Pos2 {
            field_in(&self.texts, label)
        }

        fn shows(&self, text: &str) -> bool {
            self.texts.iter().any(|(t, _)| t == text)
        }

        fn click(&mut self, at: egui::Pos2) {
            for pressed in [true, false] {
                self.frame(vec![
                    egui::Event::PointerMoved(at),
                    egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
            }
        }

        /// Types into a field without leaving it.
        pub fn write(&mut self, label: &str, text: &str) {
            self.click(self.field(label));
            self.frame(Vec::new());
            self.frame(vec![egui::Event::Text(text.into())]);
        }

        pub fn enter(&mut self) {
            self.key(egui::Key::Enter);
        }

        fn key(&mut self, key: egui::Key) {
            for pressed in [true, false] {
                self.frame(vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]);
            }
            self.frame(Vec::new());
        }
    }

    const AXES: [&str; 3] = ["X", "Y", "Z"];

    /// A box, selected, with its place, size and angles all different.
    fn one_box() -> DesignTab {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
        tab.change(|d| {
            d.bodies[0].position = Vec3::new(1.0, 2.0, 30.0);
            d.bodies[0].resize(Vec3::new(11.0, 12.0, 13.0));
        });
        tab.settle();
        tab
    }

    /// Place, size and angles of the first body.
    fn numbers_of(card: &Card) -> [f32; 9] {
        let body = &card.tab.doc.design().bodies[0];
        let (p, s, r) = (body.position, body.kind.size(), body.rotation);
        [p.x, p.y, p.z, s.x, s.y, s.z, r.x, r.y, r.z]
    }

    #[test]
    fn test_position_size_and_rotation_take_a_row_each() {
        let card = Card::new(one_box());
        for row in ["Position", "Size", "Rotate"] {
            let fields = AXES.map(|axis| card.field(&format!("{row} {axis}")));
            assert!(fields.iter().all(|f| f.y == fields[0].y), "{row}");
            assert!(fields[0].x < fields[1].x && fields[1].x < fields[2].x);
        }
        // Below each other they are in line.
        for axis in AXES {
            let letters = card.texts.iter().filter(|(t, _)| t == axis).map(|t| t.1.x);
            let xs: Vec<f32> = letters.take(3).collect();
            assert!(xs == [xs[0]; 3], "{axis}: {xs:?}");
        }
        // The lock is right below the sizes.
        let at = |text: &str| card.texts.iter().find(|(t, _)| t == text).expect(text).1.y;
        assert!(at("Size") < at("Lock X to Y") && at("Lock X to Y") < at("Rotate"));
    }

    #[test]
    fn test_the_card_is_shorter() {
        let card = Card::new(one_box());
        let at = |text: &str| card.texts.iter().find(|(t, _)| t == text).expect(text).1.y;
        let height = at("Colour") - at("Name");
        // A row for each of the nine numbers took six of these more.
        let row = at("Size") - at("Position");
        assert!(height < 6.0 * row, "{height}, of {row} each");
    }

    #[test]
    fn test_nothing_is_cut_off_in_a_narrow_panel() {
        use crate::design::units::Units;
        for units in Units::ALL {
            for count in [1, 2] {
                let mut tab = one_box();
                for _ in 1..count {
                    tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
                }
                tab.change(|d| {
                    for body in &mut d.bodies {
                        body.position = Vec3::new(-1234.567, -1234.567, -1234.567);
                        body.rotation = Vec3::new(-123.4, -123.4, -123.4);
                    }
                });
                select_all(&mut tab);
                let mut card = Card::new(tab);
                super::super::viewing::set_units(&card.ctx, units);
                // The least width of the panel, without its margins.
                card.width = 290.0;
                (0..3).for_each(|_| card.frame(Vec::new()));
                let right = card.right;
                assert!(right <= card.width, "{units:?}, {count}: {right}");
                for axis in AXES {
                    card.field(&format!("Position {axis}"));
                }
            }
        }
    }

    #[test]
    fn test_each_field_changes_only_its_own_axis() {
        for width in [600.0, 290.0] {
            for (at, row) in ["Position", "Size", "Rotate"].into_iter().enumerate() {
                for (axis, name) in AXES.into_iter().enumerate() {
                    let mut card = Card::new(one_box());
                    card.width = width;
                    (0..3).for_each(|_| card.frame(Vec::new()));
                    let was = numbers_of(&card);
                    card.write(&format!("{row} {name}"), "77");
                    card.enter();
                    let now = numbers_of(&card);
                    let changed = |i: &usize| (now[*i] - was[*i]).abs() > 1e-3;
                    let changed: Vec<usize> = (0..9).filter(changed).collect();
                    // A shape keeps its foot when its height changes, so its middle moves.
                    let foot = (row, name) == ("Size", "Z");
                    let own = 3 * at + axis;
                    let all = if foot { vec![2, own] } else { vec![own] };
                    assert_eq!(changed, all, "{row} {name}");
                    card.tab.undo();
                    assert_eq!(numbers_of(&card), was, "one step");
                }
            }
        }
    }

    const ALL_UNITS: [Units; 3] = [Units::Millimetres, Units::Inches, Units::Fractions];
    /// The room on the card in the narrowest panel, and as the panel is at first.
    const ROOM: [f32; 2] = [290.0, 380.0];

    fn card_with(width: f32, units: Units, change: impl Fn(&mut Body)) -> Card {
        let mut tab = one_box();
        tab.change(|d| change(&mut d.bodies[0]));
        tab.settle();
        let mut card = Card::new(tab);
        super::super::viewing::set_units(&card.ctx, units);
        card.width = width;
        card.frame(Vec::new());
        card.frame(Vec::new());
        card
    }

    #[test]
    fn test_a_drag_goes_on_when_the_number_gets_longer() {
        for (label, least) in [("Position X", 25.0), ("Size Z", 25.0), ("Rotate Z", 40.0)] {
            for width in ROOM {
                for units in ALL_UNITS {
                    for way in [1.0, -1.0] {
                        let mut card = card_with(width, units, |b| {
                            b.resize(Vec3::new(95.0, 95.0, 95.0));
                            b.position.x = -15.0;
                            b.rotation.z = 95.0 * way;
                        });
                        let name = format!("{label} at {width} in {units:?}, {way}");
                        let was = numbers_of(&card);
                        let below = text_at(&card, "Hole");
                        let from = card.field(label);
                        let press = |pressed, pos| egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        };
                        card.frame(vec![egui::Event::PointerMoved(from)]);
                        card.frame(vec![press(true, from)]);
                        let mut at = from;
                        for _ in 0..70 {
                            at.x += way;
                            card.frame(vec![egui::Event::PointerMoved(at)]);
                            assert_eq!(text_at(&card, "Hole"), below, "{name}: it jumps");
                        }
                        card.frame(vec![press(false, at)]);
                        card.frame(Vec::new());
                        let far = numbers_of(&card).into_iter().zip(was);
                        let far = far.fold(0.0, |far: f32, (a, b)| far.max((a - b).abs()));
                        assert!(far > least, "{name}: only {far}");
                        card.tab.undo();
                        assert_eq!(numbers_of(&card), was, "{name}: one step");
                    }
                }
            }
        }
    }

    #[test]
    fn test_a_click_after_typing_a_long_number_goes_where_it_was_aimed() {
        for width in ROOM {
            for units in ALL_UNITS {
                let mut card = card_with(width, units, |_| {});
                card.write("Size X", "1234.56 mm");
                card.write("Size Z", "77 mm");
                card.enter();
                let size = card.tab.doc.design().bodies[0].kind.size();
                let right = Vec3::new(1234.56, 12.0, 77.0);
                assert!(
                    (size - right).length() < 0.01,
                    "{width}, {units:?}: {size:?}"
                );
            }
        }
    }

    #[test]
    fn test_the_first_panel_has_room_for_a_row() {
        for units in ALL_UNITS {
            let card = card_with(ROOM[1], units, |b| {
                b.resize(Vec3::new(119.59, 120.25, 219.87));
                b.position = Vec3::new(-229.59, -120.25, 119.87);
                b.rotation = Vec3::new(-359.5, -120.5, 359.5);
            });
            for row in ["Position", "Size", "Rotate"] {
                let fields = AXES.map(|axis| card.field(&format!("{row} {axis}")));
                let level = fields.iter().all(|f| f.y == fields[0].y);
                assert!(level, "{row} in {units:?}: {fields:?}");
            }
            assert!(card.right <= ROOM[1], "{units:?}: {}", card.right);
        }
    }

    #[test]
    fn test_each_step_of_an_array_has_its_own_field() {
        use crate::design::array::Pattern;
        let step = Vec3::new(30.0, 0.0, 0.0);
        let line = |step| Pattern::Line { count: 2, step };
        let grid = |x, y| Pattern::Grid {
            counts: [2, 2],
            steps: [x, y],
        };
        for (pattern, axis, want) in [
            (line(step), "X", line(Vec3::new(41.0, 0.0, 0.0))),
            (line(step), "Y", line(Vec3::new(30.0, 41.0, 0.0))),
            (line(step), "Z", line(Vec3::new(30.0, 0.0, 41.0))),
            (grid(30.0, 31.0), "X", grid(41.0, 31.0)),
            (grid(30.0, 31.0), "Y", grid(30.0, 41.0)),
        ] {
            let mut tab = one_box();
            let id = tab.doc.design().bodies[0].id;
            let array = tab.change(|d| d.repeat(id, pattern)).flatten();
            tab.selection.set(Some(array.expect("an array")));
            let mut card = Card::new(tab);
            card.write(&format!("Step {axis}"), "41");
            card.enter();
            let bodies = &card.tab.doc.design().bodies;
            assert_eq!(bodies[0].pattern(), Some(want), "{axis}");
        }
    }

    #[test]
    fn test_several_shapes_move_along_one_axis_at_a_time() {
        for (axis, name) in AXES.into_iter().enumerate() {
            let mut tab = three_boxes();
            tab.change(|d| d.bodies[0].rotation.z = 10.0);
            tab.settle();
            let mut card = Card::new(tab);
            assert!(card.shows(DIFFERS), "their angles differ");
            let places = |card: &Card| -> Vec<Vec3> {
                let bodies = &card.tab.doc.design().bodies;
                bodies.iter().map(|b| b.position).collect()
            };
            let was = places(&card);
            card.write(&format!("Position {name}"), "150");
            card.enter();
            let moved: Vec<Vec3> = places(&card)
                .iter()
                .zip(&was)
                .map(|(n, w)| *n - *w)
                .collect();
            let by = [moved[0].x, moved[0].y, moved[0].z];
            assert!(by[axis].abs() > 1.0, "{name}");
            assert!((0..3).all(|i| i == axis || by[i] == 0.0), "{name}: {by:?}");
            assert!((moved[1] - moved[0]).length() < 1e-3 && moved[2] == Vec3::default());
            assert!(card.shows(DIFFERS), "their angles still differ");
        }
    }

    #[test]
    fn test_tab_goes_from_x_to_y_to_z() {
        let mut card = Card::new(one_box());
        card.write("Size X", "21");
        for text in ["22", "23"] {
            card.key(egui::Key::Tab);
            card.frame(vec![egui::Event::Text(text.into())]);
        }
        card.enter();
        assert_eq!(numbers_of(&card)[3..6], [21.0, 22.0, 23.0]);
    }

    fn text_at(card: &Card, text: &str) -> egui::Pos2 {
        let found = card.texts.iter().find(|(t, _)| t == text);
        found.unwrap_or_else(|| panic!("no {text}")).1
    }

    #[test]
    fn test_a_shape_gets_print_settings_of_its_own() {
        use crate::settings_registry::Value;
        const BOX: &str = "Use plate settings";
        const ADD: &str = "Add a setting...";
        let mut card = Card::new(one_box());
        let print = |card: &Card| card.tab.doc.design().bodies[0].print.clone();
        assert!(card.shows(BOX) && !card.shows(ADD));
        card.click(text_at(&card, BOX));
        card.frame(Vec::new());
        assert!(card.shows(ADD));
        assert!(print(&card).is_empty() && !card.shows("Moved Box"));
        card.click(text_at(&card, ADD));
        card.frame(Vec::new());
        card.click(text_at(&card, "  Walls"));
        card.frame(Vec::new());
        // It starts at the plate's.
        let plate = PrintSettings::default().walls;
        assert_eq!(print(&card).get("walls"), Some(Value::Count(plate)));
        assert_eq!(
            card.tab.undo_name().as_deref(),
            Some("Changed the print settings of Box")
        );
        card.write("Walls", "7");
        card.enter();
        assert_eq!(print(&card).get("walls"), Some(Value::Count(7)));
        card.tab.undo();
        assert_eq!(print(&card).get("walls"), Some(Value::Count(plate)));
        card.tab.redo();
        card.frame(Vec::new());
        // Back to the plate's, in one step.
        card.click(text_at(&card, BOX));
        card.frame(Vec::new());
        assert!(print(&card).is_empty() && !card.shows(ADD));
        card.tab.undo();
        assert_eq!(print(&card).get("walls"), Some(Value::Count(7)));
    }

    #[test]
    fn test_the_list_stays_when_its_last_setting_is_removed() {
        use crate::settings_registry::Value;
        const ADD: &str = "Add a setting...";
        let mut tab = one_box();
        tab.change(|d| d.bodies[0].print.set("walls", Value::Count(5)));
        tab.add_shape(Primitive::DEFAULTS[3]).expect("valid");
        let ids = [0, 1].map(|i| tab.doc.design().bodies[i].id);
        tab.selection.set(Some(ids[0]));
        let mut card = Card::new(tab);
        card.click(text_at(&card, "x"));
        card.frame(Vec::new());
        assert!(card.tab.doc.design().bodies[0].print.is_empty());
        assert!(card.shows(ADD), "to choose another one");
        // Without any it is as it was at first when it is selected again.
        for id in [ids[1], ids[0]] {
            card.tab.selection.set(Some(id));
            card.frame(Vec::new());
            card.frame(Vec::new());
            assert!(!card.shows(ADD));
        }
    }

    #[test]
    fn test_only_what_is_printed_has_print_settings() {
        const BOX: &str = "Use plate settings";
        let mut tab = one_box();
        tab.change(|d| d.bodies[0].hole = true);
        assert!(!Card::new(tab).shows(BOX), "a hole is not printed");
        let mut tab = one_box();
        tab.change(|d| d.bodies[0].locked = true);
        let mut card = Card::new(tab);
        card.click(text_at(&card, BOX));
        card.frame(Vec::new());
        assert!(!card.shows("Add a setting..."), "it is locked");
    }

    #[test]
    fn test_print_settings_fit_in_a_narrow_panel() {
        use crate::settings_registry::{all, value_json};
        let mut tab = one_box();
        let plate = PrintSettings::default();
        let mut all_of_them = serde_json::Map::new();
        for s in all() {
            all_of_them.insert(s.key.into(), value_json((s.get)(&plate)));
        }
        let print = crate::overrides::Overrides::from_json(&all_of_them.into());
        assert_eq!(print.len(), crate::overrides::PER_OBJECT.len());
        tab.change(|d| d.bodies[0].print = print);
        let mut card = Card::new(tab);
        card.width = 290.0;
        card.frame(Vec::new());
        card.frame(Vec::new());
        assert!(card.right <= 290.0, "{}", card.right);
    }

    #[test]
    fn test_shared_values() {
        assert_eq!(shared([5.0, 5.0].into_iter()), Some(5.0));
        assert_eq!(shared([5.0, 8.0].into_iter()), None);
        assert_eq!(shared(std::iter::empty::<f64>()), None);
    }

    #[test]
    fn test_setting_a_mixed_height_changes_all() {
        let mut tab = with_parts(&["Rectangle", "Rectangle"]);
        set(&mut tab, 0, "height", 5.0);
        set(&mut tab, 1, "height", 8.0);
        let mut card = Card::new(tab);
        assert!(card.shows("---"));
        // Only looking at the field changes nothing.
        let before = card.tab.doc.revision();
        card.click(card.field("Height"));
        card.enter();
        assert_eq!(card.tab.doc.revision(), before);
        for (typed, height) in [("6", 6.0), ("7.5", 7.5)] {
            card.write("Height", typed);
            card.enter();
            assert_eq!(numbers(&card.tab, "height"), [height, height]);
        }
        card.tab.undo();
        assert_eq!(numbers(&card.tab, "height"), [6.0, 6.0]);
        card.tab.undo();
        assert_eq!(numbers(&card.tab, "height"), [5.0, 8.0]);
        // The number that the first one has already is taken too.
        card.frame(Vec::new());
        card.write("Height", "5");
        card.enter();
        assert_eq!(numbers(&card.tab, "height"), [5.0, 5.0]);
    }

    #[test]
    fn test_only_common_fields_are_offered() {
        let labels = |tab: &DesignTab| -> Vec<&str> {
            let fields = common_fields(&tab.doc.design().bodies);
            fields.into_iter().map(|f| f.label).collect()
        };
        let mut tab = with_parts(&["Rectangle", "Circle"]);
        let both = labels(&tab);
        assert!(both.contains(&"Height") && both.contains(&"Offset"));
        assert!(!both.contains(&"Diameter") && !both.contains(&"Width"));
        let card = Card::new(tab);
        assert!(card.shows("Height") && !card.shows("Diameter"));
        tab = card.tab;
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
        assert!(labels(&tab).is_empty());
    }

    #[test]
    fn test_typed_turn_goes_about_the_common_middle() {
        let mut tab = DesignTab::default();
        for x in [-30.0, 50.0] {
            tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
            tab.change(|d| {
                if let Some(body) = d.bodies.last_mut() {
                    body.position = Vec3::new(x, 7.0, 10.0);
                }
            });
        }
        tab.settle();
        select_all(&mut tab);
        let mut card = Card::new(tab);
        card.write("Rotate Z", "90");
        card.enter();
        let bodies = &card.tab.doc.design().bodies;
        for (body, y) in bodies.iter().zip([-33.0, 47.0]) {
            assert!((body.position - Vec3::new(10.0, y, 10.0)).length() < 1e-3);
            assert_eq!(body.rotation, Vec3::new(0.0, 0.0, 90.0));
        }
        // Back again, from the 90 degrees they have now.
        card.write("Rotate Z", "0");
        card.enter();
        let place = card.tab.doc.design().bodies[0].position;
        assert!((place - Vec3::new(-30.0, 7.0, 10.0)).length() < 1e-3);
        card.tab.undo();
        assert_eq!(card.tab.doc.design().bodies[1].rotation.z, 90.0);
        // When their angles differ, all of them are turned by what is typed.
        card.tab.change(|d| d.bodies[0].rotation.z = 10.0);
        card.frame(Vec::new());
        card.write("Rotate Z", "20");
        card.enter();
        let turned = card.tab.doc.design().bodies.iter().map(|b| b.rotation.z);
        assert_eq!(turned.collect::<Vec<_>>(), [30.0, 110.0]);
    }

    #[test]
    fn test_a_turn_right_after_a_move_keeps_the_move() {
        let mut tab = with_parts(&["Rectangle", "Circle"]);
        tab.change(|d| d.bodies[1].position.x = 60.0);
        tab.settle();
        let middle = |tab: &DesignTab| box_around(&tab.doc.design().bodies).center();
        let mut card = Card::new(tab);
        card.write("Position X", "150");
        // Straight into the next field, with no undo step in between.
        card.write("Rotate Z", "90");
        card.enter();
        let at = middle(&card.tab);
        assert!((at.x - 40.0).abs() < 1e-3, "{at:?}");
        assert_eq!(card.tab.doc.design().bodies[1].rotation.z, 90.0);
    }

    #[test]
    fn test_a_turn_by_dragging_does_not_wander() {
        let mut tab = with_parts(&["Rectangle", "Circle"]);
        tab.change(|d| d.bodies[1].position.x = 60.0);
        tab.settle();
        let middle = bounds_of(tab.doc.design(), tab.selection.ids()).center();
        let start = tab.doc.design().bodies.clone();
        let mut bodies = start.clone();
        for degrees in [10.0, 25.0, 47.0, 180.0] {
            turn_to(&mut bodies, &start, degrees);
        }
        let at = (bodies[1].position - middle) + (start[1].position - middle);
        assert!(at.x.abs() < 1e-3 && at.y.abs() < 1e-3, "{at:?}");
    }

    #[test]
    fn test_several_are_moved_coloured_and_made_holes_in_one_step_each() {
        let mut tab = with_parts(&["Rectangle", "Circle"]);
        tab.change(|d| {
            d.bodies[1].position.x = 60.0;
            d.bodies[1].hole = true;
        });
        tab.settle();
        let places = |tab: &DesignTab| -> Vec<f32> {
            let bodies = &tab.doc.design().bodies;
            bodies.iter().map(|b| b.position.x).collect()
        };
        let before = places(&tab);
        let box_x = bounds_of(tab.doc.design(), tab.selection.ids()).center().x;
        let mut card = Card::new(tab);
        card.write("Position X", "150");
        card.enter();
        let moved = places(&card.tab);
        for (now, was) in moved.iter().zip(&before) {
            assert!((now - was - (40.0 - box_x)).abs() < 1e-3);
        }
        card.click(card.field("Hole") - egui::vec2(60.0, 0.0));
        let holes = |tab: &DesignTab| tab.doc.design().bodies.iter().all(|b| b.hole);
        assert!(holes(&card.tab));
        card.tab.undo();
        assert!(!holes(&card.tab));
        card.tab.undo();
        assert_eq!(places(&card.tab), before);
    }

    #[test]
    fn test_a_locked_shape_or_a_refused_number_changes_none() {
        let mut tab = with_parts(&["Rectangle", "Rectangle"]);
        set(&mut tab, 0, "height", 5.0);
        tab.change(|d| d.bodies[1].locked = true);
        tab.settle();
        let mut card = Card::new(tab);
        card.write("Height", "6");
        card.enter();
        assert_eq!(numbers(&card.tab, "height")[0], 5.0);
        // An offset inwards that leaves nothing of the smaller one.
        card.tab.change(|d| d.bodies[1].locked = false);
        for key in ["x", "y"] {
            set(&mut card.tab, 0, key, 100.0);
            set(&mut card.tab, 1, key, 4.0);
        }
        card.tab.settle();
        card.frame(Vec::new());
        card.write("Offset", "-5");
        card.enter();
        assert_eq!(numbers(&card.tab, "offset"), [0.0, 0.0]);
        assert!(card.tab.take_refusal().is_some());
    }

    #[test]
    fn test_a_field_left_open_changes_the_shapes_it_was_typed_for() {
        // The mouse picks another shape before or after the field notices it was left.
        for early in [false, true] {
            for several in [false, true] {
                let mut tab = with_parts(&["Rectangle", "Rectangle", "Rectangle"]);
                let ids = tab.selection.ids().to_vec();
                tab.selection.set(Some(ids[0]));
                if several {
                    tab.selection.toggle(ids[1]);
                }
                let mut card = Card::new(tab);
                card.write("Height", "6");
                let away = egui::pos2(590.0, 1490.0);
                if early {
                    card.tab.selection.set(Some(ids[2]));
                }
                card.click(away);
                card.tab.selection.set(Some(ids[2]));
                for _ in 0..4 {
                    card.frame(Vec::new());
                }
                let second = if several { 6.0 } else { 10.0 };
                assert_eq!(numbers(&card.tab, "height"), [6.0, second, 10.0]);
                assert_eq!(card.tab.card.ids, [ids[2]]);
            }
        }
    }

    #[test]
    fn test_locked_x_and_y() {
        let mut tab = with_parts(&["Rectangle"]);
        for (key, value) in [("x", 20.0), ("y", 10.0), ("height", 5.0)] {
            set(&mut tab, 0, key, value);
        }
        tab.lock_x_to_y = true;
        let mut card = Card::new(tab);
        let near = |card: &Card, x: f32, y: f32, z: f32| {
            let size = card.tab.doc.design().bodies[0].kind.size();
            (size - Vec3::new(x, y, z)).length() < 1e-3
        };
        card.write("Size X", "40");
        card.enter();
        assert!(near(&card, 40.0, 20.0, 5.0));
        card.write("Size Y", "5");
        card.enter();
        assert!(near(&card, 10.0, 5.0, 5.0));
        card.write("Size Z", "7");
        card.enter();
        assert!(near(&card, 10.0, 5.0, 7.0));
        // Neither goes out of range, so that they stay in proportion.
        let most = in_step(
            Vec3::new(20.0, 10.0, 5.0),
            Vec3::new(20.0, MAX_SIZE_MM, 5.0),
        );
        assert!((most.x - MAX_SIZE_MM).abs() < 1.0 && (most.x / most.y - 2.0).abs() < 1e-3);
    }

    /// The whole app with a mouse and keys, and the texts it shows.
    pub struct Whole {
        pub ctx: egui::Context,
        pub app: GcodeCraftApp,
        texts: Vec<(String, egui::Pos2)>,
    }

    impl Whole {
        pub fn new(tab: DesignTab) -> Self {
            let mut app = GcodeCraftApp::for_tests();
            app.design = tab;
            app.mode = Mode::Design;
            let (ctx, texts) = (app.egui_ctx.clone(), Vec::new());
            let mut whole = Self { ctx, app, texts };
            // Until the shapes are built.
            while whole.app.design.scene.body(whole.last()).is_none() {
                whole.frame(Vec::new());
            }
            whole.frame(Vec::new());
            whole
        }

        fn last(&self) -> BodyId {
            self.app.design.doc.design().bodies.last().expect("one").id
        }

        pub fn frame(&mut self, events: Vec<egui::Event>) {
            let size = egui::vec2(1600.0, 1800.0);
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                events,
                ..Default::default()
            };
            let app = &mut self.app;
            let mut drawn = self.ctx.run_ui(input, |ui| {
                eframe::App::ui(app, ui, &mut eframe::Frame::_new_kittest());
            });
            drawn.textures_delta.clear();
            self.texts.clear();
            for clipped in &drawn.shapes {
                take_texts(&clipped.shape, &mut self.texts);
            }
        }

        fn button(&mut self, at: egui::Pos2, pressed: bool) {
            self.frame(vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }

        pub fn row(&self, text: &str) -> egui::Pos2 {
            let row = self.texts.iter().rfind(|(t, _)| t == text);
            row.unwrap_or_else(|| panic!("no {text}")).1
        }

        /// Whether a text is in the window.
        pub fn has(&self, text: &str) -> bool {
            self.texts.iter().any(|(t, _)| t == text)
        }

        pub fn write(&mut self, label: &str, text: &str) {
            let at = field_in(&self.texts, label);
            self.button(at, true);
            self.button(at, false);
            self.frame(Vec::new());
            self.frame(vec![egui::Event::Text(text.into())]);
        }

        pub fn xs(&self) -> Vec<f32> {
            let bodies = &self.app.design.doc.design().bodies;
            bodies.iter().map(|b| b.position.x).collect()
        }

        /// Where a body is in the view.
        pub fn in_view(&self, at: usize) -> egui::Pos2 {
            let design = &self.app.design;
            let point = design.doc.design().bodies[at].position;
            let seen = self.app.camera.project(point, design.view_rect);
            seen.expect("in view").0
        }
    }

    /// Two boxes at x = -60 and -30, and a third at 50.
    pub fn three_boxes() -> DesignTab {
        let mut tab = DesignTab::default();
        for (name, x) in [("One", -60.0), ("Two", -30.0), ("Three", 50.0)] {
            tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
            tab.change(|d| {
                if let Some(body) = d.bodies.last_mut() {
                    body.position.x = x;
                    body.name = name.into();
                }
            });
        }
        tab.settle();
        let ids: Vec<BodyId> = tab.doc.design().bodies.iter().map(|b| b.id).collect();
        tab.selection.set(Some(ids[0]));
        tab.selection.toggle(ids[1]);
        tab
    }

    #[test]
    fn test_a_number_typed_for_a_bundle_stays_when_a_row_is_clicked() {
        for bundled in [false, true] {
            let mut tab = three_boxes();
            if bundled {
                tab.bundle_selected();
            }
            let mut whole = Whole::new(tab);
            whole.write("Position X", "75");
            let row = whole.row("Three");
            // Both at once, as in a slow frame.
            let button = |pressed| egui::Event::PointerButton {
                pos: row,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            whole.frame(vec![egui::Event::PointerMoved(row)]);
            whole.frame(vec![button(true), button(false)]);
            for _ in 0..4 {
                whole.frame(Vec::new());
            }
            assert_eq!(whole.xs(), [-50.0, -20.0, 50.0], "bundled: {bundled}");
            assert_eq!(whole.app.design.selection.ids(), [whole.last()]);
        }
    }

    #[test]
    fn test_a_typed_number_stays_when_another_shape_is_dragged() {
        let mut whole = Whole::new(three_boxes());
        whole.write("Position X", "75");
        let from = whole.in_view(2);
        whole.button(from, true);
        for step in 1..8 {
            let at = from + egui::vec2(step as f32 * 8.0, 0.0);
            whole.frame(vec![egui::Event::PointerMoved(at)]);
        }
        whole.button(from + egui::vec2(56.0, 0.0), false);
        whole.frame(Vec::new());
        let xs = whole.xs();
        assert_eq!(xs[..2], [-50.0, -20.0]);
        assert!(xs[2] > 51.0, "{xs:?}");
        // The number and the drag are a step each.
        whole.app.design.undo();
        assert_eq!(whole.xs(), [-50.0, -20.0, 50.0]);
        whole.app.design.undo();
        assert_eq!(whole.xs(), [-60.0, -30.0, 50.0]);
    }

    #[test]
    fn test_a_common_field_only_takes_what_all_can_have() {
        for order in [["Rectangle", "Vase"], ["Vase", "Rectangle"]] {
            let mut tab = DesignTab::default();
            for label in order {
                let sort = SORTS.iter().copied().find(|s| s.label == label);
                tab.add_part(sort.expect("a sort")).expect("a part");
            }
            select_all(&mut tab);
            let mut card = Card::new(tab);
            card.write("Height", "5");
            card.enter();
            assert_eq!(numbers(&card.tab, "height"), [10.0, 10.0]);
        }
    }

    #[test]
    fn test_each_turn_goes_about_the_middle_there_is_now() {
        let mut tab = with_parts(&["Rectangle", "Circle"]);
        tab.change(|d| d.bodies[1].position = Vec3::new(60.0, 25.0, 5.0));
        tab.settle();
        let mut card = Card::new(tab);
        card.write("Rotate Z", "45");
        card.enter();
        let now = box_around(&card.tab.doc.design().bodies).center();
        let was = card.tab.doc.design().bodies[0].position;
        card.write("Rotate Z", "90");
        card.enter();
        let turned = now + (was - now).turned(Vec3::new(0.0, 0.0, 45.0));
        let at = card.tab.doc.design().bodies[0].position;
        assert!((at - turned).length() < 1e-3, "{at:?} {turned:?}");
    }

    #[test]
    fn test_a_mixed_angle_says_what_typing_does() {
        let mut tab = with_parts(&["Rectangle", "Circle"]);
        tab.change(|d| d.bodies[0].rotation.z = 10.0);
        tab.settle();
        let mut card = Card::new(tab);
        let at = card.field("Rotate Z");
        card.frame(vec![egui::Event::PointerMoved(at)]);
        // Hints wait until the mouse has been still for a while.
        (0..90).for_each(|_| card.frame(Vec::new()));
        assert!(card.shows(TURNS_ALL));
    }

    #[test]
    fn test_half_a_turn_either_way_is_the_same_angle() {
        let mut tab = with_parts(&["Rectangle", "Circle"]);
        tab.change(|d| {
            d.bodies[0].rotation.z = 180.0;
            d.bodies[1].rotation.z = -180.0;
        });
        tab.settle();
        assert!(!Card::new(tab).shows("---"));
    }
}

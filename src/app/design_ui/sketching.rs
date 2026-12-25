//! The Sketch tool in the window: drawing with the mouse and typed sizes, changing what is
//! there, and the Sketch card.

use super::*;
use crate::design::drawing::{snapped, trim, Pen, Stroke, MAX_SIDES};
use crate::design::handoff;
use crate::design::pieces::Piece;
use crate::design::primitive::MAX_SIZE_MM;
use crate::design::sketch::{Form, Rule, Sketch, Vec2};
use crate::design::underlay::{Picture, Underlay};
use crate::design::view::SketchLook;
use crate::design::SketchId;

/// How near a point or a line, in points on the screen, the mouse picks it.
const REACH_POINTS: f32 = 10.0;

/// What is being drawn.
pub(super) struct Sketching {
    /// The sketch that is drawn in; `None` makes a new one.
    open: Option<SketchId>,
    stroke: Stroke,
    /// What was typed for the next place.
    typed: String,
    /// Where on the sheet the mouse last was.
    mouse: Vec2,
    picked: Vec<usize>,
    /// The point being dragged.
    dragged: Option<usize>,
    /// The picture last drawn under a sketch, as the graphics card has it.
    texture: Option<(Arc<Picture>, egui::TextureHandle)>,
    /// How dark a part of a picture must be to be traced, from 0 to 1.
    darkness: f32,
}

impl Default for Sketching {
    fn default() -> Self {
        Self {
            open: None,
            stroke: Stroke {
                sides: 6,
                ..Stroke::default()
            },
            typed: String::new(),
            mouse: Vec2::default(),
            picked: Vec::new(),
            dragged: None,
            texture: None,
            darkness: 0.5,
        }
    }
}

impl Sketching {
    /// Lets go of what is being drawn and what is picked.
    pub(super) fn let_go(&mut self) {
        self.stroke.places.clear();
        self.typed.clear();
        self.picked.clear();
        self.dragged = None;
    }

    pub(super) fn is_dragging(&self) -> bool {
        self.dragged.is_some()
    }

    #[cfg(test)]
    pub(super) fn pen(&self) -> Pen {
        self.stroke.pen
    }

    fn texture_of(&mut self, picture: &Arc<Picture>, ctx: &egui::Context) -> egui::TextureId {
        let same = |(p, _): &&(Arc<Picture>, _)| Arc::ptr_eq(p, picture);
        if let Some((_, texture)) = self.texture.as_ref().filter(same) {
            return texture.id();
        }
        let pixels = picture.pixels();
        let size = [pixels.width() as usize, pixels.height() as usize];
        let image = egui::ColorImage::from_rgba_unmultiplied(size, pixels);
        let options = egui::TextureOptions::LINEAR;
        let texture = ctx.load_texture("sketch picture", image, options);
        let id = texture.id();
        self.texture = Some((picture.clone(), texture));
        id
    }

    fn take_pen(&mut self, pen: Pen) {
        self.let_go();
        self.stroke.pen = pen;
    }
}

/// What the mouse button did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Click {
    None,
    Single,
    /// The second click of two.
    Double,
}

/// The place on a sketch's sheet under the mouse, and how much of it the mouse reaches.
fn under(cam: &Camera, rect: egui::Rect, sketch: &Sketch, at: egui::Pos2) -> Option<(Vec2, f64)> {
    let middle = sketch.placed(Vec2::default());
    let point = gizmo::plane_point(cam, rect, middle, sketch.plane.normal(), at)?;
    let reach = REACH_POINTS * cam.world_per_pixel(point, rect);
    Some((sketch.on_sheet(point), f64::from(reach)))
}

impl DesignTab {
    /// The sketch being drawn in, or an empty one that is not in the design yet.
    fn sketch(&self) -> Sketch {
        let design = self.doc.design();
        let open = |s: &&Sketch| Some(s.id) == self.sketching.open;
        let open = design.sketches.iter().find(open).cloned();
        open.unwrap_or_else(|| design.blank_sketch())
    }

    /// Puts the changed sketch in the design and keeps it open.
    fn put_sketch(&mut self, sketch: Sketch) -> Option<String> {
        let id = sketch.id;
        let put = |d: &mut Design| {
            d.put_sketch(sketch);
            d.follow_sketch(id)
        };
        match self.try_change(put) {
            Ok(followed) => {
                self.sketching.open = Some(id);
                followed.err()
            }
            Err(why) => Some(why.to_string()),
        }
    }

    /// Changes the open sketch as one undo step. Says what went wrong, if anything did.
    fn draw_in(&mut self, change: impl FnOnce(&mut Sketch, &mut Stroke)) -> Option<String> {
        self.settle();
        let mut sketch = self.sketch();
        let before = sketch.curves.clone();
        change(&mut sketch, &mut self.sketching.stroke);
        if sketch.curves == before {
            return None;
        }
        let refused = self.put_sketch(sketch);
        self.settle();
        refused
    }

    /// Takes the next place of what is being drawn.
    fn place(&mut self, at: Vec2) -> Option<String> {
        self.sketching.typed.clear();
        self.draw_in(|sketch, stroke| {
            stroke.place(sketch, at);
        })
    }

    /// Takes the typed size, or says that it is not one.
    fn place_typed(&mut self) -> Option<String> {
        let now = &self.sketching;
        match now.stroke.typed(&now.typed, now.mouse, self.grid.units) {
            Some(at) => self.place(at),
            None => Some(format!("Type {}, such as 20, 45.", now.stroke.typed_hint())),
        }
    }

    /// Whether numbers typed over the view are the size of what is being drawn.
    pub(super) fn takes_sizes(&self) -> bool {
        self.tool == Tool::Sketch && self.sketching.stroke.pen.draws()
    }

    /// With the Sketch tool: numbers typed over the view are the size of what is being
    /// drawn, Enter takes it or ends a line, and Esc lets go. Says what went wrong, if
    /// anything did.
    pub(in crate::app) fn type_in_sketch(&mut self, events: &[egui::Event]) -> Option<String> {
        if self.tool != Tool::Sketch {
            return None;
        }
        let mut refused = None;
        for event in events {
            let now = &mut self.sketching;
            match event {
                egui::Event::Text(text) if now.stroke.pen.draws() => {
                    let fits = |c: &char| c.is_ascii_digit() || ".,- x</\"".contains(*c);
                    now.typed.extend(text.chars().filter(fits));
                }
                egui::Event::Key {
                    key, pressed: true, ..
                } => match key {
                    egui::Key::Backspace => drop(now.typed.pop()),
                    egui::Key::Escape => now.let_go(),
                    egui::Key::Enter if !now.typed.trim().is_empty() => {
                        refused = self.place_typed();
                    }
                    egui::Key::Enter => {
                        refused = self.draw_in(|sketch, stroke| {
                            stroke.end(sketch);
                        });
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        refused
    }

    /// Takes hold of the point under the mouse, when picking.
    pub(super) fn begin_point_drag(&mut self, cam: &Camera, rect: egui::Rect, at: egui::Pos2) {
        if self.tool != Tool::Sketch || self.sketching.stroke.pen != Pen::Pick {
            return;
        }
        let sketch = self.sketch();
        let Some((at, reach)) = under(cam, rect, &sketch, at) else {
            return;
        };
        let off = |i: &usize| (sketch.points[*i] - at).length();
        let nearest = (0..sketch.points.len()).min_by(|a, b| off(a).total_cmp(&off(b)));
        self.sketching.dragged = nearest.filter(|i| off(i) <= reach);
        if self.sketching.is_dragging() {
            self.settle();
        }
    }

    /// Brings the dragged point to the mouse; Alt leaves out the snapping.
    pub(super) fn drag_point_to(
        &mut self,
        cam: &Camera,
        rect: egui::Rect,
        at: egui::Pos2,
        keys: egui::Modifiers,
    ) {
        let mut sketch = self.sketch();
        let under = under(cam, rect, &sketch, at);
        let (Some(point), Some((mut at, reach))) = (self.sketching.dragged, under) else {
            return;
        };
        if !keys.alt {
            // It does not snap to what moves along with it.
            let mut others = sketch.clone();
            let with_it = |i: &usize| sketch.curves[*i].form.points().contains(&point);
            let with_it: Vec<usize> = (0..sketch.curves.len()).filter(with_it).collect();
            others.remove(&with_it);
            at = snapped(&others, &[], at, reach, self.grid.units);
        }
        sketch.move_point(point, at);
        // INTENTIONAL: a place that the fixed sizes don't allow leaves it where it was.
        if sketch.solve(&[point]).is_ok() {
            let _ = self.put_sketch(sketch);
        }
    }

    /// Ends the drag. A point let go on another one is joined to it.
    pub(super) fn end_point_drag(&mut self) {
        if let Some(point) = self.sketching.dragged.take() {
            let mut sketch = self.sketch();
            sketch.weld(point);
            // INTENTIONAL: an outline that is still open is told of in the card.
            let _ = self.put_sketch(sketch);
        }
        self.settle();
    }

    /// Takes the picked curves out, as one undo step.
    pub(super) fn delete_curves(&mut self) {
        let picked = std::mem::take(&mut self.sketching.picked);
        self.draw_in(|sketch, _| sketch.remove(&picked));
    }

    /// Draws the plate's sketches and, with the Sketch tool, does what a click asks for and
    /// shows what the next one would. Says what went wrong, if anything did.
    pub(super) fn sketch_in_view(
        &mut self,
        painter: &egui::Painter,
        cam: &Camera,
        rect: egui::Rect,
        mouse: Option<egui::Pos2>,
        click: Click,
        keys: egui::Modifiers,
    ) -> Option<String> {
        let drawing = self.tool == Tool::Sketch;
        let design = self.doc.design();
        for sketch in &design.sketches {
            let open = drawing && self.sketching.open == Some(sketch.id);
            if sketch.plate == design.active_plate && !open {
                view::draw_sketch(painter, cam, rect, sketch, SketchLook::Closed);
            }
        }
        if !drawing {
            return None;
        }
        let sketch = self.sketch();
        let pen = self.sketching.stroke.pen;
        let place = mouse.and_then(|at| under(cam, rect, &sketch, at));
        let (mut refused, mut hovered) = (None, None);
        if let Some((free, reach)) = place {
            let near = sketch.nearest(free);
            let near = near.filter(|(_, on)| (*on - free).length() <= reach);
            if pen.draws() {
                let at = match keys.alt {
                    true => free,
                    false => snapped(
                        &sketch,
                        &self.sketching.stroke.places,
                        free,
                        reach,
                        self.grid.units,
                    ),
                };
                self.sketching.mouse = at;
                match click {
                    Click::None => {}
                    Click::Single => refused = self.place(at),
                    Click::Double => {
                        refused = self.draw_in(|sketch, stroke| {
                            stroke.end(sketch);
                        });
                    }
                }
            } else if click != Click::None {
                match (pen, near) {
                    (Pen::Trim, Some((curve, on))) => {
                        let mut why = None;
                        let failed = self.draw_in(|s, _| why = trim(s, curve, on).err());
                        refused = why.or(failed);
                    }
                    (_, Some((curve, _))) => {
                        let picked = &mut self.sketching.picked;
                        let was = picked.contains(&curve);
                        if !(keys.command || keys.shift) {
                            picked.clear();
                        }
                        picked.retain(|i| *i != curve);
                        if !was {
                            picked.push(curve);
                        }
                    }
                    (_, None) => self.sketching.picked.clear(),
                }
            }
            hovered = near.map(|(curve, _)| curve).filter(|_| !pen.draws());
        }
        let sketch = self.sketch();
        if self.doc.design().workplane != Some(sketch.plane) {
            view::draw_workplane(painter, cam, rect, &sketch.plane);
        }
        if let Some(underlay) = &sketch.underlay {
            let texture = self.sketching.texture_of(&underlay.picture, painter.ctx());
            view::draw_underlay(painter, cam, rect, &sketch, underlay, texture);
        }
        let now = &self.sketching;
        let mut picked = now.picked.clone();
        picked.extend(hovered);
        let look = SketchLook::Open { picked: &picked };
        view::draw_sketch(painter, cam, rect, &sketch, look);
        if let Some(mouse) = mouse.filter(|_| pen.draws() && place.is_some()) {
            let typed = now.stroke.typed(&now.typed, now.mouse, self.grid.units);
            let at = typed.unwrap_or(now.mouse);
            let next = now.stroke.preview(&sketch, at);
            let look = SketchLook::Open { picked: &[] };
            view::draw_sketch(painter, cam, rect, &next, look);
            let size = now.stroke.size(at, self.grid.units);
            let size = size.unwrap_or_else(|| {
                let written = |v: f64| self.grid.units.number(v, 2);
                format!("{}, {}", written(at.x), written(at.y))
            });
            let note = match now.typed.as_str() {
                "" => size,
                typed => format!("{}: {typed}_", now.stroke.typed_hint()),
            };
            view::draw_note(painter, mouse + egui::vec2(16.0, 14.0), &note);
        }
        refused
    }

    /// Whether to show the Sketch card.
    pub(super) fn shows_sketches(&self) -> bool {
        self.tool == Tool::Sketch || !self.doc.design().sketches.is_empty()
    }

    /// The Sketch card: what the mouse draws, sizes to type, and the design's sketches.
    /// Whether a file was asked for.
    pub(super) fn sketch_card(&mut self, ui: &mut Ui, cam: &mut Camera) -> bool {
        if self.tool == Tool::Sketch {
            self.pen_fields(ui, cam);
            ui.separator();
        }
        let open = self.sketching.open.filter(|_| self.tool == Tool::Sketch);
        let sketches = self.doc.design().sketches.clone();
        for mut sketch in sketches {
            let id = sketch.id;
            ui.push_id(id, |ui| {
                ui.horizontal(|ui| {
                    let name = egui::TextEdit::singleline(&mut sketch.name).desired_width(130.0);
                    if ui.add(name).changed() {
                        self.change(|d| d.put_sketch(sketch));
                    }
                    if ui.selectable_label(open == Some(id), "Edit").clicked() {
                        self.open_sketch(Some(id));
                    }
                    if open.is_some() && open != Some(id) {
                        let with = &mut self.solids.with;
                        let mut on = with.contains(&id);
                        let hint = "Sweep along it, or loft through it";
                        if ui.checkbox(&mut on, "").on_hover_text(hint).changed() {
                            with.retain(|i| *i != id);
                            with.extend(on.then_some(id));
                        }
                    }
                    if ui.button("Delete").clicked() {
                        self.settle();
                        self.change(|d| d.sketches.retain(|s| s.id != id));
                        self.settle();
                        self.sketching.let_go();
                    }
                });
            });
        }
        let new = ui.button("New sketch");
        if new
            .on_hover_text("Draw on the workplane, or on the plate when there is none")
            .clicked()
        {
            self.open_sketch(None);
        }
        let picture = ui.button("Add a file...");
        picture
            .on_hover_text("A drawing (SVG, DXF) becomes a sketch of its own. A photo (PNG, JPEG) goes under the \
                 open sketch, to draw over")
            .clicked()
    }

    /// The length, radius or angle of what is picked, to change and to fix; with two picked,
    /// how they compare.
    fn size_fields(&mut self, ui: &mut Ui, sketch: &Sketch) {
        let is_line = |i: usize| {
            let form = sketch.curves.get(i).map(|c| &c.form);
            matches!(form, Some(Form::Line { .. }))
        };
        let mut wanted = None;
        // A number to change, and a box to tick for keeping it.
        let row =
            |ui: &mut Ui, label: &str, value: f64, length: bool, rule: &dyn Fn(f64) -> Rule| {
                let was = sketch.is_fixed(&rule(value));
                let (mut now, mut fixed) = (value, was);
                ui.label(label);
                let field = if length {
                    length_value(ui, &mut now, 0.1, 3, f64::MIN..=f64::MAX)
                } else {
                    let field = egui::DragValue::new(&mut now).speed(0.1).max_decimals(3);
                    ui.add(field.suffix("°").update_while_editing(false))
                };
                let changed = field.changed();
                let hint = "Keep it when other things change";
                let ticked = ui
                    .checkbox(&mut fixed, "Fixed")
                    .on_hover_text(hint)
                    .changed();
                ui.end_row();
                (changed || ticked).then(|| (rule(now), fixed, was))
            };
        settings_grid(ui, "sketch_sizes", |ui| match self.sketching.picked[..] {
            [curve] => {
                if let Some(size) = sketch.size_of(curve) {
                    let label = if is_line(curve) { "Length" } else { "Radius" };
                    wanted = row(ui, label, size, true, &|mm| Rule::Size { curve, mm });
                }
                if let Some(angle) = sketch.angle_of(curve, None) {
                    let changed = row(ui, "Angle", angle, false, &|degrees| Rule::Angle {
                        line: curve,
                        from: None,
                        degrees,
                    });
                    wanted = wanted.take().or(changed);
                }
            }
            [from, line] => {
                if let Some(angle) = sketch.angle_of(line, Some(from)) {
                    wanted = row(ui, "Angle between", angle, false, &|degrees| Rule::Angle {
                        line,
                        from: Some(from),
                        degrees,
                    });
                }
                let sized = [from, line].iter().all(|i| sketch.size_of(*i).is_some());
                if sized && is_line(from) == is_line(line) {
                    let rule = Rule::Equal {
                        curves: [from, line],
                    };
                    let was = sketch.is_fixed(&rule);
                    let mut equal = was;
                    ui.label("Same size");
                    let hint = "The one picked last follows the first";
                    if ui
                        .checkbox(&mut equal, "Equal")
                        .on_hover_text(hint)
                        .changed()
                    {
                        wanted = Some((rule, equal, was));
                    }
                    ui.end_row();
                }
            }
            _ => {}
        });
        let Some((rule, fixed, was)) = wanted else {
            return;
        };
        let mut sketch = sketch.clone();
        if was && !fixed {
            sketch.rules.retain(|r| !r.same_subject(&rule));
        } else if let Err(why) = sketch.apply(rule, fixed) {
            return self.refuse(why);
        }
        if let Some(why) = self.put_sketch(sketch) {
            self.refuse(why);
        }
    }

    /// Makes a sketch of a drawing's lines, as one undo step, and opens it.
    pub(super) fn add_drawing(&mut self, name: &str, pieces: &[Piece]) -> Option<String> {
        self.settle();
        self.open_sketch(None);
        let mut sketch = self.sketch();
        sketch.name = name.into();
        sketch.add_pieces(pieces);
        let refused = self.put_sketch(sketch);
        self.settle();
        self.sketching.take_pen(Pen::Pick);
        refused
    }

    /// Makes a sketch of the outline of the selected bodies, as one undo step, and opens it.
    /// Says what went wrong, if anything did.
    pub(super) fn outline_selected(&mut self) -> Option<String> {
        match self.convert(Design::outline_to_sketch) {
            Ok(id) => {
                self.open_sketch(Some(id));
                None
            }
            Err(why) => Some(why),
        }
    }

    /// Puts one rectangle in the place of the selected bodies, as one undo step, and selects
    /// it. Says what went wrong, if anything did.
    pub(super) fn selected_to_rectangle(&mut self) -> Option<String> {
        match self.convert(Design::replace_by_rectangle) {
            Ok(id) => {
                self.selection.set(Some(id));
                None
            }
            Err(why) => Some(why),
        }
    }

    /// Makes something of the selected bodies' finished shapes, as one undo step.
    fn convert<T>(
        &mut self,
        make: impl FnOnce(&mut Design, &[BodyId], &Scene) -> Result<T, String>,
    ) -> Result<T, String> {
        self.settle();
        self.scene.update(&self.doc);
        if !self.scene.is_current(&self.doc) {
            return Err(handoff::NOT_READY.into());
        }
        // On a copy, so that nothing counts as changed when it can't be made.
        let mut design = self.doc.design().clone();
        let made = make(&mut design, self.selection.ids(), &self.scene)?;
        let changed = self.try_change(|d| *d = design);
        self.settle();
        changed.map(|()| made).map_err(|e| e.to_string())
    }

    /// Lays a picture under the open sketch, or under a new one, as one undo step.
    pub(super) fn add_picture(&mut self, picture: Picture) -> Option<String> {
        self.settle();
        if self.tool != Tool::Sketch {
            self.open_sketch(None);
        }
        let mut sketch = self.sketch();
        sketch.underlay = Some(Underlay::new(picture));
        let refused = self.put_sketch(sketch);
        self.settle();
        refused
    }

    /// Where the picture lies, how clearly it shows, and tracing it.
    fn picture_fields(&mut self, ui: &mut Ui, mut sketch: Sketch) {
        let Some(underlay) = &mut sketch.underlay else {
            return;
        };
        let before = underlay.clone();
        settings_grid(ui, "sketch_picture", |ui| {
            ui.label("Picture width");
            let most = f64::from(MAX_SIZE_MM);
            length_value(ui, &mut underlay.width, 0.2, 2, 0.1..=most);
            ui.end_row();
            ui.label("Middle X, Y");
            ui.horizontal(|ui| {
                length_value(ui, &mut underlay.middle.x, 0.2, 2, -most..=most);
                length_value(ui, &mut underlay.middle.y, 0.2, 2, -most..=most);
            });
            ui.end_row();
            ui.label("Clearness");
            ui.add(egui::Slider::new(&mut underlay.opacity, 0.0..=1.0));
            ui.end_row();
            ui.label("Trace darker than");
            ui.add(egui::Slider::new(&mut self.sketching.darkness, 0.05..=0.95));
            ui.end_row();
        });
        let (mut trace, mut remove) = (false, false);
        ui.horizontal(|ui| {
            let hint = "Draw lines around the dark parts of the picture";
            trace = ui.button("Trace").on_hover_text(hint).clicked();
            remove = ui.button("Remove picture").clicked();
        });
        if trace {
            match underlay.traced(self.sketching.darkness) {
                Ok(outlines) => {
                    let refused = self.draw_in(|sketch, _| {
                        for outline in outlines {
                            sketch.add_path(&outline, true);
                        }
                    });
                    if let Some(why) = refused {
                        self.refuse(why);
                    }
                }
                Err(why) => self.refuse(why),
            }
            return;
        }
        if *underlay == before && !remove {
            return;
        }
        if remove {
            self.settle();
            sketch.underlay = None;
        }
        // INTENTIONAL: an outline that is still open is told of in the card.
        let _ = self.put_sketch(sketch);
        if remove {
            self.settle();
        }
    }

    /// Starts drawing in this sketch, or in a new one. A sketch that has something in it is
    /// first of all to be changed.
    pub(super) fn open_sketch(&mut self, id: Option<SketchId>) {
        self.tool = Tool::Sketch;
        self.sketching.open = id;
        let pen = if id.is_some() { Pen::Pick } else { Pen::Line };
        self.sketching.take_pen(pen);
    }

    /// Draws with this pen, in the sketch that is open or in a new one.
    pub(super) fn pick_pen(&mut self, pen: Pen) {
        if self.tool != Tool::Sketch {
            self.pick_tool(Tool::Sketch);
        }
        self.sketching.take_pen(pen);
    }

    /// The pens, and what goes with the one in use.
    fn pen_fields(&mut self, ui: &mut Ui, cam: &mut Camera) {
        let sketch = self.sketch();
        ui.horizontal_wrapped(|ui| {
            for pen in Pen::ALL {
                let on = self.sketching.stroke.pen == pen;
                let button = ui.selectable_label(on, pen.label());
                if button.on_hover_text(pen.hint()).clicked() {
                    self.sketching.take_pen(pen);
                }
            }
        });
        let pen = self.sketching.stroke.pen;
        dim(ui, pen.hint());
        if pen == Pen::Polygon {
            ui.horizontal(|ui| {
                ui.label("Sides");
                let sides = &mut self.sketching.stroke.sides;
                ui.add(egui::DragValue::new(sides).range(3..=MAX_SIDES));
            });
        }
        if pen.draws() {
            ui.horizontal(|ui| {
                ui.label("Exact");
                let now = &mut self.sketching;
                let field = egui::TextEdit::singleline(&mut now.typed)
                    .hint_text(now.stroke.typed_hint())
                    .desired_width(110.0);
                let entered =
                    ui.add(field).lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let button = ui.button("Place").on_hover_text(
                    "Put the next point exactly there. You can also type over the view and \
                     press Enter",
                );
                if (button.clicked() || entered) && !self.sketching.typed.is_empty() {
                    self.place_typed();
                }
            });
        }
        if pen == Pen::Pick && !self.sketching.picked.is_empty() {
            self.size_fields(ui, &sketch);
            ui.horizontal(|ui| {
                let picked = self.sketching.picked.clone();
                let guides = |s: &Sketch| {
                    let guide = |i: &usize| s.curves.get(*i).is_some_and(|c| c.guide);
                    picked.iter().all(guide)
                };
                let mut guide = guides(&sketch);
                let hint = "Only to draw by: it is no part of the outline";
                if ui
                    .checkbox(&mut guide, "Guide")
                    .on_hover_text(hint)
                    .changed()
                {
                    self.draw_in(|s, _| {
                        for i in &picked {
                            if let Some(curve) = s.curves.get_mut(*i) {
                                curve.guide = guide;
                            }
                        }
                    });
                }
                if ui.button("Delete").on_hover_text("Del").clicked() {
                    self.delete_curves();
                }
            });
        }
        if !sketch.curves.is_empty() {
            match sketch.profiles() {
                Ok(areas) => {
                    let holes: usize = areas.iter().map(|a| a.holes.len()).sum();
                    let count = |n: usize, what: &str| match n {
                        1 => format!("1 {what}"),
                        n => format!("{n} {what}s"),
                    };
                    let (areas, holes) = (count(areas.len(), "closed area"), count(holes, "hole"));
                    dim(ui, &format!("It has {areas} with {holes}."));
                }
                Err(why) => dim(ui, &why),
            }
        }
        let there = self.doc.design().sketches.iter().any(|s| s.id == sketch.id);
        if let Some(body) = sketch.solid.and_then(|id| self.doc.design().body(id)) {
            dim(ui, &format!("{} follows this sketch.", body.title()));
            if ui.button("Done").clicked() {
                self.pick_tool(Tool::Move);
            }
        } else if there {
            self.solid_buttons(ui, sketch.id);
        }
        self.picture_fields(ui, sketch.clone());
        let look = ui.button("Look straight at it");
        if look
            .on_hover_text("Turn the view to face the sheet")
            .clicked()
        {
            cam.look_at(sketch.placed(Vec2::default()), sketch.plane.normal());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view() -> (Camera, egui::Rect) {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        (Camera::for_plate(220.0, 220.0), rect)
    }

    /// Clicks these places of the sheet.
    fn click(tab: &mut DesignTab, places: &[(f64, f64)]) {
        let (cam, rect) = view();
        let ctx = egui::Context::default();
        for (x, y) in places {
            let at = tab.sketch().placed(Vec2::new(*x, *y));
            let at = cam.project(at, rect).expect("in view").0;
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let painter = ui.painter_at(rect);
                let keys = egui::Modifiers::NONE;
                let why = tab.sketch_in_view(&painter, &cam, rect, Some(at), Click::Single, keys);
                assert_eq!(why, None);
            });
            output.textures_delta.clear();
        }
    }

    fn key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn test_drawing_makes_a_sketch_and_each_piece_is_an_undo_step() {
        let mut tab = DesignTab::default();
        // Upright, to show that it is drawn on the workplane.
        tab.change(|d| d.workplane = Some(BasePlane::Front.into()));
        tab.settle();
        tab.pick_tool(Tool::Sketch);
        click(
            &mut tab,
            &[(0.0, 0.0), (20.0, 0.0), (20.0, 30.0), (0.0, 0.0)],
        );
        let sketch = &tab.doc.design().sketches[0];
        assert_eq!((sketch.points.len(), sketch.curves.len()), (3, 3));
        assert_eq!(sketch.points[2], Vec2::new(20.0, 30.0));
        assert_eq!(sketch.profiles().expect("a triangle").len(), 1);
        assert!(tab.sketching.stroke.places.is_empty(), "closed, so ended");
        assert_eq!(tab.undo_name().as_deref(), Some("Drew in Sketch 1"));
        tab.undo();
        assert_eq!(tab.doc.design().sketches[0].curves.len(), 2);
        let saved = tab.to_save().expect("a design");
        let back = DesignTab::open(Some(saved));
        assert_eq!(back.doc.design().sketches, tab.doc.design().sketches);
    }

    #[test]
    fn test_a_size_is_typed_over_the_view() {
        let mut tab = DesignTab::default();
        tab.pick_tool(Tool::Sketch);
        click(&mut tab, &[(5.0, 5.0)]);
        let typed = [egui::Event::Text("12.5,90".into()), key(egui::Key::Enter)];
        assert_eq!(tab.type_in_sketch(&typed), None);
        let points = &tab.doc.design().sketches[0].points;
        assert!((points[1] - Vec2::new(5.0, 17.5)).length() < 1e-9);
        assert!(tab
            .type_in_sketch(&[egui::Event::Text("-".into()), key(egui::Key::Enter)])
            .is_some());
        tab.type_in_sketch(&[key(egui::Key::Escape)]);
        assert!(tab.sketching.stroke.places.is_empty() && tab.sketching.typed.is_empty());
    }

    #[test]
    fn test_points_are_dragged_and_lines_deleted() {
        let mut tab = DesignTab::default();
        tab.pick_tool(Tool::Sketch);
        tab.sketching.take_pen(Pen::Rectangle);
        click(&mut tab, &[(0.0, 0.0), (20.0, 10.0)]);
        tab.sketching.take_pen(Pen::Pick);
        let (cam, rect) = view();
        let at = |x: f32, y: f32| {
            let at = Vec3::new(x, y, 0.0);
            cam.project(at, rect).expect("in view").0
        };
        tab.begin_point_drag(&cam, rect, at(20.0, 10.0));
        for (x, y) in [(22.0, 11.0), (30.0, 20.0)] {
            tab.drag_point_to(&cam, rect, at(x, y), egui::Modifiers::NONE);
        }
        tab.end_point_drag();
        assert_eq!(
            tab.doc.design().sketches[0].points[2],
            Vec2::new(30.0, 20.0)
        );
        tab.undo();
        assert_eq!(
            tab.doc.design().sketches[0].points[2],
            Vec2::new(20.0, 10.0)
        );
        click(&mut tab, &[(10.0, 0.0)]);
        assert_eq!(tab.sketching.picked, [0]);
        tab.delete_selected();
        assert_eq!(tab.doc.design().sketches[0].curves.len(), 3);
    }
}

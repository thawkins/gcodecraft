//! The Draw tool: flat shapes dragged out on the plate or the workplane.

use super::*;
use crate::design::draw::{self, Cut, Drawn, NewShape};
use crate::design::parts::{flat_sorts, Sort};
use crate::design::sketch::Vec2;
use crate::design::units::Units;
use std::collections::VecDeque;
use std::sync::mpsc::{channel, Receiver, TryRecvError};

/// What the Draw tool works with.
pub(super) struct Drawing {
    sort: Option<&'static Sort>,
    new: NewShape,
    drag: Option<Dragged>,
    /// Shapes that were let go, to add in this order.
    todo: VecDeque<Todo>,
    /// The design they are to go into.
    revision: u64,
    /// The first of them, a pocket, being cut on a thread.
    cutting: Option<Receiver<Result<Cut, String>>>,
}

struct Todo {
    drawn: Drawn,
    pocket: bool,
}

impl Default for Drawing {
    fn default() -> Self {
        Self {
            sort: flat_sorts().next(),
            new: NewShape::default(),
            drag: None,
            todo: VecDeque::new(),
            revision: 0,
            cutting: None,
        }
    }
}

/// A shape being dragged out, between two places on the sheet.
struct Dragged {
    from: Vec2,
    to: Vec2,
    /// Whether its sides are to be the same.
    equal: bool,
}

impl Drawing {
    pub(super) fn is_dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// Whether shapes are still to be added.
    pub(super) fn is_working(&self) -> bool {
        !self.todo.is_empty()
    }

    /// Drops the shape being dragged out.
    pub(super) fn let_go(&mut self) {
        self.drag = None;
    }

    /// Drops the shapes that are still to be added.
    fn forget(&mut self) {
        self.todo.clear();
        self.cutting = None;
    }

    /// Drops the last shape that is still to be added; whether there was one.
    pub(super) fn forget_last(&mut self) -> bool {
        let any = self.todo.pop_back().is_some();
        if self.todo.is_empty() {
            self.cutting = None;
        }
        any
    }

    /// What the last shape that is still to be added is called.
    pub(super) fn last_label(&self) -> Option<&'static str> {
        self.todo.back().map(|t| t.drawn.values.sort().label)
    }

    fn drawn(&self) -> Option<Drawn> {
        let drag = self.drag.as_ref()?;
        draw::from_drag(self.sort?, drag.from, drag.to, drag.equal, &self.new)
    }
}

impl DesignTab {
    /// The place on the sheet under the mouse, on the grid unless `free`.
    pub(super) fn drawing_place(
        &self,
        cam: &Camera,
        rect: egui::Rect,
        at: egui::Pos2,
        free: bool,
    ) -> Option<Vec2> {
        let sheet = self.doc.design().blank_sketch();
        let middle = sheet.placed(Vec2::default());
        let point = gizmo::plane_point(cam, rect, middle, sheet.plane.normal(), at)?;
        let place = sheet.on_sheet(point);
        if free {
            return Some(place);
        }
        let step = self.grid.units.snap_step(cam.world_per_pixel(point, rect));
        let on_grid = |v: f64| (v / f64::from(step)).round() * f64::from(step);
        Some(Vec2::new(on_grid(place.x), on_grid(place.y)))
    }

    /// With the Draw tool: starts a shape where the mouse button went down.
    pub(super) fn begin_drawing(
        &mut self,
        cam: &Camera,
        rect: egui::Rect,
        at: egui::Pos2,
        keys: egui::Modifiers,
    ) {
        if self.tool != Tool::Draw || self.is_looking_back() {
            return;
        }
        if let Some(from) = self.drawing_place(cam, rect, at, keys.alt) {
            self.settle();
            self.drawing.drag = Some(Dragged {
                from,
                to: from,
                equal: false,
            });
        }
    }

    /// Brings the shape's other corner to the mouse. Shift makes its sides equal, and Alt
    /// leaves out the grid.
    pub(super) fn draw_to(
        &mut self,
        cam: &Camera,
        rect: egui::Rect,
        at: egui::Pos2,
        keys: egui::Modifiers,
    ) {
        let to = self.drawing_place(cam, rect, at, keys.alt);
        if let (Some(drag), Some(to)) = (&mut self.drawing.drag, to) {
            drag.to = to;
            drag.equal = keys.shift;
        }
    }

    /// Takes in the shape that was dragged out. Gives what to tell about it, unless it is
    /// still to be worked out by `finish_drawn`.
    pub(super) fn end_drawing(&mut self) -> Option<String> {
        let drawn = self.drawing.drawn();
        self.drawing.drag = None;
        let drawn = drawn?;
        if self.unread.is_some() {
            return Some("Start a new design first: this one could not be read.".into());
        }
        if !self.drawing.is_working() {
            self.drawing.revision = self.doc.revision();
        }
        let pocket = self.drawing.new.pocket;
        self.drawing.todo.push_back(Todo { drawn, pocket });
        self.finish_drawn()
    }

    /// Whether shapes that were drawn are still to be added.
    pub(in crate::app) fn is_drawing_waiting(&self) -> bool {
        self.drawing.is_working()
    }

    /// Goes on with the shapes that are still to be added, whichever page is shown. Gives
    /// what to tell about them.
    pub(in crate::app) fn finish_waiting(&mut self) -> Option<String> {
        if !self.drawing.is_working() {
            return None;
        }
        self.scene.update(&self.doc);
        self.finish_drawn()
    }

    /// Adds the next shape that was drawn and selects it, as one undo step. A pocket is
    /// cut on a thread, once all shapes are worked out. Gives what to tell about it.
    pub(super) fn finish_drawn(&mut self) -> Option<String> {
        let first = self.drawing.todo.front()?;
        if self.drawing.revision != self.doc.revision() {
            self.drawing.forget();
            return Some("The design changed meanwhile, so the pocket was not added.".into());
        }
        // What is being dragged would be put back over it.
        if self.drag.is_some()
            || self.mark_drag.is_some()
            || self.pivot_drag
            || self.sketching.is_dragging()
        {
            return None;
        }
        let label = first.drawn.values.sort().label;
        let (made, solid) = if first.pocket {
            let Some(rx) = &self.drawing.cutting else {
                self.start_cutting();
                return None;
            };
            let cut = match rx.try_recv() {
                Err(TryRecvError::Empty) => return None,
                Ok(cut) => cut,
                Err(TryRecvError::Disconnected) => {
                    Err("The pocket could not be worked out.".into())
                }
            };
            self.drawing.cutting = None;
            match cut {
                Ok(Cut { design, id, solid }) => {
                    self.settle();
                    let put = |d: &mut Design| {
                        *d = design;
                        Ok(id)
                    };
                    (self.try_change(put), solid)
                }
                Err(why) => (Ok(Err(why)), None),
            }
        } else {
            let drawn = first.drawn.clone();
            self.settle();
            (self.try_change(|d| draw::add(d, &drawn, false)), None)
        };
        self.settle();
        let pocket = self.drawing.todo.pop_front().is_some_and(|t| t.pocket);
        self.drawing.revision = self.doc.revision();
        let id = match made.map_err(|e| e.to_string()).and_then(|made| made) {
            Ok(id) => id,
            Err(why) => return Some(why),
        };
        self.selection.set(Some(id));
        Some(match solid {
            Some(solid) => format!("{label} cut out of {solid}."),
            None if pocket => {
                format!("{label} added. It cuts nothing until it is grouped with a solid.")
            }
            None => format!("{label} added to the design."),
        })
    }

    /// Starts cutting the first pocket out of the solid under it.
    fn start_cutting(&mut self) {
        // The shapes may still be older than the design.
        if !self.scene.is_current(&self.doc) {
            return;
        }
        let Some(first) = self.drawing.todo.front() else {
            return;
        };
        let (doc, drawn) = (self.doc.clone(), first.drawn.clone());
        let fits = |b: &Body| !b.locked && self.scene.error(b.id).is_none();
        let solids = self.scene.subjects(doc.design(), fits);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            // No one is listening when the pocket was dropped since.
            let _ = tx.send(draw::cut(&doc, &solids, &drawn));
        });
        self.drawing.cutting = Some(rx);
    }

    /// Shows the shape being dragged out, and its size next to the mouse.
    pub(super) fn draw_drawing(
        &self,
        painter: &egui::Painter,
        cam: &Camera,
        rect: egui::Rect,
        mouse: Option<egui::Pos2>,
    ) {
        let Some(drawn) = self.drawing.drawn() else {
            return;
        };
        let sheet = self.doc.design().blank_sketch();
        for line in drawn.outline().unwrap_or_default() {
            let mut line: Vec<Vec3> = line.into_iter().map(|p| sheet.placed(p)).collect();
            line.extend(line.first().copied());
            view::draw_edge(painter, cam, rect, &line, true);
        }
        if let Some(mouse) = mouse {
            let note = size_note(&drawn, self.grid.units);
            view::draw_note(painter, mouse + egui::vec2(16.0, 14.0), &note);
        }
    }

    /// The Draw card, shown with its tool.
    pub(super) fn draw_card(&mut self, ui: &mut Ui) {
        dim(ui, "Drag on the plate or the workplane to draw a shape.");
        let drawing = &mut self.drawing;
        ui.horizontal_wrapped(|ui| {
            for sort in flat_sorts() {
                ui.selectable_value(&mut drawing.sort, Some(sort), sort.label);
            }
        });
        let new = &mut drawing.new;
        settings_grid(ui, "design_draw", |ui| {
            ui.label("Makes a");
            ui.horizontal(|ui| {
                ui.selectable_value(&mut new.pocket, false, "Solid");
                ui.selectable_value(&mut new.pocket, true, "Pocket")
                    .on_hover_text("Cut out of the solid it is drawn over, down from its top");
            });
            ui.end_row();
            ui.label("Height");
            length_value(ui, &mut new.height, 0.05, 3, 0.01..=1000.0);
            ui.end_row();
            ui.label("Line width");
            length_value(ui, &mut new.line, 0.05, 3, 0.01..=500.0);
            ui.end_row();
        });
        dim(
            ui,
            "Shift: equal sides, or a line in 45 degree steps. Alt: off the grid.",
        );
    }
}

/// The size of a shape being dragged out.
fn size_note(drawn: &Drawn, units: Units) -> String {
    let number = |key: &str| {
        let mut fields = drawn.values.fields();
        let found = fields.find(|(f, _)| f.key == key);
        found.map(|(_, v)| units.text(v as f32, 2))
    };
    match (
        number("x"),
        number("y"),
        number("diameter"),
        number("length"),
    ) {
        (Some(x), Some(y), _, _) => format!("{x} x {y}"),
        (_, _, Some(across), _) => format!("{across} across"),
        (_, _, _, Some(long)) => format!("{long}, {:.1}\u{b0}", drawn.degrees),
        _ => String::new(),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::design::group::{combine, GroupOp};
    use crate::design::kernel::{Kernel, RustManifold};
    use crate::design::notes::Anchor;
    use crate::design::workplane::BasePlane;
    use crate::model::PlacedObject;

    /// Picks what the Draw tool draws next, and how high.
    pub fn draw_next(tab: &mut DesignTab, label: &str, height: f64) {
        tab.drawing.sort = flat_sorts().find(|s| s.label == label);
        tab.drawing.new.height = height;
    }

    /// Drags out a shape on the sheet as the mouse would, and gives what the status
    /// line says.
    pub fn draw(
        tab: &mut DesignTab,
        pocket: bool,
        from: (f64, f64),
        to: (f64, f64),
    ) -> Option<String> {
        tab.pick_tool(Tool::Draw);
        tab.drawing.new.pocket = pocket;
        tab.scene.settle(&tab.doc);
        let place = |(x, y)| Vec2::new(x, y);
        tab.drawing.drag = Some(Dragged {
            from: place(from),
            to: place(to),
            equal: false,
        });
        assert!(!tab.can_undo());
        tab.end_drawing().or_else(|| finish(tab))
    }

    /// Waits for the pockets being worked out, as the app does each frame.
    fn finish(tab: &mut DesignTab) -> Option<String> {
        let start = std::time::Instant::now();
        while !tab.drawing.todo.is_empty() {
            tab.scene.update(&tab.doc);
            let said = tab.finish_drawn();
            if said.is_some() {
                return said;
            }
            assert!(start.elapsed().as_secs() < 20, "still working");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        None
    }

    #[test]
    fn test_a_pocket_waits_for_the_newest_shapes() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
        tab.scene.settle(&tab.doc);
        // Raised, but not worked out yet.
        tab.change(|d| d.bodies[0].position.z += 30.0);
        tab.settle();
        let before = tab.doc.design().bodies[0].bounds();
        tab.drawing.new.pocket = true;
        tab.drawing.drag = Some(Dragged {
            from: Vec2::new(-5.0, -5.0),
            to: Vec2::new(5.0, 3.0),
            equal: false,
        });
        assert_eq!(tab.end_drawing(), None);
        assert!(tab.is_working());
        assert!(finish(&mut tab).is_some_and(|s| s.contains("Box")));
        let whole = f64::from(before.size().x * before.size().y * before.size().z);
        assert!((whole - volume(&mut tab) - 800.0).abs() < 0.5);
    }

    #[test]
    fn test_undo_or_a_change_drops_a_pocket_being_worked_out() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
        tab.drawing.new.pocket = true;
        let start = |tab: &mut DesignTab| {
            tab.drawing.drag = Some(Dragged {
                from: Vec2::new(-5.0, -5.0),
                to: Vec2::new(5.0, 3.0),
                equal: false,
            });
            assert_eq!(tab.end_drawing(), None);
        };
        start(&mut tab);
        tab.undo();
        assert!(!tab.drawing.is_working() && tab.doc.design().bodies.len() == 1);
        start(&mut tab);
        tab.change(|d| d.bodies[0].position.x = 3.0);
        assert!(finish(&mut tab).is_some_and(|s| s.contains("changed meanwhile")));
        assert_eq!(tab.doc.design().bodies.len(), 1);
    }

    /// Lets go of a pocket of 10 x 8 mm around the middle, without waiting for it.
    pub fn let_go_of_a_pocket(tab: &mut DesignTab) {
        tab.drawing.new.pocket = true;
        tab.drawing.drag = Some(Dragged {
            from: Vec2::new(-5.0, -5.0),
            to: Vec2::new(5.0, 3.0),
            equal: false,
        });
        assert_eq!(tab.end_drawing(), None);
    }

    #[test]
    fn test_a_pocket_does_not_land_in_the_middle_of_a_drag() {
        for moves in [false, true] {
            let mut tab = DesignTab::default();
            tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
            tab.scene.settle(&tab.doc);
            let whole = volume(&mut tab);
            let_go_of_a_pocket(&mut tab);
            tab.pick_tool(Tool::Move);
            let cam = Camera::for_plate(220.0, 220.0);
            let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
            let at = |x: f32| {
                let top = Vec3::new(x - 7.0, -7.0, 20.0);
                cam.project(top, rect).expect("in view").0
            };
            tab.begin_drag(&cam, rect, at(0.0), false);
            for _ in 0..100 {
                assert_eq!(tab.finish_drawn(), None);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            if moves {
                tab.drag.as_mut().expect("a drag").at = at(30.0);
                tab.drag_to(&cam, rect, egui::Modifiers::NONE);
            }
            tab.end_drag();
            let said = finish(&mut tab).expect("a word on it");
            assert_eq!(said.contains("changed meanwhile"), moves, "{said}");
            let cut = whole - volume(&mut tab);
            assert!((cut - if moves { 0.0 } else { 800.0 }).abs() < 0.5, "{cut}");
        }
    }

    #[test]
    fn test_a_pocket_against_a_taller_wall_is_cut_from_the_floor() {
        for turned in [0.0, 30.0] {
            let mut tab = DesignTab::default();
            let mut plane = Workplane::from(BasePlane::Plate);
            plane.rotation = Vec3::new(0.0, 0.0, turned);
            tab.change(|d| d.workplane = Some(plane));
            tab.drawing.new.height = 20.0;
            draw(&mut tab, false, (-20.0, -20.0), (20.0, 20.0));
            tab.drawing.new.height = 30.0;
            draw(&mut tab, false, (10.0, -5.0), (18.0, 5.0));
            tab.change(|d| {
                let bodies = d.bodies.clone();
                let ids: Vec<BodyId> = bodies.iter().map(|b| b.id).collect();
                let made = combine(GroupOp::Join, &bodies).expect("a shape");
                d.group(&ids, made)
            });
            tab.drawing.new.height = 3.0;
            for (from, to) in [
                ((7.0, -2.0), (10.0, 1.0)),
                ((11.0, -9.0), (17.0, -5.0)),
                ((18.0, -1.0), (19.5, 1.0)),
                ((11.0, 5.0), (17.0, 9.0)),
            ] {
                let before = volume(&mut tab);
                let said = draw(&mut tab, true, from, to);
                assert!(said.is_some_and(|s| s.contains("cut out of")));
                let asked = (to.0 - from.0) * (to.1 - from.1) * 3.0;
                let cut = before - volume(&mut tab);
                assert!((cut - asked).abs() < 0.1, "{turned} {from:?}: {cut}");
            }
        }
    }

    #[test]
    fn test_a_pocket_being_cut_counts_as_a_change() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
        tab.saved = tab.latest().revision();
        assert!(!tab.is_changed());
        let_go_of_a_pocket(&mut tab);
        assert!(tab.is_changed());
        tab.undo();
        assert!(!tab.is_changed());
    }

    #[test]
    fn test_undo_drops_the_last_pocket_and_names_it() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
        let_go_of_a_pocket(&mut tab);
        let_go_of_a_pocket(&mut tab);
        assert_eq!(tab.undo_name().as_deref(), Some("Added Rectangle"));
        tab.undo();
        assert_eq!(tab.drawing.todo.len(), 1);
        tab.undo();
        assert_eq!(tab.undo_name().as_deref(), Some("Added Box"));
    }

    #[test]
    fn test_another_pocket_leaves_the_rest_of_a_group_as_it_was() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
        draw(&mut tab, true, (-8.0, -8.0), (-6.0, -6.0));
        // Higher on one side, so that the pocket makes the group lower.
        let id = tab.doc.design().bodies[0].id;
        let corner = Vec3::new(30.0, 12.0, 4.0);
        let spot = Vec3::new(8.0, -3.0, 4.0);
        tab.change(|d| {
            let add = d.add_primitive(Primitive::Box {
                x: 6.0,
                y: 6.0,
                z: 30.0,
            });
            d.body_mut(add).expect("a post").position = Vec3::new(0.0, 0.0, 15.0);
            let bodies = d.bodies.clone();
            let made = combine(GroupOp::Join, &bodies).expect("a shape");
            let ids: Vec<BodyId> = bodies.iter().map(|b| b.id).collect();
            let id = d.group(&ids, made).expect("a group");
            let group = d.body_mut(id).expect("a group");
            group.rotation = Vec3::new(0.0, 0.0, 30.0);
            group.position = group.position + Vec3::new(1.0, 2.0, 0.0);
            group.set_pivot_point(corner);
            group.name = "Post".into();
            let anchor = Anchor::on(group, spot);
            d.add_note(anchor, "here");
        });
        tab.settle();
        assert!(tab.doc.design().body(id).is_none());
        let before = tab.doc.design().bodies[0].clone();
        let whole = volume(&mut tab);
        tab.drawing.new.height = 15.0;
        // All of the post, and what is under it.
        let said = draw(&mut tab, true, (-6.0, -6.0), (7.0, 8.0));
        assert_eq!(said.as_deref(), Some("Rectangle cut out of Post."));
        let design = tab.doc.design();
        let after = design.bodies[0].clone();
        assert!(after.bounds().max.z < before.bounds().max.z - 5.0);
        assert_eq!((after.id, after.rotation), (before.id, before.rotation));
        assert!((after.pivot_point() - corner).length() < 1e-3);
        let note = design.note_place(&design.notes[0]).expect("a place").1;
        assert!((note - spot).length() < 1e-3);
        // 10 mm of the post, and 5 mm of the whole pocket.
        let cut = whole - volume(&mut tab);
        assert!((cut - 36.0 * 10.0 - 182.0 * 5.0).abs() < 0.5, "{cut}");
    }

    #[test]
    fn test_a_locked_part_does_not_lock_its_group() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
        draw(&mut tab, true, (-8.0, -8.0), (-6.0, -6.0));
        tab.change(|d| {
            let id = d.bodies[0].id;
            let ids = d.ungroup(id).expect("its parts");
            d.body_mut(ids[0]).expect("the box").locked = true;
            let bodies = d.bodies.clone();
            let made = combine(GroupOp::Join, &bodies).expect("a shape");
            let id = d.group(&ids, made).expect("a group");
            d.body_mut(id).expect("a group").locked = false;
        });
        for x in [-3.0, 3.0] {
            let said = draw(&mut tab, true, (x, 0.0), (x + 2.0, 2.0));
            assert!(said.is_some_and(|s| s.contains("cut out of")));
            assert!(!tab.doc.design().bodies[0].locked);
        }
    }

    #[test]
    fn test_many_pockets_go_into_the_same_group() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
        let bundle = tab.change(|d| {
            d.bodies[0].name = "Lid".into();
            d.bodies[0].kind = BodyKind::Primitive(Primitive::Box {
                x: 200.0,
                y: 40.0,
                z: 20.0,
            });
            d.bodies[0].position.z = 10.0;
            let id = d.add_primitive(Primitive::DEFAULTS[1]);
            d.bodies[1].position.y = 80.0;
            d.bundle(&[d.bodies[0].id, id])
        });
        let mut id = None;
        for i in 0..34 {
            let x = f64::from(i) * 5.0 - 90.0;
            let said = draw(&mut tab, true, (x, -5.0), (x + 2.0, 5.0));
            assert_eq!(said.as_deref(), Some("Rectangle cut out of Lid."), "{i}");
            let group = &tab.doc.design().bodies[0];
            assert_eq!(*id.get_or_insert(group.id), group.id);
        }
        let group = &tab.doc.design().bodies[0];
        assert!(bundle.is_some() && group.bundle.is_some());
        let BodyKind::Group(inside) = &group.kind else {
            panic!("a group");
        };
        assert_eq!(inside.members().len(), 35);
        assert!((volume(&mut tab) - (160_000.0 - 34.0 * 200.0)).abs() < 1.0);
    }

    #[test]
    fn test_a_pocket_is_exactly_as_deep_as_asked() {
        for deep in [0.01, 0.2, 2.0] {
            let mut tab = DesignTab::default();
            tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
            let whole = volume(&mut tab);
            tab.drawing.new.height = deep;
            draw(&mut tab, true, (-5.0, -5.0), (5.0, 5.0));
            let cut = whole - volume(&mut tab);
            assert!((cut - 100.0 * deep).abs() < 0.1, "{deep}: {cut}");
        }
    }

    #[test]
    fn test_letting_go_adds_the_shape_and_escape_drops_it() {
        for escape in [false, true] {
            let mut app = GcodeCraftApp::for_tests();
            app.design.pick_tool(Tool::Draw);
            let ctx = egui::Context::default();
            let size = egui::vec2(800.0, 700.0);
            let mut frame = |events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    events,
                    ..Default::default()
                };
                let mut drawn = ctx.run_ui(input, |ui| app.design_viewport(ui));
                drawn.textures_delta.clear();
                (
                    app.design.drawing.is_dragging(),
                    app.design.doc.design().bodies.len(),
                )
            };
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            let (from, to) = (egui::pos2(380.0, 340.0), egui::pos2(480.0, 420.0));
            frame(Vec::new());
            frame(vec![egui::Event::PointerMoved(from), button(from, true)]);
            frame(vec![egui::Event::PointerMoved(to)]);
            assert_eq!(frame(Vec::new()), (true, 0));
            if escape {
                frame(vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }]);
                assert_eq!(frame(Vec::new()), (false, 0));
            }
            frame(vec![button(to, false)]);
            assert_eq!(frame(Vec::new()), (false, usize::from(!escape)));
        }
    }

    #[test]
    fn test_changing_the_tool_drops_the_shape_being_drawn() {
        let mut tab = DesignTab::default();
        tab.pick_tool(Tool::Draw);
        tab.drawing.drag = Some(Dragged {
            from: Vec2::default(),
            to: Vec2::new(20.0, 10.0),
            equal: false,
        });
        tab.pick_tool(Tool::Move);
        assert!(!tab.drawing.is_dragging());
        assert_eq!(tab.end_drawing(), None);
        assert!(tab.doc.design().bodies.is_empty());
    }

    fn volume(tab: &mut DesignTab) -> f64 {
        tab.scene.settle(&tab.doc);
        let design = tab.doc.design();
        let mesh = design.bodies[0].placed_mesh();
        RustManifold::from_mesh(&mesh).expect("a solid").volume()
    }

    #[test]
    fn test_a_drawn_shape_stands_where_it_was_dragged() {
        let mut tab = DesignTab::default();
        let said = draw(&mut tab, false, (10.0, 10.0), (30.0, 20.0));
        assert_eq!(said.as_deref(), Some("Rectangle added to the design."));
        let body = &tab.doc.design().bodies[0];
        let bounds = body.bounds();
        assert!((bounds.min - Vec3::new(10.0, 10.0, 0.0)).length() < 1e-3);
        assert!((bounds.max - Vec3::new(30.0, 20.0, 10.0)).length() < 1e-3);
        assert!(!body.hole && tab.selection.contains(body.id));
        assert_eq!(tab.tool, Tool::Draw);
        assert_eq!(draw(&mut tab, false, (0.0, 0.0), (0.5, 0.5)), None);
        assert_eq!(tab.doc.design().bodies.len(), 1);
        tab.undo();
        assert!(tab.doc.design().bodies.is_empty() && !tab.can_undo());
    }

    #[test]
    fn test_a_pocket_joins_the_solid_below() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
        let whole = volume(&mut tab);
        let top = tab.doc.design().bodies[0].bounds().max.z;
        let said = draw(&mut tab, true, (-5.0, -5.0), (5.0, 3.0));
        assert!(said.is_some_and(|s| s.contains("Box")));
        let [group] = tab.doc.design().bodies.as_slice() else {
            panic!("one group");
        };
        assert!(matches!(group.kind, BodyKind::Group(_)) && !group.hole);
        assert!(tab.selection.contains(group.id));
        assert!((group.bounds().max.z - top).abs() < 1e-3);
        assert!((whole - volume(&mut tab) - 800.0).abs() < 2.0);
        tab.undo();
        assert_eq!(tab.doc.design().bodies.len(), 1);
        assert!((whole - volume(&mut tab)).abs() < 1e-6);
        tab.undo();
        assert!(!tab.can_undo());
    }

    #[test]
    fn test_a_pocket_over_none_or_two_stays_alone() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
        let alone = |tab: &mut DesignTab| {
            let before = tab.doc.design().bodies.len();
            let said = draw(tab, true, (-5.0, -5.0), (5.0, 5.0)).expect("a word on it");
            assert!(said.contains("cuts nothing until"), "{said}");
            let bodies = &tab.doc.design().bodies;
            assert_eq!(bodies.len(), before + 1);
            assert!(bodies[before].hole);
            tab.undo();
        };
        tab.change(|d| d.bodies[0].position.x = 80.0);
        alone(&mut tab);
        tab.change(|d| d.bodies[0].position.x = 0.0);
        for locked in [true, false] {
            tab.change(|d| {
                d.bodies[0].locked = locked;
                d.bodies[0].visible = locked;
            });
            alone(&mut tab);
        }
        tab.change(|d| d.bodies[0].visible = true);
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
        alone(&mut tab);
        // Beside the second one, with a hole there that does not count.
        tab.change(|d| d.bodies[1].position.x = 80.0);
        tab.change(|d| d.add_primitive(Primitive::DEFAULTS[1]));
        tab.change(|d| d.bodies[2].hole = true);
        let said = draw(&mut tab, true, (-5.0, -5.0), (5.0, 5.0));
        assert!(said.is_some_and(|s| !s.contains("cuts nothing")));
    }

    #[test]
    fn test_a_pocket_that_takes_all_stays_alone() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a box");
        tab.drawing.new.height = 50.0;
        let said = draw(&mut tab, true, (-40.0, -40.0), (40.0, 40.0));
        assert!(said.is_some_and(|s| s.contains("cuts nothing until")));
        assert_eq!(tab.doc.design().bodies.len(), 2);
    }

    #[test]
    fn test_a_pocket_as_deep_as_the_solid_leaves_no_skin() {
        for (lean, heading) in [(0.0, 0.0), (90.0, 90.0), (37.0, 21.0), (143.0, 200.0)] {
            let mut tab = DesignTab::default();
            let mut plane = Workplane::from(BasePlane::Plate);
            plane.base = Vec3::new(3.3, -7.7, 11.1);
            plane.rotation = Vec3::new(lean, 0.0, heading);
            tab.change(|d| d.workplane = Some(plane));
            draw(&mut tab, false, (-20.0, -20.0), (20.0, 20.0));
            let said = draw(&mut tab, true, (-5.0, -5.0), (5.0, 5.0));
            assert!(said.is_some_and(|s| !s.contains("cuts nothing")));
            let mesh = tab.doc.design().bodies[0].placed_mesh();
            for at in [-4.7, -1.3, 0.2, 2.9, 4.6] {
                let from = plane.point(Vec3::new(at, at * 0.7, 50.0));
                let hit =
                    PlacedObject::face_hit_triangles(mesh.triangles(), from, plane.normal() * -1.0);
                assert!(hit.is_none(), "{lean} {heading} {at}: {hit:?}");
            }
        }
    }

    #[test]
    fn test_drawing_on_an_upright_workplane() {
        let mut tab = DesignTab::default();
        tab.change(|d| {
            let mut plane = Workplane::from(BasePlane::Front);
            plane.base = Vec3::new(0.0, -10.0, 0.0);
            d.workplane = Some(plane);
        });
        draw(&mut tab, false, (10.0, 5.0), (30.0, 25.0));
        let bounds = tab.doc.design().bodies[0].bounds();
        // It faces the front, so it stands out to the front.
        assert!((bounds.min - Vec3::new(10.0, -20.0, 5.0)).length() < 1e-3);
        assert!((bounds.max - Vec3::new(30.0, -10.0, 25.0)).length() < 1e-3);
        // A pocket as deep as the shape goes all the way through it.
        let said = draw(&mut tab, true, (12.0, 7.0), (20.0, 15.0));
        assert!(said.is_some_and(|s| !s.contains("cuts nothing")));
        let after = volume(&mut tab);
        assert!((after - (4000.0 - 640.0)).abs() < 2.0, "{after}");
    }
}

//! Reference points and guide lines in the window: the right-click menu that adds them,
//! dragging them in the view, and the Guides card.

use super::commands::Command;
use super::properties::mm_field;
use super::*;
use crate::design::marks::{nearest_corner, nearest_edge, Mark, MarkKind};
use crate::design::notes::Anchor;
use crate::design::primitive::MAX_SIZE_MM;
use crate::design::MarkId;

/// How near a mark, in points, the mouse takes hold of it.
pub(super) const GRAB_POINTS: f32 = 8.0;

/// A mark being dragged, as it was, and what it can snap to.
pub(super) struct MarkDrag {
    mark: Mark,
    from: egui::Pos2,
    targets: Targets,
    guides: Vec<Guide>,
}

/// What was right-clicked: a place on a face, or on the plate.
pub(super) struct Clicked {
    pub(super) at: Vec3,
    face: Option<(Hit, Face)>,
}

/// A line of the right-click menu that runs a command.
pub(super) struct Entry {
    command: Command,
    keys: String,
    why_not: Option<&'static str>,
}

impl Entry {
    /// Draws it, and gives its command when it is clicked.
    fn show(&self, ui: &mut Ui, name: &str) -> Option<Command> {
        let button = egui::Button::new(name).right_text(self.keys.as_str());
        let mut button = ui.add_enabled(self.why_not.is_none(), button);
        if let Some(why) = self.why_not {
            button = button.on_disabled_hover_text(why);
        }
        button.clicked().then(|| {
            ui.close();
            self.command.clone()
        })
    }
}

impl GcodeCraftApp {
    /// What the right-click menu can do with shapes: the clipboard, what they can become,
    /// then the turns.
    pub(super) fn menu_entries(&self) -> Vec<Entry> {
        let commands = [
            Command::Cut,
            Command::Copy,
            Command::Paste,
            Command::OutlineToSketch,
            Command::ToRectangle,
        ]
        .into_iter();
        let entry = |command: Command| Entry {
            keys: self
                .keys_of(&command)
                .map_or(String::new(), |k| k.to_string()),
            why_not: self.why_not(&command),
            command,
        };
        commands.chain(Command::TURNS).map(entry).collect()
    }
}

impl DesignTab {
    /// The marks of the active plate.
    fn marks_shown(&self) -> impl Iterator<Item = &Mark> {
        let design = self.doc.design();
        let plate = design.active_plate;
        design.marks.iter().filter(move |m| m.plate == plate)
    }

    /// Adds a mark, as one undo step.
    fn add_mark(&mut self, kind: MarkKind) {
        self.settle();
        self.change(|d| d.add_mark(kind));
        self.settle();
    }

    /// Changes a mark, or drops it when `change` gives nothing.
    fn change_mark(&mut self, id: MarkId, change: impl FnOnce(MarkKind) -> Option<MarkKind>) {
        self.change(|d| {
            let Some(i) = d.marks.iter().position(|m| m.id == id) else {
                return;
            };
            match change(d.marks[i].kind) {
                Some(kind) => d.marks[i].kind = kind,
                None => drop(d.marks.remove(i)),
            }
        });
    }

    /// Notes what is under a right click, for the menu.
    pub(super) fn note_clicked(&mut self, cam: &Camera, rect: egui::Rect, at: egui::Pos2) {
        let face = view::pick(cam, rect, &self.doc, &self.scene, at).and_then(|hit| {
            let shape = &self.scene.body(hit.body)?.mesh.triangles();
            Some((hit, Face::of(shape, hit.triangle)?))
        });
        let place = match &face {
            Some((hit, _)) => Some(hit.point),
            None => cam.plate_point(at, rect),
        };
        // The menu is about the shape it opens on, with what is selected with it.
        let on = face.as_ref().map(|(hit, _)| hit.body);
        let on_handle = self.handle_at(cam, rect, at).is_some();
        if let Some(id) = on.filter(|id| !on_handle && !self.selection.contains(*id)) {
            let ids = self.doc.design().together_with(id);
            self.click(&ids, false);
        }
        self.clicked = place.map(|at| Clicked { at, face });
    }

    /// The right-click menu. Gives the command that was chosen, if one was.
    pub(super) fn mark_menu(&mut self, ui: &mut Ui, entries: &[Entry]) -> Option<Command> {
        let Some(Clicked { at, face }) = &self.clicked else {
            ui.close();
            return None;
        };
        let mut wanted = None;
        let is_turn = |e: &&Entry| matches!(e.command, Command::Turn(_));
        let (turns, others): (Vec<&Entry>, Vec<&Entry>) = entries.iter().partition(is_turn);
        for entry in others {
            wanted = entry.show(ui, &entry.command.name()).or(wanted);
        }
        ui.menu_button("Turn", |ui| {
            for entry in turns {
                let name = entry.command.name();
                let name = name.trim_start_matches("Turn ");
                wanted = entry.show(ui, name).or(wanted.take());
            }
        });
        ui.separator();
        let mut choices = vec![("Mark this place", Some(MarkKind::Point(*at)))];
        if let Some((hit, face)) = face {
            let Some(shape) = self.scene.body(hit.body) else {
                ui.close();
                return wanted;
            };
            let edges = shape.edges.straight();
            let point = |p: Option<Vec3>| p.map(MarkKind::Point);
            let half_way = nearest_edge(&edges, *at).map(|[a, b]| (a + b) * 0.5);
            choices.extend([
                (
                    "Mark the nearest corner",
                    point(nearest_corner(&edges, *at)),
                ),
                ("Mark the middle of the nearest edge", point(half_way)),
                ("Mark the middle of this face", point(Some(face.middle))),
                (
                    "Mark the middle of the shape",
                    point(Some(shape.bounds.center())),
                ),
                (
                    "Guide line beside the nearest edge",
                    MarkKind::beside_edge(face, &edges, *at),
                ),
            ]);
        }
        let mut chosen = None;
        for (name, kind) in choices {
            if ui
                .add_enabled(kind.is_some(), egui::Button::new(name))
                .clicked()
            {
                chosen = kind;
                ui.close();
            }
        }
        let noted = ui.button("Add a note here").clicked().then(|| {
            let design = self.doc.design();
            let on = face.as_ref().and_then(|(hit, _)| design.body(hit.body));
            match on {
                Some(body) => Anchor::on(body, *at),
                None => Anchor::Place {
                    plate: design.active_plate,
                    at: *at,
                },
            }
        });
        let under = face.as_ref().map(|(_, face)| face.clone());
        if let Some(face) = under.filter(|f| f.normal.z < -0.05) {
            if ui.button("Support rib under this face").clicked() {
                self.add_rib(&face);
                ui.close();
            }
        }
        if let Some(anchor) = noted {
            self.add_note(anchor);
            ui.close();
        }
        if let Some(kind) = chosen {
            self.add_mark(kind);
        }
        wanted
    }

    /// Takes hold of the mark at `at`, if there is one.
    pub(super) fn begin_mark_drag(
        &mut self,
        cam: &Camera,
        rect: egui::Rect,
        at: egui::Pos2,
    ) -> bool {
        let far = |mark: &Mark| {
            let [a, b] = mark.kind.ends().map(|p| Some(cam.project(p, rect)?.0));
            Some(gizmo::dist_to_segment(at, a?, b?))
        };
        let near = self
            .marks_shown()
            .filter_map(|m| Some((far(m)?, m)))
            .filter(|(d, _)| *d <= GRAB_POINTS)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some(mark) = near.map(|(_, m)| m.clone()) else {
            return false;
        };
        self.settle();
        let targets = Targets::around(self.doc.design(), &self.scene, &[], Some(mark.id));
        let targets = targets.on_grid(self.grid);
        self.mark_drag = Some(MarkDrag {
            mark,
            from: at,
            targets,
            guides: Vec::new(),
        });
        true
    }

    /// Brings the dragged mark to the mouse: a point slides level, a line nearer to its
    /// edge or away from it.
    pub(super) fn drag_mark_to(
        &mut self,
        cam: &Camera,
        rect: egui::Rect,
        at: egui::Pos2,
        keys: egui::Modifiers,
    ) {
        let Some(drag) = &mut self.mark_drag else {
            return;
        };
        let [start, _] = drag.mark.kind.ends();
        let scale = cam.world_per_pixel(start, rect);
        let kind = match drag.mark.kind {
            MarkKind::Point(start) => {
                let level = |p| cam.level_point(p, rect, start.z);
                let (Some(now), Some(from)) = (level(at), level(drag.from)) else {
                    return;
                };
                let mut by = now - from;
                if !keys.alt {
                    let here = Bounds::of([start]);
                    (by, drag.guides) = drag.targets.shift(&here, by, scale);
                }
                MarkKind::Point(start + by)
            }
            MarkKind::Line {
                edge,
                across,
                offset,
            } => {
                let along = |p| gizmo::along_line(cam, rect, start, across, p);
                let (Some(now), Some(from)) = (along(at), along(drag.from)) else {
                    return;
                };
                let offset = offset + now - from;
                let offset = if keys.alt { offset } else { offset.round() };
                MarkKind::Line {
                    edge,
                    across,
                    offset,
                }
            }
        };
        let id = drag.mark.id;
        if self.marks_shown().any(|m| m.id == id && m.kind != kind) {
            self.change_mark(id, |_| Some(kind));
        }
    }

    /// Draws the marks, and lines through what a dragged one snapped to.
    pub(super) fn draw_marks(&self, painter: &egui::Painter, cam: &Camera, rect: egui::Rect) {
        for mark in self.marks_shown() {
            view::draw_mark(painter, cam, rect, &mark.kind);
        }
        if let Some(drag) = &self.mark_drag {
            view::draw_guides(painter, cam, rect, &drag.guides);
        }
    }

    /// The Guides card: the marks with their numbers. `bed` is the plate's size: places
    /// are shown from its front left corner, as on the Properties card.
    pub(super) fn mark_list(&mut self, ui: &mut Ui, bed: (f32, f32)) {
        let marks: Vec<Mark> = self.marks_shown().cloned().collect();
        if marks.is_empty() {
            dim(
                ui,
                "Right-click a shape to add a reference point or a guide line.",
            );
        }
        let corner = Vec3::new(bed.0 / 2.0, bed.1 / 2.0, 0.0);
        for mark in marks {
            ui.push_id(mark.id, |ui| {
                ui.horizontal(|ui| {
                    let mut kind = mark.kind;
                    let changed = match &mut kind {
                        MarkKind::Point(at) => {
                            ui.label("Point");
                            let mut shown = *at + corner;
                            let mut changed = mm_field(ui, "", &mut shown.x, -MAX_SIZE_MM);
                            changed |= mm_field(ui, "", &mut shown.y, -MAX_SIZE_MM);
                            changed |= mm_field(ui, "", &mut shown.z, -MAX_SIZE_MM);
                            *at = shown - corner;
                            changed
                        }
                        MarkKind::Line { offset, .. } => {
                            ui.label("Line");
                            mm_field(ui, "from its edge", offset, -MAX_SIZE_MM)
                        }
                    };
                    if changed {
                        self.change_mark(mark.id, |_| Some(kind));
                    }
                    if ui.button("Delete").clicked() {
                        self.settle();
                        self.change_mark(mark.id, |_| None);
                        self.settle();
                    }
                });
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::several::tests::{three_boxes, Whole};
    use super::*;

    fn view() -> (Camera, egui::Rect) {
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        (Camera::for_plate(220.0, 220.0), rect)
    }

    #[test]
    fn test_a_mark_is_dragged_into_line_and_undone_in_one_step() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.scene.settle(&tab.doc);
        let start = Vec3::new(40.0, -33.0, 0.0);
        tab.add_mark(MarkKind::Point(start));
        assert_eq!(tab.undo_name().as_deref(), Some("Added a guide"));
        let (cam, rect) = view();
        let at = |p: Vec3| cam.project(p, rect).expect("in view").0;
        assert!(!tab.begin_mark_drag(&cam, rect, at(Vec3::new(70.0, 0.0, 0.0))));
        assert!(tab.begin_mark_drag(&cam, rect, at(start)));
        for x in [30.0, 20.0, 10.9] {
            let to = at(Vec3::new(x, -33.0, 0.0));
            tab.drag_mark_to(&cam, rect, to, egui::Modifiers::NONE);
        }
        tab.mark_drag = None;
        tab.settle();
        let place = |tab: &DesignTab| tab.doc.design().marks[0].kind.ends()[0];
        assert!((place(&tab) - Vec3::new(10.0, -33.0, 0.0)).length() < 0.05);
        assert_eq!(tab.undo_name().as_deref(), Some("Moved a guide"));
        tab.undo();
        assert_eq!(place(&tab), start);
    }

    #[test]
    fn test_the_menu_knows_what_was_clicked() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.scene.settle(&tab.doc);
        let (cam, rect) = view();
        let at = |p: Vec3| cam.project(p, rect).expect("in view").0;
        tab.note_clicked(&cam, rect, at(Vec3::new(6.0, -7.0, 20.0)));
        let clicked = tab.clicked.as_ref().expect("the top of the box");
        assert!(clicked.face.as_ref().is_some_and(|(_, f)| f.normal.z > 0.9));
        tab.note_clicked(&cam, rect, at(Vec3::new(60.0, 10.0, 0.0)));
        let clicked = tab.clicked.as_ref().expect("the plate");
        assert!(clicked.face.is_none() && clicked.at.z.abs() < 1e-3);
    }

    /// Right-clicks a place in the view.
    fn right_click(whole: &mut Whole, at: egui::Pos2) {
        for pressed in [true, false] {
            whole.frame(vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        (0..3).for_each(|_| whole.frame(Vec::new()));
    }

    fn choose(whole: &mut Whole, name: &str) {
        let at = whole.row(name);
        for pressed in [true, false] {
            whole.frame(vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        (0..3).for_each(|_| whole.frame(Vec::new()));
    }

    #[test]
    fn test_the_menu_takes_the_shape_it_was_opened_on_and_pastes_there() {
        // The first two of three boxes are selected.
        let mut whole = Whole::new(three_boxes());
        let third = whole.in_view(2);
        right_click(&mut whole, third);
        assert_eq!(whole.app.design.selection.ids().len(), 1);
        choose(&mut whole, "Cut");
        assert_eq!(whole.xs(), [-60.0, -30.0]);
        let rect = whole.app.design.view_rect;
        let place = Vec3::new(20.0, -60.0, 0.0);
        let at = whole.app.camera.project(place, rect).expect("in view").0;
        right_click(&mut whole, at);
        choose(&mut whole, "Paste");
        let design = whole.app.design.doc.design();
        let pasted = design.bodies.last().expect("the copy").position;
        assert!((pasted.x - 20.0).abs() < 0.1 && (pasted.y + 60.0).abs() < 0.1);
        assert_eq!(design.bodies.len(), 3);
    }

    #[test]
    fn test_the_menu_keeps_a_selection_it_was_opened_on() {
        let mut whole = Whole::new(three_boxes());
        let first = whole.in_view(0);
        right_click(&mut whole, first);
        assert_eq!(whole.app.design.selection.ids().len(), 2);
        choose(&mut whole, "Turn");
        choose(&mut whole, "90\u{b0} left");
        let turned = |b: &crate::design::body::Body| b.rotation.z == 90.0;
        let bodies = &whole.app.design.doc.design().bodies;
        assert!(turned(&bodies[0]) && turned(&bodies[1]) && !turned(&bodies[2]));
    }

    #[test]
    fn test_copy_keys_do_nothing_while_typing() {
        let mut whole = Whole::new(three_boxes());
        whole.write("Position X", "7");
        let before = whole.app.design.doc.revision();
        for event in [
            egui::Event::Copy,
            egui::Event::Cut,
            egui::Event::Paste("8".into()),
        ] {
            whole.frame(vec![event]);
        }
        assert_eq!(whole.app.design.doc.revision(), before);
        assert!(whole.app.design_clipboard.is_empty());
        // And they do once nothing is typed in.
        whole.ctx.memory_mut(|m| m.stop_text_input());
        whole.frame(vec![egui::Event::Copy]);
        whole.frame(vec![egui::Event::Paste("8".into())]);
        assert_eq!(whole.app.design.doc.design().bodies.len(), 5);
    }

    #[test]
    fn test_the_menu_takes_its_shape_with_other_tools_too() {
        for tool in [Tool::Measure, Tool::Face] {
            let mut whole = Whole::new(three_boxes());
            whole.app.design.pick_tool(tool);
            let third = whole.in_view(2);
            right_click(&mut whole, third);
            choose(&mut whole, "Cut");
            assert_eq!(whole.xs(), [-60.0, -30.0]);
        }
    }

    #[test]
    fn test_a_handle_does_not_give_the_menu_to_the_shape_behind_it() {
        let mut whole = Whole::new(three_boxes());
        let design = &whole.app.design;
        let rect = design.view_rect;
        let held = design.handled().expect("two boxes");
        let frame = tools::frame(design.tool, &held.body, &held.bounds, design.own_axes);
        let handles = tools::handles(design.tool, true);
        let on = |at: &egui::Pos2| gizmo::pick(&whole.app.camera, rect, &frame, &handles, *at);
        let across = (0..rect.width() as i32).step_by(4);
        let places = across.flat_map(|x| {
            let down = (0..rect.height() as i32).step_by(4);
            down.map(move |y| rect.min + egui::vec2(x as f32, y as f32))
        });
        let at = places.into_iter().find(|p| on(p).is_some());
        let at = at.expect("a handle");
        // The third box goes behind it.
        let place = whole.app.camera.plate_point(at, rect).expect("the plate");
        whole.app.design.change(|d| {
            d.bodies[2].position = Vec3::new(place.x, place.y, 10.0);
        });
        whole.app.design.settle();
        whole.app.design.scene.settle(&whole.app.design.doc);
        whole.frame(Vec::new());
        right_click(&mut whole, at);
        assert_eq!(whole.app.design.selection.ids().len(), 2);
    }

    #[test]
    fn test_the_menu_makes_a_sketch_of_the_outline() {
        let mut whole = Whole::new(three_boxes());
        let third = whole.in_view(2);
        right_click(&mut whole, third);
        choose(&mut whole, "Outline to sketch");
        let design = whole.app.design.doc.design();
        assert_eq!((design.sketches.len(), design.bodies.len()), (1, 3));
        assert_eq!(design.sketches[0].curves.len(), 4);
    }
}

//! Reference points and guide lines in the window: the right-click menu that adds them,
//! dragging them in the view, and the Guides card.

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
    at: Vec3,
    face: Option<(Hit, Face)>,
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
            let shape = &self.scene.body(hit.body)?.mesh.triangles;
            Some((hit, Face::of(shape, hit.triangle)?))
        });
        let place = match &face {
            Some((hit, _)) => Some(hit.point),
            None => cam.plate_point(at, rect),
        };
        self.clicked = place.map(|at| Clicked { at, face });
    }

    /// The right-click menu.
    pub(super) fn mark_menu(&mut self, ui: &mut Ui) {
        let Some(Clicked { at, face }) = &self.clicked else {
            return ui.close();
        };
        let mut choices = vec![("Mark this place", Some(MarkKind::Point(*at)))];
        if let Some((hit, face)) = face {
            let Some(shape) = self.scene.body(hit.body) else {
                return ui.close();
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
}

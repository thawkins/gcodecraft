//! The part of the Properties card that cuts the selected body in two at a plane,
//! stretches it there, or grows and shrinks it. The plane is shown in the view.

use super::properties::mm_field;
use super::*;
use crate::design::cut::{Keep, Stretch};
use crate::design::mold::MoldSize;
use crate::design::primitive::{MAX_SIZE_MM, MIN_SIZE_MM};
use crate::geometry::Bounds;

/// How far the two sides of a cut are put apart, in mm.
const SIDES_GAP: f32 = 5.0;

/// Which way the plane faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Across {
    Width,
    Depth,
    Height,
    /// The design's workplane.
    Workplane,
}

impl Across {
    const ALL: [Self; 4] = [Self::Width, Self::Depth, Self::Height, Self::Workplane];

    /// What to call it, and the sides beyond and before the plane.
    fn labels(self) -> [&'static str; 3] {
        match self {
            Self::Width => ["Width", "right", "left"],
            Self::Depth => ["Depth", "back", "front"],
            Self::Height => ["Height", "top", "bottom"],
            Self::Workplane => ["Workplane", "upper side", "lower side"],
        }
    }
}

/// What the cutting buttons work with.
pub(super) struct Cutting {
    /// Whether the fields are unfolded, so that the plane is shown.
    open: bool,
    across: Across,
    /// How far the plane is from the shape's left, front or bottom, as a share of its size.
    at: f32,
    stretch: f32,
    offset: f32,
    simplify: f32,
    /// How thick the walls of a mold are.
    mold: f32,
    /// Why the last button did nothing, until it is shown.
    why: Option<String>,
}

impl Default for Cutting {
    fn default() -> Self {
        Self {
            open: false,
            across: Across::Height,
            at: 0.5,
            stretch: 10.0,
            offset: 1.0,
            simplify: 0.1,
            mold: 8.0,
            why: None,
        }
    }
}

impl DesignTab {
    /// The body to cut and the box around it: the one selected, unless it is locked.
    fn to_cut(&self) -> Option<(&Body, Bounds)> {
        let [id] = self.selection.ids() else {
            return None;
        };
        let body = self.doc.design().body(*id).filter(|b| !b.locked)?;
        Some((body, self.scene.body(*id)?.bounds))
    }

    /// Where the plane is.
    fn cut_plane(&self) -> Option<Workplane> {
        let (_, bounds) = self.to_cut()?;
        let (low, size) = (bounds.min, bounds.size() * self.cutting.at);
        let mut at = bounds.center();
        let normal = match self.cutting.across {
            Across::Width => {
                at.x = low.x + size.x;
                Vec3::new(1.0, 0.0, 0.0)
            }
            Across::Depth => {
                at.y = low.y + size.y;
                Vec3::new(0.0, 1.0, 0.0)
            }
            Across::Height => {
                at.z = low.z + size.z;
                Vec3::new(0.0, 0.0, 1.0)
            }
            Across::Workplane => {
                let plane = self.doc.design().workplane;
                return Some(plane.unwrap_or(BasePlane::Plate.into()));
            }
        };
        Some(Workplane::facing(at, normal))
    }

    /// Shows the plane while the fields are unfolded.
    pub(super) fn draw_cut_plane(&self, painter: &egui::Painter, cam: &Camera, rect: egui::Rect) {
        if let Some(plane) = self.cut_plane().filter(|_| self.cutting.open) {
            view::draw_workplane(painter, cam, rect, &plane);
        }
    }

    /// The fields and buttons, folded up at first.
    pub(super) fn cut_fields(&mut self, ui: &mut Ui) {
        self.cutting.open = false;
        let Some((_, bounds)) = self.to_cut() else {
            return;
        };
        ui.collapsing("Cut, stretch, offset, simplify, mold", |ui| {
            self.cutting.open = true;
            self.unfolded(ui, bounds.size());
        });
    }

    fn unfolded(&mut self, ui: &mut Ui, size: Vec3) {
        let now = &mut self.cutting;
        ui.horizontal_wrapped(|ui| {
            ui.label("Plane across");
            for across in Across::ALL {
                ui.selectable_value(&mut now.across, across, across.labels()[0]);
            }
        });
        let long = match now.across {
            Across::Width => Some(size.x),
            Across::Depth => Some(size.y),
            Across::Height => Some(size.z),
            Across::Workplane => None,
        };
        let [_, beyond, before] = now.across.labels();
        if let Some(long) = long.filter(|l| *l > 0.0) {
            settings_grid(ui, "design_cut", |ui| {
                let mut at = now.at * long;
                if mm_field(ui, &format!("From the {before}"), &mut at, 0.0) {
                    now.at = (at / long).min(1.0);
                }
            });
        }
        let mut keep = None;
        ui.horizontal_wrapped(|ui| {
            for (name, side) in [
                ("Split in two".to_owned(), Keep::Both),
                (format!("Keep the {beyond}"), Keep::Beyond),
                (format!("Keep the {before}"), Keep::Before),
            ] {
                if ui.button(name).clicked() {
                    keep = Some(side);
                }
            }
        });
        let (mut stretch, mut offset, mut simplify) = (false, false, false);
        let mut mold = false;
        settings_grid(ui, "design_stretch", |ui| {
            let hint = format!("Pull the {beyond} away from the plane by this much");
            stretch = ui.button("Stretch").on_hover_text(hint).clicked();
            super::edges::mm_value(ui, &mut now.stretch, MIN_SIZE_MM);
            ui.end_row();
            let hint = "Grow the shape by this much on every side, or shrink it below 0";
            offset = ui.button("Offset").on_hover_text(hint).clicked();
            super::edges::mm_value(ui, &mut now.offset, -MAX_SIZE_MM);
            ui.end_row();
            let hint = "Use fewer triangles, nowhere further off than this";
            simplify = ui.button("Simplify").on_hover_text(hint).clicked();
            super::edges::mm_value(ui, &mut now.simplify, 0.0);
            ui.end_row();
            let hint = "Make the two halves of a mold around the shape, with walls this thick";
            mold = ui.button("Mold").on_hover_text(hint).clicked();
            super::edges::mm_value(ui, &mut now.mold, MIN_SIZE_MM);
            ui.end_row();
        });
        if let Some(keep) = keep {
            self.split_selected(keep);
        }
        if stretch {
            self.stretch_selected();
        }
        if offset {
            self.rework_selected(GroupOp::Offset(self.cutting.offset));
        }
        if mold {
            self.mold_selected();
        }
        if simplify {
            self.rework_selected(GroupOp::Simplify(self.cutting.simplify));
        }
    }

    /// Cuts the selected body at the plane, as one undo step, and selects what is kept.
    pub(super) fn split_selected(&mut self, keep: Keep) {
        let (Some((body, around)), Some(plane)) = (self.to_cut(), self.cut_plane()) else {
            return;
        };
        let id = body.id;
        self.settle();
        let made = self.try_change(|d| d.split(id, &plane, keep, &around, SIDES_GAP));
        self.select_made(made);
    }

    /// Makes a mold around the selected body, as one undo step, and selects its halves.
    pub(super) fn mold_selected(&mut self) {
        let Some((body, around)) = self.to_cut() else {
            return;
        };
        let id = body.id;
        let size = MoldSize {
            wall: self.cutting.mold,
            gap: 0.2,
            pour: 6.0,
        };
        self.settle();
        let made = self.try_change(|d| d.mold(id, &around, size));
        self.select_made(made);
    }

    fn stretch_selected(&mut self) {
        let (Some((body, _)), Some(plane)) = (self.to_cut(), self.cut_plane()) else {
            return;
        };
        let stretch = Stretch {
            through: plane.point(Vec3::default()) - body.position,
            along: plane.normal(),
            by: self.cutting.stretch,
        };
        self.rework_selected(GroupOp::Stretch(stretch.clamped()));
    }

    /// Offsets or stretches the selected body, as one undo step.
    fn rework_selected(&mut self, op: GroupOp) {
        let Some((body, _)) = self.to_cut() else {
            return;
        };
        let id = body.id;
        self.settle();
        let made = self.try_change(|d| d.rework(id, op).map(|id| vec![id]));
        self.select_made(made);
    }

    /// Cuts the shapes selected after the first one right through that, along the
    /// workplane's upward direction.
    pub(super) fn punch_selected(&mut self) {
        let [target, punches @ ..] = self.selection.ids() else {
            return;
        };
        let (target, punches) = (*target, punches.to_vec());
        let plane = self.doc.design().workplane;
        let along = plane.unwrap_or(BasePlane::Plate.into()).normal();
        self.settle();
        let made = self.try_change(|d| d.punch(target, &punches, along).map(|id| vec![id]));
        self.select_made(made);
    }

    /// Why the last cut, stretch, offset or punch could not be made; told only once.
    pub(super) fn take_refusal(&mut self) -> Option<String> {
        self.cutting.why.take()
    }

    /// Shows why something could not be done.
    pub(super) fn refuse(&mut self, why: String) {
        self.cutting.why = Some(why);
    }

    pub(super) fn select_made(&mut self, made: Result<Result<Vec<BodyId>, String>, DesignError>) {
        self.settle();
        let made = made.map_err(|e| e.to_string()).and_then(|made| made);
        self.cutting.why = None;
        match made {
            Ok(ids) => {
                self.selection.set(None);
                ids.into_iter().for_each(|id| self.selection.toggle(id));
            }
            Err(why) => self.cutting.why = Some(why),
        }
    }
}

/// How far a body is offset, stretched or simplified, to adjust.
pub(super) fn amount_field(ui: &mut Ui, body: &mut Body) {
    let Some(now) = body.amount() else {
        return;
    };
    let mut amount = now;
    let label = body.kind.label();
    let min = match label {
        "Stretch" => MIN_SIZE_MM,
        "Simplify" => 0.0,
        _ => -MAX_SIZE_MM,
    };
    settings_grid(ui, "design_amount", |ui| {
        if mm_field(ui, label, &mut amount, min) {
            // INTENTIONAL: with a number that can't be, the shape stays as it was.
            let _ = body.set_amount(amount);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_the_selected_shape_is_cut_and_stretched_at_the_plane() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.scene.settle(&tab.doc);
        tab.cutting.at = 0.25;
        tab.split_selected(Keep::Both);
        assert_eq!(tab.selection.ids().len(), 2);
        assert_eq!(tab.undo_name().as_deref(), Some("Split Box"));
        let high = |tab: &DesignTab| {
            let bodies = &tab.doc.design().bodies;
            let high = |b: &Body| b.bounds().size().z.round() as i32;
            bodies.iter().map(high).collect::<Vec<_>>()
        };
        assert_eq!(high(&tab), [5, 15]);
        tab.undo();
        assert_eq!(high(&tab), [20]);

        let id = tab.doc.design().bodies[0].id;
        tab.selection.set(Some(id));
        tab.split_selected(Keep::Beyond);
        assert_eq!(tab.undo_name().as_deref(), Some("Cut Box"));
        assert_eq!(high(&tab), [15]);
        tab.scene.settle(&tab.doc);
        tab.stretch_selected();
        assert_eq!(tab.undo_name().as_deref(), Some("Stretched Box"));
        assert_eq!(high(&tab), [25]);
        tab.scene.settle(&tab.doc);
        tab.rework_selected(GroupOp::Offset(-20.0));
        assert!(tab.cutting.why.is_some());
        assert_eq!(high(&tab), [25]);
        tab.rework_selected(GroupOp::Offset(-1.0));
        assert_eq!(tab.cutting.why, None);
        assert_eq!(tab.undo_name().as_deref(), Some("Offset Box"));
        assert_eq!(high(&tab), [23]);

        // Saved and opened again, all of it is still there.
        let saved = tab.to_save().expect("a design");
        let back = DesignTab::open(Some(saved));
        assert_eq!(back.unread(), None);
        assert_eq!(high(&back), [23]);
        assert_eq!(back.doc.design().bodies[0].amount(), Some(-1.0));
    }
}

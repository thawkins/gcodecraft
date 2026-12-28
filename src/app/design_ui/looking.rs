//! Looking back at earlier states of the design, without changing it. Any of them can be
//! exported or gone on from.

use super::*;

/// What is kept while an earlier state is shown.
pub(super) struct Looking {
    /// The design as it really is.
    latest: DesignDoc,
    /// Which state is shown: 0 is the oldest.
    at: usize,
}

impl DesignTab {
    pub(in crate::app) fn is_looking_back(&self) -> bool {
        self.looking.is_some()
    }

    /// The design as it is, also while an earlier state is shown.
    pub(super) fn latest(&self) -> &DesignDoc {
        self.looking.as_ref().map_or(&self.doc, |l| &l.latest)
    }

    /// Starts looking back, at the state before the last change. Says why not, if so.
    pub(super) fn look_back(&mut self) -> Option<String> {
        if self.is_working() {
            return Some("The design is still being worked out. Try again in a moment.".into());
        }
        self.settle();
        let states = self.history.len();
        if states < 2 {
            return Some("There are no earlier states yet.".into());
        }
        self.pick_tool(Tool::Move);
        self.settle();
        let now = self.history.position();
        self.looking = Some(Looking {
            latest: self.doc.clone(),
            at: now,
        });
        self.look_at(now.saturating_sub(1));
        None
    }

    /// Shows one of the states.
    fn look_at(&mut self, at: usize) {
        let Some(looking) = &mut self.looking else {
            return;
        };
        if let Some(doc) = self.history.state(at, &looking.latest) {
            looking.at = at;
            self.doc = doc.clone();
            self.selection.keep_existing(self.doc.design());
        }
    }

    /// Goes back to the design as it is.
    pub(super) fn stop_looking(&mut self) {
        if let Some(looking) = self.looking.take() {
            self.doc = looking.latest;
            self.selection.keep_existing(self.doc.design());
        }
    }

    /// Makes the state being shown the design, as one undo step, so that nothing is lost.
    fn go_on_from_here(&mut self) {
        let chosen = self.doc.clone();
        self.stop_looking();
        if chosen.design() != self.doc.design() {
            self.history.record(self.doc.clone());
            self.doc = chosen;
            self.selection.keep_existing(self.doc.design());
        }
    }

    /// What led to the state being shown.
    fn step_name(&self, looking: &Looking) -> String {
        let before = looking.at.checked_sub(1);
        let before = before.and_then(|at| self.history.state(at, &looking.latest));
        before.map_or("The oldest state kept".into(), |before| {
            steps::describe(before.design(), self.doc.design())
        })
    }

    /// The bar for going through the states, along the bottom of the view.
    pub(super) fn looking_bar(&mut self, ui: &mut Ui, rect: egui::Rect) {
        const WIDTH: f32 = 420.0;
        let Some(looking) = &self.looking else {
            return;
        };
        let name = self.step_name(looking);
        let (mut at, last) = (looking.at, self.history.len() - 1);
        let (mut stop, mut go_on) = (false, false);
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.center().x - WIDTH / 2.0, rect.top() + 12.0),
            egui::vec2(WIDTH, 100.0),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(bar), |ui| {
            let frame = egui::Frame::new()
                .fill(theme::PANEL)
                .corner_radius(8)
                .inner_margin(egui::Margin::same(10));
            frame.show(ui, |ui| {
                ui.label(RichText::new(format!("{} of {}: {name}", at + 1, last + 1)).strong());
                ui.spacing_mut().slider_width = WIDTH - 24.0;
                ui.add(egui::Slider::new(&mut at, 0..=last).show_value(false));
                ui.horizontal(|ui| {
                    stop = ui
                        .button("Back to the latest")
                        .on_hover_text("Nothing changes (Esc)")
                        .clicked();
                    go_on = ui
                        .button("Go on from here")
                        .on_hover_text("Make this the design; undo brings the latest back")
                        .clicked();
                    dim(ui, "Export writes this state.");
                });
            });
        });
        if at != looking.at {
            self.look_at(at);
        }
        if go_on {
            self.go_on_from_here();
        } else if stop {
            self.stop_looking();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_looking_back_changes_nothing_until_going_on_from_there() {
        let mut tab = DesignTab::default();
        assert!(tab.look_back().is_some(), "nothing to look back at");
        for shape in [0, 1, 3] {
            tab.add_shape(Primitive::DEFAULTS[shape]).expect("valid");
        }
        tab.scene.settle(&tab.doc);
        tab.undo();
        let (saved, revision) = (tab.to_save(), tab.doc.revision());
        let count = |tab: &DesignTab| tab.doc.design().bodies.len();
        assert_eq!(count(&tab), 2);

        assert_eq!(tab.look_back(), None);
        assert_eq!(count(&tab), 1);
        let looking = tab.looking.as_ref().expect("looking back");
        assert_eq!(tab.step_name(looking), "Added Box");
        tab.look_at(0);
        assert_eq!(count(&tab), 0);
        // Also forward, to what was undone.
        tab.look_at(3);
        assert_eq!(count(&tab), 3);
        tab.look_at(1);
        // What would be exported is that state, but the project still has the latest.
        tab.scene.settle(&tab.doc);
        let shapes = io::shapes(&tab.doc, &tab.scene, None).expect("shapes");
        assert_eq!(shapes.len(), 1);
        assert_eq!(tab.to_save(), saved);
        assert!(tab.add_shape(Primitive::DEFAULTS[0]).is_err());
        assert!(!tab.can_undo() && !tab.can_redo());
        tab.stop_looking();
        assert_eq!((count(&tab), tab.doc.revision()), (2, revision));
        assert!(tab.can_undo() && tab.can_redo());

        assert_eq!(tab.look_back(), None);
        tab.go_on_from_here();
        assert_eq!(count(&tab), 1);
        assert!(!tab.is_looking_back());
        tab.undo();
        assert_eq!(count(&tab), 2, "the latest is one step back");
    }
}

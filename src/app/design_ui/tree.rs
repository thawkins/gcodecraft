//! The Objects card: the design's bodies as a tree, with their bundles and what groups are
//! made of. Rows can be clicked, hidden, locked and dragged to another place.

use super::*;

/// How far each level is set in.
const INDENT: f32 = 16.0;

/// A row that stands for bodies of the design.
struct Row {
    ids: Vec<BodyId>,
    bundle: Option<BundleId>,
    depth: usize,
}

/// What was done to a row.
enum Done {
    Clicked,
    Hidden(bool),
    Locked(bool),
}

/// The rows of the active plate in the order of the design: each bundle followed by its bodies.
fn rows(design: &Design) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut last = None;
    let here = |b: &&Body| b.plate == design.active_plate;
    for body in design.bodies.iter().filter(here) {
        if let Some(bundle) = body.bundle.filter(|_| body.bundle != last) {
            rows.push(Row {
                ids: design.bundled(bundle),
                bundle: Some(bundle),
                depth: 0,
            });
        }
        last = body.bundle;
        rows.push(Row {
            ids: vec![body.id],
            bundle: None,
            depth: usize::from(body.bundle.is_some()),
        });
    }
    rows
}

/// The two things that can be switched in each row.
#[derive(Clone, Copy)]
enum Sign {
    Eye,
    Lock,
}

/// A small button showing a state that can be switched. A closed eye and an open lock are
/// drawn dim.
fn switch(ui: &mut Ui, sign: Sign, on: bool, hint: &str) -> bool {
    let size = egui::vec2(20.0, ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let color = match (response.hovered(), on) {
        (true, _) => Color32::WHITE,
        (false, true) => theme::TEXT,
        (false, false) => theme::PLATE_GRID_MAJOR,
    };
    let (painter, c) = (ui.painter(), rect.center());
    let stroke = egui::Stroke::new(1.4, color);
    let line = |points: &[(f32, f32)]| {
        let points = points.iter().map(|(x, y)| c + egui::vec2(*x, *y));
        painter.line(points.collect(), stroke);
    };
    match sign {
        Sign::Eye if on => {
            painter.add(egui::epaint::EllipseShape::stroke(
                c,
                egui::vec2(7.0, 4.5),
                stroke,
            ));
            painter.circle_filled(c, 2.0, color);
        }
        Sign::Eye => line(&[
            (-7.0, -1.0),
            (-3.5, 2.0),
            (0.0, 3.0),
            (3.5, 2.0),
            (7.0, -1.0),
        ]),
        Sign::Lock => {
            let body =
                egui::Rect::from_min_max(c + egui::vec2(-5.0, -1.0), c + egui::vec2(5.0, 6.0));
            painter.rect_filled(body, 1.5, color);
            // The bow of an open lock ends above the body on one side.
            let end = if on { -1.0 } else { -4.0 };
            line(&[
                (-3.0, -1.0),
                (-3.0, -4.5),
                (-1.5, -6.5),
                (1.5, -6.5),
                (3.0, -4.5),
                (3.0, end),
            ]);
        }
    }
    let label = || egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, hint);
    response.widget_info(label);
    response.on_hover_text(hint).clicked()
}

impl DesignTab {
    /// The Objects card.
    pub(super) fn object_list(&mut self, ui: &mut Ui) {
        if let Some(why) = self.unread() {
            let text = format!(
                "The project's design could not be read, but it is still in the project. {why}"
            );
            ui.label(RichText::new(text).color(theme::WARNING));
            if ui
                .button("Start a new design")
                .on_hover_text("Drops the unreadable design the next time the project is saved")
                .clicked()
            {
                self.start_over();
            }
            return;
        }
        let rows = rows(self.doc.design());
        if rows.is_empty() {
            dim(ui, "The plate has no objects.");
        }
        let mut done = None;
        let mut places = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            let (response, did) = self.row(ui, row);
            if response.drag_started() {
                self.row_drag = Some(row.ids.clone());
            }
            // Dropped on the upper half of a row, it goes before that row.
            places.push((response.rect.center().y, row.ids[0]));
            done = did.map(|did| (i, did)).or(done);
        }
        self.drop_row(ui, &places);
        let Some((i, done)) = done else {
            return;
        };
        let ids = &rows[i].ids;
        match done {
            Done::Clicked => {
                let extend = ui.input(|i| i.modifiers.command || i.modifiers.shift);
                self.click(ids, extend);
            }
            Done::Hidden(hidden) => self.change_these(ids, |b| b.visible = !hidden),
            Done::Locked(locked) => self.change_these(ids, |b| b.locked = locked),
        }
    }

    /// One row, and below it what a group is made of.
    fn row(&self, ui: &mut Ui, row: &Row) -> (egui::Response, Option<Done>) {
        let design = self.doc.design();
        let bodies: Vec<&Body> = row.ids.iter().filter_map(|id| design.body(*id)).collect();
        let bundle = design.bundles.iter().find(|b| Some(b.id) == row.bundle);
        let title = match (bundle, &bodies[..]) {
            (Some(bundle), _) => bundle.title(),
            (None, [body, ..]) => body.title(),
            (None, []) => "",
        };
        let selected = row.ids.iter().all(|id| self.selection.contains(*id));
        let hidden = bodies.iter().all(|b| !b.visible);
        let locked = bodies.iter().all(|b| b.locked);
        let mut done = None;
        let response = ui
            .horizontal(|ui| {
                if switch(ui, Sign::Eye, !hidden, "Show or hide") {
                    done = Some(Done::Hidden(!hidden));
                }
                if switch(ui, Sign::Lock, locked, "Lock or unlock") {
                    done = Some(Done::Locked(!locked));
                }
                ui.add_space(INDENT * row.depth as f32);
                let name = ui
                    .add(egui::Button::selectable(selected, title).sense(Sense::click_and_drag()));
                if bodies.len() == 1 && bodies[0].hole {
                    dim(ui, "hole");
                }
                name
            })
            .inner;
        if response.clicked() {
            done = Some(Done::Clicked);
        }
        if let (None, [body]) = (bundle, &bodies[..]) {
            // Lined up with the names, which come after the two switches.
            let start = response.rect.left() - ui.max_rect().left();
            body.each(0, &mut |part, depth| {
                if depth > 0 {
                    ui.horizontal(|ui| {
                        ui.add_space(start + INDENT * depth as f32);
                        let mark = if part.hole { " (hole)" } else { "" };
                        dim(ui, &format!("{}{mark}", part.title()));
                    });
                }
            });
            if let Some(why) = self.scene.error(body.id) {
                ui.label(RichText::new(why).color(theme::WARNING));
            }
        }
        (response, done)
    }

    /// While a row is dragged, shows where it would go, and puts it there when it is let
    /// go of. `places` has each row's middle and first body.
    fn drop_row(&mut self, ui: &Ui, places: &[(f32, BodyId)]) {
        let Some(ids) = &self.row_drag else {
            return;
        };
        let (at, down) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.primary_down()));
        let Some(at) = at else {
            self.row_drag = None;
            return;
        };
        let next = places.iter().find(|(middle, _)| at.y < *middle);
        if down {
            let half = ui.spacing().interact_size.y / 2.0 + ui.spacing().item_spacing.y / 2.0;
            let y = match (next, places.last()) {
                (Some((middle, _)), _) => middle - half,
                (None, Some((middle, _))) => middle + half,
                (None, None) => return,
            };
            let line = egui::Stroke::new(2.0, theme::ACCENT);
            ui.painter().hline(ui.max_rect().x_range(), y, line);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            return;
        }
        let (ids, before) = (ids.clone(), next.map(|(_, id)| *id));
        self.row_drag = None;
        self.settle();
        self.change(|d| d.reorder(&ids, before));
        self.settle();
    }

    /// Makes a change to these bodies, as one undo step.
    fn change_these(&mut self, ids: &[BodyId], change: impl Fn(&mut Body)) {
        self.settle();
        self.change(|d| {
            for id in ids {
                if let Some(body) = d.body_mut(*id) {
                    change(body);
                }
            }
        });
        self.settle();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box, then a bundle of a cylinder and a cone, then a sphere.
    fn tab() -> (DesignTab, Vec<BodyId>) {
        let mut tab = DesignTab::default();
        for shape in &Primitive::DEFAULTS[..4] {
            tab.add_shape(*shape).expect("valid");
        }
        let ids: Vec<BodyId> = tab.doc.design().bodies.iter().map(|b| b.id).collect();
        tab.click(&ids[1..3], false);
        tab.bundle_selected();
        (tab, ids)
    }

    #[test]
    fn test_the_rows_follow_the_design() {
        let (mut tab, ids) = tab();
        let shown = |tab: &DesignTab| -> Vec<(usize, Vec<BodyId>)> {
            let rows = rows(tab.doc.design()).into_iter();
            rows.map(|r| (r.depth, r.ids)).collect()
        };
        let [a, b, c, d] = ids[..] else {
            panic!("four shapes");
        };
        let bundle = vec![b, c];
        let one = |id| vec![id];
        let expected = [
            (0, one(a)),
            (0, bundle.clone()),
            (1, one(b)),
            (1, one(c)),
            (0, one(d)),
        ];
        assert_eq!(shown(&tab), expected);
        tab.change(|design| design.reorder(&bundle, None));
        let order: Vec<usize> = shown(&tab).iter().map(|(depth, _)| *depth).collect();
        assert_eq!(order, [0, 0, 0, 1, 1]);
        assert_eq!(tab.undo_name().as_deref(), Some("Changed the order"));
    }

    #[test]
    fn test_a_bundle_is_selected_copied_and_taken_apart_as_one() {
        let (mut tab, ids) = tab();
        assert_eq!(tab.undo_name().as_deref(), Some("Bundled 2 objects"));
        tab.click(&[ids[0]], false);
        tab.click(&ids[1..3], true);
        assert_eq!(tab.selection.ids(), &ids[..3]);
        tab.click(&ids[1..3], true);
        assert_eq!(tab.selection.ids(), &ids[..1]);
        tab.click(&ids[1..3], false);
        tab.duplicate_selected();
        assert_eq!(tab.doc.design().bundles.len(), 2);
        let copies = tab.selection.ids().to_vec();
        assert_eq!(tab.doc.design().together_with(copies[0]), copies);
        tab.ungroup_selected();
        assert_eq!(tab.doc.design().bundles.len(), 1);
        assert_eq!(tab.undo_name().as_deref(), Some("Unbundled 2 objects"));
        assert_eq!(tab.selection.ids(), copies);
    }

    #[test]
    fn test_hiding_and_locking_a_row_is_one_step() {
        let (mut tab, ids) = tab();
        tab.change_these(&ids[1..3], |b| b.locked = true);
        let locked: Vec<bool> = tab.doc.design().bodies.iter().map(|b| b.locked).collect();
        assert_eq!(locked, [false, true, true, false]);
        assert_eq!(tab.undo_name().as_deref(), Some("Locked 2 objects"));
    }
}

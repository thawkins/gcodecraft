//! The Draw tool: flat shapes dragged out on the plate or the workplane.

use super::*;
use crate::design::draw::{self, Drawn, NewShape};
use crate::design::parts::{flat_sorts, Sort};
use crate::design::sketch::Vec2;
use crate::design::units::Units;

/// What the Draw tool works with.
pub(super) struct Drawing {
    sort: Option<&'static Sort>,
    new: NewShape,
    drag: Option<Dragged>,
}

impl Default for Drawing {
    fn default() -> Self {
        Self {
            sort: flat_sorts().next(),
            new: NewShape::default(),
            drag: None,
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

    fn drawn(&self) -> Option<Drawn> {
        let drag = self.drag.as_ref()?;
        draw::from_drag(self.sort?, drag.from, drag.to, drag.equal, &self.new)
    }
}

impl DesignTab {
    /// The place on the sheet under the mouse, on the grid unless `free`.
    fn drawing_place(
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

    /// Adds the shape that was dragged out and selects it, as one undo step. Gives what to
    /// tell about it.
    pub(super) fn end_drawing(&mut self) -> Option<String> {
        let drawn = self.drawing.drawn();
        self.drawing.drag = None;
        let (drawn, pocket) = (drawn?, self.drawing.new.pocket);
        self.settle();
        let design = self.doc.design();
        let under = match drawn.outline() {
            Ok(outline) if pocket => draw::solid_under(design, &self.scene, &outline),
            Ok(_) => None,
            Err(why) => return Some(why),
        };
        let solid = under.and_then(|under| design.body(under.id));
        let solid = solid.map(|b| b.title().to_owned());
        let made = self.try_change(|d| draw::add(d, &drawn, pocket, under));
        self.settle();
        let (id, cuts) = match made.map_err(|e| e.to_string()).and_then(|made| made) {
            Ok(made) => made,
            Err(why) => return Some(why),
        };
        self.selection.set(Some(id));
        let label = drawn.values.sort().label;
        Some(match solid.filter(|_| cuts) {
            Some(solid) => format!("{label} cut out of {solid}."),
            None if pocket => {
                format!("{label} added. It cuts nothing until it is grouped with a solid.")
            }
            None => format!("{label} added to the design."),
        })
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
mod tests {
    use super::*;
    use crate::design::kernel::{Kernel, RustManifold};
    use crate::design::workplane::BasePlane;
    use crate::model::PlacedObject;

    /// Drags out a rectangle on the sheet as the mouse would, and gives what the status
    /// line says.
    fn draw(tab: &mut DesignTab, pocket: bool, from: (f64, f64), to: (f64, f64)) -> Option<String> {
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
        tab.end_drawing()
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
                    PlacedObject::face_hit_triangles(&mesh.triangles, from, plane.normal() * -1.0);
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

//! The Edges tool: picking edges and faces of the selected body in the view, and the
//! buttons and fields for rounding, bevelling and hollowing it.

use super::*;
use crate::design::exact::{self, Parts};
use crate::design::feature::Feature;
use crate::design::primitive::MIN_SIZE_MM;
use std::sync::mpsc::{self, Receiver, TryRecvError};

/// How near an edge, in points, the mouse picks it rather than the face beside it.
const REACH_POINTS: f32 = 7.0;

/// An edge or a face, by its place in `Parts`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pick {
    Edge(usize),
    Face(usize),
}

/// What the Edges tool can do to a shape.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Treat {
    Fillet,
    Chamfer,
    Hollow,
    Delete,
}

impl Treat {
    pub(super) const ALL: [Self; 4] = [Self::Fillet, Self::Chamfer, Self::Hollow, Self::Delete];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Fillet => "Fillet",
            Self::Chamfer => "Chamfer",
            Self::Hollow => "Hollow",
            Self::Delete => "Delete faces",
        }
    }
}

/// What the Edges tool works with.
pub(super) struct Edges {
    /// The body that `parts` are of, as it was then.
    of: Option<Body>,
    /// Its parts while they are being worked out on a thread.
    rx: Option<Receiver<Result<Parts, String>>>,
    parts: Result<Parts, String>,
    picked: Vec<Pick>,
    radius: f32,
    distance: f32,
    wall: f32,
}

impl Default for Edges {
    fn default() -> Self {
        Self {
            of: None,
            rx: None,
            parts: Ok(Parts::default()),
            picked: Vec::new(),
            radius: 2.0,
            distance: 1.0,
            wall: 2.0,
        }
    }
}

impl Edges {
    /// Finds the parts of this body, unless they are known or being worked out already.
    /// Quick enough for every frame. Whether it is still working.
    fn follow(&mut self, body: Option<&Body>) -> bool {
        let same = match (&self.of, body) {
            (Some(of), Some(body)) => of.id == body.id && of.same_shape(body),
            (None, None) => true,
            (Some(_), None) | (None, Some(_)) => false,
        };
        if !same {
            self.of = body.cloned();
            self.parts = Ok(Parts::default());
            self.picked.clear();
            self.rx = body.cloned().map(|body| {
                let (tx, rx) = mpsc::channel();
                // INTENTIONAL: no one is listening when the body has changed since.
                std::thread::spawn(move || drop(tx.send(exact::parts(&body))));
                rx
            });
        }
        if let Some(rx) = &self.rx {
            match rx.try_recv() {
                Err(TryRecvError::Empty) => return true,
                Ok(parts) => self.parts = parts,
                Err(TryRecvError::Disconnected) => {
                    self.parts = Err("The edges could not be worked out.".into());
                }
            }
            self.rx = None;
        }
        false
    }

    /// The edge under the mouse, or else the face there. What is behind something else is
    /// left out.
    fn under(&self, cam: &Camera, rect: egui::Rect, at: egui::Pos2) -> Option<Pick> {
        let parts = self.parts.as_ref().ok()?;
        let nearest_face = |at: egui::Pos2| {
            let (eye, dir) = cam.ray(at, rect);
            let hits = parts.faces.iter().enumerate().filter_map(|(i, face)| {
                let (_, along) = PlacedObject::face_hit_triangles(&face.look, eye, dir)?;
                Some((i, along))
            });
            hits.min_by(|a, b| a.1.total_cmp(&b.1))
        };
        let in_sight = |p: Vec3| {
            let Some((on_screen, depth)) = cam.project(p, rect) else {
                return false;
            };
            // The faces beside the edge are as deep in the picture as the edge itself. How
            // far along its ray a face is, is its depth.
            nearest_face(on_screen).is_none_or(|(_, along)| along > depth * 0.995 - 0.1)
        };
        let edges = parts.edges.iter().enumerate().filter_map(|(i, edge)| {
            let (off, p) = nearest_on(cam, rect, &edge.look, at)?;
            (off <= REACH_POINTS && in_sight(p)).then_some((i, off))
        });
        let edge = edges.min_by(|a, b| a.1.total_cmp(&b.1));
        edge.map(|(i, _)| Pick::Edge(i))
            .or_else(|| nearest_face(at).map(|(i, _)| Pick::Face(i)))
    }

    /// Picks an edge or face, or lets go of it when it is picked already.
    fn toggle(&mut self, pick: Pick) {
        if self.picked.contains(&pick) {
            self.picked.retain(|p| *p != pick);
        } else {
            self.picked.push(pick);
        }
    }

    /// This done to what is picked, unless nothing is that it needs.
    fn feature(&self, treat: Treat) -> Option<Feature> {
        self.of.as_ref()?;
        let (edges, faces) = self.names();
        match treat {
            Treat::Fillet => (!edges.is_empty()).then_some(Feature::Fillet {
                radius: self.radius,
                edges,
            }),
            Treat::Chamfer => (!edges.is_empty()).then_some(Feature::Chamfer {
                distance: self.distance,
                edges,
            }),
            Treat::Hollow => Some(Feature::Shell {
                wall: self.wall,
                open: faces,
            }),
            Treat::Delete => (!faces.is_empty()).then_some(Feature::Delete { faces }),
        }
    }

    /// The points that name the picked edges, and the picked faces.
    fn names(&self) -> (Vec<Vec3>, Vec<Vec3>) {
        let Ok(parts) = &self.parts else {
            return Default::default();
        };
        let (mut edges, mut faces) = (Vec::new(), Vec::new());
        for pick in &self.picked {
            match pick {
                Pick::Edge(i) => edges.extend(parts.edges.get(*i).map(|e| e.name)),
                Pick::Face(i) => faces.extend(parts.faces.get(*i).map(|f| f.name)),
            }
        }
        (edges, faces)
    }
}

/// How far a line is from `at` on the screen, and its nearest point.
fn nearest_on(
    cam: &Camera,
    rect: egui::Rect,
    line: &[Vec3],
    at: egui::Pos2,
) -> Option<(f32, Vec3)> {
    let spans = line.windows(2).filter_map(|ends| {
        let (a, b) = (cam.project(ends[0], rect)?.0, cam.project(ends[1], rect)?.0);
        let along = b - a;
        let share = ((at - a).dot(along) / along.length_sq().max(1e-6)).clamp(0.0, 1.0);
        let off = (a + along * share).distance(at);
        Some((off, ends[0] + (ends[1] - ends[0]) * share))
    });
    spans.min_by(|a, b| a.0.total_cmp(&b.0))
}

/// "1 edge", "3 edges".
fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

impl DesignTab {
    /// With the Edges tool: marks what is picked and what is under the mouse, and picks
    /// that on a click. A click on another body selects it. Whether the edges are still
    /// being worked out.
    pub(super) fn edges_in_view(
        &mut self,
        painter: &egui::Painter,
        cam: &Camera,
        rect: egui::Rect,
        mouse: Option<egui::Pos2>,
        clicked: bool,
    ) -> bool {
        let body = match self.selection.ids() {
            [id] if self.tool == Tool::Edges => self.doc.design().body(*id),
            _ => None,
        };
        let body = body.filter(|b| b.visible && b.plate == self.doc.design().active_plate);
        let working = self.edges.follow(body);
        if self.tool != Tool::Edges {
            return false;
        }
        let under = mouse.and_then(|at| self.edges.under(cam, rect, at));
        if clicked {
            let hit = mouse.and_then(|at| view::pick(cam, rect, &self.doc, &self.scene, at));
            match (under, hit) {
                (Some(pick), _) => self.edges.toggle(pick),
                (None, Some(hit)) => self.selection.set(Some(hit.body)),
                (None, None) => self.edges.picked.clear(),
            }
        }
        if let Ok(parts) = &self.edges.parts {
            let picked = self.edges.picked.iter().map(|pick| (pick, true));
            for (pick, picked) in under.iter().map(|pick| (pick, false)).chain(picked) {
                match pick {
                    Pick::Edge(i) => {
                        if let Some(edge) = parts.edges.get(*i) {
                            view::draw_edge(painter, cam, rect, &edge.look, picked);
                        }
                    }
                    Pick::Face(i) => {
                        if let Some(face) = parts.faces.get(*i) {
                            view::draw_face(painter, cam, rect, &face.look, picked);
                        }
                    }
                }
            }
        }
        working
    }

    /// Picks an edge of the one selected body, once its edges are known.
    #[cfg(test)]
    pub(super) fn pick_first_edge(&mut self) {
        let body = self.doc.design().body(self.selection.ids()[0]).cloned();
        while self.edges.follow(body.as_ref()) {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        self.edges.toggle(Pick::Edge(0));
    }

    /// Works a feature into the selected body, as one undo step.
    fn add_feature(&mut self, feature: Feature) {
        self.settle();
        self.change_selected(|b| b.features.push(feature.clone()));
        self.settle();
    }

    /// Does this to what is picked, or takes the Edges tool to pick something first. Says
    /// what to do then.
    pub(super) fn treat(&mut self, treat: Treat) -> Option<String> {
        let feature = (self.tool == Tool::Edges)
            .then(|| self.edges.feature(treat))
            .flatten();
        let locked = !self.all_selected(|b| !b.locked);
        match feature.filter(|_| !locked && self.selection.ids().len() == 1) {
            Some(feature) => {
                self.add_feature(feature);
                None
            }
            None => {
                self.pick_tool(Tool::Edges);
                let what = match treat {
                    Treat::Fillet | Treat::Chamfer => "edges",
                    Treat::Hollow => "the faces to leave open",
                    Treat::Delete => "the faces to delete",
                };
                let name = treat.label();
                Some(format!("Select a shape and click {what}, then {name}."))
            }
        }
    }

    /// The Edges card, shown with its tool.
    pub(super) fn edges_card(&mut self, ui: &mut Ui) {
        let Some(body) = &self.edges.of else {
            return dim(ui, "Select one shape to see its edges.");
        };
        if let Err(why) = &self.edges.parts {
            ui.colored_label(theme::WARNING, why);
            return;
        }
        let locked = body.locked;
        let (edges, faces) = self.edges.names();
        dim(
            ui,
            &match (edges.len(), faces.len()) {
                (0, 0) => "Click edges to round or bevel, and faces to leave open.".into(),
                (e, 0) => format!("{} picked.", count(e, "edge")),
                (0, f) => format!("{} picked.", count(f, "face")),
                (e, f) => format!("{} and {} picked.", count(e, "edge"), count(f, "face")),
            },
        );
        let mut made = None;
        ui.add_enabled_ui(!locked, |ui| {
            settings_grid(ui, "design_edges", |ui| {
                let now = &mut self.edges;
                let button = |ui: &mut Ui, on: bool, name: &str, hint: &str| {
                    let button = ui.add_enabled(on, egui::Button::new(name));
                    button.on_hover_text(hint).clicked()
                };
                let any = !edges.is_empty();
                if button(ui, any, "Fillet", "Round the picked edges") {
                    made = now.feature(Treat::Fillet);
                }
                mm_value(ui, &mut now.radius, MIN_SIZE_MM);
                ui.end_row();
                if button(ui, any, "Chamfer", "Cut the picked edges off at a slant") {
                    made = now.feature(Treat::Chamfer);
                }
                mm_value(ui, &mut now.distance, MIN_SIZE_MM);
                ui.end_row();
                let hint = "Leave only a wall this thick, open at the picked faces";
                if button(ui, true, "Hollow", hint) {
                    made = now.feature(Treat::Hollow);
                }
                mm_value(ui, &mut now.wall, MIN_SIZE_MM);
                ui.end_row();
                let hint = "Take the picked faces away, as to fill a hole; pick all of its sides";
                if button(ui, !faces.is_empty(), "Delete", hint) {
                    made = now.feature(Treat::Delete);
                }
                ui.end_row();
            });
        });
        if let Some(feature) = made {
            self.add_feature(feature);
        }
    }
}

/// A length to drag or type, for a small measure.
pub(super) fn mm_value(ui: &mut Ui, value: &mut f32, min: f32) {
    length_value(ui, value, 0.1, 2, min..=1000.0);
}

/// The body's features, to adjust or take off.
pub(super) fn feature_fields(ui: &mut Ui, body: &mut Body) {
    if body.features.is_empty() {
        return;
    }
    let mut gone = None;
    settings_grid(ui, "design_features", |ui| {
        for (i, feature) in body.features.iter_mut().enumerate() {
            let label = feature.label();
            let what = match feature {
                Feature::Fillet { .. } | Feature::Chamfer { .. } => "edge",
                Feature::Shell { .. } => "open face",
                Feature::Delete { .. } => "face",
            };
            let (size, picks) = feature.parts_mut();
            ui.label(label).on_hover_text(count(picks.len(), what));
            ui.horizontal(|ui| {
                if let Some(size) = size {
                    mm_value(ui, size, MIN_SIZE_MM);
                }
                if ui.button("Remove").clicked() {
                    gone = Some(i);
                }
            });
            ui.end_row();
        }
    });
    if let Some(i) = gone {
        body.features.remove(i);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_edges_and_faces_are_picked_rounded_and_opened() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        let cam = Camera::for_plate(220.0, 220.0);
        let follow = |tab: &mut DesignTab| {
            tab.scene.settle(&tab.doc);
            let body = tab.doc.design().bodies[0].clone();
            while tab.edges.follow(Some(&body)) {
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
        };
        let under = |tab: &DesignTab, p: Vec3| {
            let at = cam.project(p, rect).expect("in view").0;
            tab.edges.under(&cam, rect, at)
        };
        tab.pick_tool(Tool::Edges);
        follow(&mut tab);
        // The top front edge, the top beside it, and the hidden edge at the back below.
        let edge = under(&tab, Vec3::new(3.0, -10.0, 20.0));
        assert!(matches!(edge, Some(Pick::Edge(_))));
        let top = under(&tab, Vec3::new(2.0, 1.0, 20.0));
        assert!(matches!(top, Some(Pick::Face(_))));
        let hidden = under(&tab, Vec3::new(0.0, 10.0, 0.0));
        assert!(matches!(hidden, Some(Pick::Face(_))));

        tab.edges.toggle(edge.expect("an edge"));
        tab.edges.toggle(top.expect("a face"));
        let (edges, open) = tab.edges.names();
        assert_eq!(edges, [Vec3::new(0.0, -1.0, 1.0)]);
        tab.add_feature(Feature::Fillet { radius: 3.0, edges });
        assert_eq!(tab.undo_name().as_deref(), Some("Rounded Box"));
        follow(&mut tab);
        assert!(tab.edges.picked.is_empty(), "the shape is another one now");
        let id = tab.doc.design().bodies[0].id;
        let volume = |tab: &DesignTab| tab.scene.body(id).expect("a shape").volume;
        assert!(volume(&tab) < 7970.0);
        tab.change(|d| d.bodies[0].features.clear());
        tab.settle();
        let undo = tab.undo_name();
        assert_eq!(undo.as_deref(), Some("Removed a feature of Box"));

        tab.add_feature(Feature::Shell { wall: 2.0, open });
        assert_eq!(tab.undo_name().as_deref(), Some("Hollowed Box"));
        tab.scene.settle(&tab.doc);
        assert_eq!(tab.scene.error(id), None);
        assert!((volume(&tab) - (8000.0 - 16.0 * 16.0 * 18.0)).abs() < 1.0);
    }

    #[test]
    fn test_edges_are_picked_away_from_the_middle_of_the_view() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        let body = tab.doc.design().bodies[0].clone();
        while tab.edges.follow(Some(&body)) {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        for (x, y) in [(80.0, 0.0), (-80.0, 0.0), (0.0, 80.0), (0.0, -80.0)] {
            let mut cam = Camera::for_plate(220.0, 220.0);
            cam.target = Vec3::new(x, y, 15.0);
            // The name of the edge picked at this point, if it is an edge.
            let edge_at = |p: Vec3| {
                let at = cam.project(p, rect).expect("in view").0;
                assert!(
                    at.distance(rect.center()) > 100.0,
                    "{at:?} is in the middle"
                );
                match tab.edges.under(&cam, rect, at) {
                    Some(Pick::Edge(i)) => {
                        Some(tab.edges.parts.as_ref().expect("parts").edges[i].name)
                    }
                    Some(Pick::Face(_)) | None => None,
                }
            };
            let top_front = edge_at(Vec3::new(3.0, -10.0, 20.0));
            assert_eq!(top_front, Some(Vec3::new(0.0, -1.0, 1.0)), "{x}, {y}");
            // Behind the box, though a visible edge may be near it on the screen.
            let low_back = edge_at(Vec3::new(0.0, 10.0, 0.0));
            assert_ne!(low_back, Some(Vec3::new(0.0, 1.0, -1.0)), "{x}, {y}");
        }
    }

    /// The spec's acceptance scenario A3.
    #[test]
    fn test_a_box_is_rounded_and_hollowed_and_put_back() {
        use crate::design::kernel::is_watertight;
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        let id = tab.doc.design().bodies[0].id;
        let edges = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
        let edges = edges.map(|(x, y)| Vec3::new(x, y, 0.0)).to_vec();
        tab.add_feature(Feature::Fillet { radius: 4.0, edges });
        let open = vec![Vec3::new(0.0, 0.0, 1.0)];
        tab.add_feature(Feature::Shell { wall: 1.5, open });
        // A square of this size with its corners rounded.
        let area =
            |side: f64, radius: f64| side * side - (4.0 - std::f64::consts::PI) * radius * radius;
        let check = |tab: &mut DesignTab, radius: f64, wall: f64| {
            tab.scene.settle(&tab.doc);
            assert_eq!(tab.scene.error(id), None);
            let shape = tab.scene.body(id).expect("a shape");
            assert!(is_watertight(&shape.mesh));
            let inside = area(20.0 - 2.0 * wall, radius - wall) * (20.0 - wall);
            let want = area(20.0, radius) * 20.0 - inside;
            assert!(
                (shape.volume - want).abs() < want * 2e-3,
                "{}",
                shape.volume
            );
        };
        check(&mut tab, 4.0, 1.5);
        // Straight through the front wall: 1.5 mm.
        let (from, along) = (Vec3::new(1.0, -50.0, 9.0), Vec3::new(0.0, 1.0, 0.0));
        let mesh = &tab.scene.body(id).expect("a shape").mesh;
        let hits = mesh.triangles().iter().filter_map(|t| {
            let hit = PlacedObject::face_hit_triangles(std::slice::from_ref(t), from, along);
            hit.map(|(_, far)| far)
        });
        let mut hits: Vec<f32> = hits.collect();
        hits.sort_by(f32::total_cmp);
        hits.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        assert!((hits[1] - hits[0] - 1.5).abs() < 1e-3, "{hits:?}");

        tab.change(|d| *d.bodies[0].features[0].parts_mut().0.expect("a radius") = 6.0);
        tab.change(|d| *d.bodies[0].features[1].parts_mut().0.expect("a wall") = 2.0);
        tab.settle();
        check(&mut tab, 6.0, 2.0);
        tab.change(|d| d.bodies[0].features.clear());
        tab.settle();
        tab.scene.settle(&tab.doc);
        assert!((tab.scene.body(id).expect("a shape").volume - 8000.0).abs() < 0.1);
        tab.undo();
        check(&mut tab, 6.0, 2.0);
    }

    #[test]
    fn test_a_failed_feature_keeps_the_last_good_shape() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.scene.settle(&tab.doc);
        let edges = vec![Vec3::new(1.0, 1.0, 0.0)];
        tab.add_feature(Feature::Fillet {
            radius: 50.0,
            edges,
        });
        tab.scene.settle(&tab.doc);
        let id = tab.doc.design().bodies[0].id;
        assert!(tab.scene.error(id).is_some_and(|e| e.contains("smaller")));
        assert!((tab.scene.body(id).expect("a shape").volume - 8000.0).abs() < 1.0);
    }
}

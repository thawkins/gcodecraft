//! The Design screen's layout: the design's bodies on a plate in the 3D view, with cards
//! for its objects, properties and shapes on the right.
//!
//! docs/DESIGN_TAB_PLAN.md lists what is still to come.

#[cfg(test)]
mod acceptance;
mod checking;
mod commands;
mod cutting;
mod drawing;
mod edges;
mod looking;
mod marks;
mod measuring;
mod notes;
mod own_shapes;
mod painting;
#[cfg(test)]
mod parity;
mod parts;
mod pictures;
mod pivot;
mod plates;
mod properties;
mod reliefs;
mod several;
mod sketching;
mod solids;
mod tree;
mod viewing;

use super::*;
use crate::design::body::{Body, BodyKind};
use crate::design::check::Limits;
use crate::design::fixture::Build;
use crate::design::io;
use crate::design::picture_file::{self, FlatFormat, Seen};
use crate::design::place;
use crate::design::primitive::{Primitive, MAX_SIZE_MM};
use crate::design::scene::Scene;
use crate::design::settings::{Aid, Detail};
use crate::design::shape_icon::ShapeIcon;
use crate::design::sheet::{self, Paper};
use crate::design::snap::{self, Guide, Targets};
use crate::design::tools::{self, Grip};
use crate::design::view::{self, DesignView, Hit, ViewCache};
use crate::design::workplane::{BasePlane, Face, Workplane};
use crate::design::{
    file, handoff, steps, BodyId, BundleId, Design, DesignDoc, DesignError, PlateId, Selection,
};
use crate::geometry::Bounds;
use crate::gizmo::{Frame, Handle, Tool};
use crate::history::History;
use commands::Command;
use properties::{Grouping, MeasuredFrom};
use std::collections::HashMap;
use viewing::length_value;
pub(super) use viewing::Screen;

const HINT: &str = "Click a shape to select it · drag it or its handles to move (M), scale (S) or rotate (R) · Alt-drag to copy · drag empty space to turn the view · right-drag to pan · scroll to zoom";
/// Said while a slice waits for shapes that are being worked out.
pub(super) const WAITING_TO_SLICE: &str =
    "Slicing starts as soon as the design has been worked out.";
const DRAW_HINT: &str = "Drag to draw a shape · Shift for equal sides · Alt to leave out the grid · right-drag to pan · scroll to zoom · pick another tool to turn the view";

/// Bodies being moved, sized or turned with the mouse.
struct BodyDrag {
    drag: tools::Drag,
    /// Where the mouse last was.
    at: egui::Pos2,
    /// Lines through what they snapped to.
    guides: Vec<Guide>,
}

/// Bodies the mouse can take hold of.
struct Held {
    /// The body, or a box standing in for several.
    body: Body,
    /// The bodies in that box; none when there is one body.
    several: Vec<Body>,
    /// The box around the finished shapes.
    bounds: Bounds,
}

/// What the Design screen works with.
pub(super) struct DesignTab {
    doc: DesignDoc,
    scene: Scene,
    selection: Selection,
    view_cache: ViewCache,
    /// The design's revision when the project was last saved or opened.
    saved: u64,
    /// The bodies as they were when objects in Prepare were made from them, by the shape
    /// number in the object's `Source`.
    sent: HashMap<(BodyId, u64), Body>,
    /// A project's design that could not be read, and why. It is kept, and saved again as
    /// it was, until the user lets it go.
    unread: Option<(serde_json::Value, String)>,
    /// The design as it was before each change.
    history: History<DesignDoc>,
    /// The design as it was before the change going on now (a drag, a number being
    /// typed), which becomes one undo step when it ends.
    before: Option<DesignDoc>,
    /// The shapes on the Properties card.
    card: several::Card,
    measured_from: MeasuredFrom,
    /// Whether a typed width changes the depth in proportion, and the other way round.
    lock_x_to_y: bool,
    /// Whether mirroring adds a copy.
    mirror_copy: bool,
    grouping: Option<Grouping>,
    /// Whether to export only what is selected.
    export_selected: bool,
    /// Whether to join shapes that overlap when exporting.
    export_joined: bool,
    /// What shapes snap to, with the units of lengths.
    grid: snap::Grid,
    /// How wide the printer's nozzle is, in mm.
    nozzle: f32,
    /// The plate's print settings, which a shape prints with unless it has its own.
    plate_settings: PrintSettings,
    /// The shape for which "Use plate settings" was unticked, to give it its own.
    own_print: Option<BodyId>,
    /// Whether shapes move and turn along their own axes.
    own_axes: bool,
    /// How much the view shows besides the shapes.
    detail: Detail,
    screen: Screen,
    /// The command search, while it is open.
    finder: Option<commands::Finder>,
    /// The latest state, while an earlier one is shown.
    looking: Option<looking::Looking>,
    /// Where the 3D view was last drawn.
    view_rect: egui::Rect,
    /// Whether notes are drawn in the view.
    show_notes: bool,
    /// The paper of an exported drawing.
    paper: Paper,
    tool: Tool,
    /// With the Align tool: the face to put against the next one, and the design's
    /// revision when it was clicked.
    first_face: Option<(BodyId, Face, u64)>,
    mark_drag: Option<marks::MarkDrag>,
    /// Whether the pivot is being dragged.
    pivot_drag: bool,
    /// The rows being dragged in the Objects card.
    row_drag: Option<Vec<BodyId>>,
    measuring: measuring::Measuring,
    edges: edges::Edges,
    cutting: cutting::Cutting,
    checking: checking::Checking,
    sketching: sketching::Sketching,
    solids: solids::Solids,
    painting: painting::Painting,
    drawing: drawing::Drawing,
    pictures: pictures::Pictures,
    /// Where the right-click menu was opened.
    clicked: Option<marks::Clicked>,
    /// The gap the Align tool leaves, in mm, and whether it brings the middles together.
    align_gap: f32,
    align_centred: bool,
    drag: Option<BodyDrag>,
    /// The Shapes card's buttons.
    shapes: [(Primitive, ShapeIcon); Primitive::DEFAULTS.len()],
}

impl Default for DesignTab {
    fn default() -> Self {
        let doc = DesignDoc::default();
        Self {
            saved: doc.revision(),
            doc,
            sent: HashMap::new(),
            unread: None,
            scene: Scene::default(),
            selection: Selection::default(),
            view_cache: ViewCache::default(),
            history: History::new(UNDO_STEPS),
            before: None,
            card: Default::default(),
            measured_from: MeasuredFrom::default(),
            lock_x_to_y: false,
            mirror_copy: false,
            grouping: None,
            export_selected: false,
            export_joined: true,
            grid: Default::default(),
            nozzle: 0.4,
            plate_settings: PrintSettings::default(),
            own_print: None,
            own_axes: false,
            detail: Detail::default(),
            screen: Screen::default(),
            finder: None,
            looking: None,
            view_rect: egui::Rect::ZERO,
            show_notes: true,
            paper: Paper::default(),
            tool: Tool::default(),
            first_face: None,
            mark_drag: None,
            pivot_drag: false,
            row_drag: None,
            measuring: Default::default(),
            edges: Default::default(),
            cutting: Default::default(),
            checking: Default::default(),
            sketching: Default::default(),
            solids: Default::default(),
            painting: Default::default(),
            drawing: Default::default(),
            pictures: Default::default(),
            clicked: None,
            align_gap: 0.0,
            align_centred: true,
            drag: None,
            shapes: Primitive::DEFAULTS.map(|shape| (shape, ShapeIcon::of(shape))),
        }
    }
}

impl DesignTab {
    /// The tab for a project's design, if it has one.
    pub(super) fn open(saved: Option<serde_json::Value>) -> Self {
        let mut tab = Self::default();
        if let Some(raw) = saved {
            let read = file::from_json(&raw)
                .and_then(|design| DesignDoc::new(design).map_err(|e| e.to_string()));
            match read {
                Ok(doc) => {
                    tab.saved = doc.revision();
                    // An object read from a project has the shape number 0.
                    let bodies = doc.design().bodies.iter();
                    tab.sent = bodies.map(|b| ((b.id, 0), b.clone())).collect();
                    tab.doc = doc;
                }
                Err(why) => tab.unread = Some((raw, why)),
            }
        }
        tab
    }

    /// Whether the body that this object was made from has changed since, or is gone.
    fn is_newer_than(&self, object: &PlacedObject) -> bool {
        let Some(source) = object.source else {
            return false;
        };
        let Some(was) = self.sent.get(&(source.body, source.shape)) else {
            return false;
        };
        let now = self.latest().design().body(source.body);
        now.is_none_or(|now| !now.same_shape(was) || now.print != object.design_print)
    }

    /// Why the project's design could not be read, if it could not.
    pub(super) fn unread(&self) -> Option<&str> {
        self.unread.as_ref().map(|(_, why)| why.as_str())
    }

    /// Lets go of a design that could not be read. The next save drops it from the file.
    fn start_over(&mut self) {
        self.unread = None;
        // No design has this number, so the project counts as changed.
        self.saved = 0;
    }

    /// What to put in the project file; `None` when there is no design.
    pub(super) fn to_save(&self) -> Option<serde_json::Value> {
        if let Some((raw, _)) = &self.unread {
            return Some(raw.clone());
        }
        let design = self.latest().design();
        (!design.is_empty()).then(|| file::to_json(design))
    }

    /// Notes that the design is in the project file as it is now.
    pub(super) fn mark_saved(&mut self) {
        self.saved = self.latest().revision();
    }

    /// Whether the design changed since the project was last saved or opened.
    pub(super) fn is_changed(&self) -> bool {
        self.latest().revision() != self.saved || self.drawing.is_working()
    }

    /// Fills the empty design with a demo and selects its bodies.
    pub(super) fn open_fixture(&mut self, build: Build) {
        if let Err(e) = self.doc.edit(build) {
            eprintln!("Could not open the demo design: {e}");
        }
        for body in &self.doc.design().bodies {
            self.selection.toggle(body.id);
        }
    }

    /// Adds a body of this shape at the middle of the plate and selects it, as one undo
    /// step.
    fn add_shape(&mut self, shape: Primitive) -> Result<(), DesignError> {
        self.settle();
        let id = self.try_change(|d| d.add_primitive(shape))?;
        self.settle();
        self.selection.set(Some(id));
        Ok(())
    }

    /// Changes the design. Changes in a row are one undo step until `settle` is called.
    fn try_change<T>(&mut self, change: impl FnOnce(&mut Design) -> T) -> Result<T, DesignError> {
        if self.is_looking_back() {
            return Err(DesignError::LookingBack);
        }
        if self.unread.is_some() {
            return Err(DesignError::Unread);
        }
        let before = self.doc.clone();
        let answer = self.doc.edit(change)?;
        self.before.get_or_insert(before);
        Ok(answer)
    }

    /// Changes the design, or leaves it as it was when the change breaks a rule.
    fn change<T>(&mut self, change: impl FnOnce(&mut Design) -> T) -> Option<T> {
        self.try_change(change).ok()
    }

    /// Ends the change going on, making it one undo step.
    pub(super) fn settle(&mut self) {
        if let Some(before) = self.before.take() {
            if before.design() != self.doc.design() {
                self.history.record(before);
            }
        }
    }

    pub(super) fn can_undo(&self) -> bool {
        self.looking.is_none()
            && self.drag.is_none()
            && self.mark_drag.is_none()
            && !self.pivot_drag
            && !self.sketching.is_dragging()
            && !self.drawing.is_dragging()
            && (self.before.is_some() || self.history.can_undo() || self.drawing.is_working())
    }

    pub(super) fn can_redo(&self) -> bool {
        self.looking.is_none()
            && self.drag.is_none()
            && self.mark_drag.is_none()
            && !self.pivot_drag
            && !self.sketching.is_dragging()
            && !self.drawing.is_dragging()
            && self.history.can_redo()
    }

    /// What undo would take back, such as "Moved Box".
    pub(super) fn undo_name(&self) -> Option<String> {
        if let Some(label) = self.drawing.last_label() {
            return Some(format!("Added {label}"));
        }
        let back = self.before.as_ref().or(self.history.undo_state())?;
        Some(steps::describe(back.design(), self.doc.design()))
    }

    /// What redo would do again.
    pub(super) fn redo_name(&self) -> Option<String> {
        let forward = self.history.redo_state()?;
        Some(steps::describe(self.doc.design(), forward.design()))
    }

    /// Changes to this tool, if the Design view has it.
    pub(super) fn pick_tool(&mut self, tool: Tool) {
        if tools::TOOLS.contains(&tool) {
            self.settle();
            // Only when there are any, or the design would count as changed.
            let mut tidy = self.doc.design().clone();
            tidy.put_sketches_away();
            if tidy.sketches.len() != self.doc.design().sketches.len() {
                self.change(Design::put_sketches_away);
            }
            self.settle();
            self.tool = tool;
            self.first_face = None;
            self.measuring.start_over();
            self.sketching.let_go();
            self.drawing.let_go();
            self.pictures.let_go();
        }
    }

    /// These bodies, ready to be changed with the mouse, with the box around their
    /// finished shapes; `None` when one can't be or its shape is not known yet.
    fn held(&self, ids: &[BodyId]) -> Option<Held> {
        let design = self.doc.design();
        let free = |b: &&Body| !b.locked && b.plate == design.active_plate;
        let mut bodies = Vec::new();
        let mut corners = Vec::new();
        for id in ids {
            bodies.push(design.body(*id).filter(free)?.clone());
            let bounds = self.scene.body(*id)?.bounds;
            corners.extend([bounds.min, bounds.max]);
        }
        if !bodies.iter().any(|b| b.visible) {
            return None;
        }
        let bounds = Bounds::of(corners);
        let (body, several) = match bodies.len() {
            1 => (bodies.remove(0), Vec::new()),
            _ => (tools::stand_in(&bodies, &bounds)?, bodies),
        };
        Some(Held {
            body,
            several,
            bounds,
        })
    }

    /// What is selected, if all of it can be changed.
    fn handled(&self) -> Option<Held> {
        self.held(self.selection.ids())
    }

    /// The handle under the mouse, and the box it is on.
    fn handle_at(&self, cam: &Camera, rect: egui::Rect, at: egui::Pos2) -> Option<(Handle, Frame)> {
        let held = self.handled()?;
        let frame = tools::frame(self.tool, &held.body, &held.bounds, self.own_axes);
        let handles = tools::handles(self.tool, !held.several.is_empty());
        Some((gizmo::pick(cam, rect, &frame, &handles, at)?, frame))
    }

    /// Takes hold of the handle or the body at `at`, if there is one; with `copy`, of a
    /// copy when it is about to be moved. A selected body brings the whole selection.
    fn begin_drag(&mut self, cam: &Camera, rect: egui::Rect, at: egui::Pos2, copy: bool) {
        let mut ids = self.selection.ids().to_vec();
        let grip = if let Some((handle, frame)) = self.handle_at(cam, rect, at) {
            Grip::Handle(handle, frame)
        } else if let Some(hit) = view::pick(cam, rect, &self.doc, &self.scene, at) {
            if !ids.contains(&hit.body) {
                ids = self.doc.design().together_with(hit.body);
            }
            let plane = self.doc.design().workplane;
            let up = plane.map_or(Vec3::new(0.0, 0.0, 1.0), |p| p.normal());
            match (self.doc.design().body(hit.body), &ids[..]) {
                (Some(body), [_]) if self.own_axes => Grip::on_own_axes(hit.point, body),
                _ => Grip::on_plane(hit.point, up),
            }
        } else {
            return;
        };
        let Some(mut held) = self.held(&ids) else {
            return;
        };
        self.settle();
        if copy && grip.moves() {
            // When the design is full, the bodies themselves move instead.
            let copied = self.change(|d| d.duplicate(&ids));
            if let Some(copied) = copied {
                ids = copied;
                let design = self.doc.design();
                let copies: Vec<Body> = ids
                    .iter()
                    .filter_map(|i| design.body(*i))
                    .cloned()
                    .collect();
                match &copies[..] {
                    [one] => held.body = one.clone(),
                    _ => held.several = copies,
                }
            }
        }
        self.selection.set(None);
        ids.iter().for_each(|id| self.selection.toggle(*id));
        let drag = tools::Drag {
            body: held.body,
            several: held.several,
            grip,
            from: at,
            bounds: held.bounds,
            targets: Targets::around(self.doc.design(), &self.scene, &ids, None).on_grid(self.grid),
        };
        self.drag = Some(BodyDrag {
            drag,
            at,
            guides: Vec::new(),
        });
    }

    /// Whether the mouse selects and drags whole shapes with this tool.
    fn picks_shapes(&self) -> bool {
        matches!(self.tool, Tool::Move | Tool::Scale | Tool::Rotate)
    }

    /// Whether the box around the selection is shown with this tool.
    fn shows_handles(&self) -> bool {
        !matches!(self.tool, Tool::Edges | Tool::Sketch | Tool::Paint)
    }

    /// Whether a click with this tool is on a face rather than on a whole shape.
    fn picks_faces(&self) -> bool {
        matches!(self.tool, Tool::Face | Tool::Workplane | Tool::Align)
    }

    /// The face under the mouse, with a tool that needs one.
    fn face_at(&self, cam: &Camera, rect: egui::Rect, at: egui::Pos2) -> Option<(Hit, Face)> {
        if !self.picks_faces() {
            return None;
        }
        let hit = view::pick(cam, rect, &self.doc, &self.scene, at)?;
        let shape = &self.scene.body(hit.body)?.mesh.triangles();
        Some((hit, Face::of(shape, hit.triangle)?))
    }

    /// Sets the selected bodies down where another shape's face, or the plate, was
    /// clicked; with `sink`, into it. A face of a selected body is laid on the plate
    /// instead. One undo step, after which the Move tool is back.
    fn set_down(&mut self, on: Option<(Hit, Face)>, plate: Option<Vec3>, sink: bool) {
        self.settle();
        let selected = self.selection.ids().to_vec();
        match on {
            Some((hit, _)) if selected.is_empty() => return self.selection.set(Some(hit.body)),
            Some((hit, face)) if selected.contains(&hit.body) => {
                self.change(|d| {
                    if let Some(body) = d.body_mut(hit.body).filter(|b| !b.locked) {
                        place::lay_down(body, face.normal);
                    }
                });
            }
            on => {
                let up = Vec3::new(0.0, 0.0, 1.0);
                let Some((point, normal)) = on
                    .map(|(hit, face)| (hit.point, face.normal))
                    .or(plate.map(|p| (p, up)))
                else {
                    return;
                };
                if !self.all_selected(|b| !b.locked) {
                    return;
                }
                let shapes: Vec<&[Triangle]> = selected
                    .iter()
                    .filter_map(|id| Some(self.scene.body(*id)?.mesh.triangles()))
                    .collect();
                if let Some(by) = place::set_down(&shapes, point, normal, sink) {
                    self.change_selected(|b| b.position = b.position + by);
                }
            }
        }
        self.settle();
        self.tool = Tool::Move;
    }

    /// The face clicked first with the Align tool, unless the design changed since.
    fn first_face(&self) -> Option<(BodyId, &Face)> {
        let (id, face, revision) = self.first_face.as_ref()?;
        (*revision == self.doc.revision()).then_some((*id, face))
    }

    /// Notes the face to line up, or puts it against the one clicked now, as one undo
    /// step. A click on nothing starts over.
    fn align_face(&mut self, on: Option<(Hit, Face)>) {
        self.settle();
        let first = self.first_face().map(|(id, face)| (id, face.clone()));
        let Some((hit, clicked)) = on else {
            self.first_face = None;
            return;
        };
        match first {
            Some((id, face)) if id != hit.body => {
                let (gap, centred) = (self.align_gap, self.align_centred);
                self.change(|d| {
                    if let Some(body) = d.body_mut(id) {
                        place::face_to_face(body, &face, &clicked, gap, centred);
                    }
                });
                self.settle();
                self.pick_tool(Tool::Move);
            }
            _ => {
                let body = self.doc.design().body(hit.body);
                if body.is_some_and(|b| !b.locked) {
                    self.selection.set(Some(hit.body));
                    self.first_face = Some((hit.body, clicked, self.doc.revision()));
                }
            }
        }
    }

    /// Puts the workplane on a face, or back on the plate when there is none, as one undo
    /// step, and goes back to the Move tool.
    fn put_workplane(&mut self, face: Option<Face>) {
        self.settle();
        self.change(|d| d.workplane = face.map(|f| Workplane::facing(f.middle, f.normal)));
        self.settle();
        self.tool = Tool::Move;
    }

    /// Brings what is dragged to where the mouse is.
    fn drag_to(&mut self, cam: &Camera, rect: egui::Rect, keys: egui::Modifiers) {
        let Some(BodyDrag { drag, at, guides }) = &mut self.drag else {
            return;
        };
        let Some(dragged) = drag.to(cam, rect, *at, keys) else {
            return;
        };
        *guides = dragged.guides;
        let design = self.doc.design();
        let still = |b: &Body| design.body(b.id) == Some(b);
        if dragged.bodies.iter().all(still) {
            return;
        }
        self.change(|d| {
            for moved in dragged.bodies {
                if let Some(body) = d.body_mut(moved.id) {
                    *body = moved;
                }
            }
        });
    }

    /// Ends the drag; whatever it changed is one undo step.
    fn end_drag(&mut self) {
        self.drag = None;
        self.settle();
    }

    /// Goes back one step.
    pub(super) fn undo(&mut self) {
        // A pocket that is still being cut is the last thing that was done.
        if self.drawing.forget_last() {
            return;
        }
        self.settle();
        if let Some(back) = self.history.undo(self.doc.clone()) {
            self.restore(back);
        }
    }

    /// Goes forward again one undone step.
    pub(super) fn redo(&mut self) {
        if let Some(forward) = self.history.redo(self.doc.clone()) {
            self.restore(forward);
        }
    }

    fn restore(&mut self, doc: DesignDoc) {
        self.selection.keep_existing(doc.design());
        self.doc = doc;
        self.sketching.let_go();
    }

    /// The Shapes card: a button for each shape. Gives the one that was clicked.
    fn shape_buttons(&self, ui: &mut Ui) -> Option<Primitive> {
        const COLUMNS: usize = 3;
        let mut clicked = None;
        for shapes in self.shapes.chunks(COLUMNS) {
            ui.columns(COLUMNS, |columns| {
                for (ui, (shape, icon)) in columns.iter_mut().zip(shapes) {
                    if shape_button(ui, *shape, icon).clicked() {
                        clicked = Some(*shape);
                    }
                }
            });
        }
        clicked
    }

    /// Whether every shape of the design as it is now has been worked out.
    pub(super) fn is_ready(&self) -> bool {
        self.scene.is_current(&self.doc)
    }

    /// Whether shapes are still being worked out.
    pub(super) fn is_working(&self) -> bool {
        self.is_shaping() || self.drawing.is_working()
    }

    /// Whether shapes are being worked out, not counting pockets that were just drawn.
    fn is_shaping(&self) -> bool {
        self.scene.progress().is_some() || self.grouping.is_some()
    }

    /// Selects the clicked bodies alone (or nothing); with `extend`, adds them to the
    /// selection or takes them out, and a click on nothing changes nothing.
    fn click(&mut self, bodies: &[BodyId], extend: bool) {
        if !extend {
            self.selection.set(None);
        }
        let out = !bodies.is_empty() && bodies.iter().all(|id| self.selection.contains(*id));
        for id in bodies {
            if self.selection.contains(*id) == out {
                self.selection.toggle(*id);
            }
        }
    }
}

/// How high the Shapes card's buttons are.
const TILE_HEIGHT: f32 = 76.0;

/// A button with a drawing above its name.
fn tile(
    ui: &mut Ui,
    name: &str,
    icon: impl FnOnce(&egui::Painter, egui::Rect, egui::Stroke),
) -> egui::Response {
    const NAME_HEIGHT: f32 = 20.0;
    let size = egui::vec2(ui.available_width(), TILE_HEIGHT);
    let response = ui.add_sized(size, egui::Button::new(""));
    let color = if response.hovered() {
        Color32::WHITE
    } else {
        theme::TEXT
    };
    let (mut above, mut below) = (response.rect.shrink(6.0), response.rect.shrink(4.0));
    above.max.y -= NAME_HEIGHT;
    below.min.y = above.max.y;
    icon(ui.painter(), above, egui::Stroke::new(1.5, color));
    ui.painter().text(
        below.center(),
        egui::Align2::CENTER_CENTER,
        name,
        egui::FontId::proportional(13.0),
        color,
    );
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), name));
    response
}

/// A button showing a shape's drawing above its name.
fn shape_button(ui: &mut Ui, shape: Primitive, icon: &ShapeIcon) -> egui::Response {
    let button = tile(ui, shape.label(), |painter, rect, stroke| {
        icon.draw(painter, rect, stroke)
    });
    button.on_hover_text(format!(
        "Add a {} in the middle of the plate, or of the workplane when there is one",
        shape.label().to_lowercase()
    ))
}

/// The button that brings in a picture, as wide as the card: a frame with hills and a sun.
fn picture_button(ui: &mut Ui) -> egui::Response {
    let button = tile(ui, "Image", |painter, rect, stroke| {
        let frame = egui::Rect::from_center_size(rect.center(), egui::vec2(46.0, 34.0));
        painter.rect_stroke(frame, 3.0, stroke, egui::StrokeKind::Middle);
        let at = |x: f32, y: f32| frame.left_top() + egui::vec2(x, y);
        let hills = [
            (4.0, 29.0),
            (16.0, 13.0),
            (25.0, 25.0),
            (31.0, 18.0),
            (42.0, 29.0),
        ];
        painter.line(hills.map(|(x, y)| at(x, y)).to_vec(), stroke);
        painter.circle_stroke(at(35.0, 9.0), 3.5, stroke);
    });
    button
        .on_hover_text("Bring in a PNG or JPEG file, as a relief to print or to trace in a sketch")
}

/// A card's quiet text, for when it has nothing to show.
fn dim(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(theme::TEXT_DIM));
}

impl GcodeCraftApp {
    /// The panel to the right of the Design view.
    pub(super) fn design_panel(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            if self.design.is_looking_back() {
                // Nothing here is to be changed; it can only be exported.
                card(ui, "View", |ui| self.view_settings(ui));
                card(ui, "Export", |ui| self.export_buttons(ui));
                return;
            }
            card(ui, "Objects", |ui| self.design.object_list(ui));
            let bed = (self.printer.bed_x, self.printer.bed_y);
            if self.design.unread().is_some() {
                return;
            }
            if self.design.tool == Tool::Measure {
                card(ui, "Measure", |ui| self.design.measure_card(ui));
            }
            if self.design.tool == Tool::Edges {
                card(ui, "Edges and faces", |ui| self.design.edges_card(ui));
            }
            if self.design.tool == Tool::Paint {
                card(ui, "Paint", |ui| self.design.paint_card(ui));
            }
            if self.design.tool == Tool::Draw {
                card(ui, "Draw", |ui| self.design.draw_card(ui));
            }
            if self.design.shows_sketches() {
                let cam = &mut self.camera;
                let mut wants_drawing = false;
                card(ui, "Sketch", |ui| {
                    wants_drawing = self.design.sketch_card(ui, cam);
                });
                if wants_drawing {
                    self.ask_drawing();
                }
            }
            card(ui, "Properties", |ui| self.design.properties(ui, bed));
            card(ui, "Shapes", |ui| {
                if let Some(shape) = self.design.shape_buttons(ui) {
                    self.add_shape(shape);
                }
                if picture_button(ui).clicked() {
                    self.ask_picture();
                }
            });
            card(ui, "Parts", |ui| {
                if let Some(why) = self.design.part_buttons(ui) {
                    self.status = why;
                }
            });
            card(ui, "My shapes", |ui| self.own_shapes_card(ui));
            card(ui, "Print check", |ui| {
                let printing = checking::Printing {
                    limits: Limits {
                        nozzle: self.printer.nozzle_diameter,
                        support_angle: self.settings.support_angle,
                        layer_height: self.settings.layer_height,
                        room: Vec3::new(bed.0, bed.1, self.printer.max_z),
                    },
                    density: self.filament.density,
                    diameter: self.filament.diameter,
                };
                self.design.check_card(ui, &mut self.camera, printing);
            });
            card(ui, "Workplane", |ui| self.design.workplane_fields(ui));
            card(ui, "Guides", |ui| self.design.mark_list(ui, bed));
            card(ui, "Notes", |ui| self.design.note_list(ui));
            card(ui, "View", |ui| self.view_settings(ui));
            card(ui, "Export", |ui| self.export_buttons(ui));
        });
    }

    /// The Export card: what to write, and a button for each kind of file.
    fn export_buttons(&mut self, ui: &mut Ui) {
        let tab = &mut self.design;
        ui.checkbox(&mut tab.export_selected, "Only what is selected");
        ui.checkbox(&mut tab.export_joined, "Join shapes that overlap")
            .on_hover_text(
                "Shapes of one colour become one; of two colours, the later one in the list \
                 is cut out of the other. Without this, each shape is written whole.",
            );
        ui.horizontal(|ui| {
            for format in io::Format::ALL {
                let hint = match format {
                    io::Format::Step => {
                        "True round shapes and flat faces, for CAD programs. Each shape is \
                         written whole; meshes get flat faces only"
                    }
                    io::Format::Stl => "The shapes only",
                    io::Format::Obj => "With names and colours",
                    io::Format::ThreeMf => {
                        "The whole plate in one file, with names, colours and filament numbers"
                    }
                };
                if ui.button(format.label()).on_hover_text(hint).clicked() {
                    self.export_design(format);
                }
            }
        });
        egui::Grid::new("flat files").show(ui, |ui| {
            for pair in FlatFormat::ALL.chunks(2) {
                for format in pair {
                    let button = ui.button(format.label()).on_hover_text(format.hint());
                    if button.clicked() {
                        self.export_flat(*format);
                    }
                }
                ui.end_row();
            }
        });
        ui.horizontal(|ui| {
            let paper = &mut self.design.paper;
            ui.label("Drawing on");
            egui::ComboBox::from_id_salt("paper")
                .width(70.0)
                .selected_text(paper.label())
                .show_ui(ui, |ui| {
                    for choice in Paper::ALL {
                        ui.selectable_value(paper, choice, choice.label());
                    }
                });
            let hint = "Front, top and right views at true size, with hidden edges, sizes and \
                        a table of the round holes. Large ones take several sheets";
            for pdf in [true, false] {
                let name = if pdf { "PDF" } else { "SVG" };
                if ui.button(name).on_hover_text(hint).clicked() {
                    self.export_drawing(pdf);
                }
            }
        });
    }

    /// The shapes to write to a file; the reason goes to the status line if there are none.
    fn shapes_to_export(&mut self) -> Option<Vec<io::Shape>> {
        if self.screenshot.is_some() {
            return None;
        }
        let tab = &mut self.design;
        tab.settle();
        tab.scene.update(&tab.doc);
        let only = tab.export_selected.then_some(&tab.selection);
        match io::shapes(&tab.doc, &tab.scene, only) {
            Ok(shapes) => Some(shapes),
            Err(why) => {
                self.status = why;
                None
            }
        }
    }

    /// Asks where to write a flat file of the design's solids, then writes it there.
    fn export_flat(&mut self, format: FlatFormat) {
        let Some(shapes) = self.shapes_to_export() else {
            return;
        };
        let seen = Seen {
            camera: self.camera.clone(),
            rect: self.design.view_rect,
            pixels_per_point: self.egui_ctx.pixels_per_point(),
        };
        let joined = self.design.export_joined;
        let name = shapes.first().map_or("design", |s| s.name());
        let name = format!("{name}.{}", format.extension());
        self.ask_file(move || {
            let path = rfd::FileDialog::new()
                .add_filter(format.label(), &[format.extension()])
                .set_file_name(name)
                .save_file()?;
            // Lines are only drawn where shapes meet if they are one shape.
            let shapes = match joined && format == FlatFormat::ViewSvg {
                true => io::join_overlapping(shapes, false),
                false => Ok(shapes),
            };
            let made = shapes.and_then(|s| picture_file::write(format, &s, &seen));
            Some(match made {
                Ok(bytes) => dialogs::Picked::Export {
                    path,
                    bytes,
                    notes: Vec::new(),
                },
                Err(why) => dialogs::Picked::Failed(format!("Could not export: {why}")),
            })
        });
    }

    /// Asks where to write a drawing of the design's solids, then writes it there: as a PDF
    /// or an SVG file.
    fn export_drawing(&mut self, pdf: bool) {
        let Some(shapes) = self.shapes_to_export() else {
            return;
        };
        let (paper, joined) = (self.design.paper, self.design.export_joined);
        let title = shapes.first().map_or("design", |s| s.name()).to_string();
        let (label, extension) = if pdf { ("PDF", "pdf") } else { ("SVG", "svg") };
        self.ask_file(move || {
            let path = rfd::FileDialog::new()
                .add_filter(label, &[extension])
                .set_file_name(format!("{title}.{extension}"))
                .save_file()?;
            let shapes = match joined {
                true => io::join_overlapping(shapes, false),
                false => Ok(shapes),
            };
            let sheets = shapes.and_then(|shapes| {
                let meshes: Vec<&Mesh> = shapes.iter().map(|s| s.mesh()).collect();
                sheet::drawing(&meshes, &title, paper)
            });
            Some(match sheets {
                Ok(sheets) => dialogs::Picked::Export {
                    path,
                    bytes: if pdf {
                        sheet::to_pdf(&sheets)
                    } else {
                        sheet::to_svg(&sheets).into_bytes()
                    },
                    notes: Vec::new(),
                },
                Err(why) => dialogs::Picked::Failed(format!("Could not export: {why}")),
            })
        });
    }

    /// Asks where to write the design's solids, then writes them there.
    fn export_design(&mut self, format: io::Format) {
        let Some(shapes) = self.shapes_to_export() else {
            return;
        };
        let tab = &self.design;
        let design = tab.doc.design();
        let filaments = design.filaments(design.active_plate);
        let joined = tab.export_joined;
        let name = shapes.first().map_or("design", |s| s.name());
        let name = format!("{name}.{}", format.extension());
        // Files have the plate's front left corner at zero, as slicers do.
        let origin = Vec3::new(self.printer.bed_x / 2.0, self.printer.bed_y / 2.0, 0.0);
        self.ask_file(move || {
            let path = rfd::FileDialog::new()
                .add_filter(format.label(), &[format.extension()])
                .set_file_name(name)
                .save_file()?;
            let shapes = if joined && format != io::Format::Step {
                io::join_overlapping(shapes, format.has_colours())
            } else {
                Ok(shapes)
            };
            Some(
                match shapes.and_then(|s| io::write(format, s, origin, &filaments)) {
                    Ok(bytes) => dialogs::Picked::Export {
                        path,
                        bytes,
                        notes: Vec::new(),
                    },
                    Err(why) => dialogs::Picked::Failed(format!("Could not export: {why}")),
                },
            )
        });
    }

    /// Asks for a drawing to make a sketch of, or a picture to put under one.
    fn ask_drawing(&mut self) {
        self.ask_file(|| {
            let path = rfd::FileDialog::new()
                .add_filter(
                    "Drawings and pictures (SVG, DXF, PNG, JPEG)",
                    &[
                        "svg", "SVG", "dxf", "DXF", "png", "PNG", "jpg", "JPG", "jpeg", "JPEG",
                    ],
                )
                .pick_file()?;
            Some(dialogs::Picked::DesignModels(io::import(&[path])))
        });
    }

    /// Adds models read from files to the design, as one undo step, and selects them.
    /// Drawings become sketches. Pictures go under the open sketch; without one, a window
    /// asks what to make of each.
    pub(super) fn add_imported(&mut self, mut imported: io::Imported) {
        let repaired = std::mem::take(&mut imported.repaired);
        let mut problems = std::mem::take(&mut imported.problems);
        let pictures = std::mem::take(&mut imported.pictures);
        let drawings = std::mem::take(&mut imported.drawings);
        let tab = &mut self.design;
        if tab.unread.is_some() {
            self.status = "Start a new design first: this one could not be read.".into();
            return;
        }
        tab.settle();
        let added = match tab.try_change(|d| d.add_imported(imported)) {
            Ok(ids) => ids,
            Err(why) => {
                self.status = why.to_string();
                return;
            }
        };
        tab.settle();
        let mut status = Vec::new();
        if !added.is_empty() {
            let s = if added.len() == 1 { "" } else { "s" };
            status.push(format!("Added {} object{s} to the design.", added.len()));
            tab.selection.set(None);
            added.into_iter().for_each(|id| tab.selection.toggle(id));
        }
        for (name, pieces) in drawings {
            match tab.add_drawing(&name, &pieces) {
                None => status.push(format!("{name} is a sketch now.")),
                Some(why) => problems.push(format!("{name}: {why}")),
            }
        }
        let sketching = tab.tool == Tool::Sketch;
        let (under, ask) = match sketching {
            true => (pictures, Vec::new()),
            false => (Vec::new(), pictures),
        };
        for (name, picture) in under {
            match tab.add_picture(picture) {
                None => status.push(format!("{name} lies under the sketch.")),
                Some(why) => problems.push(format!("{name}: {why}")),
            }
        }
        if !repaired.is_empty() {
            status.push(format!("Repaired {}.", repaired.join("; ")));
        }
        if !problems.is_empty() {
            status.push(format!("Could not use {}", problems.join("; ")));
        }
        self.status = status.join(" ");
        for (name, picture) in ask {
            self.ask_about_picture(name, picture);
        }
    }

    /// Adds a shape to the design, or says why it can't be.
    pub(super) fn add_shape(&mut self, shape: Primitive) {
        self.status = match self.design.add_shape(shape) {
            Ok(()) => format!("{} added to the design.", shape.label()),
            Err(why) => why.to_string(),
        };
    }

    /// Puts the active plate's solids, or those of all plates, on Prepare's plates as one
    /// undo step on each, replacing what was sent before. Whether it did; the status bar
    /// says why not.
    pub(super) fn send_design(&mut self, all: bool) -> bool {
        let tab = &mut self.design;
        tab.settle();
        tab.scene.update(&tab.doc);
        let design = tab.doc.design();
        let solid = |plate: PlateId| {
            let solid = |b: &Body| b.plate == plate && b.visible && !b.hole;
            design.bodies.iter().any(solid)
        };
        let active = design.active_plate;
        // The first design plate goes to the first plate in Prepare, and so on.
        let plates = design.plates.iter().map(|p| p.id).enumerate();
        let plates = plates.filter(|(_, p)| if all { solid(*p) } else { *p == active });
        // Nothing is sent when one of them can't be.
        let sent: Result<Vec<_>, String> = if tab.is_working() {
            Err("The design is still being worked out. Try again in a moment.".into())
        } else {
            let objects = |(i, p)| Ok((i, p, handoff::objects(&tab.doc, &tab.scene, p)?));
            plates.map(objects).collect()
        };
        let sent = match sent {
            Ok(sent) if sent.is_empty() => Err("There is no visible solid to use.".into()),
            sent => sent,
        };
        let sent = match sent {
            Ok(sent) => sent,
            Err(why) => {
                self.status = why;
                return false;
            }
        };
        self.cancel_slice();
        let (mut count, mut lowered, mut too_large) = (0, 0, String::new());
        let mut differ = Vec::new();
        let shown = sent.iter().find(|(_, p, _)| *p == active).or(sent.first());
        let shown = shown.map_or(0, |(i, _, _)| *i);
        let plates = sent.len();
        for (index, plate, sent) in sent {
            while self.plates.len() <= index {
                self.plates.push(plates_ui::StoredPlate::default());
            }
            self.switch_plate(index);
            self.note_changes(true);
            count += sent.objects.len();
            lowered += sent.lowered;
            let design = self.design.doc.design();
            for source in sent.objects.iter().filter_map(|o| o.source) {
                if let Some(body) = design.body(source.body) {
                    let key = (source.body, source.shape);
                    self.design.sent.insert(key, body.clone());
                }
            }
            differ.extend(handoff::replace(
                plate,
                &mut self.objects,
                sent.objects,
                design,
            ));
            self.selected = None;
            self.drag = Drag::None;
            self.face_hover = None;
            self.refresh_plate();
            self.note_changes(true);
            if let Some(i) = (0..self.objects.len()).find(|&i| !self.fits_on_plate(i)) {
                let name = &self.objects[i].name;
                too_large += &format!(" \"{name}\" doesn't fit on the plate.");
            }
        }
        self.switch_plate(shown);
        self.mode = Mode::Prepare;
        let objects = |n: usize| match n {
            1 => "1 object".to_string(),
            n => format!("{n} objects"),
        };
        let mut status = match plates {
            1 => format!("Sent {} to Prepare.", objects(count)),
            n => format!("Sent {} on {n} plates to Prepare.", objects(count)),
        };
        if lowered > 0 {
            status += &format!(
                " {} set down on the plate; group shapes that belong together.",
                objects(lowered)
            );
        }
        for name in differ {
            status += &format!(
                " The shapes in \"{name}\" had different settings; those of the first are used."
            );
        }
        self.status = status + &too_large;
        true
    }

    /// Sends the design to Prepare and slices the plate, once all shapes are worked out.
    pub(super) fn slice_design(&mut self) {
        let tab = &mut self.design;
        tab.settle();
        tab.scene.update(&tab.doc);
        if tab.is_working() {
            self.cancel_slice();
            self.slice_design_when_ready = true;
            self.status = WAITING_TO_SLICE.into();
            return;
        }
        if self.send_design(false) {
            self.start_slice();
        }
    }

    /// Slices the design that `slice_design` left waiting, if its shapes are ready now.
    /// Works on every page, as the person may have left Design meanwhile.
    pub(super) fn slice_waiting_design(&mut self) {
        if !self.slice_design_when_ready {
            return;
        }
        if let Some(why) = self.design.take_group() {
            self.status = why;
        }
        let tab = &mut self.design;
        tab.scene.update(&tab.doc);
        if tab.is_working() {
            self.egui_ctx.request_repaint();
            return;
        }
        self.slice_design_when_ready = false;
        self.slice_design();
    }

    /// Whether something on the plate was made from a shape that has changed in Design
    /// since, so that a slice of the plate is not of the design as it is now.
    pub(super) fn design_is_newer(&self) -> bool {
        self.objects.iter().any(|o| self.design.is_newer_than(o))
    }

    /// "Slice plate" and "Send to Prepare", where Prepare has its own buttons.
    fn design_buttons(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 8.0;
        let size = egui::vec2(220.0, 36.0);
        let idle = self.job.is_none() && !self.slice_design_when_ready;
        let ready = idle && !self.design.doc.design().bodies.is_empty();
        let several = self.design.doc.design().plates.len() > 1;
        let label = |text: &str| RichText::new(text).size(15.0).strong();
        ui.add_enabled_ui(ready, |ui| {
            let slice = egui::Button::new(label("Slice plate").color(Color32::WHITE))
                .fill(theme::ACCENT_DARK);
            let slice = ui.add_sized(size, slice);
            if slice
                .on_hover_text("Send the design to Prepare and slice the plate")
                .clicked()
            {
                self.slice_design();
            }
            let send = ui.add_sized(size, egui::Button::new(label("Send to Prepare")));
            if send
                .on_hover_text("Put the design's solids on the plate, replacing those sent before")
                .clicked()
            {
                self.send_design(false);
            }
            if several {
                let send = ui.add_sized(size, egui::Button::new(label("Send all plates")));
                let hint = "Put the solids of each plate on the plate of that number in Prepare";
                if send.on_hover_text(hint).clicked() {
                    self.send_design(true);
                }
            }
        });
    }

    /// The Design 3D view: the plate and the design's bodies. It shares the camera with
    /// Prepare and turns, pans and zooms the same way, but never shows or touches
    /// Prepare's models.
    pub(super) fn design_viewport(&mut self, ui: &mut Ui) {
        self.show_picture_window(ui.ctx());
        if self.design.screen == Screen::Presentation {
            return self.present(ui);
        }
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.design.view_rect = rect;
        let units = self.design.grid.units;
        let (step, strong) = units.plate_lines();
        let grid = view3d::PlateGrid {
            step,
            strong,
            from_corner: true,
        };
        let painter = ui.painter_at(rect);
        paint_background(&painter, rect);
        view3d::draw_plate(
            &painter,
            &self.camera,
            rect,
            self.printer.bed_x,
            self.printer.bed_y,
            self.printer.max_z,
            self.design.shows(Aid::Grid).then_some(grid),
        );
        if self.design.shows(Aid::Labels) {
            view::draw_plate_numbers(
                &painter,
                &self.camera,
                rect,
                (self.printer.bed_x, self.printer.bed_y),
                &grid,
                units,
            );
        }
        if self.design.shows(Aid::Axes) {
            view::draw_axes(
                &painter,
                &self.camera,
                rect,
                self.printer.bed_x,
                self.printer.bed_y,
            );
        }
        let pointer = response.interact_pointer_pos().or(response.hover_pos());
        let keys = ui.input(|i| i.modifiers);
        let refused = self.design.take_group();
        if let Some(why) = refused.or_else(|| self.design.take_refusal()) {
            self.status = why;
        }
        let entries = self.menu_entries();
        let (cam, tab) = (&mut self.camera, &mut self.design);
        tab.scene.update(&tab.doc);
        // Then the mouse only turns the view and says where the picture goes.
        let placing = tab.pictures.is_placing();
        let clicked = response.clicked() && !placing;
        if response.drag_started_by(egui::PointerButton::Primary) && !placing {
            // Where the button went down: the mouse has moved a little since.
            let at = ui.input(|i| i.pointer.press_origin());
            if let Some(at) = at {
                tab.begin_point_drag(cam, rect, at);
                tab.begin_drawing(cam, rect, at, keys);
            }
            if let Some(at) = at.filter(|_| tab.picks_shapes()) {
                let mark = tab.shows(Aid::Guides);
                if !tab.begin_pivot_drag(cam, rect, at)
                    && !(mark && tab.begin_mark_drag(cam, rect, at))
                {
                    tab.begin_drag(cam, rect, at, keys.alt);
                }
            }
        }
        if let Some(drag) = &mut tab.drag {
            drag.at = pointer.unwrap_or(drag.at);
            // A step waits until the last one is drawn; otherwise a shape that takes long
            // to work out would not be seen moving at all.
            if response.drag_stopped() || !tab.is_shaping() {
                tab.drag_to(cam, rect, keys);
            }
            if !response.dragged() {
                tab.end_drag();
            }
        } else if tab.pivot_drag {
            if let Some(at) = pointer {
                tab.drag_pivot_to(cam, rect, at, keys);
            }
            if !response.dragged() {
                tab.pivot_drag = false;
                tab.settle();
            }
        } else if tab.sketching.is_dragging() {
            if let Some(at) = pointer {
                tab.drag_point_to(cam, rect, at, keys);
            }
            if !response.dragged() {
                tab.end_point_drag();
            }
        } else if tab.drawing.is_dragging() {
            if let Some(at) = pointer {
                tab.draw_to(cam, rect, at, keys);
            }
            if !response.dragged() {
                // Otherwise Escape ended it, or the page was left.
                if ui.input(|i| i.pointer.primary_released()) {
                    if let Some(said) = tab.end_drawing() {
                        self.status = said;
                    }
                }
                tab.drawing.let_go();
            }
        } else if tab.mark_drag.is_some() {
            if let Some(at) = pointer {
                tab.drag_mark_to(cam, rect, at, keys);
            }
            if !response.dragged() {
                tab.mark_drag = None;
                tab.settle();
            }
        } else if response.dragged_by(egui::PointerButton::Primary) {
            // Also from below, to see faces that hang over.
            cam.orbit(response.drag_delta(), -89.0);
        } else if response.dragged() {
            cam.pan(response.drag_delta(), rect);
        }
        tab.scene.update(&tab.doc);
        if tab.is_working() {
            ui.ctx().request_repaint();
        }
        let over = response.hover_pos().filter(|_| !response.dragged());
        let free = over.filter(|_| !placing);
        let handle = free
            .and_then(|at| tab.handle_at(cam, rect, at))
            .map(|(h, _)| h);
        let hovered = free
            .filter(|_| handle.is_none() && tab.picks_shapes())
            .and_then(|at| view::pick(cam, rect, &tab.doc, &tab.scene, at))
            .map(|hit| hit.body);
        let face = free.and_then(|at| tab.face_at(cam, rect, at));
        if clicked && tab.tool == Tool::Workplane {
            tab.put_workplane(face.clone().map(|(_, face)| face));
        } else if clicked && tab.tool == Tool::Face {
            let plate = pointer.and_then(|at| cam.plate_point(at, rect));
            tab.set_down(face.clone(), plate, keys.shift);
        } else if clicked && tab.tool == Tool::Align {
            tab.align_face(face.clone());
        } else if clicked && handle.is_none() && tab.picks_shapes() {
            // The whole bundle first; a double click picks the one shape.
            let ids = match hovered {
                Some(id) if !response.double_clicked() => tab.doc.design().together_with(id),
                one => one.into_iter().collect(),
            };
            tab.click(&ids, keys.command || keys.shift);
        }
        if response.secondary_clicked() {
            if let Some(at) = pointer {
                tab.note_clicked(cam, rect, at);
            }
        }
        let mut wanted = None;
        response.context_menu(|ui| wanted = tab.mark_menu(ui, &entries));
        let shown = DesignView {
            doc: &tab.doc,
            scene: &tab.scene,
            selection: &tab.selection,
            hovered: hovered.or(tab.checking.body()),
            opened: tab.checking.opened.as_ref(),
            hatch: tab.checking.hatch.then_some(self.settings.support_angle),
        };
        view::draw(&painter, cam, rect, &shown, &mut tab.view_cache);
        let plane = tab.doc.design().workplane.as_ref();
        if let Some(plane) = plane.filter(|_| tab.shows(Aid::Guides)) {
            view::draw_workplane(&painter, cam, rect, plane);
        }
        tab.draw_finding(&painter, cam, rect);
        tab.draw_cut_plane(&painter, cam, rect);
        if tab.shows(Aid::Guides) {
            tab.draw_marks(&painter, cam, rect);
        }
        if tab.shows(Aid::Notes) {
            tab.draw_notes(&painter, cam, rect);
        }
        let first = tab.first_face().map(|(_, face)| face);
        for face in face.iter().map(|(_, face)| face).chain(first) {
            view::draw_face(&painter, cam, rect, &face.triangles, true);
        }
        if let Some(drag) = &tab.drag {
            view::draw_guides(&painter, cam, rect, &drag.guides);
        }
        tab.draw_drawing(&painter, cam, rect, pointer);
        let place = tab.draw_placing(&painter, cam, rect, over, keys.alt);
        let place = place.filter(|_| response.clicked());
        let measured = tab.measure_in_view(&painter, cam, rect, free, clicked, keys);
        if tab.edges_in_view(&painter, cam, rect, free, clicked) {
            ui.ctx().request_repaint();
        }
        if let Some(why) = tab.paint_in_view(&painter, cam, rect, free, clicked) {
            self.status = why;
        }
        let click = match (clicked, response.double_clicked() && !placing) {
            (_, true) => sketching::Click::Double,
            (true, false) => sketching::Click::Single,
            (false, false) => sketching::Click::None,
        };
        if let Some(why) = tab.sketch_in_view(&painter, cam, rect, free, click, keys) {
            self.status = why;
        }
        if handle.is_some() || tab.drag.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        if let Some(held) = tab.handled().filter(|_| tab.shows_handles()) {
            let active = tab.drag.as_ref().and_then(|d| match d.drag.grip {
                Grip::Handle(handle, _) => Some(handle),
                Grip::Body { .. } => None,
            });
            let frame = tools::frame(tab.tool, &held.body, &held.bounds, tab.own_axes);
            let handles = tools::handles(tab.tool, !held.several.is_empty());
            gizmo::draw(&painter, cam, rect, &frame, &handles, handle, active);
            if tab.shows(Aid::Sizes) {
                size_label(&painter, cam, rect, &held.bounds, tab.grid.units);
            }
            if let Some(pivot) = tab.pivot() {
                view::draw_pivot(&painter, cam, rect, pivot.pivot_point());
            }
        }
        if let Some(text) = measured {
            self.status = text;
        }
        if let Some(at) = place {
            self.place_picture(at);
        }
        match wanted {
            // Where the menu was opened.
            Some(Command::Paste) => {
                self.paste_shapes(self.design.clicked.as_ref().map(|c| c.at));
            }
            Some(command) => self.run_command(&command),
            None => {}
        }
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.camera.zoom(scroll);
            }
        }
        self.view_buttons(ui, rect, 0.0);
        if !self.design.is_looking_back() {
            self.design_plate_tabs(ui, rect);
        }
        let several = self.design.doc.design().plates.len() > 1;
        let high = if several { 134.0 } else { 90.0 };
        let buttons = egui::Rect::from_min_size(
            egui::pos2(rect.right() - 240.0, rect.bottom() - high - 6.0),
            egui::vec2(222.0, high),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(buttons), |ui| {
            self.design_buttons(ui);
        });
        let hint = if self.design.pictures.is_placing() {
            pictures::PLACE_HINT
        } else if self.design.tool == Tool::Draw {
            DRAW_HINT
        } else {
            HINT
        };
        let hint_top = view_hint(ui, rect, buttons.left() - 16.0, hint);
        // As high above the middle of the view as below it.
        const ROOM_FOR_ONE: f32 = 50.0;
        // The plate tabs above it, the hint below it, and as much again at the other end.
        const ROOM_AROUND: f32 = 90.0;
        let count = tools::TOOLS.len();
        let fits = count as f32 * ROOM_FOR_ONE + ROOM_AROUND <= rect.height();
        let columns = if fits { 1 } else { 2 };
        let above = count.div_ceil(columns) as f32 * ROOM_FOR_ONE / 2.0;
        let strip = egui::pos2(rect.left() + 10.0, rect.center().y - above);
        let place = pointer
            .filter(|_| self.design.shows(Aid::Labels))
            .and_then(|at| self.design.pointer_place(&self.camera, rect, at));
        if let Some(place) = place {
            // Beside the tools when they come down this far.
            let tools_end = strip.y + 2.0 * above + 10.0;
            let left = match tools_end > hint_top - 24.0 {
                true => strip.x + columns as f32 * ROOM_FOR_ONE + 16.0,
                false => rect.left() + 12.0,
            };
            ui.painter().text(
                egui::pos2(left, hint_top - 6.0),
                egui::Align2::LEFT_BOTTOM,
                place,
                egui::FontId::proportional(12.0),
                theme::TEXT,
            );
        }
        let hint = |t| match t {
            Tool::Move => {
                "Drag an arrow, or the shape itself, to move it; Alt leaves out the snapping"
            }
            Tool::Scale => {
                "Drag a corner to size the shape evenly, or a side for one direction (Ctrl swaps)"
            }
            Tool::Rotate => {
                "Drag a ring to turn the shape in 15 degree steps (Ctrl: any angle), or the \
                 dot to set the point it turns about"
            }
            Tool::Face => {
                "Click another shape's face, or the plate, to set the selection down there \
                 (Shift: into it), or its own face to lay that on the plate"
            }
            Tool::Workplane => "Click a face to work on it, or the plate to go back to that",
            Tool::Align => "Click a face, then the face of another shape to put it against",
            Tool::Measure => "Click points to measure the distance or angle between them",
            Tool::Edges => {
                "Click edges and faces of the selected shape to round, bevel or hollow it"
            }
            Tool::Sketch => "Draw lines and curves on the plate or the workplane",
            Tool::Paint => "Click faces to give them a colour",
            Tool::Draw => {
                "Drag out a rectangle, circle or other flat shape on the plate or the workplane"
            }
        };
        if let Some(tool) = tool_strip(ui, strip, &tools::TOOLS, columns, self.design.tool, hint) {
            self.design.pick_tool(tool);
        }
        self.design.looking_bar(ui, rect);
        self.show_finder(ui.ctx());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_adding_a_shape_selects_it_and_undo_removes_it() {
        let mut tab = DesignTab::default();
        let names = |tab: &DesignTab| -> Vec<String> {
            let bodies = &tab.doc.design().bodies;
            bodies.iter().map(|b| b.name.clone()).collect()
        };
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.add_shape(Primitive::DEFAULTS[3]).expect("valid");
        assert_eq!(names(&tab), ["Box", "Sphere"]);
        let sphere = tab.doc.design().bodies[1].id;
        assert_eq!(tab.selection.ids(), [sphere]);
        tab.undo();
        assert_eq!(names(&tab), ["Box"]);
        assert!(tab.selection.ids().is_empty());
        tab.redo();
        assert_eq!(names(&tab), ["Box", "Sphere"]);
        tab.undo();
        tab.undo();
        assert!(names(&tab).is_empty() && !tab.can_undo());
    }

    #[test]
    fn test_a_selected_shape_brings_the_whole_selection() {
        let mut tab = DesignTab::default();
        for _ in 0..2 {
            tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        }
        tab.change(|d| d.bodies[1].position = Vec3::new(-60.0, 40.0, 10.0));
        tab.settle();
        let ids: Vec<BodyId> = tab.doc.design().bodies.iter().map(|b| b.id).collect();
        tab.selection.set(None);
        ids.iter().for_each(|id| tab.selection.toggle(*id));
        tab.scene.settle(&tab.doc);
        drag_box(&mut tab, false);
        assert_eq!(places(&tab), [30.0, -30.0]);
        assert_eq!(tab.selection.ids(), ids);
        tab.undo();
        assert_eq!(places(&tab), [0.0, -60.0]);
        drag_box(&mut tab, true);
        assert_eq!(places(&tab), [0.0, -60.0, 30.0, -30.0]);
        // A shape that is not selected goes alone.
        tab.undo();
        tab.selection.set(Some(ids[1]));
        drag_box(&mut tab, false);
        assert_eq!(places(&tab), [30.0, -60.0]);
    }

    /// Drags the only box by its top, 30 mm to the right.
    fn drag_box(tab: &mut DesignTab, copy: bool) {
        let cam = Camera::for_plate(220.0, 220.0);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        // Clear of the arrows, which start at the box's middle.
        let at = |x: f32| {
            let top = Vec3::new(x - 7.0, -7.0, 20.0);
            cam.project(top, rect).expect("in view").0
        };
        tab.begin_drag(&cam, rect, at(0.0), copy);
        for x in [10.0, 20.0, 30.0] {
            tab.drag.as_mut().expect("a drag").at = at(x);
            tab.drag_to(&cam, rect, egui::Modifiers::NONE);
        }
        assert!(!tab.can_undo(), "not in the middle of a drag");
        tab.end_drag();
    }

    fn places(tab: &DesignTab) -> Vec<f32> {
        let bodies = &tab.doc.design().bodies;
        bodies.iter().map(|b| b.position.x.round()).collect()
    }

    #[test]
    fn test_a_drag_is_one_undo_step() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.scene.settle(&tab.doc);
        drag_box(&mut tab, false);
        assert_eq!(places(&tab), [30.0]);
        tab.undo();
        assert_eq!(places(&tab), [0.0]);
    }

    #[test]
    fn test_alt_drag_moves_a_copy() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.scene.settle(&tab.doc);
        drag_box(&mut tab, true);
        assert_eq!(places(&tab), [0.0, 30.0]);
        let copy = tab.doc.design().bodies[1].id;
        assert_eq!(tab.selection.ids(), [copy]);
        tab.undo();
        assert_eq!(places(&tab), [0.0]);
    }

    #[test]
    fn test_the_selection_is_set_down_on_the_face_clicked() {
        let mut tab = DesignTab::default();
        for shape in [Primitive::DEFAULTS[0], Primitive::DEFAULTS[1]] {
            tab.add_shape(shape).expect("valid");
        }
        let place = |tab: &DesignTab, i: usize| tab.doc.design().bodies[i].position;
        // The box stands beside the cylinder, which is selected.
        tab.change(|d| d.bodies[0].position.x = 50.0);
        tab.settle();
        tab.scene.settle(&tab.doc);
        let cam = Camera::for_plate(220.0, 220.0);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        let click = |tab: &mut DesignTab, at: Vec3, sink| {
            tab.pick_tool(Tool::Face);
            let at = cam.project(at, rect).expect("in view").0;
            let face = tab.face_at(&cam, rect, at);
            tab.set_down(face, cam.plate_point(at, rect), sink);
            tab.scene.settle(&tab.doc);
        };
        let top = Vec3::new(52.0, -1.0, 20.0);
        click(&mut tab, top, false);
        assert!((place(&tab, 1) - Vec3::new(52.0, -1.0, 30.0)).length() < 0.01);
        tab.undo();
        tab.scene.settle(&tab.doc);
        click(&mut tab, top, true);
        assert!((place(&tab, 1) - Vec3::new(52.0, -1.0, 10.0)).length() < 0.01);
        click(&mut tab, Vec3::new(-40.0, 5.0, 0.0), false);
        assert!((place(&tab, 1) - Vec3::new(-40.0, 5.0, 10.0)).length() < 0.01);
        // Its own top goes face down.
        click(&mut tab, Vec3::new(-40.0, 5.0, 20.0), false);
        assert!(tab.doc.design().bodies[1].rotation.x.abs() > 179.0);
    }

    #[test]
    fn test_two_clicks_put_faces_against_each_other() {
        let mut tab = DesignTab::default();
        for _ in 0..2 {
            tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        }
        tab.change(|d| {
            d.bodies[0].position.x = -40.0;
            d.bodies[1].position = Vec3::new(40.0, 13.0, 10.0);
        });
        tab.settle();
        tab.scene.settle(&tab.doc);
        let cam = Camera::for_plate(220.0, 220.0);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        let click = |tab: &mut DesignTab, at: Vec3| {
            let at = cam.project(at, rect).expect("in view").0;
            let face = tab.face_at(&cam, rect, at);
            tab.align_face(face);
        };
        tab.pick_tool(Tool::Align);
        tab.align_gap = 2.0;
        // The top of the right box goes against the front of the left one.
        click(&mut tab, Vec3::new(40.0, 13.0, 20.0));
        assert!(tab.first_face().is_some());
        click(&mut tab, Vec3::new(-40.0, -10.0, 10.0));
        assert_eq!(tab.tool, Tool::Move);
        let place = tab.doc.design().bodies[1].position;
        let expected = Vec3::new(-40.0, -22.0, 10.0);
        assert!((place - expected).length() < 0.01, "{place:?}");
        tab.undo();
        assert_eq!(tab.doc.design().bodies[1].position.y, 13.0);
    }

    #[test]
    fn test_the_workplane_goes_on_the_face_under_the_mouse() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.scene.settle(&tab.doc);
        let cam = Camera::for_plate(220.0, 220.0);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        let front = Vec3::new(3.0, -10.0, 6.0);
        let at = cam.project(front, rect).expect("in view").0;
        assert!(tab.face_at(&cam, rect, at).is_none(), "only with its tool");
        tab.pick_tool(Tool::Workplane);
        let face = tab.face_at(&cam, rect, at).map(|(_, face)| face);
        tab.put_workplane(face);
        assert_eq!(tab.tool, Tool::Move);
        assert_eq!(tab.undo_name().as_deref(), Some("Moved the workplane"));
        // A new box stands on the middle of that face.
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        let place = tab.doc.design().bodies[1].position;
        assert!((place - Vec3::new(0.0, -20.0, 10.0)).length() < 1e-3);
        tab.put_workplane(None);
        assert_eq!(tab.doc.design().workplane, None);
        tab.undo();
        assert!(tab.doc.design().workplane.is_some());
    }

    /// The spec's acceptance scenario A2.
    #[test]
    fn test_parts_sit_flush_and_stay_so_after_reopening() {
        use crate::design::place::Part;
        use crate::design::snap::Axis;
        let mut tab = DesignTab::default();
        let shapes = [0, 6, 1].map(|i| Primitive::DEFAULTS[i]);
        for shape in shapes {
            tab.add_shape(shape).expect("valid");
        }
        let ids: Vec<BodyId> = tab.doc.design().bodies.iter().map(|b| b.id).collect();
        tab.change(|d| {
            d.bodies[0].position.x = -50.0;
            d.bodies[1].position = Vec3::new(40.0, 20.0, 30.0);
        });
        tab.settle();
        tab.scene.settle(&tab.doc);
        // The wedge goes level with the box, and the cylinder down on the wedge's slope.
        tab.click(&ids[..2], false);
        tab.align_selected(Axis::Z, Part::Low);
        tab.align_selected(Axis::Y, Part::High);
        tab.scene.settle(&tab.doc);
        let wedge = tab.scene.body(ids[1]).expect("a shape").clone();
        let slope = (0..wedge.mesh.triangles().len())
            .filter_map(|i| Some((i, Face::of(wedge.mesh.triangles(), i)?)))
            .find(|(_, f)| f.normal.z > 0.1 && f.normal.z < 0.9)
            .expect("a slope");
        let hit = |(triangle, face): &(usize, Face)| Hit {
            body: ids[1],
            point: face.middle,
            triangle: *triangle,
        };
        tab.click(&ids[2..], false);
        tab.set_down(Some((hit(&slope), slope.1.clone())), None, false);
        tab.put_workplane(Some(slope.1.clone()));
        tab.scene.settle(&tab.doc);

        let saved = tab.to_save().expect("a design");
        let mut back = DesignTab::open(Some(saved));
        assert_eq!(back.unread(), None);
        back.scene.settle(&back.doc);
        let bounds = |i: usize| back.scene.body(ids[i]).expect("a shape").bounds;
        assert!((bounds(1).min.z - bounds(0).min.z).abs() < 0.01);
        assert!((bounds(1).max.y - bounds(0).max.y).abs() < 0.01);
        // The cylinder touches the slope and does not go into it.
        let triangles = &back.scene.body(ids[2]).expect("a shape").mesh.triangles();
        let above = |p: &Vec3| (*p - slope.1.middle).dot(slope.1.normal);
        let lowest = triangles
            .iter()
            .flatten()
            .map(above)
            .fold(f32::MAX, f32::min);
        assert!(lowest.abs() < 0.01, "{lowest}");
        let plane = back.doc.design().workplane.expect("a workplane");
        assert!(above(&plane.point(Vec3::default())).abs() < 0.01);
        assert!((plane.normal() - slope.1.normal).length() < 1e-3);
    }

    #[test]
    fn test_a_locked_body_does_not_move() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.doc.edit(|d| d.bodies[0].locked = true).expect("valid");
        tab.scene.settle(&tab.doc);
        let cam = Camera::for_plate(220.0, 220.0);
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0));
        let (at, _) = cam
            .project(Vec3::new(0.0, 0.0, 20.0), rect)
            .expect("in view");
        tab.begin_drag(&cam, rect, at, false);
        assert!(tab.drag.is_none() && tab.handled().is_none());
    }

    #[test]
    fn test_a_refused_shape_leaves_no_undo_step() {
        let mut tab = DesignTab::default();
        let shape = Primitive::DEFAULTS[0];
        let fill = |d: &mut Design| {
            for _ in 0..crate::design::MAX_BODIES {
                d.add_primitive(shape);
            }
        };
        tab.doc.edit(fill).expect("just within the limit");
        assert!(tab.add_shape(shape).is_err());
        assert!(!tab.can_undo());
    }
    /// A temporary project file, deleted when the test ends.
    struct TempProject(PathBuf);

    impl TempProject {
        fn new(name: &str) -> Self {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/temp/design");
            std::fs::create_dir_all(&dir).expect("a folder");
            Self(dir.join(format!("{name}.gcodecraft")))
        }
    }

    impl Drop for TempProject {
        fn drop(&mut self) {
            // INTENTIONAL: the test may have failed before writing it.
            let _ = std::fs::remove_file(&self.0);
        }
    }

    type Edit = fn(&mut DesignTab);

    #[test]
    fn test_every_edit_undoes_and_redoes() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.add_shape(Primitive::DEFAULTS[6]).expect("valid");
        let edits: [(&str, Edit); 5] = [
            ("Made a hole of Wedge", |t| t.toggle_hole()),
            ("Added Wedge", |t| t.duplicate_selected()),
            ("Deleted Wedge", |t| t.delete_selected()),
            ("Moved Box", |t| {
                t.change(|d| d.bodies[0].position.x = 4.0);
                t.settle();
            }),
            ("Sized Box", |t| {
                t.change(|d| d.bodies[0].resize(Vec3::new(5.0, 6.0, 7.0)));
                t.settle();
            }),
        ];
        let mut states = vec![tab.doc.design().clone()];
        for (name, edit) in &edits {
            edit(&mut tab);
            assert_eq!(tab.undo_name().as_deref(), Some(*name));
            states.push(tab.doc.design().clone());
        }
        for (state, (name, _)) in states.iter().rev().skip(1).zip(edits.iter().rev()) {
            tab.undo();
            assert_eq!(tab.redo_name().as_deref(), Some(*name));
            // Ids given out by an undone step are given out again.
            assert_eq!(tab.doc.design(), state);
        }
        for state in &states[1..] {
            tab.redo();
            assert_eq!(tab.doc.design(), state);
        }
        assert!(!tab.can_redo() && tab.redo_name().is_none());
    }

    #[test]
    fn test_an_unsaved_design_asks_before_it_is_replaced() {
        let mut app = GcodeCraftApp::for_tests();
        assert!(!app.has_work_to_lose());
        app.add_shape(Primitive::DEFAULTS[0]);
        app.request(project_ui::ProjectAction::New);
        assert!(app.pending_project.is_some());
        assert_eq!(app.design.doc.design().bodies.len(), 1);
        app.design.undo();
        assert!(!app.has_work_to_lose());
        app.design.redo();
        let file = TempProject::new("asks");
        app.save_to(&file.0);
        assert!(!app.has_unsaved_changes());
        app.run(project_ui::ProjectAction::New);
        assert!(app.design.doc.design().bodies.is_empty() && !app.design.can_undo());
        assert!(!app.has_unsaved_changes());
        app.open_project(&file.0);
        assert_eq!(app.design.doc.design().bodies.len(), 1);
        assert!(!app.has_unsaved_changes());
        // A new shape does not take an id that is in use.
        app.add_shape(Primitive::DEFAULTS[1]);
        assert_eq!(app.design.doc.design().bodies.len(), 2);
    }

    /// Where `text` is written in this frame.
    fn place_of(frame: &egui::FullOutput, text: &str) -> Option<egui::Pos2> {
        frame.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos + t.galley.size() / 2.0),
            _ => None,
        })
    }

    #[test]
    fn test_a_changed_project_can_be_left_without_saving() {
        let mut app = GcodeCraftApp::for_tests();
        app.add_shape(Primitive::DEFAULTS[0]);
        // Also when New is waiting for the same answer.
        app.request(project_ui::ProjectAction::New);
        let ctx = app.egui_ctx.clone();
        let frame = |app: &mut GcodeCraftApp, close: bool, events: Vec<egui::Event>| {
            let mut input = egui::RawInput {
                events,
                ..Default::default()
            };
            if close {
                let window = input.viewports.entry(egui::ViewportId::ROOT).or_default();
                window.events.push(egui::ViewportEvent::Close);
            }
            let mut out = ctx.run_ui(input, |ui| {
                app.handle_close_request(ui.ctx());
                app.discard_dialog(ui.ctx());
            });
            out.textures_delta.clear();
            let root = &out.viewport_output[&egui::ViewportId::ROOT];
            let sent = |c: &egui::ViewportCommand| root.commands.contains(c);
            let kept = sent(&egui::ViewportCommand::CancelClose);
            let closes = sent(&egui::ViewportCommand::Close);
            (out, kept, closes)
        };
        assert!(frame(&mut app, true, vec![]).1, "asks first");
        frame(&mut app, false, vec![]);
        let shown = frame(&mut app, false, vec![]).0;
        let at = place_of(&shown, "Quit without saving").expect("the button");
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut app, false, vec![egui::Event::PointerMoved(at)]);
        frame(&mut app, false, vec![press(true)]);
        assert!(frame(&mut app, false, vec![press(false)]).2, "closes");
        // The window now asks to be closed: it must not be stopped again.
        let (after, kept, _) = frame(&mut app, true, vec![]);
        assert!(!kept);
        assert!(place_of(&after, "Save changes?").is_none());
    }

    #[test]
    fn test_closing_goes_before_a_new_project_that_waits_for_a_save() {
        let mut app = GcodeCraftApp::for_tests();
        app.add_shape(Primitive::DEFAULTS[0]);
        app.close_requested = true;
        let file = TempProject::new("closing");
        let (tx, rx) = std::sync::mpsc::channel();
        let answer = dialogs::Picked::SaveProject {
            path: file.0.clone(),
            then: Some(project_ui::ProjectAction::New),
        };
        assert!(tx.send(Some(answer)).is_ok());
        app.file_dialog = Some(rx);
        app.poll_file_dialog();
        assert!(app.closing && !app.close_requested);
        assert_eq!(app.design.doc.design().bodies.len(), 1);
    }

    #[test]
    fn test_closing_a_minimised_window_asks_about_unsaved_work() {
        let mut app = GcodeCraftApp::for_tests();
        app.add_shape(Primitive::DEFAULTS[0]);
        let ctx = app.egui_ctx.clone();
        let mut input = egui::RawInput::default();
        let window = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        window.events.push(egui::ViewportEvent::Close);
        // What eframe runs when nothing is to be drawn.
        let mut frame = eframe::Frame::_new_kittest();
        let out = ctx.run_logic(&input, |ctx| eframe::App::logic(&mut app, ctx, &mut frame));
        let sent = &out.viewport_commands[&egui::ViewportId::ROOT];
        assert!(sent.contains(&egui::ViewportCommand::CancelClose));
        assert!(sent.contains(&egui::ViewportCommand::Minimized(false)));
        assert!(app.close_requested);
    }

    #[test]
    fn test_an_unreadable_design_stays_in_the_project_until_it_is_let_go() {
        let file = TempProject::new("unreadable");
        let raw = serde_json::json!({ "version": 99, "bodies": "?" });
        let mut app = GcodeCraftApp::for_tests();
        let mut project = app.current_project();
        project.design = Some(raw.clone());
        crate::project::save(&file.0, &project).expect("saved");
        app.open_project(&file.0);
        assert!(app.design.unread().is_some());
        assert!(app.design.doc.design().bodies.is_empty());
        assert!(!app.has_unsaved_changes());
        app.save_to(&file.0);
        let again = crate::project::open(&file.0).expect("opened");
        assert_eq!(again.project.design, Some(raw));
        app.design.start_over();
        assert!(app.has_unsaved_changes());
        app.save_to(&file.0);
        let again = crate::project::open(&file.0).expect("opened");
        assert_eq!(again.project.design, None);
    }

    #[test]
    fn test_nothing_is_added_beside_a_design_that_can_not_be_read() {
        use commands::Command;
        let mut app = GcodeCraftApp::for_tests();
        app.mode = Mode::Design;
        app.add_shape(Primitive::DEFAULTS[0]);
        app.run_command(&Command::Copy);
        let mut project = app.current_project();
        project.design = Some(serde_json::json!({ "version": 99 }));
        app.apply_project(project);
        app.mode = Mode::Design;
        let shape = Command::Shape(Primitive::DEFAULTS[0]);
        for command in [Command::Paste, shape, Command::Tool(Tool::Sketch)] {
            app.run_command(&command);
            assert!(app.status.starts_with("Start a new design"), "{command:?}");
        }
        app.add_shape(Primitive::DEFAULTS[0]);
        assert!(app.design.doc.design().is_empty());
        app.design.start_over();
        app.run_command(&Command::Paste);
        assert_eq!(app.design.doc.design().bodies.len(), 1);
    }

    #[test]
    fn test_keys_do_nothing_behind_the_question_about_saving() {
        let mut app = GcodeCraftApp::for_tests();
        app.mode = Mode::Design;
        app.add_shape(Primitive::DEFAULTS[0]);
        let mut press = |asks| {
            app.close_requested = asks;
            let key = egui::Event::Key {
                key: egui::Key::Delete,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            let events = vec![key];
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let ctx = egui::Context::default();
            let mut frame = ctx.run_ui(input, |ui| app.handle_keys_and_drops(ui.ctx()));
            frame.textures_delta.clear();
            app.design.doc.design().bodies.len()
        };
        assert_eq!((press(true), press(false)), (1, 0));
    }

    #[test]
    fn test_design_keys_do_nothing_on_other_pages() {
        let mut app = GcodeCraftApp::for_tests();
        app.add_shape(Primitive::DEFAULTS[0]);
        let mut press = |mode, key, modifiers| {
            app.mode = mode;
            let input = egui::RawInput {
                events: vec![
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers,
                    },
                ],
                ..Default::default()
            };
            let ctx = egui::Context::default();
            let mut frame = ctx.run_ui(input, |ui| app.handle_keys_and_drops(ui.ctx()));
            frame.textures_delta.clear();
            let bodies = &app.design.doc.design().bodies;
            (bodies.len(), bodies.first().is_some_and(|b| b.hole))
        };
        let ctrl = egui::Modifiers::COMMAND;
        for (key, modifiers) in [
            (egui::Key::H, egui::Modifiers::NONE),
            (egui::Key::Delete, egui::Modifiers::NONE),
            (egui::Key::D, ctrl),
            (egui::Key::Z, ctrl),
        ] {
            assert_eq!(press(Mode::Prepare, key, modifiers), (1, false));
        }
        let none = egui::Modifiers::NONE;
        assert_eq!(press(Mode::Design, egui::Key::H, none), (1, true));
        assert_eq!(press(Mode::Design, egui::Key::D, ctrl), (2, true));
        assert_eq!(press(Mode::Design, egui::Key::Delete, none), (1, true));
        assert_eq!(press(Mode::Design, egui::Key::Z, ctrl), (2, true));
        assert_eq!(press(Mode::Design, egui::Key::Y, ctrl), (1, true));
    }
    /// Waits for the design's shapes, as the page does while it is shown.
    pub(super) fn work_out(app: &mut GcodeCraftApp) {
        app.design.settle();
        app.design.scene.settle(&app.design.doc);
    }

    pub(super) fn finish_slice(app: &mut GcodeCraftApp) {
        let start = std::time::Instant::now();
        while app.job.is_some() {
            app.poll_slice(&egui::Context::default());
            assert!(start.elapsed().as_secs() < 60, "still slicing");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    /// The specification's scenario A1: a box with a hole through it, sent and sliced.
    #[test]
    fn test_what_design_last_set_is_undone_and_saved_with_the_plate() {
        use crate::settings_registry::Value;
        let infill = |app: &GcodeCraftApp| app.objects[0].overrides.get("infill_percent");
        let mut app = GcodeCraftApp::for_tests();
        app.add_shape(Primitive::DEFAULTS[0]);
        let print = |app: &mut GcodeCraftApp, v: Option<f32>| {
            app.design.change(|d| {
                let print = &mut d.bodies[0].print;
                print.remove("infill_percent");
                v.map(|v| print.set("infill_percent", Value::Num(v)))
            });
            work_out(app);
            assert!(app.send_design(false), "{}", app.status);
            app.note_changes(true);
        };
        print(&mut app, Some(50.0));
        app.objects[0].overrides.remove("infill_percent");
        app.note_changes(true);
        // Prepare's settings stay the same, but it is no longer Design's.
        let sliced = app.fingerprint();
        app.saved_fingerprint = app.project_fingerprint();
        print(&mut app, None);
        assert_ne!(app.project_fingerprint(), app.saved_fingerprint, "to save");
        assert_eq!(app.fingerprint(), sliced, "it prints the same");
        let set = |app: &mut GcodeCraftApp, v: f32| {
            app.objects[0]
                .overrides
                .set("infill_percent", Value::Num(v));
            app.note_changes(true);
        };
        set(&mut app, 10.0);
        app.undo();
        assert_eq!(infill(&app), None);
        set(&mut app, 15.0);
        print(&mut app, None);
        assert_eq!(infill(&app), Some(Value::Num(15.0)), "it is Prepare's own");
    }

    #[test]
    fn test_own_print_settings_need_a_new_slice_but_no_new_shape() {
        use crate::settings_registry::Value;
        let mut app = GcodeCraftApp::for_tests();
        app.add_shape(Primitive::DEFAULTS[0]);
        work_out(&mut app);
        assert!(app.send_design(false), "{}", app.status);
        let sliced = app.fingerprint();
        let walls = |d: &mut Design| d.bodies[0].print.set("walls", Value::Count(6));
        app.design.change(walls);
        // Nothing has to be worked out again first.
        assert!(app.send_design(false), "{}", app.status);
        assert_ne!(app.fingerprint(), sliced);
    }

    #[test]
    fn test_a_drilled_box_is_sent_and_sliced() {
        use crate::design::group::{combine, GroupOp};
        let mut app = GcodeCraftApp::for_tests();
        app.add_shape(Primitive::DEFAULTS[0]);
        app.add_shape(Primitive::DEFAULTS[1]);
        app.design.toggle_hole();
        app.design.change(|d| {
            d.bodies[0].resize(Vec3::new(40.0, 40.0, 20.0));
            let made = combine(GroupOp::Join, &d.bodies).expect("a shape");
            let ids: Vec<BodyId> = d.bodies.iter().map(|b| b.id).collect();
            d.group(&ids, made);
        });
        assert!(!app.send_design(false), "not worked out yet");
        assert!(app.objects.is_empty());
        work_out(&mut app);
        assert!(app.send_design(false), "{}", app.status);
        assert_eq!((app.mode, app.objects.len()), (Mode::Prepare, 1));
        app.start_slice();
        finish_slice(&mut app);
        assert!(app.slice_is_current(), "{}", app.status);
        let sliced = app.sliced.as_ref().expect("a slice");
        assert!(sliced.gcode.estimate.layers > 50);
        assert!(sliced.shared_text.contains("G1"));
        // Nothing is printed inside the hole, which is 10 mm in radius.
        let centre = (app.printer.bed_x / 2.0, app.printer.bed_y / 2.0);
        let printed = |l: &str| {
            let at = |axis: char| {
                let mut words = l.split(' ');
                words
                    .find_map(|w| w.strip_prefix(axis))?
                    .parse::<f32>()
                    .ok()
            };
            let forward = l.starts_with("G1") && at('E')? > 0.0;
            forward.then_some((at('X')? - centre.0, at('Y')? - centre.1))
        };
        let from_centre: Vec<f32> = sliced
            .shared_text
            .lines()
            .filter_map(printed)
            .map(|(x, y)| x.hypot(y))
            .collect();
        assert!(from_centre.len() > 1000);
        let nearest = from_centre.iter().copied().fold(f32::MAX, f32::min);
        assert!((9.9..11.0).contains(&nearest), "{nearest}");
    }

    #[test]
    fn test_the_demo_bracket_is_sliced_as_one_object() {
        let mut app = GcodeCraftApp::for_tests();
        let build = crate::design::fixture::named("bracket").expect("a demo");
        app.design.open_fixture(build);
        assert!(!app.design.is_ready(), "not worked out yet");
        work_out(&mut app);
        assert!(app.design.is_ready());
        app.slice_design();
        assert_eq!(app.objects.len(), 1, "{}", app.status);
        assert_eq!(app.objects[0].name, "Bracket");
        finish_slice(&mut app);
        assert!(app.slice_is_current(), "{}", app.status);
    }

    #[test]
    fn test_sending_is_one_undo_step_and_outdates_the_slice() {
        let mut app = GcodeCraftApp::for_tests();
        app.add_shape(Primitive::DEFAULTS[0]);
        work_out(&mut app);
        assert!(app.send_design(false));
        app.start_slice();
        finish_slice(&mut app);
        assert!(app.slice_is_current());
        // The same design again changes nothing.
        assert!(app.send_design(false));
        assert!(app.slice_is_current());
        // A new shape with as many triangles and the same place does.
        app.design
            .change(|d| d.bodies[0].resize(Vec3::new(12.0, 12.0, 12.0)));
        work_out(&mut app);
        app.sliced.as_mut().expect("a slice").fingerprint.clear();
        app.start_slice();
        assert!(app.job.is_some());
        assert!(app.send_design(false));
        assert!(app.job.is_none(), "the running slice is dropped");
        assert!(!app.slice_is_current() && app.sliced.is_some());
        let width = |app: &GcodeCraftApp| app.objects[0].world_bounds().size().x.round();
        assert_eq!(width(&app), 12.0);
        app.undo();
        assert_eq!(width(&app), 20.0);
        app.undo();
        assert!(app.objects.is_empty());
        assert_eq!(app.design.doc.design().bodies.len(), 1, "the design stays");
    }

    #[test]
    fn test_sent_objects_are_found_again_after_saving() {
        let mut app = GcodeCraftApp::for_tests();
        app.add_shape(Primitive::DEFAULTS[0]);
        work_out(&mut app);
        assert!(app.send_design(false));
        app.selected = Some(0);
        app.duplicate_selected();
        let file = TempProject::new("sent");
        app.save_to(&file.0);
        let mut app = GcodeCraftApp::for_tests();
        app.open_project(&file.0);
        work_out(&mut app);
        assert!(app.send_design(false));
        // The copy made in Prepare stays; the object itself is not added twice.
        let names: Vec<&str> = app.objects.iter().map(|o| o.name.as_str()).collect();
        assert_eq!(names, ["Box", "Box copy"]);
    }
    #[test]
    fn test_models_dropped_on_the_design_page_become_one_undo_step() {
        let part = crate::formats::Part {
            name: "Lid".into(),
            colour: [0; 3],
            faces: Vec::new(),
            mesh: Primitive::DEFAULTS[0].mesh(),
        };
        let file = TempProject::new("dropped");
        let path = file.0.with_extension("3mf");
        let bytes = crate::formats::write_3mf(&[part.clone(), part], &[]).expect("a file");
        std::fs::write(&path, bytes).expect("written");
        let mut app = GcodeCraftApp::for_tests();
        app.mode = Mode::Design;
        app.load_paths(std::slice::from_ref(&path));
        let start = std::time::Instant::now();
        while app.file_dialog.is_some() {
            app.poll_file_dialog();
            assert!(start.elapsed().as_secs() < 20, "still reading");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        std::fs::remove_file(&path).expect("deleted");
        assert!(app.objects.is_empty() && app.mode == Mode::Design);
        assert_eq!(app.status, "Added 2 objects to the design.");
        assert_eq!(app.design.selection.ids().len(), 2);
        assert_eq!(app.design.undo_name().as_deref(), Some("Added 2 objects"));
        app.design.undo();
        assert!(app.design.doc.design().bodies.is_empty());
    }
}

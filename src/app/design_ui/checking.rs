//! The Print check card: places that will not print well, the gaps between shapes, ribs
//! under faces, and how much plastic the design takes.

use super::*;
use crate::design::check::{
    check, clearances, Amount, Clearance, Finding, Kind, Limits, Subject, WIDEST_GAP,
};
use crate::design::rib::{rib, RibSize};
use crate::design::view::Opened;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

/// What a check gave.
enum Answer {
    Findings(Vec<Finding>),
    Gaps(Vec<Clearance>),
}

/// A check going on in the background. Dropping it stops it.
struct Running {
    stop: Arc<AtomicBool>,
    rx: Receiver<Result<Answer, String>>,
    revision: u64,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// What the Print check card works with.
#[derive(Default)]
pub(super) struct Checking {
    running: Option<Running>,
    /// The last answer, and the design's revision it is about.
    answer: Option<(Answer, u64)>,
    /// The finding or pair that is shown in the view.
    chosen: Option<usize>,
    /// The solids cut open at the chosen finding's height.
    pub(super) opened: Option<Opened>,
    /// Whether faces that lean out too far are hatched.
    pub(super) hatch: bool,
}

/// What the card takes from the printer, the filament and the print settings.
#[derive(Clone, Copy)]
pub(super) struct Printing {
    pub limits: Limits,
    /// In g/cm3 and mm.
    pub density: f32,
    pub diameter: f32,
}

impl DesignTab {
    /// Hands these shapes to a thread for looking at.
    fn start_check(
        &mut self,
        subjects: Vec<Subject>,
        work: impl FnOnce(&[Subject], &AtomicBool) -> Result<Answer, String> + Send + 'static,
    ) {
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let stopped = stop.clone();
        std::thread::spawn(move || {
            // INTENTIONAL: no one is listening when a newer check has taken over.
            let _ = tx.send(work(&subjects, &stopped));
        });
        self.checking.answer = None;
        self.checking.choose_nothing();
        self.checking.running = Some(Running {
            stop,
            rx,
            revision: self.doc.revision(),
        });
    }

    /// Takes in the answer when it is ready.
    fn take_answer(&mut self) {
        let Some(running) = &self.checking.running else {
            return;
        };
        let answer = match running.rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("The check broke down.".into()),
            Ok(answer) => answer,
        };
        let revision = running.revision;
        self.checking.running = None;
        match answer {
            Ok(answer) => self.checking.answer = Some((answer, revision)),
            Err(why) => self.refuse(why),
        }
    }

    /// Whether a check is going on.
    pub(super) fn is_checking(&self) -> bool {
        self.checking.running.is_some()
    }

    fn check_design(&mut self, limits: Limits) {
        self.settle();
        let design = self.doc.design();
        let subjects = self.scene.subjects(design, |_| true);
        let shown = design.bodies.iter().filter(|b| b.visible && !b.hole);
        // Shapes that could not be worked out have nothing to look at.
        let broken = shown.filter_map(|b| {
            let why = self.scene.error(b.id)?.to_string();
            Some(Finding::whole(
                Kind::Broken,
                b.id,
                b.title(),
                b.bounds(),
                why,
            ))
        });
        let mut found: Vec<Finding> = broken.collect();
        self.start_check(subjects, move |subjects, stop| {
            found.extend(check(subjects, &limits, stop));
            Ok(Answer::Findings(found))
        });
    }

    fn check_gaps(&mut self) {
        self.settle();
        let selected = |b: &Body| self.selection.contains(b.id);
        let subjects = self.scene.subjects(self.doc.design(), selected);
        self.start_check(subjects, |subjects, stop| {
            clearances(subjects, stop).map(Answer::Gaps)
        });
    }

    /// The Print check card.
    pub(super) fn check_card(&mut self, ui: &mut Ui, cam: &mut Camera, printing: Printing) {
        self.take_answer();
        if self.is_checking() {
            ui.ctx().request_repaint();
        }
        let ready = !self.is_checking() && self.is_ready();
        let mut solids = self.doc.design().bodies.iter().filter(|b| !b.hole);
        let any = solids.next().is_some();
        ui.horizontal(|ui| {
            let hint = "Look for thin walls, overhangs and parts that start in the air";
            let button = ui.add_enabled(ready && any, egui::Button::new("Check"));
            if button.on_hover_text(hint).clicked() {
                self.check_design(printing.limits);
            }
            let several = ready && self.selection.ids().len() > 1;
            let hint = "Measure the smallest gap between the selected shapes";
            let button = ui.add_enabled(several, egui::Button::new("Clearance"));
            if button.on_hover_text(hint).clicked() {
                self.check_gaps();
            }
            if self.is_checking() {
                ui.spinner();
            }
        });
        let angle = printing.limits.support_angle;
        let hatch = ui.checkbox(&mut self.checking.hatch, "Hatch overhangs");
        hatch.on_hover_text(format!(
            "Mark faces that lean out more than {angle:.0}\u{b0}, the support angle in Prepare"
        ));
        self.answer_list(ui, cam);
        self.amounts(ui, printing);
    }

    /// What was found; a click on a line shows the place.
    fn answer_list(&mut self, ui: &mut Ui, cam: &mut Camera) {
        let Some((answer, revision)) = &self.checking.answer else {
            return;
        };
        if *revision != self.doc.revision() {
            self.checking.choose_nothing();
            return dim(ui, "The design has changed since the check.");
        }
        let lines: Vec<String> = match answer {
            Answer::Findings(found) => found.iter().map(finding_line).collect(),
            Answer::Gaps(pairs) => pairs.iter().map(gap_line).collect(),
        };
        if lines.is_empty() {
            return dim(ui, "Nothing found that would print badly.");
        }
        const HIGHEST: f32 = 220.0;
        let mut clicked = None;
        egui::ScrollArea::vertical()
            .id_salt("design_findings")
            .max_height(HIGHEST)
            .min_scrolled_height(HIGHEST)
            .show(ui, |ui| {
                for (i, line) in lines.iter().enumerate() {
                    let on = self.checking.chosen == Some(i);
                    let line = egui::Button::selectable(on, line).wrap();
                    if ui.add(line).clicked() {
                        clicked = Some(i);
                    }
                }
            });
        if let Some(i) = clicked {
            match self.checking.chosen == Some(i) {
                true => self.checking.choose_nothing(),
                false => self.choose(i, cam),
            }
        }
        if let Some(finding) = self.checking.finding() {
            dim(ui, finding.kind.hint());
        }
    }

    /// Shows a finding or a pair: turns the view to it, and opens the solids at its height.
    fn choose(&mut self, i: usize, cam: &mut Camera) {
        /// How far away the view stays, in mm and as a share of the place's size.
        const NEAREST: f32 = 120.0;
        const TIMES: f32 = 3.0;
        self.checking.choose_nothing();
        self.checking.chosen = Some(i);
        let bounds = match self.checking.finding().cloned() {
            Some(finding) => {
                if !finding.marked.is_empty() {
                    let solids = self.scene.subjects(self.doc.design(), |_| true);
                    let at = finding.at;
                    let below = |s: Subject| {
                        (
                            s.id,
                            crate::cut::cut(s.shape.mesh.triangles(), at)
                                .0
                                .into_triangles(),
                        )
                    };
                    self.checking.opened = Some(Opened {
                        at,
                        solids: solids.into_iter().map(below).collect(),
                    });
                }
                finding.bounds
            }
            None => Bounds::of(self.checking.marked().iter().flatten().copied()),
        };
        if bounds.is_valid() {
            cam.target = bounds.center();
            cam.distance = (bounds.size().length() * TIMES).max(NEAREST);
            cam.pitch = cam.pitch.max(35.0);
        }
    }

    /// Fills in the chosen place.
    pub(super) fn draw_finding(&self, painter: &egui::Painter, cam: &Camera, rect: egui::Rect) {
        let marked = self.checking.marked();
        if !marked.is_empty() {
            view::draw_problem(painter, cam, rect, marked);
        }
    }

    /// How much plastic the selection and the whole design take.
    fn amounts(&self, ui: &mut Ui, printing: Printing) {
        let design = self.doc.design();
        let solids = || self.scene.shown(design).filter(|(b, _)| !b.hole);
        let all = Amount::of(solids().map(|(_, shape)| shape));
        if all == Amount::default() {
            return;
        }
        let selected = solids().filter(|(b, _)| self.selection.contains(b.id));
        let selected = Amount::of(selected.map(|(_, shape)| shape));
        ui.add_space(6.0);
        egui::Grid::new("design_amounts")
            .num_columns(3)
            .spacing([14.0, 4.0])
            .show(ui, |ui| {
                dim(ui, "Solid plastic");
                dim(ui, "Selected");
                dim(ui, "All");
                ui.end_row();
                let mut row = |name: &str, of: &dyn Fn(&Amount) -> String| {
                    ui.label(name);
                    for amount in [&selected, &all] {
                        match *amount == Amount::default() {
                            true => dim(ui, "-"),
                            false => drop(ui.label(of(amount))),
                        }
                    }
                    ui.end_row();
                };
                row("Volume", &|a| format!("{:.2} cm\u{b3}", a.volume / 1000.0));
                row("Surface", &|a| format!("{:.1} cm\u{b2}", a.area / 100.0));
                row("Mass", &|a| format!("{:.1} g", a.mass(printing.density)));
                row("Filament", &|a| {
                    format!("{:.2} m", a.filament(printing.diameter))
                });
            });
        dim(
            ui,
            "Printed with infill it takes less; slicing tells how much.",
        );
    }

    /// Puts a rib under a face, as one undo step, and selects it.
    pub(super) fn add_rib(&mut self, face: &Face) {
        const SIZE: RibSize = RibSize {
            thickness: 0.8,
            gap: 0.2,
        };
        self.settle();
        let shapes = self.scene.subjects(self.doc.design(), |_| true);
        let around: Vec<_> = shapes.iter().map(|s| &s.shape.mesh).collect();
        let made = rib(face, SIZE, &around).and_then(|mesh| {
            let added = self.try_change(|d| d.add_rib(mesh));
            added.map_err(|e| e.to_string())
        });
        self.select_made(Ok(made.map(|id| vec![id])));
    }
}

impl Checking {
    fn choose_nothing(&mut self) {
        self.chosen = None;
        self.opened = None;
    }

    /// The shape the chosen finding is about.
    pub(super) fn body(&self) -> Option<BodyId> {
        self.finding().map(|f| f.body)
    }

    fn finding(&self) -> Option<&Finding> {
        match &self.answer {
            Some((Answer::Findings(found), _)) => found.get(self.chosen?),
            Some((Answer::Gaps(_), _)) | None => None,
        }
    }

    /// The place that is chosen.
    fn marked(&self) -> &[Triangle] {
        let marked = match (&self.answer, self.chosen) {
            (Some((Answer::Findings(found), _)), Some(i)) => found.get(i).map(|f| &f.marked),
            (Some((Answer::Gaps(pairs), _)), Some(i)) => pairs.get(i).map(|p| &p.marked),
            (_, None) | (None, _) => None,
        };
        marked.map_or(&[], Vec::as_slice)
    }
}

fn finding_line(finding: &Finding) -> String {
    let Finding { from, to, name, .. } = finding;
    let what = finding.kind.label();
    let detail = match finding.detail.as_str() {
        "" => String::new(),
        detail => format!(", {detail}"),
    };
    format!("{from:.1} to {to:.1} mm \u{b7} {name}: {what}{detail}")
}

fn gap_line(pair: &Clearance) -> String {
    let [a, b] = &pair.names;
    let how = match pair.gap {
        _ if pair.overlap > 0.0 => format!("collide, {:.2} mm\u{b3}", pair.overlap),
        Some(gap) if gap < 5e-4 => "touch".into(),
        Some(gap) => format!("{gap:.2} mm apart"),
        None => format!("more than {WIDEST_GAP:.0} mm apart"),
    };
    format!("{a} and {b}: {how}")
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: Limits = Limits {
        nozzle: 0.4,
        support_angle: 50.0,
        layer_height: 0.2,
        room: Vec3::new(220.0, 220.0, 250.0),
    };

    fn wait(tab: &mut DesignTab) {
        let start = std::time::Instant::now();
        while tab.is_checking() {
            tab.take_answer();
            assert!(start.elapsed().as_secs() < 20, "still checking");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    #[test]
    fn test_a_finding_opens_the_view_at_its_height() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.change(|d| d.bodies[0].position.z += 7.0);
        tab.scene.settle(&tab.doc);
        tab.check_design(LIMITS);
        wait(&mut tab);
        let mut cam = Camera::for_plate(220.0, 220.0);
        tab.choose(0, &mut cam);
        let finding = tab.checking.finding().expect("it floats");
        assert_eq!(finding.kind, Kind::Floating);
        assert!((cam.target.z - 7.2).abs() < 1e-3);
        let opened = tab.checking.opened.as_ref().expect("cut open");
        let top = Bounds::of(opened.solids.values().flatten().flatten().copied());
        assert!((top.max.z - 7.2).abs() < 1e-3);
    }

    #[test]
    fn test_selected_shapes_are_measured_and_told_in_words() {
        let mut tab = DesignTab::default();
        for _ in 0..2 {
            tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        }
        let gaps = |tab: &mut DesignTab, x: f32| {
            tab.change(|d| d.bodies[1].position.x = x);
            tab.scene.settle(&tab.doc);
            let ids: Vec<BodyId> = tab.doc.design().bodies.iter().map(|b| b.id).collect();
            tab.selection.set(None);
            ids.iter().for_each(|id| tab.selection.toggle(*id));
            tab.check_gaps();
            wait(tab);
            match &tab.checking.answer {
                Some((Answer::Gaps(pairs), _)) => gap_line(&pairs[0]),
                _ => panic!("no answer"),
            }
        };
        assert!(gaps(&mut tab, 20.25).ends_with(": 0.25 mm apart"));
        assert!(gaps(&mut tab, 20.0).ends_with(": touch"));
        assert!(gaps(&mut tab, 19.0).ends_with(": collide, 400.00 mm\u{b3}"));
        assert!(gaps(&mut tab, 90.0).ends_with(": more than 10 mm apart"));
    }

    #[test]
    fn test_a_rib_is_one_undo_step_and_only_under_a_face() {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("valid");
        tab.change(|d| d.bodies[0].position.z += 10.0);
        tab.settle();
        tab.scene.settle(&tab.doc);
        let shape = tab.scene.body(tab.doc.design().bodies[0].id);
        let shape = shape.expect("a shape").mesh.triangles().to_vec();
        let facing = |up: f32| {
            let faces = (0..shape.len()).filter_map(|i| Face::of(&shape, i));
            let mut faces = faces.filter(|f| f.normal.z * up > 0.9);
            faces.next().expect("a face")
        };
        tab.add_rib(&facing(1.0));
        assert_eq!(tab.doc.design().bodies.len(), 1);
        assert!(tab.take_refusal().is_some());
        tab.add_rib(&facing(-1.0));
        assert_eq!(tab.doc.design().bodies.len(), 2);
        assert_eq!(tab.undo_name().as_deref(), Some("Added Support rib"));
        tab.undo();
        assert_eq!(tab.doc.design().bodies.len(), 1);
    }
}

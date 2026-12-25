//! The finished meshes of a design's bodies, worked out in the background.
//!
//! `Scene::update` is called every frame. It compares the document with the meshes it
//! holds, sends the bodies that changed to a thread, and takes in the answer when it is
//! ready, so the window never waits for geometry. A newer edit abandons the running job;
//! until its own answer arrives the last good mesh of each body stays.

use super::body::Body;
use super::check::Subject;
use super::kernel::{is_watertight, Kernel};
use super::outline::Edges;
use super::paint::Paint;
use super::{check_triangles, BodyId, Design, DesignDoc};
use crate::geometry::Bounds;
use crate::model::Mesh;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;

/// A body's finished shape, in plate coordinates.
#[derive(Clone, Debug)]
pub struct Evaluated {
    pub mesh: Mesh,
    pub bounds: Bounds,
    /// For drawing its outline.
    pub edges: Edges,
    /// Cubic millimetres.
    pub volume: f64,
    /// Square millimetres.
    pub area: f64,
}

/// A body as its mesh was worked out from it. Two count as equal when they give the same
/// mesh; a name or colour can change freely.
#[derive(Clone, Debug)]
struct Recipe(Body);

impl PartialEq for Recipe {
    fn eq(&self, other: &Self) -> bool {
        self.0.same_shape(&other.0)
    }
}

type Answer = Result<Evaluated, String>;

/// Works out one body.
fn evaluate(_: BodyId, recipe: &Recipe) -> Answer {
    let solid = recipe.0.solid()?;
    let mesh = solid.to_mesh();
    check_triangles(mesh.triangles.len()).map_err(|e| e.to_string())?;
    if !is_watertight(&mesh) {
        return Err("The shape is too small or too far away to stay closed.".into());
    }
    Ok(Evaluated {
        bounds: Bounds::of(mesh.triangles.iter().flatten().copied()),
        edges: Edges::of(&mesh),
        volume: solid.volume(),
        area: mesh.area(),
        mesh,
    })
}

/// What the scene knows about one body.
struct Entry {
    /// What the newest answer was worked out from.
    recipe: Recipe,
    /// The last good result, which may be older than `recipe` when that one failed.
    good: Option<Arc<Evaluated>>,
    /// Why `recipe` could not be worked out.
    error: Option<String>,
}

/// Bodies being worked out on a thread. Dropping the job tells the thread to stop, and
/// its answer is never seen.
struct EvalJob {
    recipes: HashMap<BodyId, Recipe>,
    progress: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    rx: Receiver<Vec<(BodyId, Answer)>>,
}

impl EvalJob {
    fn start(
        recipes: HashMap<BodyId, Recipe>,
        work: impl Fn(BodyId, &Recipe) -> Answer + Send + 'static,
    ) -> Self {
        let progress = Arc::new(AtomicU32::new(0f32.to_bits()));
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        let (todo, done, stopped) = (recipes.clone(), progress.clone(), stop.clone());
        std::thread::spawn(move || {
            let count = todo.len() as f32;
            let mut answers = Vec::with_capacity(todo.len());
            for (i, (id, recipe)) in todo.iter().enumerate() {
                if stopped.load(Ordering::Relaxed) {
                    return;
                }
                answers.push((*id, work(*id, recipe)));
                done.store(((i + 1) as f32 / count).to_bits(), Ordering::Relaxed);
            }
            // No one is listening when a newer edit has taken over.
            let _ = tx.send(answers);
        });
        Self {
            recipes,
            progress,
            stop,
            rx,
        }
    }
}

impl EvalJob {
    /// The same job, told to stop after the shape it is at.
    fn stopped(self) -> Self {
        self.stop.store(true, Ordering::Relaxed);
        self
    }

    /// Whether its thread is still at work, for a job whose answer nobody wants.
    fn is_running(&self) -> bool {
        matches!(self.rx.try_recv(), Err(TryRecvError::Empty))
    }
}

impl Drop for EvalJob {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// The finished meshes of a design.
#[derive(Default)]
pub struct Scene {
    entries: HashMap<BodyId, Entry>,
    job: Option<EvalJob>,
    /// Jobs that a newer edit made useless, whose threads may still be at a shape.
    leaving: Vec<EvalJob>,
    /// Whether an edit waits for one of them, so that quick edits of a large shape don't
    /// start a thread each.
    waiting: bool,
    /// The document's revision when it was last compared with the entries.
    seen: Option<u64>,
    version: u64,
}

impl Scene {
    /// Takes in finished work and starts on whatever `doc` changed since. Quick enough
    /// for every frame.
    pub fn update(&mut self, doc: &DesignDoc) {
        self.update_with(doc, evaluate);
    }

    fn update_with(
        &mut self,
        doc: &DesignDoc,
        work: impl Fn(BodyId, &Recipe) -> Answer + Send + 'static,
    ) {
        self.poll();
        self.leaving.retain(EvalJob::is_running);
        if !self.waiting && self.seen == Some(doc.revision()) {
            return;
        }
        self.seen = Some(doc.revision());
        let design = doc.design();
        let had = self.entries.len();
        self.entries.retain(|id, _| design.body(*id).is_some());
        if self.entries.len() != had {
            self.version += 1;
        }
        let changed: HashMap<BodyId, Recipe> = design
            .bodies
            .iter()
            .map(|b| (b.id, Recipe(b.clone())))
            .filter(|(id, recipe)| self.entries.get(id).is_none_or(|e| e.recipe != *recipe))
            .collect();
        // The running job is already doing exactly this (a colour changed, say).
        if self.job.as_ref().is_some_and(|j| j.recipes == changed) {
            self.waiting = false;
            return;
        }
        let waited = std::mem::take(&mut self.waiting);
        if changed.is_empty() {
            self.leaving.extend(self.job.take().map(EvalJob::stopped));
            return;
        }
        if waited || !self.leaving.is_empty() {
            // The running job's shapes are out of date, but newer than those shown.
            if let Some(job) = &mut self.job {
                job.recipes.retain(|id, _| changed.contains_key(id));
            }
            self.waiting = self.job.is_some() || self.leaving.len() > 1;
            if self.waiting {
                return;
            }
        }
        self.leaving.extend(self.job.take().map(EvalJob::stopped));
        self.job = Some(EvalJob::start(changed, work));
    }

    /// Takes in the running job's answer if it is ready.
    fn poll(&mut self) {
        let Some(job) = &self.job else { return };
        let answers = match job.rx.try_recv() {
            Ok(answers) => answers,
            Err(TryRecvError::Empty) => return,
            // The thread broke down. Its bodies are marked, so it is not tried again
            // until they change.
            Err(TryRecvError::Disconnected) => job
                .recipes
                .keys()
                .map(|id| (*id, Err("The shape could not be worked out.".into())))
                .collect(),
        };
        let Some(mut job) = self.job.take() else {
            return;
        };
        for (id, answer) in answers {
            let Some(recipe) = job.recipes.remove(&id) else {
                continue;
            };
            let last_good = self.entries.remove(&id).and_then(|e| e.good);
            let (good, error) = match answer {
                Ok(done) => (Some(Arc::new(done)), None),
                Err(why) => (last_good, Some(why)),
            };
            self.entries.insert(
                id,
                Entry {
                    recipe,
                    good,
                    error,
                },
            );
        }
        self.version += 1;
    }

    /// The bodies that can be seen, with their shapes: those of the active plate that are
    /// not hidden and have been worked out.
    pub fn shown<'a>(
        &'a self,
        design: &'a Design,
    ) -> impl Iterator<Item = (&'a Body, &'a Evaluated)> {
        design
            .bodies
            .iter()
            .filter(|b| b.visible && b.plate == design.active_plate)
            .filter_map(|b| Some((b, self.body(b.id)?)))
    }

    /// The body's last good shape, if it has had one.
    pub fn body(&self, id: BodyId) -> Option<&Evaluated> {
        self.entries.get(&id)?.good.as_deref()
    }

    /// The solids that can be seen and that `wanted` says yes to, for checking elsewhere.
    pub fn subjects(&self, design: &Design, wanted: impl Fn(&Body) -> bool) -> Vec<Subject> {
        self.shown(design)
            .filter(|(body, _)| !body.hole && wanted(body))
            .filter_map(|(body, _)| {
                Some(Subject {
                    id: body.id,
                    name: body.title().into(),
                    shape: self.entries.get(&body.id)?.good.clone()?,
                })
            })
            .collect()
    }

    /// The body's painted places, where they are on its last good shape.
    pub fn paint(&self, body: &Body) -> Vec<Paint> {
        let made_from = self.entries.get(&body.id).map_or(body, |e| &e.recipe.0);
        made_from.place_paint(&body.paint)
    }

    /// Why the body's newest shape could not be worked out, if it could not.
    pub fn error(&self, id: BodyId) -> Option<&str> {
        self.entries.get(&id)?.error.as_deref()
    }

    /// Updates as the app does each frame, until nothing is running.
    #[cfg(test)]
    pub fn settle(&mut self, doc: &DesignDoc) {
        use std::time::{Duration, Instant};
        let start = Instant::now();
        loop {
            self.update(doc);
            if self.progress().is_none() {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(20), "still working");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// How much of the running job is done, from 0 to 1; `None` when nothing is running.
    pub fn progress(&self) -> Option<f32> {
        let done = |j: &EvalJob| f32::from_bits(j.progress.load(Ordering::Relaxed));
        let running = self.job.as_ref().map(done);
        running.or(self.waiting.then_some(0.0))
    }

    /// Whether everything in `doc` has been worked out, or found impossible.
    pub fn is_current(&self, doc: &DesignDoc) -> bool {
        self.job.is_none() && !self.waiting && self.seen == Some(doc.revision())
    }

    /// Goes up whenever any finished shape changes, for telling when to redraw.
    pub fn version(&self) -> u64 {
        self.version
    }
}

#[cfg(test)]
mod tests {
    use super::super::body::BodyKind;
    use super::super::primitive::Primitive;
    use super::*;
    use crate::geometry::Vec3;
    use std::f64::consts::PI;

    fn settle(scene: &mut Scene, doc: &DesignDoc) {
        scene.settle(doc);
    }

    fn cube(side: f32) -> Primitive {
        Primitive::Box {
            x: side,
            y: side,
            z: side,
        }
    }

    fn with_body(shape: Primitive) -> (DesignDoc, BodyId) {
        let mut doc = DesignDoc::default();
        let id = doc.edit(|d| d.add_primitive(shape)).expect("valid");
        (doc, id)
    }

    #[test]
    fn test_every_primitive_has_the_right_volume_and_bounds() {
        let square = 2.0 * 10.0 * 10.0;
        let hexagon = 1.5 * 3f64.sqrt() * 100.0;
        let shapes = [
            (
                Primitive::Box {
                    x: 20.0,
                    y: 10.0,
                    z: 5.0,
                },
                1000.0,
            ),
            (
                Primitive::Cylinder {
                    radius: 10.0,
                    height: 5.0,
                    sides: 128,
                },
                PI * 500.0,
            ),
            (
                Primitive::Cone {
                    bottom: 10.0,
                    top: 5.0,
                    height: 12.0,
                },
                PI * 12.0 / 3.0 * (100.0 + 50.0 + 25.0),
            ),
            (
                Primitive::Cone {
                    bottom: 10.0,
                    top: 0.0,
                    height: 12.0,
                },
                PI * 400.0,
            ),
            (
                Primitive::Cone {
                    bottom: 0.0,
                    top: 10.0,
                    height: 12.0,
                },
                PI * 400.0,
            ),
            (Primitive::Sphere { radius: 10.0 }, PI * 4000.0 / 3.0),
            (
                Primitive::Tube {
                    outer: 10.0,
                    inner: 8.0,
                    height: 5.0,
                },
                PI * 36.0 * 5.0,
            ),
            (
                Primitive::Torus {
                    outer: 20.0,
                    tube: 4.0,
                },
                2.0 * PI * PI * 16.0 * 16.0,
            ),
            (
                Primitive::Wedge {
                    x: 20.0,
                    y: 10.0,
                    z: 5.0,
                },
                500.0,
            ),
            (
                Primitive::Prism {
                    radius: 10.0,
                    sides: 6,
                    height: 5.0,
                },
                hexagon * 5.0,
            ),
            (
                Primitive::Pyramid {
                    radius: 10.0,
                    sides: 4,
                    height: 9.0,
                },
                square * 3.0,
            ),
        ];
        for (shape, volume) in shapes {
            let (doc, id) = with_body(shape);
            let mut scene = Scene::default();
            settle(&mut scene, &doc);
            assert_eq!(scene.error(id), None, "{shape:?}");
            let done = scene.body(id).expect("a finished shape");
            assert!(is_watertight(&done.mesh), "{shape:?}");
            // Flat sides standing in for circles lose a little.
            assert!(
                (done.volume - volume).abs() < 0.01 * volume,
                "{shape:?}: {} instead of {volume}",
                done.volume
            );
            let (size, want) = (done.bounds.size(), shape.size());
            assert!((size.z - want.z).abs() < 1e-3, "{shape:?}: {size:?}");
            assert!(done.bounds.min.z.abs() < 1e-3, "{shape:?} is off the plate");
            // A six-sided prism is narrower one way than from corner to corner.
            assert!(
                (size.x - want.x).abs() < 0.01 * want.x,
                "{shape:?}: {size:?}"
            );
            assert!(size.y <= want.y + 1e-3 && size.y > 0.85 * want.y);
        }
    }

    #[test]
    fn test_new_shapes_stand_on_the_plate_at_their_size() {
        for shape in Primitive::DEFAULTS {
            let (doc, id) = with_body(shape);
            let mut scene = Scene::default();
            settle(&mut scene, &doc);
            let bounds = scene.body(id).expect("a finished shape").bounds;
            assert!(bounds.min.z.abs() < 1e-3, "{shape:?}");
            assert!((bounds.size().z - shape.size().z).abs() < 1e-3, "{shape:?}");
        }
    }

    #[test]
    fn test_bodies_are_turned_then_placed() {
        let (mut doc, id) = with_body(Primitive::Box {
            x: 20.0,
            y: 10.0,
            z: 4.0,
        });
        doc.edit(|d| {
            let b = d.body_mut(id).expect("the body");
            b.position = Vec3::new(30.0, -5.0, 7.0);
            b.rotation = Vec3::new(0.0, 90.0, 0.0);
        })
        .expect("valid");
        let mut scene = Scene::default();
        settle(&mut scene, &doc);
        let b = scene.body(id).expect("a finished shape").bounds;
        assert!((b.center() - Vec3::new(30.0, -5.0, 7.0)).length() < 1e-3);
        assert!((b.size() - Vec3::new(4.0, 10.0, 20.0)).length() < 1e-3);
    }

    #[test]
    fn test_only_changed_shapes_are_worked_out_again() {
        let (mut doc, a) = with_body(cube(10.0));
        let b = doc.edit(|d| d.add_primitive(cube(5.0))).expect("valid");
        let mut scene = Scene::default();
        settle(&mut scene, &doc);
        let version = scene.version();
        // A name and a colour need no work.
        doc.edit(|d| {
            let body = d.body_mut(a).expect("the body");
            body.name = "Base".into();
            body.colour = [1, 2, 3];
        })
        .expect("valid");
        scene.update(&doc);
        assert!(scene.progress().is_none());
        assert_eq!(scene.version(), version);
        // Moving one body works out just that one.
        doc.edit(|d| d.body_mut(b).expect("the body").position.x = 40.0)
            .expect("valid");
        scene.update(&doc);
        let job = scene.job.as_ref().expect("a job");
        assert_eq!(job.recipes.keys().collect::<Vec<_>>(), [&b]);
        settle(&mut scene, &doc);
        assert_ne!(scene.version(), version);
        // Deleting one drops its shape.
        doc.edit(|d| d.bodies.retain(|x| x.id != b)).expect("valid");
        settle(&mut scene, &doc);
        assert!(scene.body(b).is_none() && scene.body(a).is_some());
    }

    #[test]
    fn test_a_superseded_job_never_installs_its_result() {
        let (mut doc, id) = with_body(cube(10.0));
        let mut scene = Scene::default();
        // The first job is held until the test lets it go.
        let (go, gate) = mpsc::channel::<()>();
        let (started_tx, started) = mpsc::channel();
        let (finished_tx, finished) = mpsc::channel();
        scene.update_with(&doc, move |id, recipe| {
            let _ = started_tx.send(());
            let _ = gate.recv();
            let answer = evaluate(id, recipe);
            let _ = finished_tx.send(());
            answer
        });
        assert!(scene.progress().is_some());
        started.recv().expect("the first job starts");
        // The app keeps drawing meanwhile: updating does not wait for the job.
        scene.update(&doc);
        assert!(scene.body(id).is_none());

        doc.edit(|d| d.body_mut(id).expect("the body").kind = BodyKind::Primitive(cube(4.0)))
            .expect("valid");
        settle(&mut scene, &doc);
        assert_eq!(scene.body(id).map(|b| b.volume.round()), Some(64.0));
        let version = scene.version();
        go.send(()).expect("the first job is waiting");
        finished.recv().expect("the first job finishes");
        settle(&mut scene, &doc);
        assert_eq!(scene.body(id).map(|b| b.volume.round()), Some(64.0));
        assert_eq!(scene.version(), version);
    }

    #[test]
    fn test_a_failure_keeps_the_last_good_shape() {
        let (mut doc, id) = with_body(cube(10.0));
        let mut scene = Scene::default();
        settle(&mut scene, &doc);
        doc.edit(|d| d.body_mut(id).expect("the body").position.x = 5.0)
            .expect("valid");
        scene.update_with(&doc, |_, _| Err("No.".into()));
        settle(&mut scene, &doc);
        assert_eq!(scene.error(id), Some("No."));
        assert_eq!(scene.body(id).map(|b| b.volume.round()), Some(1000.0));
        // The next good answer clears the error.
        doc.edit(|d| d.body_mut(id).expect("the body").position.x = 6.0)
            .expect("valid");
        settle(&mut scene, &doc);
        assert_eq!(scene.error(id), None);
    }

    /// Far out, neighbouring corners of a tiny shape land on the same numbers.
    #[test]
    fn test_a_tiny_shape_far_away_stays_closed() {
        let (mut doc, id) = with_body(Primitive::Cylinder {
            radius: 0.01,
            height: 5.0,
            sides: 256,
        });
        doc.edit(|d| d.body_mut(id).expect("the body").position.x = 99_000.0)
            .expect("valid");
        let mut scene = Scene::default();
        settle(&mut scene, &doc);
        assert_eq!(scene.error(id), None);
        assert!(scene.body(id).is_some_and(|b| b.volume > 0.0));
    }

    #[test]
    fn test_a_broken_thread_is_reported_once() {
        let (doc, id) = with_body(cube(10.0));
        let mut scene = Scene::default();
        scene.update_with(&doc, |_, _| panic!("on purpose"));
        settle(&mut scene, &doc);
        assert!(scene.error(id).is_some() && scene.body(id).is_none());
        scene.update(&doc);
        assert!(scene.progress().is_none());
    }

    #[test]
    fn test_quick_edits_of_a_slow_shape_do_not_pile_up() {
        use std::sync::atomic::AtomicUsize;
        let (mut doc, id) = with_body(cube(10.0));
        let mut scene = Scene::default();
        let (now, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let slow = || {
            let (now, most) = (now.clone(), most.clone());
            move |id, recipe: &Recipe| {
                most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(30));
                now.fetch_sub(1, Ordering::SeqCst);
                evaluate(id, recipe)
            }
        };
        let mut seen = 0;
        for i in 1..=100 {
            doc.edit(|d| d.body_mut(id).expect("the body").position.x = i as f32)
                .expect("valid");
            scene.update_with(&doc, slow());
            assert!(scene.progress().is_some() && !scene.is_current(&doc));
            std::thread::sleep(std::time::Duration::from_millis(3));
            seen = seen.max(scene.version());
        }
        assert!(most.load(Ordering::SeqCst) <= 2);
        assert!(seen > 2, "it is seen to change meanwhile");
        while scene.progress().is_some() {
            scene.update_with(&doc, slow());
        }
        assert!(scene.is_current(&doc));
        let middle = scene.body(id).expect("a shape").bounds.center();
        assert!((middle.x - 100.0).abs() < 1e-3);
        // Taking edits back leaves nothing to wait for.
        for _ in 0..5 {
            for x in [50.0, 100.0] {
                doc.edit(|d| d.body_mut(id).expect("the body").position.x = x)
                    .expect("valid");
                scene.update_with(&doc, slow());
            }
        }
        assert!(scene.is_current(&doc));
        assert!(most.load(Ordering::SeqCst) <= 2);
    }
}

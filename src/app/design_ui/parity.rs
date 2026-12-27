//! The acceptance scenarios PA1 to PA7 of docs/DESIGN_PARITY_SPEC.md, done with the same
//! operations as the buttons, keys and fields.

use super::commands::Command;
use super::drawing::tests::{draw, draw_next, let_go_of_a_pocket};
use super::several::tests::{select_all, Card, Whole};
use super::tests::{finish_slice, work_out};
use super::*;
use crate::design::kernel::{is_watertight, Kernel, RustManifold};
use crate::design::parts::{flat_sorts, Part, Sort, SORTS};
use crate::design::pieces::Piece;
use crate::design::relief::{tests::picture, Relief, Settings};
use crate::design::sketch::{Sketch, Vec2};
use crate::project;
use crate::settings_registry::Value;
use std::f64::consts::PI;

fn app_with(tab: DesignTab) -> GcodeCraftApp {
    let mut app = GcodeCraftApp::for_tests();
    app.mode = Mode::Design;
    app.design = tab;
    app
}

fn sort(id: &str) -> &'static Sort {
    let mut sorts = SORTS.iter().copied();
    sorts.find(|s| s.id == id).expect("a part")
}

fn part(tab: &DesignTab, at: usize) -> &Part {
    match &tab.doc.design().bodies[at].kind {
        BodyKind::Part(part) => part,
        _ => panic!("no part"),
    }
}

fn solid(tab: &DesignTab, at: usize) -> RustManifold {
    let mesh = tab.doc.design().bodies[at].placed_mesh();
    assert!(is_watertight(&mesh));
    RustManifold::from_mesh(&mesh).expect("a solid")
}

/// Moves a body up or down, so that its bottom is this high.
fn put(body: &mut Body, bottom: f32) {
    body.position.z += bottom - body.bounds().min.z;
}

/// Joins or intersects what is selected, as the app does it.
fn group(tab: &mut DesignTab, op: GroupOp) {
    tab.group_selected(op);
    let start = std::time::Instant::now();
    while tab.grouping.is_some() {
        assert_eq!(tab.take_group(), None);
        assert!(start.elapsed().as_secs() < 20, "still working");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(tab.doc.design().bodies.len(), 1);
}

/// Sends the design and slices it.
fn slice(app: &mut GcodeCraftApp) {
    work_out(app);
    assert!(app.send_design(false), "{}", app.status);
    app.start_slice();
    finish_slice(app);
    assert!(app.slice_is_current(), "{}", app.status);
}

/// How near to the middle of the whole each layer prints, with the height of its top.
fn nearest_to_middle(app: &GcodeCraftApp) -> Vec<(f32, f32)> {
    let layers = &app.sliced.as_ref().expect("a slice").result.layers;
    let points = || layers.iter().flat_map(|l| &l.paths).flat_map(|p| &p.points);
    let ends = |v: fn(&crate::geometry::Point2) -> f32| {
        let low = points().map(v).fold(f32::MAX, f32::min);
        (low + points().map(v).fold(f32::MIN, f32::max)) / 2.0
    };
    let middle = Vec2::new(ends(|p| p.x).into(), ends(|p| p.y).into());
    let near = |ends: &[crate::geometry::Point2]| {
        let [a, b] = [ends[0], ends[1]].map(|p| Vec2::new(p.x.into(), p.y.into()) - middle);
        let along = b - a;
        let share = -a.dot(along) / along.dot(along).max(1e-12);
        (a + along * share.clamp(0.0, 1.0)).length() as f32
    };
    let layer = |l: &crate::slicer::Layer| {
        let ends = l.paths.iter().flat_map(|p| p.points.windows(2));
        (l.z, ends.map(near).fold(f32::MAX, f32::min))
    };
    layers.iter().map(layer).collect()
}

#[test]
fn test_pa1_a_plate_with_round_corners_and_a_pocket() {
    let mut tab = DesignTab::default();
    draw_next(&mut tab, "Rectangle", 5.0);
    let said = draw(&mut tab, false, (-30.0, -20.0), (30.0, 20.0));
    assert_eq!(said.as_deref(), Some("Rectangle added to the design."));
    let mut card = Card::new(tab);
    card.write("Corner radius", "4");
    card.enter();
    let mut tab = card.tab;
    draw_next(&mut tab, "Circle", 2.0);
    let said = draw(&mut tab, true, (-5.0, -5.0), (5.0, 5.0));
    assert_eq!(said.as_deref(), Some("Circle cut out of Rectangle."));
    assert_eq!(tab.doc.design().bodies.len(), 1);
    let expected = (2400.0 - (4.0 - PI) * 16.0) * 5.0 - 25.0 * PI * 2.0;
    let volume = solid(&tab, 0).volume();
    assert!(
        (volume / expected - 1.0).abs() < 5e-3,
        "{volume} {expected}"
    );

    let mut app = app_with(tab);
    slice(&mut app);
    assert_eq!(app.objects.len(), 1);
    let layers = nearest_to_middle(&app);
    assert!(layers.len() > 20);
    for (z, near) in layers {
        // The floor of the pocket is 3 mm up.
        match z < 3.05 {
            true if z > 2.95 => assert!(near < 0.5, "a floor at {z}: {near}"),
            true => {}
            false => assert!(near > 4.8, "open at {z}: {near}"),
        }
    }
}

/// What Prepare knows about an object stays when a pocket is drawn on it.
#[test]
fn test_the_first_pocket_keeps_what_prepare_set() {
    use crate::design::notes::Anchor;
    let mut app = app_with(DesignTab::default());
    app.add_shape(Primitive::DEFAULTS[0]);
    let corner = app.design.doc.design().bodies[0].bounds().max;
    app.design.change(|d| {
        let on = Anchor::on(&d.bodies[0], corner);
        d.add_note(on, "here")
    });
    app.design.settle();
    work_out(&mut app);
    assert!(app.send_design(false), "{}", app.status);
    let walls = Value::Count(7);
    assert!(app.objects[0].overrides.set("walls", walls));
    app.objects[0].extruder = 1;
    for (x, count) in [(0.0, 2), (5.0, 3)] {
        draw_next(&mut app.design, "Circle", 2.0);
        let said = draw(&mut app.design, true, (x, 0.0), (x + 3.0, 3.0));
        assert_eq!(said.as_deref(), Some("Circle cut out of Box."));
        let design = app.design.doc.design();
        let BodyKind::Group(group) = &design.bodies[0].kind else {
            panic!("a group");
        };
        assert_eq!(group.members().len(), count);
        let (_, at) = design.note_place(&design.notes[0]).expect("a place");
        assert!((at - corner).length() < 1e-3, "the note stays there");
        work_out(&mut app);
        assert!(app.send_design(false), "{}", app.status);
        assert_eq!(app.objects.len(), 1);
        assert_eq!(app.objects[0].overrides.get("walls"), Some(walls));
        assert_eq!(app.objects[0].extruder, 1);
    }
}

/// What Prepare knows about shapes stays when they are grouped.
#[test]
fn test_grouping_keeps_what_prepare_set() {
    let mut app = app_with(DesignTab::default());
    app.add_shape(Primitive::DEFAULTS[0]);
    app.add_shape(Primitive::DEFAULTS[1]);
    work_out(&mut app);
    assert!(app.send_design(false), "{}", app.status);
    let (seven, three) = (Value::Count(7), Value::Count(3));
    assert!(app.objects[0].overrides.set("walls", seven));
    app.mode = Mode::Design;
    select_all(&mut app.design);
    group(&mut app.design, GroupOp::Join);
    for _ in 0..2 {
        work_out(&mut app);
        assert!(app.send_design(false), "{}", app.status);
        assert_eq!(app.objects.len(), 1);
        assert_eq!(app.objects[0].overrides.get("walls"), Some(seven));
        assert!(!app.status.contains("different settings"));
    }
    // The first one's are used, and that is said.
    app.mode = Mode::Design;
    app.run_command(&Command::Undo);
    work_out(&mut app);
    assert!(app.send_design(false), "{}", app.status);
    assert!(app.objects[0].overrides.set("walls", seven));
    assert!(app.objects[1].overrides.set("walls", three));
    app.mode = Mode::Design;
    app.run_command(&Command::Redo);
    work_out(&mut app);
    assert!(app.send_design(false), "{}", app.status);
    assert_eq!(app.objects[0].overrides.get("walls"), Some(seven));
    assert!(app.status.contains("different settings"), "{}", app.status);
}

/// It also stays when a group is taken apart, or made and merged at once.
#[test]
fn test_ungrouping_and_merging_keep_what_prepare_set() {
    let mut app = app_with(DesignTab::default());
    app.add_shape(Primitive::DEFAULTS[0]);
    app.add_shape(Primitive::DEFAULTS[1]);
    select_all(&mut app.design);
    group(&mut app.design, GroupOp::Join);
    work_out(&mut app);
    assert!(app.send_design(false), "{}", app.status);
    let seven = Value::Count(7);
    assert!(app.objects[0].overrides.set("walls", seven));
    app.mode = Mode::Design;
    select_all(&mut app.design);
    app.run_command(&Command::Ungroup);
    work_out(&mut app);
    assert!(app.send_design(false), "{}", app.status);
    assert_eq!(app.objects.len(), 2);
    for object in &app.objects {
        assert_eq!(object.overrides.get("walls"), Some(seven));
    }
    app.mode = Mode::Design;
    select_all(&mut app.design);
    group(&mut app.design, GroupOp::Join);
    app.run_command(&Command::Merge);
    let merged = &app.design.doc.design().bodies[0].kind;
    assert!(matches!(merged, BodyKind::Mesh(_)));
    work_out(&mut app);
    assert!(app.send_design(false), "{}", app.status);
    assert_eq!(app.objects.len(), 1);
    assert_eq!(app.objects[0].overrides.get("walls"), Some(seven));
}

#[test]
fn test_a_pocket_is_finished_on_another_page_too() {
    let mut app = app_with(DesignTab::default());
    app.add_shape(Primitive::DEFAULTS[0]);
    let mut whole = Whole::new(app.design);
    whole.app.mode = Mode::Prepare;
    let_go_of_a_pocket(&mut whole.app.design);
    assert!(whole.app.design.is_drawing_waiting());
    let start = std::time::Instant::now();
    while whole.app.design.is_drawing_waiting() {
        whole.frame(Vec::new());
        assert!(start.elapsed().as_secs() < 20, "still waiting");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let body = &whole.app.design.doc.design().bodies[0];
    assert!(matches!(body.kind, BodyKind::Group(_)), "it was cut");
}

#[test]
fn test_pa2_a_sprocket_for_a_chain_from_the_list_is_kept() {
    // One of them is not what a new sprocket has.
    for bore in [5.0, 8.0] {
        keep_a_sprocket(bore);
    }
}

fn keep_a_sprocket(bore: f64) {
    let mut tab = DesignTab::default();
    tab.add_part(sort("sprocket")).expect("a sprocket");
    let chain = sort("sprocket").presets.iter();
    let chain = chain.clone().find(|p| p.name.starts_with("ANSI 25"));
    tab.change(|d| {
        let BodyKind::Part(part) = &d.bodies[0].kind else {
            panic!("a part");
        };
        let mut values = part.values().clone();
        values.take(chain.expect("in the list"));
        d.bodies[0].set_part(values)
    });
    tab.settle();
    let mut card = Card::new(tab);
    for (label, value) in [("Teeth", "24"), ("Bore", &bore.to_string())] {
        card.write(label, value);
        card.enter();
    }
    let app = app_with(card.tab);
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/temp/acceptance-pa2");
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("sprocket.gcodecraft");
    project::save(&path, &app.current_project()).expect("saved");
    let mut app = GcodeCraftApp::for_tests();
    app.apply_project(project::open(&path).expect("opened").project);
    std::fs::remove_dir_all(&dir).expect("the test's own folder");
    let values = part(&app.design, 0).values();
    let kept: Vec<f64> = values.fields().map(|(_, v)| v).collect();
    assert_eq!(kept[..3], [24.0, 6.35, 3.3], "teeth, pitch and roller");
    assert_eq!(kept.last(), Some(&bore), "the bore");
    // The pitch circle of 24 teeth is 48.65 mm wide, and the teeth reach a little beyond it.
    let wide = part(&app.design, 0).size().x;
    assert!((49.0..53.0).contains(&wide), "{wide}");
}

#[test]
fn test_pa3_two_lines_of_bold_text_on_a_plate() {
    // Any computer has the built-in font, and most have one of these.
    let known = ["Liberation Sans", "DejaVu Sans", "Noto Sans", "Arial"];
    let installed = crate::design::fonts::families();
    let found = known.iter().filter(|f| installed.iter().any(|i| i == *f));
    for family in [""].iter().chain(found) {
        let mut tab = DesignTab::default();
        tab.add_shape(Primitive::DEFAULTS[0]).expect("a plate");
        tab.add_part(sort("text")).expect("a text");
        tab.change(|d| {
            d.bodies[0].resize(Vec3::new(80.0, 60.0, 3.0));
            put(&mut d.bodies[0], 0.0);
            let BodyKind::Part(part) = &d.bodies[1].kind else {
                panic!("a part");
            };
            let mut values = part.values().clone();
            values.set_text("Bo\nAd");
            values.set_family(family);
            values.set("bold", 1.0);
            d.bodies[1].set_part(values).expect("a text");
            // A little into the plate.
            put(&mut d.bodies[1], 2.5);
        });
        select_all(&mut tab);
        group(&mut tab, GroupOp::Join);
        let whole = solid(&tab, 0);
        // B has two holes, and o, A and d have one each.
        let top = f64::from(tab.doc.design().bodies[0].bounds().max.z);
        let outlines = whole.section((3.0 + top) / 2.0).outlines();
        assert_eq!(outlines.len(), 4 + 5, "{family}");
        let mut app = app_with(tab);
        slice(&mut app);
        assert_eq!(app.objects.len(), 1);
        assert!(app.objects[0].split().len() <= 1, "one piece: {family}");
        let highest = app.sliced.as_ref().expect("a slice").result.layers.last();
        let highest = highest.expect("a layer");
        assert!((f64::from(highest.z) - top).abs() < 0.21 && !highest.paths.is_empty());
    }
}

#[test]
fn test_pa4_one_height_for_three_shapes_and_copies_on_another_plate() {
    let mut tab = DesignTab::default();
    for (label, height) in [("Rectangle", 5.0), ("Circle", 8.0), ("Triangle", 11.0)] {
        let flat = flat_sorts().find(|s| s.label == label).expect("a shape");
        tab.add_part(flat).expect("a part");
        tab.change(|d| {
            let body = d.bodies.last_mut().expect("one");
            let BodyKind::Part(part) = &body.kind else {
                panic!("a part");
            };
            let mut values = part.values().clone();
            values.set("height", height);
            body.set_part(values)
        });
        tab.settle();
    }
    select_all(&mut tab);
    let mut card = Card::new(tab);
    card.write("Height", "6.5");
    card.enter();
    let mut app = app_with(card.tab);
    app.run_command(&Command::Copy);
    app.design.change(|d| d.active_plate = d.add_plate());
    app.design.settle();
    app.run_command(&Command::Paste);
    let design = app.design.doc.design();
    let heights = design.bodies.iter().map(|b| b.bounds().size().z);
    assert!(heights.clone().all(|h| (h - 6.5).abs() < 1e-3));
    assert_eq!(heights.count(), 6);
    let on = move |i: usize| {
        design
            .bodies
            .iter()
            .filter(move |b| b.plate == design.plates[i].id)
    };
    assert_eq!((on(0).count(), on(1).count()), (3, 3));
    app.run_command(&Command::Undo);
    let design = app.design.doc.design();
    assert_eq!((design.bodies.len(), design.plates.len()), (3, 2));
}

/// The area inside the outlines of a sketch.
fn area(tab: &DesignTab, sketch: usize) -> f64 {
    let mut design = tab.doc.design().clone();
    let sketch: &Sketch = &design.sketches[sketch];
    let id = sketch.id;
    let body = design.extrude(id, 1.0, false).expect("closed outlines");
    let mesh = design.body(body).expect("a body").placed_mesh();
    RustManifold::from_mesh(&mesh).expect("a solid").volume()
}

#[test]
fn test_pa5_a_dxf_with_a_block_and_an_ellipse_there_and_back() {
    let groups = "0 SECTION, 2 BLOCKS, 0 BLOCK, 2 Plate, 10 0, 20 0, 0 LWPOLYLINE, 70 1, \
                  10 0, 20 0, 10 40, 20 0, 10 40, 20 30, 10 0, 20 30, 0 CIRCLE, 10 10, 20 10, \
                  40 5, 0 ENDBLK, 0 ENDSEC, 0 SECTION, 2 ENTITIES, 0 INSERT, 2 PLATE, 10 5, \
                  20 5, 50 30, 0 ELLIPSE, 10 90, 20 20, 11 20, 21 0, 40 0.5, 41 0, \
                  42 6.283185307179586, 0 ENDSEC, 0 EOF";
    let groups = groups.split(", ").map(|g| g.split_once(' '));
    let lines = groups.map(|g| g.expect("a code and a value"));
    let text: String = lines.map(|(c, v)| format!("{c}\n{v}\n")).collect();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/temp/acceptance-pa5");
    std::fs::create_dir_all(&dir).expect("a folder");
    let path = dir.join("plate.dxf");
    std::fs::write(&path, text).expect("written");
    let imported = import(&[path]);
    std::fs::remove_dir_all(&dir).expect("the test's own folder");
    assert!(imported.problems.is_empty(), "{:?}", imported.problems);
    let [(name, pieces)]: &[(String, Vec<Piece>)] = &imported.drawings[..] else {
        panic!("one drawing");
    };
    let mut tab = DesignTab::default();
    assert_eq!(tab.add_drawing(name, pieces), None);
    let expected = 1200.0 - 25.0 * PI + 200.0 * PI;
    let is_right = |area: f64| assert!((area / expected - 1.0).abs() < 1e-3, "{area}");
    is_right(area(&tab, 0));
    let id = tab.doc.design().sketches[0].id;
    let made = tab.change(|d| d.extrude(id, 8.0, false));
    let made = made.expect("valid").expect("closed outlines");
    tab.settle();
    tab.pick_tool(Tool::Move);
    tab.selection.set(Some(made));
    let before = tab.doc.design().body(made).expect("it").bounds().size();
    let mut app = app_with(tab);
    app.run_command(&Command::Turn(90));
    let after = app
        .design
        .doc
        .design()
        .body(made)
        .expect("it")
        .bounds()
        .size();
    assert!((before.x - after.y).abs() < 1e-2 && (before.y - after.x).abs() < 1e-2);
    work_out(&mut app);
    app.run_command(&Command::OutlineToSketch);
    let sketches = app.design.doc.design().sketches.len();
    is_right(area(&app.design, sketches - 1));
}

#[test]
fn test_pa6_a_photo_as_a_round_relief() {
    let mut app = app_with(DesignTab::default());
    let photo = picture(80, 60, |x, y| (x * 2 + y) as u8);
    let settings = Settings {
        x: 80.0,
        ppi: 25.4,
        ..Settings::default()
    };
    app.add_relief(
        "Photo".into(),
        Relief::of(photo.into(), settings),
        Vec2::default(),
    );
    app.design
        .add_shape(Primitive::DEFAULTS[1])
        .expect("a cylinder");
    app.design.change(|d| {
        d.bodies[1].resize(Vec3::new(50.0, 50.0, 10.0));
        put(&mut d.bodies[1], 0.0);
    });
    select_all(&mut app.design);
    group(&mut app.design, GroupOp::Intersect);
    let relief = solid(&app.design, 0);
    let size = app.design.doc.design().bodies[0].bounds().size();
    assert!((size.x - 50.0).abs() < 0.05 && (size.y - 50.0).abs() < 0.05);
    assert!(size.z < 3.0 && size.z > 1.0, "{size:?}");
    let flat = relief.section(0.1).area();
    assert!((flat / (625.0 * PI) - 1.0).abs() < 5e-3, "round: {flat}");
    // Higher at the left, where the photo is dark.
    let mesh = app.design.doc.design().bodies[0].placed_mesh();
    let top = |side: f32| {
        let corners = mesh.triangles().iter().flatten();
        let there = corners.filter(|p| p.x * side > 15.0);
        there.map(|p| p.z).fold(0.0, f32::max)
    };
    assert!(top(-1.0) > top(1.0) + 0.5, "{} {}", top(-1.0), top(1.0));
    slice(&mut app);
    assert!(app.sliced.as_ref().expect("a slice").result.layers.len() > 5);
}

#[test]
fn test_pa7_print_settings_from_design_and_prepare_are_both_kept() {
    let mut app = app_with(DesignTab::default());
    for shape in [0, 1] {
        app.add_shape(Primitive::DEFAULTS[shape]);
    }
    let infill = Value::Num(40.0);
    app.design.change(|d| {
        d.bodies[1].position.x = 60.0;
        d.bodies[0].print.set("infill_percent", infill)
    });
    app.design.settle();
    work_out(&mut app);
    assert!(app.send_design(false), "{}", app.status);
    let walls = Value::Count(5);
    assert!(app.objects[0].overrides.set("walls", walls));
    // Something else in the design has changed since.
    app.design.change(|d| d.bodies[0].position.y = 10.0);
    work_out(&mut app);
    assert!(app.send_design(false), "{}", app.status);
    let of = |i: usize, key: &str| app.objects[i].overrides.get(key);
    assert_eq!(app.objects.len(), 2);
    assert_eq!(of(0, "infill_percent"), Some(infill));
    assert_eq!(of(0, "walls"), Some(walls));
    assert_eq!((of(1, "infill_percent"), of(1, "walls")), (None, None));
}

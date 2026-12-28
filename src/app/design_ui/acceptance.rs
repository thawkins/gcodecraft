//! The specification's acceptance scenarios A5 to A7. A1 to A4 are tested beside what they
//! are about.

use super::commands::Command;
use super::edges::Treat;
use super::*;
use crate::design::check::clearances;
use crate::design::group::combine;
use crate::design::parts::{Sort, SORTS};
use crate::design::settings::Detail;
use crate::design::units::Units;
use std::sync::atomic::AtomicBool;

fn sort(label: &str) -> &'static Sort {
    let mut sorts = SORTS.iter().copied();
    sorts.find(|s| s.label == label).expect("a part")
}

#[test]
fn test_a5_a_rod_turns_in_its_threaded_hole_and_a_gear_is_made() {
    let mut tab = DesignTab::default();
    tab.add_shape(Primitive::DEFAULTS[0]).expect("a block");
    tab.add_part(sort("Threaded hole")).expect("a hole");
    let bodies = tab.doc.design().bodies.clone();
    let ids: Vec<BodyId> = bodies.iter().map(|b| b.id).collect();
    let made = combine(GroupOp::Join, &bodies).expect("a block with a hole");
    tab.change(|d| d.group(&ids, made)).expect("valid");
    tab.add_part(sort("Threaded rod")).expect("a rod");
    tab.scene.settle(&tab.doc);
    let subjects = tab.scene.subjects(tab.doc.design(), |_| true);
    let found = clearances(&subjects, &AtomicBool::new(false)).expect("two solids");
    let [pair] = &found[..] else {
        panic!("one pair");
    };
    assert_eq!(pair.overlap, 0.0);
    let gap = pair.gap.expect("near each other");
    assert!((0.1..0.3).contains(&gap), "{gap}");

    tab.add_part(sort("Gear")).expect("a gear");
    tab.scene.settle(&tab.doc);
    let gear = tab.selection.ids()[0];
    assert_eq!(tab.scene.error(gear), None);
}

#[test]
fn test_a6_two_plates_are_coloured_arranged_and_exported() {
    let mut tab = DesignTab::default();
    for shape in [0, 1] {
        tab.add_shape(Primitive::DEFAULTS[shape]).expect("valid");
    }
    tab.change(|d| d.bodies[1].colour = [230, 40, 40]);
    tab.scene.settle(&tab.doc);
    let finished = tab.doc.design().bodies.iter();
    let finished = finished.map(|b| (b.id, b.bounds())).collect();
    tab.change(|d| d.arrange(&finished, (220.0, 220.0)));
    tab.change(|d| {
        let first = d.active_plate;
        d.active_plate = d.add_plate();
        d.add_primitive(Primitive::DEFAULTS[3]);
        d.active_plate = first;
    });
    let mut tab = DesignTab::open(tab.to_save());
    assert_eq!(tab.unread(), None);
    let design = tab.doc.design();
    assert_eq!(design.plates.len(), 2);
    assert_ne!(design.bodies[0].plate, design.bodies[2].plate);
    assert_eq!(design.bodies[1].colour, [230, 40, 40]);
    tab.scene.settle(&tab.doc);

    let shapes = io::shapes(&tab.doc, &tab.scene, None).expect("shapes");
    assert_eq!(shapes.len(), 2, "those of the plate on show");
    let filaments = tab.doc.design().filaments(tab.doc.design().active_plate);
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/temp/acceptance-a6");
    std::fs::create_dir_all(&folder).expect("a folder");
    for format in io::Format::ALL {
        let bytes = io::write(format, shapes.clone(), Vec3::default(), &filaments);
        let path = folder.join(format!("a6.{}", format.extension()));
        std::fs::write(&path, bytes.expect("a file")).expect("written");
        let mut back = Design::default();
        let imported = import(&[path]);
        assert!(imported.problems.is_empty(), "{:?}", imported.problems);
        assert!(!back.add_imported(imported).is_empty(), "{format:?}");
    }
    std::fs::remove_dir_all(&folder).expect("the test's own folder");
    let seen = Seen {
        camera: Camera::for_plate(220.0, 220.0),
        rect: egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0)),
        pixels_per_point: 1.0,
    };
    for format in FlatFormat::ALL {
        let written = picture_file::write(format, &shapes, &seen).expect("a picture");
        assert!(!written.is_empty(), "{format:?}");
    }
}

#[test]
fn test_a7_inches_a_fillet_by_name_an_earlier_state_and_less_detail() {
    let mut app = GcodeCraftApp::for_tests();
    app.mode = Mode::Design;
    app.run_command(&Command::Units(Units::Fractions));
    app.follow_design_settings();
    assert_eq!(app.design.grid.units.text(12.7, 2), "1/2 in");

    app.run_command(&Command::Shape(Primitive::DEFAULTS[0]));
    app.run_command(&Command::Treat(Treat::Fillet));
    assert_eq!(app.design.tool, Tool::Edges, "to pick an edge first");
    app.design.pick_first_edge();
    app.run_command(&Command::Treat(Treat::Fillet));
    app.design.scene.settle(&app.design.doc);
    let volume = |app: &GcodeCraftApp| {
        let shapes = io::shapes(&app.design.doc, &app.design.scene, None).expect("shapes");
        assert_eq!(shapes.len(), 1);
        let id = app.design.doc.design().bodies[0].id;
        app.design.scene.body(id).expect("a shape").volume
    };
    let rounded = volume(&app);
    assert!(rounded < 7999.0, "{rounded}");

    let saved = app.design.to_save();
    app.run_command(&Command::LookBack);
    assert!(app.design.is_looking_back(), "{}", app.status);
    app.design.scene.settle(&app.design.doc);
    assert!(
        (volume(&app) - 8000.0).abs() < 1.0,
        "the plain box is exported"
    );
    assert_eq!(app.design.to_save(), saved);
    app.run_command(&Command::LookBack);
    app.design.scene.settle(&app.design.doc);
    assert_eq!(volume(&app), rounded);

    for hidden in 1..=Detail::MOST {
        app.run_command(&Command::LessDetail);
        let level = app.design_settings.detail.level();
        assert_eq!(level, Detail::MOST - hidden);
    }
    app.follow_design_settings();
    assert!(!app.design.shows(Aid::Grid));
}

//! Built-in demo designs, opened with `--design-fixture NAME` to check the Design view.

use super::feature::Feature;
use super::group::{combine, GroupOp};
use super::primitive::Primitive;
use super::{BodyId, Design};
use crate::geometry::Vec3;

/// Adds a fixture's bodies to an empty design.
pub type Build = fn(&mut Design);

/// Every fixture and its name.
const FIXTURES: [(&str, Build); 3] = [("box", one_box), ("bracket", bracket), ("tray", tray)];

/// The fixture with this name, or a message listing the names there are.
pub fn named(name: &str) -> Result<Build, String> {
    let found = FIXTURES.iter().find(|(n, _)| *n == name);
    found.map(|(_, build)| *build).ok_or_else(|| {
        let names = FIXTURES.map(|(n, _)| n).join(", ");
        format!("--design-fixture expects one of: {names}; got \"{name}\"")
    })
}

fn one_box(design: &mut Design) {
    design.add_primitive(Primitive::Box {
        x: 40.0,
        y: 40.0,
        z: 20.0,
    });
}

/// A box with its upright edges rounded, hollowed from the top.
fn tray(design: &mut Design) {
    one_box(design);
    let corners = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)];
    design.bodies[0].features = vec![
        Feature::Fillet {
            radius: 8.0,
            edges: corners.map(|(x, y)| Vec3::new(x, y, 0.0)).to_vec(),
        },
        Feature::Shell {
            wall: 2.0,
            open: vec![Vec3::new(0.0, 0.0, 1.0)],
        },
    ];
}

/// An angle bracket: two plates joined, with three screw holes cut out.
fn bracket(design: &mut Design) {
    let plate = |x, z| Primitive::Box { x, y: 40.0, z };
    let screw = Primitive::Cylinder {
        radius: 2.5,
        height: 20.0,
        sides: 48,
    };
    let sideways = Vec3::new(0.0, 90.0, 0.0);
    let upright = Vec3::default();
    for (shape, position, rotation, hole) in [
        (plate(60.0, 6.0), Vec3::new(0.0, 0.0, 3.0), upright, false),
        (
            plate(6.0, 40.0),
            Vec3::new(-27.0, 0.0, 20.0),
            upright,
            false,
        ),
        (screw, Vec3::new(12.0, -10.0, 3.0), upright, true),
        (screw, Vec3::new(12.0, 10.0, 3.0), upright, true),
        (screw, Vec3::new(-27.0, 0.0, 26.0), sideways, true),
    ] {
        let id = design.add_primitive(shape);
        if let Some(body) = design.body_mut(id) {
            (body.position, body.rotation, body.hole) = (position, rotation, hole);
        }
    }
    let ids: Vec<BodyId> = design.bodies.iter().map(|b| b.id).collect();
    if let Ok(made) = combine(GroupOp::Join, &design.bodies) {
        let group = design.group(&ids, made);
        if let Some(body) = group.and_then(|id| design.body_mut(id)) {
            body.name = "Bracket".into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::scene::Scene;
    use super::super::DesignDoc;
    use super::*;

    #[test]
    fn test_every_fixture_makes_a_valid_design() {
        for (name, _) in FIXTURES {
            let mut doc = DesignDoc::default();
            let build = named(name).expect("a known name");
            doc.edit(build).expect("valid");
            assert_eq!(doc.design().bodies.len(), 1, "{name}");
        }
    }

    #[test]
    fn test_the_bracket_has_its_holes_cut_out() {
        let mut doc = DesignDoc::default();
        doc.edit(bracket).expect("valid");
        let mut scene = Scene::default();
        scene.settle(&doc);
        let done = scene
            .body(doc.design().bodies[0].id)
            .expect("a finished shape");
        // Two plates sharing a corner, less three 5 mm holes through 6 mm.
        let plates = 60.0 * 40.0 * 6.0 + 34.0 * 40.0 * 6.0;
        let hole = 24.0 * 2.5_f64.powi(2) * (std::f64::consts::TAU / 48.0).sin() * 6.0;
        assert!(
            (done.volume - (plates - 3.0 * hole)).abs() < 1.0,
            "{}",
            done.volume
        );
    }

    #[test]
    fn test_an_unknown_name_lists_the_known_ones() {
        let message = named("teapot").expect_err("no such fixture");
        assert!(message.contains("box") && message.contains("teapot"));
    }
}

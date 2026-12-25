//! Sending a design to Prepare: its finished solids as objects on the build plate.

use super::body::Body;
use super::scene::{Evaluated, Scene};
use super::{BodyId, DesignDoc, PlateId};
use crate::model::{Mesh, PlacedObject};
use std::hash::{DefaultHasher, Hash, Hasher};

/// The body that an object on the build plate was made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub plate: PlateId,
    pub body: BodyId,
    /// Differs when the shape does, so that a new shape with as many triangles as the old
    /// one still calls for a new slice. 0 in an object read from a project.
    pub shape: u64,
}

/// What a design plate gives the build plate.
#[derive(Debug)]
pub struct Sent {
    pub objects: Vec<PlacedObject>,
    /// How many of them did not stand on the plate; Prepare sets every object down on it.
    pub lowered: usize,
}

/// Said when shapes are needed that are not finished yet.
pub const NOT_READY: &str = "The design is still being worked out. Try again in a moment.";

/// The visible solids of one plate that `wanted` picks, with their finished shapes.
/// Gives the reason when there are none, or when one is not finished.
pub fn solids<'a>(
    doc: &'a DesignDoc,
    scene: &'a Scene,
    plate: PlateId,
    wanted: impl Fn(&Body) -> bool,
) -> Result<Vec<(&'a Body, &'a Evaluated)>, String> {
    if !scene.is_current(doc) {
        return Err(NOT_READY.into());
    }
    let mut solids = Vec::new();
    for body in &doc.design().bodies {
        if !body.visible || body.hole || body.plate != plate || !wanted(body) {
            continue;
        }
        if let Some(why) = scene.error(body.id) {
            return Err(format!("\"{}\" can't be used: {why}", body.title()));
        }
        let Some(done) = scene.body(body.id) else {
            return Err(format!("\"{}\" has no finished shape.", body.title()));
        };
        solids.push((body, done));
    }
    if solids.is_empty() {
        return Err("There is no visible solid to use.".into());
    }
    Ok(solids)
}

/// The visible solids of one plate as objects, standing where they are in the
/// design. Gives the reason when there are none, or when one is not finished.
pub fn objects(doc: &DesignDoc, scene: &Scene, plate: PlateId) -> Result<Sent, String> {
    let mut sent = Sent {
        objects: Vec::new(),
        lowered: 0,
    };
    for (body, done) in solids(doc, scene, plate, |_| true)? {
        let mut object = PlacedObject::new(body.title(), done.mesh.clone());
        let middle = done.bounds.center();
        (object.x, object.y) = (middle.x, middle.y);
        object.source = Some(Source {
            plate: body.plate,
            body: body.id,
            shape: shape_number(&done.mesh),
        });
        sent.lowered += usize::from(done.bounds.min.z.abs() > 0.01);
        sent.objects.push(object);
    }
    Ok(sent)
}

fn shape_number(mesh: &Mesh) -> u64 {
    let mut hasher = DefaultHasher::new();
    for v in mesh.triangles().iter().flatten() {
        [v.x, v.y, v.z].map(f32::to_bits).hash(&mut hasher);
    }
    hasher.finish()
}

/// Puts sent objects among those on the build plate. Whatever came from the same design
/// plate before is replaced, in its place in the list. A single object keeps the nozzle,
/// settings, height ranges and modifiers it was given in Prepare; pieces it was cut into
/// give way to the whole. Other objects are left alone.
pub fn replace(plate: PlateId, on_plate: &mut Vec<PlacedObject>, sent: Vec<PlacedObject>) {
    let from = |o: &PlacedObject| o.source.filter(|s| s.plate == plate).map(|s| s.body);
    let old = std::mem::take(on_plate);
    let mut sent: Vec<Option<PlacedObject>> = sent.into_iter().map(Some).collect();
    for object in &old {
        let Some(body) = from(object) else {
            on_plate.push(object.clone());
            continue;
        };
        let new = sent
            .iter_mut()
            .find(|s| s.as_ref().and_then(from) == Some(body));
        let Some(mut new) = new.and_then(Option::take) else {
            continue;
        };
        new.extruder = object.extruder;
        if old.iter().filter(|o| from(o) == Some(body)).count() == 1 {
            new.overrides = object.overrides.clone();
            new.ranges = object.ranges.clone();
            new.modifiers = object.modifiers.clone();
        }
        on_plate.push(new);
    }
    on_plate.extend(sent.into_iter().flatten());
}

#[cfg(test)]
mod tests {
    use super::super::primitive::Primitive;
    use super::*;
    use crate::geometry::Vec3;

    fn settled(doc: &DesignDoc) -> Scene {
        let mut scene = Scene::default();
        scene.settle(doc);
        scene
    }

    /// A box and a sphere, apart.
    fn sample() -> DesignDoc {
        let mut doc = DesignDoc::default();
        doc.edit(|d| {
            d.add_primitive(Primitive::DEFAULTS[0]);
            let ball = d.add_primitive(Primitive::DEFAULTS[3]);
            d.body_mut(ball).expect("just added").position.x = 40.0;
        })
        .expect("valid");
        doc
    }

    fn names(objects: &[PlacedObject]) -> Vec<&str> {
        objects.iter().map(|o| o.name.as_str()).collect()
    }

    #[test]
    fn test_solids_stand_where_they_are_in_the_design() {
        let mut doc = sample();
        doc.edit(|d| {
            d.bodies[0].position = Vec3::new(-30.0, 12.0, 25.0);
            d.bodies[0].rotation.z = 30.0;
        })
        .expect("valid");
        let scene = settled(&doc);
        let sent = objects(&doc, &scene, doc.design().active_plate).expect("sent");
        assert_eq!(names(&sent.objects), ["Box", "Sphere"]);
        assert_eq!(sent.lowered, 1);
        for (object, body) in sent.objects.iter().zip(&doc.design().bodies) {
            let (now, was) = (object.world_bounds(), body.bounds());
            assert!((now.center().x - was.center().x).abs() < 1e-3);
            assert!((now.center().y - was.center().y).abs() < 1e-3);
            assert!((now.size() - was.size()).length() < 1e-3);
            assert!(now.min.z.abs() < 1e-3);
        }
    }

    #[test]
    fn test_holes_and_hidden_bodies_stay_behind_and_reasons_are_given() {
        let mut doc = sample();
        let stale = settled(&doc);
        doc.edit(|d| (d.bodies[0].hole, d.bodies[0].name) = (true, "Cut".into()))
            .expect("valid");
        assert!(
            objects(&doc, &stale, doc.design().active_plate).is_err(),
            "not compared yet"
        );
        let scene = settled(&doc);
        let sent = objects(&doc, &scene, doc.design().active_plate).expect("sent");
        assert_eq!(names(&sent.objects), ["Sphere"]);
        doc.edit(|d| d.bodies[1].visible = false).expect("valid");
        let why =
            objects(&doc, &settled(&doc), doc.design().active_plate).expect_err("nothing to send");
        assert!(why.contains("no visible solid"), "{why}");
    }

    #[test]
    fn test_sending_again_replaces_and_keeps_what_was_set_in_prepare() {
        let mut doc = sample();
        let plate = doc.design().active_plate;
        let mut on_plate = vec![PlacedObject::new("own", Primitive::DEFAULTS[0].mesh())];
        let send = |doc: &DesignDoc, on_plate: &mut Vec<PlacedObject>| {
            let sent = objects(doc, &settled(doc), plate).expect("sent");
            replace(plate, on_plate, sent.objects);
        };
        send(&doc, &mut on_plate);
        assert_eq!(names(&on_plate), ["own", "Box", "Sphere"]);
        let shape = on_plate[1].source.expect("a source").shape;
        on_plate[1].extruder = 1;
        on_plate[1].x = 90.0;
        on_plate[1]
            .overrides
            .set("infill_percent", crate::settings_registry::Value::Num(80.0));
        // The box changes shape but keeps its number of triangles; the ball goes; a cone
        // comes.
        doc.edit(|d| {
            d.bodies[0].resize(Vec3::new(5.0, 6.0, 7.0));
            d.bodies.remove(1);
            d.add_primitive(Primitive::DEFAULTS[2]);
        })
        .expect("valid");
        send(&doc, &mut on_plate);
        assert_eq!(names(&on_plate), ["own", "Box", "Cone"]);
        assert_ne!(on_plate[1].source.expect("a source").shape, shape);
        assert_eq!((on_plate[1].extruder, on_plate[1].x), (1, 0.0));
        assert!(!on_plate[1].overrides.is_empty());
        // Pieces give way to the whole.
        let pieces = on_plate[1].cut(3.0, crate::cut::CutKeep::Both);
        assert_eq!(pieces.len(), 2);
        on_plate.splice(1..2, pieces);
        send(&doc, &mut on_plate);
        assert_eq!(names(&on_plate), ["own", "Box", "Cone"]);
    }
}

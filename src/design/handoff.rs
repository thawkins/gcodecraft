//! Sending a design to Prepare: its finished solids as objects on the build plate.

use super::body::{Body, BodyKind, Origin};
use super::group::released;
use super::scene::{Evaluated, Scene};
use super::{BodyId, Design, DesignDoc, PlateId};
use crate::geometry::{Bounds, Vec3};
use crate::model::{Mesh, PlacedObject};
use crate::overrides::Overrides;
use std::collections::HashSet;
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
        object.overrides = body.print.clone();
        object.design_print = body.print.clone();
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

/// The settings of an object that is sent again: those it has in Prepare, with the ones made
/// in the design over them. A setting the design gave it `before` and has no more is gone.
/// Ungrouping hands the settings of a group to its shapes in the same way.
pub fn sent_again(prepare: &Overrides, before: &Overrides, design: &Overrides) -> Overrides {
    let mut settings = prepare.clone();
    before.iter().for_each(|(key, _)| settings.remove(key));
    for (key, value) in design.iter() {
        settings.set(key, value);
    }
    settings
}

/// The middle of a box seen from above, at its bottom.
pub(super) fn foot(b: Bounds) -> Vec3 {
    Vec3::new(b.center().x, b.center().y, b.min.z)
}

/// Every other body that a body was made from: the solids of a group, those of the groups
/// in it, and what each of them came from itself.
pub(super) fn origins(body: &Body) -> Vec<Origin> {
    let mut found = body.origins.clone();
    if let BodyKind::Group(group) = &body.kind {
        let whole = foot(body.bounds());
        for member in group.members().iter().filter(|m| !m.hole) {
            let member = released(member, body, group.scale());
            let by = foot(member.bounds()) - whole;
            let id = member.id;
            found.push(Origin { body: id, by });
            found.extend(
                origins(&member)
                    .into_iter()
                    .map(|o| Origin { by: o.by + by, ..o }),
            );
        }
    }
    let mut seen = HashSet::new();
    found.retain(|o| seen.insert(o.body));
    found
}

/// The bodies a finished shape was made from that `known` picks: the body itself, or else
/// its origins.
fn made_from(body: &Body, known: &impl Fn(BodyId) -> bool) -> Vec<Origin> {
    if known(body.id) {
        let (body, by) = (body.id, Vec3::default());
        return vec![Origin { body, by }];
    }
    let mut found = origins(body);
    found.retain(|o| known(o.body));
    found
}

/// Gives `new` what was set in Prepare on the objects it takes the place of. Height ranges
/// and modifiers are moved along by where each stands in it; those of another body that
/// don't touch it stay behind. Where two settings differ the first wins; whether any did.
fn take_over(new: &mut PlacedObject, from: &[(&PlacedObject, Vec3)]) -> bool {
    let (mut own, mut differ) = (Overrides::default(), false);
    let size = new.world_bounds().size();
    let body = |o: &PlacedObject| o.source.map(|s| s.body);
    for (object, by) in from {
        let same = body(object) == body(new);
        let set = sent_again(
            &object.overrides,
            &object.design_print,
            &Overrides::default(),
        );
        for (key, value) in set.iter() {
            match own.get(key) {
                Some(first) => differ |= first != value,
                None => {
                    own.set(key, value);
                }
            }
        }
        let ranges = object.ranges.iter().cloned().map(|mut range| {
            range.from = (range.from + by.z).max(0.0);
            range.to += by.z;
            range
        });
        let ranges = ranges.filter(|r| r.to > r.from && (same || r.from < size.z));
        new.ranges.extend(ranges);
        let modifiers = object.modifiers.iter().cloned().map(|mut modifier| {
            modifier.at = modifier.at + *by;
            modifier
        });
        new.modifiers.extend(modifiers.filter(|m| {
            let beside = |at: f32, across: f32, size: f32| at.abs() >= (across + size) / 2.0;
            let above = m.at.z >= size.z || m.at.z + m.size.z <= 0.0;
            same || !(above || beside(m.at.x, m.size.x, size.x) || beside(m.at.y, m.size.y, size.y))
        }));
    }
    new.overrides = sent_again(&own, &Overrides::default(), &new.design_print);
    differ
}

/// Puts objects sent from `design` among those on the build plate. Whatever came from the
/// same design plate before is replaced, in its place in the list. An object keeps the
/// nozzle, settings, height ranges and modifiers it was given in Prepare (see `sent_again`),
/// and a new shape takes over those of the shapes it was made from: a group or a merged shape
/// of those in it, and an ungrouped shape of its group. Pieces an object was cut into give
/// way to the whole. Other objects are left alone. Gives the names of new shapes made from some that had
/// different nozzles or settings, where those of the first are used.
pub fn replace(
    plate: PlateId,
    on_plate: &mut Vec<PlacedObject>,
    sent: Vec<PlacedObject>,
    design: &Design,
) -> Vec<String> {
    let from = |o: &PlacedObject| o.source.filter(|s| s.plate == plate).map(|s| s.body);
    let old = std::mem::take(on_plate);
    let known = |id| old.iter().any(|o| from(o) == Some(id));
    let mut sent: Vec<_> = sent
        .into_iter()
        .map(|new| {
            let body = from(&new).and_then(|id| design.body(id));
            let parts = body.map(|b| made_from(b, &known));
            Some((new, parts.unwrap_or_default()))
        })
        .collect();
    let mut differ = Vec::new();
    for object in &old {
        let Some(body) = from(object) else {
            on_plate.push(object.clone());
            continue;
        };
        let was = |id| old.iter().filter(move |o| from(o) == Some(id));
        for new in &mut sent {
            let parts = |(_, parts): &mut (_, Vec<Origin>)| parts.iter().any(|o| o.body == body);
            let Some((mut new, parts)) = new.take_if(parts) else {
                continue;
            };
            let mut nozzles = parts.iter().flat_map(|part| was(part.body));
            new.extruder = nozzles.next().map_or(object.extruder, |o| o.extruder);
            let other_nozzle = nozzles.any(|o| o.extruder != new.extruder);
            // Those that were not cut into pieces.
            let whole = parts.iter().filter(|part| was(part.body).count() == 1);
            let whole: Vec<_> = whole
                .flat_map(|part| was(part.body).map(|o| (o, part.by)))
                .collect();
            if take_over(&mut new, &whole) || (other_nozzle && parts.len() > 1) {
                differ.push(new.name.clone());
            }
            on_plate.push(new);
        }
    }
    on_plate.extend(sent.into_iter().flatten().map(|(new, _)| new));
    differ
}

#[cfg(test)]
mod tests {
    use super::super::primitive::Primitive;
    use super::*;
    use crate::settings_registry::Value;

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
            replace(plate, on_plate, sent.objects, doc.design());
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

    fn own(settings: &[(&str, f32)]) -> Overrides {
        let mut own = Overrides::default();
        for (key, v) in settings {
            let v = match *key {
                "walls" => Value::Count(*v as u32),
                _ => Value::Num(*v),
            };
            assert!(own.set(key, v));
        }
        own
    }

    /// Sends the design, and gives the settings the first object has then.
    fn send(doc: &DesignDoc, on_plate: &mut Vec<PlacedObject>) -> Overrides {
        let plate = doc.design().active_plate;
        let sent = objects(doc, &settled(doc), plate).expect("sent");
        replace(plate, on_plate, sent.objects, doc.design());
        on_plate[0].overrides.clone()
    }

    fn print_with(doc: &mut DesignDoc, settings: &[(&str, f32)]) {
        doc.edit(|d| d.bodies[0].print = own(settings))
            .expect("valid");
    }

    #[test]
    fn test_the_first_sending_carries_the_settings() {
        let mut doc = sample();
        print_with(&mut doc, &[("infill_percent", 40.0)]);
        let mut on_plate = Vec::new();
        assert_eq!(send(&doc, &mut on_plate), own(&[("infill_percent", 40.0)]));
        assert!(on_plate[1].overrides.is_empty(), "the other has none");
    }

    #[test]
    fn test_prepare_settings_stay() {
        let mut doc = sample();
        print_with(&mut doc, &[("infill_percent", 40.0)]);
        let mut on_plate = Vec::new();
        send(&doc, &mut on_plate);
        on_plate[0].overrides.set("walls", Value::Count(5));
        let both = own(&[("infill_percent", 40.0), ("walls", 5.0)]);
        assert_eq!(send(&doc, &mut on_plate), both);
        assert_eq!(send(&doc, &mut on_plate), both, "and once more");
    }

    #[test]
    fn test_design_wins_for_its_own_settings() {
        let mut doc = sample();
        print_with(&mut doc, &[("infill_percent", 40.0)]);
        let mut on_plate = Vec::new();
        send(&doc, &mut on_plate);
        on_plate[0]
            .overrides
            .set("infill_percent", Value::Num(10.0));
        let design = own(&[("infill_percent", 40.0)]);
        assert_eq!(send(&doc, &mut on_plate), design);
        on_plate[0].overrides.remove("infill_percent");
        assert_eq!(send(&doc, &mut on_plate), design);
    }

    #[test]
    fn test_a_setting_removed_in_design_goes() {
        let mut doc = sample();
        print_with(&mut doc, &[("infill_percent", 40.0)]);
        let mut on_plate = Vec::new();
        send(&doc, &mut on_plate);
        on_plate[0].overrides.set("walls", Value::Count(5));
        print_with(&mut doc, &[]);
        assert_eq!(send(&doc, &mut on_plate), own(&[("walls", 5.0)]));
        // One made in Prepare afterwards is Prepare's own.
        on_plate[0]
            .overrides
            .set("infill_percent", Value::Num(10.0));
        let both = own(&[("infill_percent", 10.0), ("walls", 5.0)]);
        assert_eq!(send(&doc, &mut on_plate), both);
    }

    #[test]
    fn test_a_piece_left_of_a_cut_knows_what_design_set() {
        let mut doc = sample();
        print_with(&mut doc, &[("infill_percent", 40.0)]);
        let mut on_plate = Vec::new();
        send(&doc, &mut on_plate);
        for piece in [
            on_plate[0].cut(3.0, crate::cut::CutKeep::Lower).remove(0),
            on_plate[0].split().remove(0),
        ] {
            let mut on_plate = vec![piece];
            let mut doc = doc.clone();
            print_with(&mut doc, &[]);
            assert!(send(&doc, &mut on_plate).is_empty());
        }
    }

    #[test]
    fn test_a_group_uses_its_own_settings() {
        use super::super::group::{combine, GroupOp};
        let mut doc = sample();
        print_with(&mut doc, &[("infill_percent", 40.0)]);
        doc.edit(|d| {
            let made = combine(GroupOp::Join, &d.bodies).expect("a shape");
            let ids: Vec<BodyId> = d.bodies.iter().map(|b| b.id).collect();
            d.group(&ids, made);
        })
        .expect("valid");
        let mut on_plate = Vec::new();
        assert!(send(&doc, &mut on_plate).is_empty(), "not a member's");
        print_with(&mut doc, &[("infill_percent", 20.0)]);
        assert_eq!(send(&doc, &mut on_plate), own(&[("infill_percent", 20.0)]));
        assert_eq!(on_plate.len(), 1);
    }

    /// Groups all shapes of the design.
    fn group_all(doc: &mut DesignDoc) -> BodyId {
        use super::super::group::{combine, GroupOp};
        let grouped = doc.edit(|d| {
            let made = combine(GroupOp::Join, &d.bodies).expect("a shape");
            let ids: Vec<BodyId> = d.bodies.iter().map(|b| b.id).collect();
            d.group(&ids, made).expect("a group")
        });
        grouped.expect("valid")
    }

    #[test]
    fn test_a_new_group_keeps_what_prepare_set_on_its_shapes() {
        let mut doc = sample();
        print_with(&mut doc, &[("infill_percent", 40.0)]);
        let mut on_plate = Vec::new();
        send(&doc, &mut on_plate);
        on_plate[0].overrides.set("walls", Value::Count(7));
        on_plate[1].overrides.set("top_layers", Value::Count(6));
        on_plate.iter_mut().for_each(|o| o.extruder = 1);
        // Grouped twice before it is sent again.
        group_all(&mut doc);
        doc.edit(|d| {
            let cone = d.add_primitive(Primitive::DEFAULTS[2]);
            d.body_mut(cone).expect("just added").position.y = 40.0;
        })
        .expect("valid");
        group_all(&mut doc);
        let settings = send(&doc, &mut on_plate);
        assert_eq!(on_plate.len(), 1);
        assert_eq!(on_plate[0].extruder, 1);
        assert_eq!(settings.get("walls"), Some(Value::Count(7)));
        assert_eq!(settings.get("top_layers"), Some(Value::Count(6)));
        assert_eq!(settings.get("infill_percent"), None, "the design's own");
        assert_eq!(send(&doc, &mut on_plate), settings, "and once more");
    }

    #[test]
    fn test_ranges_and_modifiers_stay_at_their_shape_in_a_group() {
        use crate::modifier::{Modifier, ModifierKind, ModifierShape};
        use crate::overrides::HeightRange;
        let mut doc = sample();
        doc.edit(|d| d.bodies[1].position.z += 12.0).expect("valid");
        let mut on_plate = Vec::new();
        send(&doc, &mut on_plate);
        let size = on_plate[1].world_bounds().size();
        let (kind, shape) = (ModifierKind::Infill, ModifierShape::Box);
        let modifier = Modifier::around_middle(kind, shape, size);
        on_plate[1].modifiers.push(modifier.clone());
        on_plate[1].ranges.push(HeightRange {
            from: 2.0,
            to: 5.0,
            overrides: own(&[("walls", 5.0)]),
        });
        let was = doc.design().bodies[1].bounds();
        let id = group_all(&mut doc);
        doc.edit(|d| d.body_mut(id).expect("a group").position.x += 25.0)
            .expect("valid");
        send(&doc, &mut on_plate);
        let object = &on_plate[0];
        let (from, to) = (object.ranges[0].from, object.ranges[0].to);
        assert!((from - 14.0).abs() < 1e-3 && (to - 17.0).abs() < 1e-3);
        let at = object.modifiers[0].at;
        assert!((at.x + object.x - was.center().x - 25.0).abs() < 1e-3);
        assert!((at.y + object.y - was.center().y).abs() < 1e-3);
        assert!((at.z - modifier.at.z - 12.0).abs() < 1e-3);
    }

    #[test]
    fn test_the_first_shape_wins_where_the_settings_of_a_group_differ() {
        let mut doc = sample();
        let mut on_plate = Vec::new();
        send(&doc, &mut on_plate);
        on_plate[0].overrides.set("walls", Value::Count(7));
        on_plate[1].overrides.set("walls", Value::Count(3));
        group_all(&mut doc);
        let plate = doc.design().active_plate;
        let sent = objects(&doc, &settled(&doc), plate).expect("sent");
        let differ = replace(plate, &mut on_plate, sent.objects, doc.design());
        assert_eq!(differ, ["Group"]);
        let walls = on_plate[0].overrides.get("walls");
        assert_eq!(walls, Some(Value::Count(7)));
        let sent = objects(&doc, &settled(&doc), plate).expect("sent");
        let differ = replace(plate, &mut on_plate, sent.objects, doc.design());
        assert!(differ.is_empty(), "said once");
    }

    /// What a project gives back that is saved and opened.
    fn reopened(doc: &DesignDoc) -> DesignDoc {
        use super::super::file::{from_json, to_json};
        let mut back = DesignDoc::default();
        let design = from_json(&to_json(doc.design())).expect("a design");
        back.edit(|d| *d = design).expect("valid");
        back
    }

    #[test]
    fn test_ungrouped_shapes_keep_what_prepare_set_on_their_group() {
        use crate::modifier::{Modifier, ModifierKind, ModifierShape};
        use crate::overrides::HeightRange;
        let mut doc = sample();
        doc.edit(|d| d.bodies[1].position.z += 12.0).expect("valid");
        let ball = doc.design().bodies[1].bounds();
        let id = group_all(&mut doc);
        let mut on_plate = vec![PlacedObject::new("own", Primitive::DEFAULTS[0].mesh())];
        send(&doc, &mut on_plate);
        let group = &mut on_plate[1];
        group.extruder = 1;
        group.overrides.set("walls", Value::Count(7));
        let (kind, shape) = (ModifierKind::Infill, ModifierShape::Box);
        let mut modifier = Modifier::around_middle(kind, shape, Vec3::new(8.0, 8.0, 8.0));
        let middle = ball.center();
        modifier.at = Vec3::new(middle.x - group.x, middle.y - group.y, ball.min.z + 3.0);
        group.modifiers.push(modifier);
        group.ranges.push(HeightRange {
            from: ball.max.z - 2.0,
            to: ball.max.z - 1.0,
            overrides: own(&[("walls", 5.0)]),
        });
        doc.edit(|d| d.ungroup(id)).expect("valid");
        doc.edit(|d| d.bodies[1].position.y += 50.0).expect("valid");
        doc = reopened(&doc);
        for _ in 0..2 {
            send(&doc, &mut on_plate);
            assert_eq!(names(&on_plate), ["own", "Box", "Sphere"]);
            for object in &on_plate[1..] {
                assert_eq!(object.extruder, 1);
                assert_eq!(object.overrides, own(&[("walls", 7.0)]));
            }
            // Only the ball is where these are.
            let [_, cube, ball] = &on_plate[..] else {
                panic!("three objects");
            };
            assert!(cube.ranges.is_empty() && cube.modifiers.is_empty());
            let height = ball.world_bounds().size().z;
            assert!((ball.ranges[0].from - height + 2.0).abs() < 1e-3);
            let at = ball.modifiers[0].at;
            assert!((at - Vec3::new(0.0, 0.0, 3.0)).length() < 1e-3, "{at:?}");
        }
    }

    #[test]
    fn test_shapes_grouped_and_merged_at_once_keep_what_prepare_set() {
        let mut doc = sample();
        let mut on_plate = Vec::new();
        send(&doc, &mut on_plate);
        on_plate[0].overrides.set("walls", Value::Count(7));
        on_plate[1].overrides.set("top_layers", Value::Count(6));
        on_plate.iter_mut().for_each(|o| o.extruder = 1);
        let id = group_all(&mut doc);
        doc.edit(|d| d.bake(id)).expect("valid");
        doc = reopened(&doc);
        for _ in 0..2 {
            let settings = send(&doc, &mut on_plate);
            assert_eq!((on_plate.len(), on_plate[0].extruder), (1, 1));
            assert_eq!(settings.get("walls"), Some(Value::Count(7)));
            assert_eq!(settings.get("top_layers"), Some(Value::Count(6)));
        }
    }

    #[test]
    fn test_a_group_taken_apart_and_made_again_keeps_what_prepare_set() {
        let mut doc = sample();
        let id = group_all(&mut doc);
        let mut on_plate = Vec::new();
        send(&doc, &mut on_plate);
        on_plate[0].overrides.set("walls", Value::Count(7));
        on_plate[0].ranges.push(crate::overrides::HeightRange {
            from: 1.0,
            to: 2.0,
            overrides: own(&[("walls", 5.0)]),
        });
        doc.edit(|d| d.ungroup(id)).expect("valid");
        let id = group_all(&mut doc);
        doc.edit(|d| d.bake(id)).expect("valid");
        assert_eq!(send(&doc, &mut on_plate), own(&[("walls", 7.0)]));
        assert_eq!((on_plate.len(), on_plate[0].ranges.len()), (1, 1));
    }

    #[test]
    fn test_a_copy_of_an_ungrouped_shape_starts_anew() {
        let mut doc = sample();
        let id = group_all(&mut doc);
        let mut on_plate = Vec::new();
        send(&doc, &mut on_plate);
        on_plate[0].overrides.set("walls", Value::Count(7));
        doc.edit(|d| {
            let parts = d.ungroup(id).expect("its parts");
            d.duplicate(&parts[..1]);
            let copied = d.copy(&parts[..1]);
            d.paste(&copied, None);
        })
        .expect("valid");
        send(&doc, &mut on_plate);
        let set: Vec<bool> = on_plate.iter().map(|o| !o.overrides.is_empty()).collect();
        assert_eq!(set, [true, true, false, false]);
    }
}

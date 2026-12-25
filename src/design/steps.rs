//! Names for undo steps, told from how the design differs before and after one.

use super::body::{Body, BodyKind};
use super::feature::Feature;
use super::group::GroupOp;
use super::sketch::Sketch;
use super::Design;
use std::cmp::Ordering;

/// What a change did, such as "Moved Box" or "Grouped 3 objects".
pub fn describe(before: &Design, after: &Design) -> String {
    let missing_from = |from: &Design, bodies: &Design| -> Vec<Body> {
        let bodies = bodies.bodies.iter();
        bodies
            .filter(|b| from.body(b.id).is_none())
            .cloned()
            .collect()
    };
    let (added, removed) = (missing_from(before, after), missing_from(after, before));
    let holds = |group: &Body, part: &Body| {
        let mut found = false;
        group.each(0, &mut |b, _| found |= b.id == part.id);
        found
    };
    match (added.as_slice(), removed.as_slice()) {
        ([], []) => changes(before, after),
        (sides @ [side, ..], [part]) if holds(side, part) && is_cut(side, before) => {
            let verb = if sides.len() > 1 { "Split" } else { "Cut" };
            format!("{verb} {}", part.title())
        }
        ([group], parts) if parts.iter().any(|p| holds(group, p)) => {
            let verb = match &group.kind {
                BodyKind::Group(g) if g.op == GroupOp::Intersect => "Intersected",
                BodyKind::Group(g) if matches!(g.op, GroupOp::Array(_)) => "Repeated",
                BodyKind::Group(_) if is_cut(group, before) => "Punched",
                BodyKind::Group(g) if g.op == GroupOp::Hull => "Wrapped",
                BodyKind::Group(g) if g.op == GroupOp::Adapter => "Connected",
                BodyKind::Group(g) if matches!(g.op, GroupOp::Simplify(_)) => "Simplified",
                BodyKind::Group(g) if matches!(g.op, GroupOp::Offset(_)) => "Offset",
                BodyKind::Group(g) if matches!(g.op, GroupOp::Stretch(_)) => "Stretched",
                BodyKind::Primitive(_)
                | BodyKind::Mesh(_)
                | BodyKind::Sketch(_)
                | BodyKind::Part(_)
                | BodyKind::Relief(_)
                | BodyKind::Group(_) => "Grouped",
            };
            format!("{verb} {}", all(parts))
        }
        (parts, groups) if parts.iter().any(|p| groups.iter().any(|g| holds(g, p))) => {
            format!("Ungrouped {}", all(groups))
        }
        (new, []) => format!("Added {}", all(new)),
        ([], gone) => format!("Deleted {}", all(gone)),
        ([_], gone) => format!("Replaced {}", all(gone)),
        (_, _) => "Changed the design".into(),
    }
}

/// Whether a new group was cut: it has a hole that was not in the design before.
fn is_cut(group: &Body, before: &Design) -> bool {
    match &group.kind {
        BodyKind::Group(g) => {
            let new = |m: &Body| m.hole && before.body(m.id).is_none();
            g.op == GroupOp::Join && g.members().iter().any(new)
        }
        BodyKind::Primitive(_)
        | BodyKind::Mesh(_)
        | BodyKind::Sketch(_)
        | BodyKind::Part(_)
        | BodyKind::Relief(_) => false,
    }
}

/// The name of one body, or how many there are.
fn all(bodies: &[Body]) -> String {
    match bodies {
        [one] => one.title().into(),
        several => format!("{} objects", several.len()),
    }
}

/// Names a change to bodies that are in the design before and after it.
fn changes(before: &Design, after: &Design) -> String {
    let mut changed = Vec::new();
    let mut verbs = Vec::new();
    for now in &after.bodies {
        let Some(was) = before.body(now.id).filter(|was| *was != now) else {
            continue;
        };
        changed.push(now.clone());
        verbs.push(verb(was, now));
    }
    match verbs.split_first() {
        None if before.plates != after.plates => {
            let verb = match after.plates.len().cmp(&before.plates.len()) {
                Ordering::Greater => "Added",
                Ordering::Less => "Removed",
                Ordering::Equal => "Renamed",
            };
            format!("{verb} a plate")
        }
        None if before.workplane != after.workplane => "Moved the workplane".into(),
        None if before.marks != after.marks => {
            let (was, now) = (before.marks.len(), after.marks.len());
            let verb = match now.cmp(&was) {
                Ordering::Greater => "Added",
                Ordering::Less => "Deleted",
                Ordering::Equal => "Moved",
            };
            format!("{verb} a guide")
        }
        None if before.notes != after.notes => {
            let verb = match after.notes.len().cmp(&before.notes.len()) {
                Ordering::Greater => "Added",
                Ordering::Less => "Deleted",
                Ordering::Equal => "Changed",
            };
            format!("{verb} a note")
        }
        None if before.sketches != after.sketches => {
            let new = |s: &&Sketch| before.sketches.iter().all(|was| was != *s);
            let gone = |s: &&Sketch| after.sketches.iter().all(|now| now.id != s.id);
            let changed = after.sketches.iter().find(new);
            match (before.sketches.iter().find(gone), changed) {
                (Some(gone), _) if gone.solid.is_some() => format!("Put away {}", gone.name),
                (None, Some(now)) if now.solid.is_some() => format!("Opened {}", now.name),
                (Some(gone), _) => format!("Deleted {}", gone.name),
                (None, Some(now)) => format!("Drew in {}", now.name),
                (None, None) => "Changed the sketches".into(),
            }
        }
        None if before.filaments != after.filaments => "Chose a filament".into(),
        None if before.bundles != after.bundles => "Renamed a bundle".into(),
        None if before.bodies != after.bodies => "Changed the order".into(),
        None => "Changed the design".into(),
        Some((first, rest)) if rest.iter().all(|v| v == first) => {
            format!("{first} {}", all(&changed))
        }
        Some(_) => format!("Changed {}", all(&changed)),
    }
}

/// What happened to one body.
fn verb(was: &Body, now: &Body) -> &'static str {
    let merged = matches!(was.kind, BodyKind::Group(_)) && matches!(now.kind, BodyKind::Mesh(_));
    // Each of these explains the change only when nothing else is different.
    let with = |change: &dyn Fn(&mut Body)| {
        let mut body = was.clone();
        change(&mut body);
        body == *now
    };
    let sketch = |b: &Body| match &b.kind {
        BodyKind::Sketch(solid) => Some(solid.sketch().clone()),
        BodyKind::Primitive(_)
        | BodyKind::Mesh(_)
        | BodyKind::Group(_)
        | BodyKind::Part(_)
        | BodyKind::Relief(_) => None,
    };
    let redrawn = sketch(was) != sketch(now);
    let to_plate = |b: &mut Body| {
        b.position = now.position;
        b.each_mut(&mut |part| part.plate = now.plate);
    };
    if merged {
        "Merged"
    } else if redrawn {
        "Reshaped"
    } else if with(&|b| b.position = now.position) {
        "Moved"
    } else if with(&to_plate) {
        "Moved to another plate:"
    } else if with(&|b| (b.rotation, b.position) = (now.rotation, now.position)) {
        "Turned"
    } else if with(&|b| b.pivot = now.pivot) {
        "Moved the pivot of"
    } else if was
        .pattern()
        .zip(now.pattern())
        .is_some_and(|(a, b)| a.count() != b.count())
    {
        "Changed"
    } else if with(&|b| b.features = now.features.clone()) {
        match now.features.len().cmp(&was.features.len()) {
            Ordering::Greater => match now.features.last() {
                Some(Feature::Fillet { .. }) => "Rounded",
                Some(Feature::Chamfer { .. }) => "Bevelled",
                Some(Feature::Delete { .. }) => "Deleted a face of",
                Some(Feature::Shell { .. }) | None => "Hollowed",
            },
            Ordering::Less => "Removed a feature of",
            Ordering::Equal => "Changed a feature of",
        }
    } else if with(&|b| (b.kind, b.position) = (now.kind.clone(), now.position)) {
        "Sized"
    } else if with(&|b| b.bundle = now.bundle) {
        match now.bundle {
            Some(_) => "Bundled",
            None => "Unbundled",
        }
    } else if with(&|b| b.name = now.name.clone()) {
        "Renamed"
    } else if with(&|b| b.paint = now.paint.clone()) {
        "Painted"
    } else if with(&|b| (b.colour, b.paint) = (now.colour, now.paint.clone())) {
        "Coloured"
    } else if with(&|b| b.hole = now.hole) {
        if now.hole {
            "Made a hole of"
        } else {
            "Made a solid of"
        }
    } else if with(&|b| b.print = now.print.clone()) {
        "Changed the print settings of"
    } else if with(&|b| b.visible = now.visible) {
        if now.visible {
            "Showed"
        } else {
            "Hid"
        }
    } else if with(&|b| b.locked = now.locked) {
        if now.locked {
            "Locked"
        } else {
            "Unlocked"
        }
    } else {
        "Changed"
    }
}

#[cfg(test)]
mod tests {
    use super::super::group::combine;
    use super::super::primitive::Primitive;
    use super::super::BodyId;
    use super::*;

    /// Applies a change and names it.
    fn name(design: &mut Design, change: impl FnOnce(&mut Design)) -> String {
        let before = design.clone();
        change(design);
        describe(&before, design)
    }

    fn body(design: &mut Design, id: BodyId) -> &mut Body {
        design.body_mut(id).expect("the body")
    }

    type Change = fn(&mut Body);

    #[test]
    fn test_steps_are_named_after_what_they_did() {
        let mut d = Design::default();
        let mut ids = Vec::new();
        let add = |d: &mut Design, ids: &mut Vec<BodyId>| {
            ids.push(d.add_primitive(Primitive::DEFAULTS[0]));
        };
        assert_eq!(name(&mut d, |d| add(d, &mut ids)), "Added Box");
        let two = name(&mut d, |d| {
            add(d, &mut ids);
            add(d, &mut ids);
        });
        assert_eq!(two, "Added 2 objects");
        let id = ids[0];
        let steps: [(&str, Change); 11] = [
            ("Moved Box", |b| b.position.x = 5.0),
            ("Turned Box", |b| b.rotation.z = 5.0),
            ("Sized Box", |b| b.resize(b.kind.size() * 2.0)),
            ("Renamed Base", |b| b.name = "Base".into()),
            ("Coloured Base", |b| b.colour = [0, 0, 0]),
            ("Made a hole of Base", |b| b.hole = true),
            ("Made a solid of Base", |b| b.hole = false),
            ("Hid Base", |b| b.visible = false),
            ("Showed Base", |b| b.visible = true),
            ("Locked Base", |b| b.locked = true),
            ("Changed Base", |b| {
                (b.locked, b.colour) = (false, [9, 9, 9])
            }),
        ];
        for (want, change) in steps {
            assert_eq!(name(&mut d, |d| change(body(d, id))), want);
        }
        let all_moved = name(&mut d, |d| {
            d.bodies.iter_mut().for_each(|b| b.position.y = 9.0)
        });
        assert_eq!(all_moved, "Moved 3 objects");
        for (op, want) in [
            (GroupOp::Join, "Grouped 3 objects"),
            (GroupOp::Intersect, "Intersected 3 objects"),
        ] {
            let mut d = d.clone();
            let made = combine(op, &d.bodies).expect("a shape");
            let grouped = name(&mut d, |d| {
                d.group(&ids, made);
            });
            assert_eq!(grouped, want);
            let group = d.bodies[0].id;
            let mut merged = d.clone();
            let title = d.bodies[0].title().to_string();
            let merge = name(&mut merged, |d| d.bake(group));
            assert_eq!(merge, format!("Merged {title}"));
            let apart = name(&mut d, |d| {
                d.ungroup(group);
            });
            assert_eq!(apart, format!("Ungrouped {title}"));
        }
        assert_eq!(name(&mut d, |d| d.bodies.clear()), "Deleted 3 objects");
    }
}

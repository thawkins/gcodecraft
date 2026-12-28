//! Notes: short texts pinned to a place on a plate or to a body, which they follow.

use super::body::Body;
use super::primitive::{within, MAX_SIZE_MM};
use super::{BodyId, Design, NoteId, PlateId};
use crate::geometry::Vec3;
use crate::model::rotation_undone;

/// The most letters a note can have.
pub const MAX_LETTERS: usize = 200;

/// One note.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: NoteId,
    pub anchor: Anchor,
    pub text: String,
}

/// What a note is pinned to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Place {
        plate: PlateId,
        at: Vec3,
    },
    Body {
        id: BodyId,
        /// The place on the body as shares of half its size, before it is turned. So it
        /// stays when the body is moved, turned or sized.
        at: Vec3,
    },
}

impl Anchor {
    /// Pins to the place of a body that is at `point` now.
    pub fn on(body: &Body, point: Vec3) -> Self {
        let back = rotation_undone(body.rotation, Vec3::default());
        let (at, half) = ((point - body.position).turned(back), body.kind.size() * 0.5);
        Self::Body {
            id: body.id,
            at: Vec3::new(at.x / half.x, at.y / half.y, at.z / half.z),
        }
    }

    /// Brings its numbers into their allowed ranges.
    fn clamp(&mut self) {
        let (at, most) = match self {
            Self::Place { at, .. } => (at, MAX_SIZE_MM),
            Self::Body { at, .. } => (at, 2.0),
        };
        let number = |v: f32| within(v, -most, most, 0.0);
        *at = Vec3::new(number(at.x), number(at.y), number(at.z));
    }
}

/// Where a share of half a body's size is on the plate.
fn place_on(body: &Body, at: Vec3) -> Vec3 {
    let half = body.kind.size() * 0.5;
    let from_middle = Vec3::new(at.x * half.x, at.y * half.y, at.z * half.z);
    from_middle.turned(body.rotation) + body.position
}

impl Design {
    /// Adds a note.
    pub fn add_note(&mut self, anchor: Anchor, text: &str) -> NoteId {
        let id = NoteId(self.take_id());
        self.notes.push(Note {
            id,
            anchor,
            text: text.into(),
        });
        id
    }

    /// The plate a note is on, and its place there.
    pub fn note_place(&self, note: &Note) -> Option<(PlateId, Vec3)> {
        match note.anchor {
            Anchor::Place { plate, at } => Some((plate, at)),
            Anchor::Body { id, at } => {
                let body = self.body(id)?;
                Some((body.plate, place_on(body, at)))
            }
        }
    }

    /// Pins the notes of these bodies to another one, where they are now.
    pub(super) fn hand_notes_over(&mut self, from: &[BodyId], to: &Body) {
        let mut notes = std::mem::take(&mut self.notes);
        for note in &mut notes {
            let is_theirs = matches!(note.anchor, Anchor::Body { id, .. } if from.contains(&id));
            if let Some((_, at)) = self.note_place(note).filter(|_| is_theirs) {
                note.anchor = Anchor::on(to, at);
            }
        }
        self.notes = notes;
    }

    /// Pins notes to what their bodies became since `before`: a group that holds the body
    /// now, or the nearest of the bodies that came out of a group. The notes of deleted
    /// bodies go with them.
    pub(super) fn tidy_notes(&mut self, before: &Self) {
        let mut notes = std::mem::take(&mut self.notes);
        notes.retain_mut(|note| {
            note.anchor.clamp();
            if note.text.chars().count() > MAX_LETTERS {
                note.text = note.text.chars().take(MAX_LETTERS).collect();
            }
            let Anchor::Body { id, at } = note.anchor else {
                return true;
            };
            if self.body(id).is_some() {
                return true;
            }
            let Some(was) = before.body(id) else {
                return false;
            };
            let point = place_on(was, at);
            let mut own = Vec::new();
            was.each(0, &mut |b, _| own.push(b.id));
            let far = |b: &Body| {
                let (low, high) = (b.bounds().min, b.bounds().max);
                let past = |v: f32, low: f32, high: f32| (low - v).max(v - high).max(0.0);
                Vec3::new(
                    past(point.x, low.x, high.x),
                    past(point.y, low.y, high.y),
                    past(point.z, low.z, high.z),
                )
                .length()
            };
            let heirs = self.bodies.iter().filter(|b| {
                let mut found = false;
                b.each(0, &mut |part, _| found |= own.contains(&part.id));
                found
            });
            let heir = heirs.min_by(|a, b| far(a).total_cmp(&far(b)));
            match heir {
                Some(heir) => {
                    note.anchor = Anchor::on(heir, point);
                    true
                }
                None => false,
            }
        });
        self.notes = notes;
    }
}

#[cfg(test)]
mod tests {
    use super::super::group::{combine, GroupOp};
    use super::super::primitive::Primitive;
    use super::super::{file, DesignDoc};
    use super::*;

    fn place(doc: &DesignDoc) -> Vec3 {
        let design = doc.design();
        design.note_place(&design.notes[0]).expect("a place").1
    }

    /// A box of 20 mm with a note on its top, right of the middle.
    fn noted() -> (DesignDoc, BodyId) {
        let mut doc = DesignDoc::default();
        let id = doc.edit(|d| {
            let id = d.add_primitive(Primitive::DEFAULTS[0]);
            let body = d.body_mut(id).expect("the box");
            body.resize(Vec3::new(20.0, 20.0, 20.0));
            body.position = Vec3::new(0.0, 0.0, 10.0);
            let anchor = Anchor::on(body, Vec3::new(5.0, 0.0, 20.0));
            d.add_note(anchor, "Glue here");
            id
        });
        (doc, id.expect("valid"))
    }

    #[test]
    fn test_a_note_follows_its_body() {
        let (mut doc, id) = noted();
        assert!((place(&doc) - Vec3::new(5.0, 0.0, 20.0)).length() < 1e-4);
        doc.edit(|d| {
            let body = d.body_mut(id).expect("the box");
            body.resize(Vec3::new(40.0, 20.0, 20.0));
            body.rotation = Vec3::new(0.0, 0.0, 90.0);
            body.position = Vec3::new(100.0, 0.0, 10.0);
        })
        .expect("valid");
        assert!((place(&doc) - Vec3::new(100.0, 10.0, 20.0)).length() < 1e-3);
        doc.edit(|d| d.bodies.clear()).expect("valid");
        assert!(doc.design().notes.is_empty());
    }

    #[test]
    fn test_a_note_stays_in_its_place_through_grouping() {
        let (mut doc, id) = noted();
        let group = doc.edit(|d| {
            let other = d.add_primitive(Primitive::DEFAULTS[0]);
            d.body_mut(other).expect("a box").position = Vec3::new(60.0, 0.0, 10.0);
            let made = combine(GroupOp::Join, &d.bodies).expect("a shape");
            d.group(&[id, other], made).expect("a group")
        });
        let group = group.expect("valid");
        let pinned = |doc: &DesignDoc| match doc.design().notes[0].anchor {
            Anchor::Body { id, .. } => id,
            Anchor::Place { .. } => panic!("not on a body"),
        };
        assert_eq!(pinned(&doc), group);
        assert!((place(&doc) - Vec3::new(5.0, 0.0, 20.0)).length() < 1e-3);
        doc.edit(|d| d.ungroup(group)).expect("valid");
        assert_eq!(pinned(&doc), id);
        assert!((place(&doc) - Vec3::new(5.0, 0.0, 20.0)).length() < 1e-3);
    }

    #[test]
    fn test_notes_come_back_from_the_file() {
        let (mut doc, _) = noted();
        doc.edit(|d| {
            let plate = d.active_plate;
            let at = Vec3::new(1.5, -2.0, 0.0);
            d.add_note(Anchor::Place { plate, at }, "For \"Tim\"\nnext week");
        })
        .expect("valid");
        let saved = file::to_json(doc.design());
        let opened = file::from_json(&saved).expect("its own file");
        assert_eq!(opened.notes, doc.design().notes);
        let mut wrong = saved.clone();
        wrong["notes"][0]["body"] = "b999".into();
        assert!(file::from_json(&wrong).is_err());
    }
}

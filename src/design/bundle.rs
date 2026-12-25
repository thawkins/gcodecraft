//! Bundles: bodies that belong together without being joined, and the order of the bodies.
//!
//! The bodies of a bundle stay in the design's list, next to each other, and each names
//! the bundle it is in. They keep their own colour and shape, and holes among them don't
//! cut.

use super::body::Body;
use super::{BodyId, BundleId, Design};
use std::collections::HashMap;

/// A name for bodies that belong together.
#[derive(Clone, Debug, PartialEq)]
pub struct Bundle {
    pub id: BundleId,
    pub name: String,
}

impl Bundle {
    /// Its name, or what it is when it has none.
    pub fn title(&self) -> &str {
        match self.name.trim() {
            "" => "Bundle",
            name => name,
        }
    }
}

impl Design {
    /// Puts these bodies in a new bundle, taking them out of those they were in, and
    /// returns its id; `None` when there are fewer than two.
    pub fn bundle(&mut self, ids: &[BodyId]) -> Option<BundleId> {
        if ids.iter().filter(|id| self.body(**id).is_some()).count() < 2 {
            return None;
        }
        let id = self.new_bundle("Bundle".into());
        let bodies = self.bodies.iter_mut();
        bodies
            .filter(|b| ids.contains(&b.id))
            .for_each(|b| b.bundle = Some(id));
        self.tidy_bundles();
        Some(id)
    }

    pub(super) fn new_bundle(&mut self, name: String) -> BundleId {
        let id = BundleId(self.take_id());
        self.bundles.push(Bundle { id, name });
        id
    }

    /// Takes a bundle apart. Its bodies stay as they are.
    pub fn unbundle(&mut self, id: BundleId) {
        let bodies = self.bodies.iter_mut();
        bodies
            .filter(|b| b.bundle == Some(id))
            .for_each(|b| b.bundle = None);
        self.tidy_bundles();
    }

    /// The bodies in a bundle, in order.
    pub fn bundled(&self, id: BundleId) -> Vec<BodyId> {
        let bodies = self.bodies.iter();
        bodies
            .filter(|b| b.bundle == Some(id))
            .map(|b| b.id)
            .collect()
    }

    /// What belongs together with a body: all of its bundle, or just itself.
    pub fn together_with(&self, id: BodyId) -> Vec<BodyId> {
        let bundle = self.body(id).and_then(|b| b.bundle);
        bundle.map_or(vec![id], |bundle| self.bundled(bundle))
    }

    /// The bundles that are in this list with all of their bodies.
    pub fn whole_bundles(&self, ids: &[BodyId]) -> Vec<BundleId> {
        let whole = |b: &&Bundle| self.bundled(b.id).iter().all(|id| ids.contains(id));
        self.bundles.iter().filter(whole).map(|b| b.id).collect()
    }

    /// Adds copies of these bodies in the same places and returns their ids. Copies of a
    /// whole bundle are a new bundle; a copy of a part of one joins it.
    pub fn duplicate(&mut self, ids: &[BodyId]) -> Vec<BodyId> {
        let mut bundles = HashMap::new();
        for old in self.whole_bundles(ids) {
            let name = self.bundles.iter().find(|b| b.id == old).map(|b| &b.name);
            let name = name.cloned().unwrap_or_default();
            bundles.insert(old, self.new_bundle(name));
        }
        let mut copies = Vec::new();
        for id in ids {
            let Some(mut copy) = self.body(*id).cloned() else {
                continue;
            };
            copy.each_mut(&mut |b| {
                b.id = BodyId(self.take_id());
                b.origins.clear();
            });
            copy.bundle = copy.bundle.map(|b| *bundles.get(&b).unwrap_or(&b));
            copies.push(copy.id);
            self.bodies.push(copy);
        }
        copies
    }

    /// Moves bodies to just before another one in the list, or to its end. Part of a
    /// bundle stays within the bundle, and nothing else goes into one: it ends up behind.
    pub fn reorder(&mut self, ids: &[BodyId], before: Option<BodyId>) {
        if before.is_some_and(|b| ids.contains(&b)) {
            return;
        }
        let whole = self.whole_bundles(ids);
        let bundle_of = |id: BodyId| self.body(id).and_then(|b| b.bundle);
        let part_of = ids.iter().find_map(|id| bundle_of(*id));
        if let Some(bundle) = part_of.filter(|b| !whole.contains(b)) {
            let all = self.bundled(bundle);
            let last = all.last().and_then(|last| self.after(*last));
            let inside = before.is_some_and(|b| all.contains(&b));
            if !inside && before != last {
                return;
            }
        }
        let bodies = std::mem::take(&mut self.bodies).into_iter();
        let (moving, mut rest): (Vec<Body>, Vec<Body>) = bodies.partition(|b| ids.contains(&b.id));
        let at = before.and_then(|id| rest.iter().position(|b| b.id == id));
        let at = at.unwrap_or(rest.len());
        rest.splice(at..at, moving);
        self.bodies = rest;
        self.tidy_bundles();
    }

    /// The body behind this one in the list.
    pub fn after(&self, id: BodyId) -> Option<BodyId> {
        let at = self.bodies.iter().position(|b| b.id == id)?;
        Some(self.bodies.get(at + 1)?.id)
    }

    /// Drops bundles that hold nothing, and puts the bodies of the others next to each
    /// other, where the first one is.
    pub(super) fn tidy_bundles(&mut self) {
        let mut first = HashMap::new();
        for (i, body) in self.bodies.iter().enumerate() {
            if let Some(bundle) = body.bundle {
                first.entry(bundle).or_insert(i);
            }
        }
        self.bundles.retain(|b| first.contains_key(&b.id));
        let mut bodies: Vec<(usize, Body)> = std::mem::take(&mut self.bodies)
            .into_iter()
            .enumerate()
            .collect();
        bodies.sort_by_key(|(i, b)| b.bundle.map_or(*i, |bundle| first[&bundle]));
        self.bodies = bodies.into_iter().map(|(_, b)| b).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::super::primitive::Primitive;
    use super::*;

    /// Five shapes, of which the second and the fourth are in a bundle.
    fn five() -> (Design, [BodyId; 5], BundleId) {
        let mut d = Design::default();
        let ids = [0, 1, 2, 3, 4].map(|i| d.add_primitive(Primitive::DEFAULTS[i]));
        let bundle = d.bundle(&[ids[3], ids[1]]).expect("a bundle");
        (d, ids, bundle)
    }

    fn order(d: &Design) -> Vec<BodyId> {
        d.bodies.iter().map(|b| b.id).collect()
    }

    #[test]
    fn test_a_bundle_keeps_its_bodies_in_a_row() {
        let (mut d, [a, b, c, e, f], bundle) = five();
        assert_eq!(order(&d), [a, b, e, c, f]);
        assert_eq!(d.together_with(e), [b, e]);
        assert_eq!(d.together_with(a), [a]);
        assert_eq!(d.whole_bundles(&[b, c]), []);
        assert_eq!(d.whole_bundles(&[b, c, e]), [bundle]);
        d.unbundle(bundle);
        assert!(d.bundles.is_empty() && d.bodies.iter().all(|b| b.bundle.is_none()));
        assert!(d.bundle(&[a]).is_none());
    }

    #[test]
    fn test_reordering_never_splits_a_bundle() {
        let (d, [a, b, c, e, f], _) = five();
        let moved = |ids: &[BodyId], before| {
            let mut d = d.clone();
            d.reorder(ids, before);
            order(&d)
        };
        assert_eq!(moved(&[f], Some(a)), [f, a, b, e, c]);
        assert_eq!(moved(&[a], None), [b, e, c, f, a]);
        assert_eq!(moved(&[b, e], None), [a, c, f, b, e]);
        // Into the middle of the bundle: it goes behind.
        assert_eq!(moved(&[f], Some(e)), [a, b, e, f, c]);
        // Within the bundle, but not out of it.
        assert_eq!(moved(&[e], Some(b)), [a, e, b, c, f]);
        assert_eq!(moved(&[b], Some(c)), [a, e, b, c, f]);
        assert_eq!(moved(&[e], Some(a)), order(&d));
        assert_eq!(moved(&[e], None), order(&d));
    }

    #[test]
    fn test_copies_of_a_bundle_are_a_bundle() {
        let (mut d, [_, b, _, e, _], bundle) = five();
        let copies = d.duplicate(&[b, e]);
        let new = d.body(copies[0]).and_then(|b| b.bundle).expect("a bundle");
        assert_ne!(new, bundle);
        assert_eq!(d.bundled(new), copies);
        let one = d.duplicate(&[b]);
        assert_eq!(d.body(one[0]).and_then(|b| b.bundle), Some(bundle));
        assert_eq!(d.validate(), Ok(()));
        // A bundle goes when its last body does.
        d.bodies.retain(|b| b.bundle != Some(new));
        d.tidy_bundles();
        assert_eq!(d.bundles.len(), 1);
    }
}

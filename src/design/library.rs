//! Shapes a person saved to use again, each in a file of its own in the `shapes` folder of
//! the settings folder. A file holds a small design, as a project file does.

use super::body::Body;
use super::{file, BodyId, Design};
use crate::geometry::{Bounds, Vec3};
use std::collections::HashMap;
use std::path::PathBuf;

/// The most letters of a shape's name.
const MAX_NAME: usize = 60;
const ENDING: &str = ".json";

#[derive(Debug, Default)]
pub struct Library {
    /// `None` keeps nothing (tests, check pictures).
    folder: Option<PathBuf>,
    names: Vec<String>,
}

impl Library {
    /// Where this user's shapes live, if a settings folder can be found.
    pub fn default_folder() -> Option<PathBuf> {
        Some(crate::fsutil::settings_dir()?.join("shapes"))
    }

    /// The shapes in this folder.
    pub fn open(folder: Option<PathBuf>) -> Self {
        let files = folder.as_deref().and_then(|f| std::fs::read_dir(f).ok());
        let mut names: Vec<String> = files
            .into_iter()
            .flatten()
            .filter_map(|file| {
                let name = file.ok()?.file_name().into_string().ok()?;
                Some(name.strip_suffix(ENDING)?.to_owned())
            })
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        Self { folder, names }
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    fn path(&self, name: &str) -> Result<PathBuf, String> {
        let folder = self.folder.as_ref().ok_or("There is no settings folder.")?;
        Ok(folder.join(format!("{name}{ENDING}")))
    }

    /// Saves these shapes under a name, in place of any saved under it before. Gives the
    /// name, without what can't be in a file's name.
    pub fn save(&mut self, name: &str, shapes: &Design) -> Result<String, String> {
        let allowed = |c: char| c.is_alphanumeric() || " -_()".contains(c);
        let name: String = name
            .chars()
            .map(|c| if allowed(c) { c } else { '_' })
            .take(MAX_NAME)
            .collect();
        let name = match name.trim() {
            "" => "Shape".to_string(),
            name => name.to_string(),
        };
        let path = self.path(&name)?;
        crate::fsutil::write_atomically(&path, file::to_json(shapes).to_string().as_bytes())
            .map_err(|e| format!("Could not save the shape: {e}"))?;
        *self = Self::open(self.folder.take());
        Ok(name)
    }

    /// The shapes saved under this name.
    pub fn read(&self, name: &str) -> Result<Design, String> {
        let why = |e: &dyn std::fmt::Display| format!("Could not open \"{name}\": {e}");
        let text = std::fs::read_to_string(self.path(name)?).map_err(|e| why(&e))?;
        let saved = serde_json::from_str(&text).map_err(|e| why(&e))?;
        file::from_json(&saved).map_err(|e| why(&e))
    }

    /// Deletes what was saved under this name.
    pub fn remove(&mut self, name: &str) -> Result<(), String> {
        std::fs::remove_file(self.path(name)?)
            .map_err(|e| format!("Could not delete \"{name}\": {e}"))?;
        self.names.retain(|n| n != name);
        Ok(())
    }
}

impl Design {
    /// A design with only these bodies.
    pub fn excerpt(&self, ids: &[BodyId]) -> Self {
        let mut part = Self {
            next_id: self.next_id,
            ..Self::default()
        };
        let whole = self.whole_bundles(ids);
        let bundles = self.bundles.iter().filter(|b| whole.contains(&b.id));
        part.bundles = bundles.cloned().collect();
        let plate = part.active_plate;
        let bodies = self.bodies.iter().filter(|b| ids.contains(&b.id));
        part.bodies = bodies
            .cloned()
            .map(|mut body| {
                body.each_mut(&mut |b| b.plate = plate);
                body.bundle = body.bundle.filter(|b| whole.contains(b));
                body
            })
            .collect();
        part
    }

    /// Adds the bodies of another design, standing at the middle of the active plate, and
    /// returns their new ids.
    pub fn insert(&mut self, other: Self) -> Vec<BodyId> {
        let bounds = other.bodies.iter().map(Body::bounds);
        let around = Bounds::of(bounds.flat_map(|b| [b.min, b.max]));
        let middle = around.center();
        self.insert_moved(other, Vec3::new(-middle.x, -middle.y, -around.min.z))
    }

    /// Adds the bodies of another design to the active plate, moved by `shift`, and returns
    /// their new ids.
    pub(super) fn insert_moved(&mut self, other: Self, shift: Vec3) -> Vec<BodyId> {
        let bundles: HashMap<_, _> = other
            .bundles
            .into_iter()
            .map(|b| (b.id, self.new_bundle(b.name)))
            .collect();
        let plate = self.active_plate;
        let mut ids = Vec::new();
        for mut body in other.bodies {
            body.each_mut(&mut |b| {
                b.id = BodyId(self.take_id());
                b.origins.clear();
                b.plate = plate;
            });
            body.bundle = body.bundle.and_then(|b| bundles.get(&b).copied());
            body.position = body.position + shift;
            ids.push(body.id);
            self.bodies.push(body);
        }
        ids
    }
}

#[cfg(test)]
mod tests {
    use super::super::primitive::Primitive;
    use super::super::DesignDoc;
    use super::*;

    #[test]
    fn test_a_saved_shape_comes_back_the_same_beside_others() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let folder = folder.join("target/temp/library-test");
        // INTENTIONAL: the folder may not be there yet.
        let _ = std::fs::remove_dir_all(&folder);
        let mut design = Design::default();
        for shape in [0, 1, 3] {
            design.add_primitive(Primitive::DEFAULTS[shape]);
        }
        design.bodies[0].position = Vec3::new(40.0, 10.0, 30.0);
        design.bodies[1].position = Vec3::new(60.0, 10.0, 35.0);
        let ids = [design.bodies[0].id, design.bodies[1].id];
        design.bundle(&ids);

        let mut library = Library::open(Some(folder.clone()));
        assert!(library.names().is_empty());
        let name = library.save(" Two/parts ", &design.excerpt(&ids));
        assert_eq!(name.as_deref(), Ok("Two_parts"));
        let library = Library::open(Some(folder.clone()));
        assert_eq!(library.names(), ["Two_parts"]);
        let saved = library.read("Two_parts").expect("a design");

        let mut doc = DesignDoc::new(design).expect("valid");
        let added = doc.edit(|d| d.insert(saved)).expect("valid");
        let design = doc.design();
        assert_eq!((added.len(), design.bodies.len()), (2, 5));
        let [a, b] = [&design.bodies[3], &design.bodies[4]];
        assert!(!ids.contains(&a.id) && a.id != b.id);
        assert!((b.position - a.position - Vec3::new(20.0, 0.0, 5.0)).length() < 1e-3);
        assert!(a.bounds().min.z.abs() < 1e-3, "it stands on the plate");
        assert!(a.bundle.is_some() && a.bundle == b.bundle);
        assert_ne!(a.bundle, design.bodies[0].bundle);
        assert_eq!(a.kind, design.bodies[0].kind);

        let mut library = library;
        library.remove("Two_parts").expect("it is there");
        assert!(library.names().is_empty() && library.read("Two_parts").is_err());
        std::fs::remove_dir_all(&folder).expect("the test's own folder");
    }
}

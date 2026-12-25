//! Model files for the design: STL, OBJ and 3MF files as bodies, and the design's solids
//! as such files. All of it can take a while with large meshes, so it works on its own
//! copies and can run on a thread.

use super::body::{Body, BodyKind};
use super::exact;
use super::group::Surface;
use super::handoff;
use super::kernel::{Kernel, RustManifold};
use super::paint::{self, Colour, Paint};
use super::pieces::{self, Piece, DRAWINGS};
use super::scene::Scene;
use super::underlay::Picture;
use super::{BodyId, Design, DesignDoc, Selection};
use crate::formats::{self, Part};
use crate::geometry::{Bounds, Vec3};
use crate::model::Mesh;
use std::path::{Path, PathBuf};

/// The gap between the contents of files imported together, in mm.
const FILE_GAP: f32 = 5.0;

/// One object from a file, ready to become a body.
#[derive(Debug)]
struct Loaded {
    name: String,
    colour: Option<Colour>,
    surface: Surface,
    /// Where its middle was in the file.
    middle: Vec3,
}

/// What came out of some model files.
#[derive(Debug, Default)]
pub struct Imported {
    /// The objects of each file that had any.
    files: Vec<Vec<Loaded>>,
    /// The pictures to draw over, each with its file's name.
    pub pictures: Vec<(String, Picture)>,
    /// The lines of drawings, each with its file's name.
    pub drawings: Vec<(String, Vec<Piece>)>,
    /// What was repaired, for each object that needed it.
    pub repaired: Vec<String>,
    /// Why files or objects in them can't be used.
    pub problems: Vec<String>,
}

/// The endings of STEP files.
pub const STEP: [&str; 2] = ["step", "stp"];

/// The endings of picture files.
pub const PICTURES: [&str; 3] = ["png", "jpg", "jpeg"];

fn has_extension(path: &Path, any: &[&str]) -> bool {
    let extension = path.extension().unwrap_or_default();
    any.iter().any(|e| extension.eq_ignore_ascii_case(e))
}

/// Reads and repairs model files, and reads drawings and pictures. Each object in a 3MF file stays
/// separate.
pub fn import(paths: &[PathBuf]) -> Imported {
    let mut imported = Imported::default();
    for path in paths {
        let stem = path.file_stem().unwrap_or_default().to_string_lossy();
        if has_extension(path, &PICTURES) {
            match Picture::read(path) {
                Ok(picture) => imported.pictures.push((stem.into(), picture)),
                Err(why) => imported.problems.push(format!("{stem}: {why}")),
            }
            continue;
        }
        if has_extension(path, &DRAWINGS) {
            match pieces::read(path) {
                Ok(drawing) => {
                    if !drawing.skipped.is_empty() {
                        let skipped: Vec<String> = drawing.skipped.into_iter().collect();
                        let why = format!("{stem}: its {}", skipped.join(", "));
                        imported.problems.push(why);
                    }
                    imported.drawings.push((stem.into(), drawing.pieces));
                }
                Err(why) => imported.problems.push(format!("{stem}: {why}")),
            }
            continue;
        }
        if has_extension(path, &STEP) {
            match step_solids(path, &stem) {
                Ok(file) => imported.files.push(file),
                Err(why) => imported.problems.push(format!("{stem}: {why}")),
            }
            continue;
        }
        let objects = match objects_in(path) {
            Ok(objects) => objects,
            Err(why) => {
                imported.problems.push(format!("{stem}: {why}"));
                continue;
            }
        };
        let several = objects.len() > 1;
        let mut file = Vec::new();
        for (i, (name, mesh)) in objects.into_iter().enumerate() {
            let name = match name.trim() {
                "" if several => format!("{stem} {}", i + 1),
                "" => stem.to_string(),
                name => name.to_string(),
            };
            let (mesh, fixed) = crate::repair::repair(mesh);
            if !fixed.is_empty() {
                imported.repaired.push(format!("{name}: {fixed}"));
            }
            let usable = RustManifold::from_mesh(&mesh)
                .map_err(|_| "It is not a closed solid, also after repair.".to_string())
                .and_then(|_| Surface::checked(mesh));
            match usable {
                Ok((surface, middle)) => file.push(Loaded {
                    name,
                    colour: None,
                    surface,
                    middle,
                }),
                Err(why) => imported.problems.push(format!("{name}: {why}")),
            }
        }
        if !file.is_empty() {
            imported.files.push(file);
        }
    }
    imported
}

fn step_solids(path: &Path, stem: &str) -> Result<Vec<Loaded>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("It can't be read: {e}"))?;
    let solids = exact::read_step(&bytes)?;
    let several = solids.len() > 1;
    let loaded = |(i, (colour, surface, middle)): (usize, _)| Loaded {
        name: match several {
            true => format!("{stem} {}", i + 1),
            false => stem.to_string(),
        },
        colour,
        surface,
        middle,
    };
    Ok(solids.into_iter().enumerate().map(loaded).collect())
}

fn objects_in(path: &Path) -> Result<Vec<(String, Mesh)>, String> {
    if has_extension(path, &["3mf"]) {
        formats::load_3mf_objects(path)
    } else {
        Mesh::load(path).map(|mesh| vec![(String::new(), mesh)])
    }
}

impl Design {
    /// Adds what was imported, standing on the plate, and returns the new bodies' ids. The
    /// objects of one file keep their places among each other; the first file goes to the
    /// middle of the plate and the others to its right.
    pub fn add_imported(&mut self, imported: Imported) -> Vec<BodyId> {
        let mut ids = Vec::new();
        let mut right: Option<f32> = None;
        for file in imported.files {
            let corners = file.iter().flat_map(|o| {
                let half = o.surface.size() * 0.5;
                [o.middle - half, o.middle + half]
            });
            let around = Bounds::of(corners);
            let (middle, half) = (around.center(), around.size().x / 2.0);
            let x = right.map_or(0.0, |r| r + FILE_GAP + half);
            right = Some(x + half);
            let shift = Vec3::new(x - middle.x, -middle.y, -around.min.z);
            for object in file {
                let kind = BodyKind::Mesh(object.surface);
                let id = self.add_body(object.name, kind, object.middle + shift);
                if let (Some(colour), Some(body)) = (object.colour, self.body_mut(id)) {
                    body.colour = colour;
                }
                ids.push(id);
            }
        }
        ids
    }
}

/// A kind of file the design can be written to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Stl,
    Obj,
    ThreeMf,
    Step,
}

impl Format {
    pub const ALL: [Self; 4] = [Self::Stl, Self::Obj, Self::ThreeMf, Self::Step];

    /// The file name ending, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Stl => "stl",
            Self::Obj => "obj",
            Self::ThreeMf => "3mf",
            Self::Step => "step",
        }
    }

    /// Whether a file of this kind says what colour things are.
    pub fn has_colours(self) -> bool {
        match self {
            Self::Stl => false,
            Self::Obj | Self::ThreeMf | Self::Step => true,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Stl => "STL",
            Self::Obj => "OBJ",
            Self::ThreeMf => "3MF",
            Self::Step => "STEP",
        }
    }
}

/// One solid to write to a file.
#[derive(Clone, Debug)]
pub struct Shape {
    /// What it was before it was joined with others.
    body: Body,
    name: String,
    colour: Colour,
    /// Painted places, where they are on the plate.
    paint: Vec<Paint>,
    mesh: Mesh,
}

impl Shape {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn mesh(&self) -> &Mesh {
        &self.mesh
    }

    pub fn colour(&self) -> Colour {
        self.colour
    }

    pub fn paint(&self) -> &[Paint] {
        &self.paint
    }

    fn into_part(self) -> Part {
        let faces = match self.paint.is_empty() {
            true => Vec::new(),
            false => paint::colours(&self.mesh, self.colour, &self.paint),
        };
        Part {
            name: self.name,
            colour: self.colour,
            faces,
            mesh: self.mesh,
        }
    }
}

/// The visible solids of the active plate, or only the selected ones. Gives the reason when
/// there are none or one is not finished.
pub fn shapes(
    doc: &DesignDoc,
    scene: &Scene,
    only: Option<&Selection>,
) -> Result<Vec<Shape>, String> {
    let solids = handoff::solids(doc, scene, doc.design().active_plate, |b| {
        only.is_none_or(|s| s.contains(b.id))
    })?;
    Ok(solids
        .into_iter()
        .map(|(body, done)| Shape {
            body: body.clone(),
            name: body.title().into(),
            colour: body.colour,
            paint: scene.paint(body),
            mesh: done.mesh.clone(),
        })
        .collect())
}

/// Writes the shapes as a file of this format. `origin` is added to every point; it takes
/// the middle of the plate to where the file should have it. `filaments` has the number of
/// each colour's filament. STEP files get each body as it is, not joined with others.
pub fn write(
    format: Format,
    shapes: Vec<Shape>,
    origin: Vec3,
    filaments: &[(Colour, u8)],
) -> Result<Vec<u8>, String> {
    let parts = |shapes: Vec<Shape>| {
        let mut parts: Vec<Part> = shapes.into_iter().map(Shape::into_part).collect();
        for part in &mut parts {
            part.mesh = std::mem::take(&mut part.mesh).moved(origin);
        }
        parts
    };
    match format {
        Format::Stl => Ok(formats::write_stl(&parts(shapes))),
        Format::Obj => Ok(formats::write_obj(&parts(shapes))),
        Format::ThreeMf => formats::write_3mf(&parts(shapes), filaments),
        Format::Step => exact::write_step(shapes.iter().map(|s| (&s.body, &s.mesh)), origin),
    }
}

/// Joins the shapes that share space, directly or through others. Each result has the name
/// and colour of its first shape. With `by_colour`, only those of the same colour are
/// joined, and where two colours share space the later shape has it.
pub fn join_overlapping(shapes: Vec<Shape>, by_colour: bool) -> Result<Vec<Shape>, String> {
    let mut joined: Vec<(Shape, Bounds, RustManifold)> = Vec::new();
    for mut shape in shapes {
        let mut solid = RustManifold::from_mesh(&shape.mesh)?;
        let mut bounds = shape.mesh.bounds();
        // Everything it touches becomes part of the first of them.
        let mut first: Option<usize> = None;
        let mut i = 0;
        while i < joined.len() {
            let (other_shape, other_bounds, other) = &joined[i];
            let shares = (!by_colour || other_shape.colour == shape.colour)
                && boxes_meet(&bounds, other_bounds)
                && !solid.intersection(other).to_mesh().triangles().is_empty();
            if !shares {
                i += 1;
                continue;
            }
            solid = other.union(&solid);
            bounds.include(other_bounds.min);
            bounds.include(other_bounds.max);
            if let Some(first) = first {
                let (gone, ..) = joined.remove(i);
                joined[first].0.paint.extend(gone.paint);
            } else {
                first = Some(i);
                i += 1;
            }
        }
        match first {
            Some(first) => {
                let (there, its_bounds, its_solid) = &mut joined[first];
                there.paint.append(&mut shape.paint);
                there.mesh = solid.to_mesh();
                (*its_bounds, *its_solid) = (bounds, solid);
            }
            None => joined.push((shape, bounds, solid)),
        }
    }
    let mut done = Vec::new();
    for (i, (shape, bounds, solid)) in joined.iter().enumerate() {
        let later = joined[i + 1..].iter();
        let cutters = later.filter(|(_, other, _)| by_colour && boxes_meet(bounds, other));
        let mut shape = shape.clone();
        let mut left = None;
        for (_, _, cutter) in cutters {
            let whole = left.as_ref().unwrap_or(solid);
            left = Some(whole.difference(cutter));
        }
        if let Some(left) = left {
            shape.mesh = left.to_mesh();
        }
        if !shape.mesh.triangles().is_empty() {
            done.push(shape);
        }
    }
    Ok(done)
}

fn boxes_meet(a: &Bounds, b: &Bounds) -> bool {
    a.min.x < b.max.x
        && b.min.x < a.max.x
        && a.min.y < b.max.y
        && b.min.y < a.max.y
        && a.min.z < b.max.z
        && b.min.z < a.max.z
}

#[cfg(test)]
mod tests {
    use super::super::kernel::is_watertight;
    use super::super::primitive::Primitive;
    use super::*;

    /// A folder for one test's files, deleted when the test ends.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("target/temp/design-io")
                .join(name);
            std::fs::create_dir_all(&dir).expect("a folder");
            Self(dir)
        }

        fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            std::fs::write(&path, bytes).expect("written");
            path
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            // INTENTIONAL: leftovers in target/temp do no harm.
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn settled(doc: &DesignDoc) -> Scene {
        let mut scene = Scene::default();
        scene.settle(doc);
        scene
    }

    /// A red box, a wedge 50 mm to its right, and a hole.
    fn sample() -> DesignDoc {
        let mut doc = DesignDoc::default();
        doc.edit(|d| {
            d.add_primitive(Primitive::DEFAULTS[0]);
            d.add_primitive(Primitive::DEFAULTS[6]);
            d.add_primitive(Primitive::DEFAULTS[1]);
            d.bodies[0].colour = [255, 0, 0];
            d.bodies[0].name = "Base <1> & \"co\"".into();
            d.bodies[1].position.x = 50.0;
            d.bodies[2].hole = true;
        })
        .expect("valid");
        doc
    }

    fn volumes(doc: &DesignDoc) -> Vec<f64> {
        let scene = settled(doc);
        let bodies = doc.design().bodies.iter();
        bodies
            .map(|b| scene.body(b.id).expect("a finished shape").volume)
            .collect()
    }

    fn opened(path: PathBuf) -> (DesignDoc, Imported) {
        let mut imported = import(&[path]);
        let rest = Imported {
            pictures: Vec::new(),
            drawings: Vec::new(),
            files: Vec::new(),
            repaired: std::mem::take(&mut imported.repaired),
            problems: std::mem::take(&mut imported.problems),
        };
        let mut doc = DesignDoc::default();
        doc.edit(|d| d.add_imported(imported)).expect("valid");
        (doc, rest)
    }

    #[test]
    fn test_every_format_comes_back_with_its_size_and_volume() {
        let folder = Folder::new("round-trip");
        let doc = sample();
        let origin = Vec3::new(110.0, 110.0, 0.0);
        let sent = shapes(&doc, &settled(&doc), None).expect("parts");
        assert_eq!(sent.len(), 2);
        for format in Format::ALL {
            let bytes = write(format, sent.clone(), origin, &[]).expect("written");
            let path = folder.file(&format!("model.{}", format.extension()), &bytes);
            let (back, rest) = opened(path);
            assert!(
                rest.problems.is_empty() && rest.repaired.is_empty(),
                "{rest:?}"
            );
            let volume: f64 = volumes(&back).iter().sum();
            assert!((volume - 12_000.0).abs() < 1.0, "{format:?}: {volume}");
            let bodies = &back.design().bodies;
            let around = Bounds::of(
                bodies
                    .iter()
                    .map(|b| b.bounds())
                    .flat_map(|b| [b.min, b.max]),
            );
            assert!((around.size() - Vec3::new(70.0, 20.0, 20.0)).length() < 1e-3);
            assert!((around.center() - Vec3::new(0.0, 0.0, 10.0)).length() < 1e-3);
            // Only 3MF keeps the names. STEP keeps the objects apart too.
            let names: Vec<&str> = bodies.iter().map(|b| b.title()).collect();
            match format {
                Format::ThreeMf => assert_eq!(names, ["Base <1> & \"co\"", "Wedge"]),
                Format::Stl | Format::Obj => assert_eq!(names, ["model"]),
                Format::Step => assert_eq!(names, ["model 1", "model 2"]),
            }
        }
    }

    #[test]
    fn test_only_the_selected_solids_are_exported() {
        let doc = sample();
        let scene = settled(&doc);
        let mut selection = Selection::default();
        selection.set(Some(doc.design().bodies[1].id));
        let some = shapes(&doc, &scene, Some(&selection)).expect("parts");
        assert_eq!(some.len(), 1);
        assert_eq!(some[0].name, "Wedge");
        selection.set(Some(doc.design().bodies[2].id));
        assert!(shapes(&doc, &scene, Some(&selection)).is_err(), "a hole");
    }

    #[test]
    fn test_colours_and_names_are_in_the_files() {
        let doc = sample();
        let sent = shapes(&doc, &settled(&doc), None).expect("parts");
        let obj = write(Format::Obj, sent, Vec3::default(), &[]).expect("written");
        let obj = String::from_utf8(obj).expect("text");
        assert!(obj.contains("\no Base_<1>_&_\"co\"\n") && obj.contains("\no Wedge\n"));
        let first = obj.lines().find(|l| l.starts_with("v ")).expect("a point");
        assert!(first.ends_with(" 1.000 0.000 0.000"), "{first}");
    }

    #[test]
    fn test_only_parts_that_share_space_are_joined() {
        let mut doc = DesignDoc::default();
        doc.edit(|d| {
            for x in [0.0, 30.0, 100.0, 15.0] {
                let id = d.add_primitive(Primitive::DEFAULTS[0]);
                d.body_mut(id).expect("just added").position.x = x;
            }
            d.bodies[0].name = "First".into();
        })
        .expect("valid");
        let sent = shapes(&doc, &settled(&doc), None).expect("parts");
        // The last box bridges the first two.
        let joined = join_overlapping(sent, false).expect("joined");
        let names: Vec<&str> = joined.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["First", "Box"]);
        assert!((joined[0].mesh.bounds().size().x - 50.0).abs() < 1e-3);
        assert!(joined.iter().all(|p| is_watertight(&p.mesh)));
    }

    #[test]
    fn test_shapes_of_two_colours_share_no_space() {
        let mut doc = DesignDoc::default();
        doc.edit(|d| {
            for x in [0.0, 15.0, 30.0] {
                let id = d.add_primitive(Primitive::DEFAULTS[0]);
                d.body_mut(id).expect("just added").position.x = x;
            }
            d.bodies[1].colour = [255, 0, 0];
            d.bodies[2].colour = [255, 0, 0];
        })
        .expect("valid");
        let sent = shapes(&doc, &settled(&doc), None).expect("shapes");
        let joined = join_overlapping(sent, true).expect("joined");
        let wide = |i: usize| joined[i].mesh.bounds().size().x;
        assert_eq!(joined.len(), 2);
        // The first one gives way: 25 to 5 mm of the red ones, less its own 5.
        assert!((wide(0) - 15.0).abs() < 1e-3 && (wide(1) - 35.0).abs() < 1e-3);
    }

    #[test]
    fn test_painted_faces_have_their_filament_in_a_3mf_file() {
        let mut doc = DesignDoc::default();
        let red = [255, 0, 0];
        doc.edit(|d| {
            let id = d.add_primitive(Primitive::DEFAULTS[0]);
            let body = d.body_mut(id).expect("just added");
            let mesh = body.placed_mesh();
            let up = Vec3::new(0.0, 0.0, 1.0);
            let top = Paint {
                at: up * 20.0,
                normal: up,
                flat: false,
                colour: red,
            };
            body.paint(top, &mesh);
            d.set_filament(red, 3);
        })
        .expect("valid");
        let sent = shapes(&doc, &settled(&doc), None).expect("shapes");
        let filaments = doc.design().filaments(doc.design().active_plate);
        let write =
            |format| write(format, sent.clone(), Vec3::default(), &filaments).expect("written");
        let file = std::io::Cursor::new(write(Format::ThreeMf));
        let mut zip = zip::ZipArchive::new(file).expect("a zip file");
        let mut text = |name: &str| {
            let mut text = String::new();
            let mut file = zip.by_name(name).expect("in the file");
            std::io::Read::read_to_string(&mut file, &mut text).expect("text");
            text
        };
        let model = text("3D/3dmodel.model");
        assert_eq!(model.matches("paint_color=\"0C\"").count(), 2, "{model}");
        assert_eq!(model.matches("<triangle ").count(), 12);
        for name in ["model_settings", "Slic3r_PE_model"] {
            let config = text(&format!("Metadata/{name}.config"));
            assert!(config.contains("key=\"extruder\" value=\"1\""), "{config}");
        }
        // PrusaSlicer finds an object without this empty.
        let config = text("Metadata/Slic3r_PE_model.config");
        assert!(
            config.contains("<volume firstid=\"0\" lastid=\"11\">"),
            "{config}"
        );
        let obj = String::from_utf8(write(Format::Obj)).expect("text");
        let points = obj.lines().filter(|l| l.ends_with(" 1.000 0.000 0.000"));
        assert_eq!(points.count(), 4);
        // It reads back as one closed shape.
        let folder = Folder::new("painted");
        let imported = import(&[folder.file("a.3mf", &write(Format::ThreeMf))]);
        assert!(imported.problems.is_empty() && imported.repaired.is_empty());
        let imported = import(&[folder.file("a.obj", &write(Format::Obj))]);
        assert!(imported.problems.is_empty(), "{:?}", imported.problems);
    }

    #[test]
    fn test_files_stand_beside_each_other_and_bad_ones_are_named() {
        let folder = Folder::new("several");
        let cube = Part {
            name: String::new(),
            colour: [0; 3],
            faces: Vec::new(),
            mesh: Primitive::DEFAULTS[0].mesh(),
        };
        let mut open = cube.clone();
        // One triangle alone can't be closed.
        open.mesh = Mesh::new(cube.mesh.triangles()[..1].to_vec());
        let stl = |p: &Part| formats::write_stl(std::slice::from_ref(p));
        let mut holed = cube.clone();
        holed.mesh = Mesh::new(cube.mesh.triangles()[1..].to_vec());
        let paths = [
            folder.file("one.stl", &stl(&cube)),
            folder.file("torn.stl", &stl(&open)),
            folder.file("two.stl", &stl(&holed)),
            folder.file("nothing.obj", b"hello"),
        ];
        let imported = import(&paths);
        assert_eq!(imported.problems.len(), 2, "{:?}", imported.problems);
        assert!(imported.problems[0].starts_with("torn: "));
        assert!(imported.problems[1].starts_with("nothing: "));
        assert_eq!(imported.repaired, ["two: closed 1 hole"]);
        let mut doc = DesignDoc::default();
        let ids = doc.edit(|d| d.add_imported(imported)).expect("valid");
        let xs: Vec<f32> = doc.design().bodies.iter().map(|b| b.position.x).collect();
        assert_eq!((ids.len(), xs), (2, vec![0.0, 25.0]));
    }
}

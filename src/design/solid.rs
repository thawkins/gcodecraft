//! Solids made from sketches: pulled up, turned about a line, led along a path, or
//! stretched between sketches. Such a body keeps its sketches, so it stays adjustable.

use super::body::{Body, BodyKind};
use super::exact;
use super::flat;
use super::group::{factors, scaled, shared_print, Surface};
use super::hatch::Hatch;
use super::parts::Part;
use super::pieces::check_lines;
use super::primitive::{within, Primitive, MAX_SIZE_MM, MIN_SIZE_MM};
use super::scene::{Evaluated, Scene};
use super::sketch::{Form, Sketch, Vec2};
use super::workplane::{BasePlane, Workplane};
use super::{check_triangles, BodyId, Design, SketchId};
use crate::geometry::{Bounds, Vec3};
use crate::model::{rotation_inside, rotation_mirrored, rotation_undone, Mesh};

/// The line that a revolved outline turns about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Spindle {
    /// The sheet's own X.
    X,
    /// The sheet's own Y.
    #[default]
    Y,
    /// The first guide line in the sketch.
    Guide,
}

impl Spindle {
    pub const ALL: [Self; 3] = [Self::X, Self::Y, Self::Guide];

    /// What to call it in the window.
    pub fn label(self) -> &'static str {
        match self {
            Self::X => "X",
            Self::Y => "Y",
            Self::Guide => "Guide line",
        }
    }

    /// A place on it and its direction.
    pub fn line(self, sketch: &Sketch) -> Result<(Vec2, Vec2), String> {
        let origin = Vec2::default();
        Ok(match self {
            Self::X => (origin, Vec2::new(1.0, 0.0)),
            Self::Y => (origin, Vec2::new(0.0, 1.0)),
            Self::Guide => {
                let line = sketch.curves.iter().find_map(|c| match c.form {
                    Form::Line { from, to } if c.guide => {
                        let (from, to) = (sketch.points[from], sketch.points[to]);
                        Some((from, to - from))
                    }
                    _ => None,
                });
                line.ok_or("The sketch has no guide line to turn about.")?
            }
        })
    }
}

/// How a sketch becomes a solid.
#[derive(Clone, Debug, PartialEq)]
pub enum Making {
    /// Pulled up by this many mm, or down when it is negative; with `both`, half of it each
    /// way.
    Extrude { height: f32, both: bool },
    /// Turned by this many degrees.
    Revolve { about: Spindle, degrees: f32 },
    /// Led along the line in another sketch, whose plane is seen from the first one's.
    Sweep { path: Box<Sketch> },
    /// Stretched on through other sketches, one after the other; straight or smooth.
    Loft {
        through: Vec<Sketch>,
        straight: bool,
    },
    /// Filled with lines.
    Hatch(Hatch),
}

/// A size in this range that keeps its sign.
pub(super) fn signed_size(v: f32, most: f32, least: f32) -> f32 {
    let size = within(v.abs(), least, most, least);
    if v < 0.0 {
        -size
    } else {
        size
    }
}

impl Making {
    /// What to call a body made like this.
    pub fn label(&self) -> &'static str {
        match self {
            Self::Extrude { .. } => "Extrusion",
            Self::Revolve { .. } => "Revolved shape",
            Self::Sweep { .. } => "Sweep",
            Self::Loft { .. } => "Loft",
            Self::Hatch(_) => "Hatch",
        }
    }

    /// The sketches besides the first one.
    pub fn others(&self) -> &[Sketch] {
        match self {
            Self::Extrude { .. } | Self::Revolve { .. } | Self::Hatch(_) => &[],
            Self::Sweep { path } => std::slice::from_ref(path),
            Self::Loft { through, .. } => through,
        }
    }

    fn others_mut(&mut self) -> &mut [Sketch] {
        match self {
            Self::Extrude { .. } | Self::Revolve { .. } | Self::Hatch(_) => &mut [],
            Self::Sweep { path } => std::slice::from_mut(path),
            Self::Loft { through, .. } => through,
        }
    }

    /// Brings its numbers into their allowed ranges.
    fn clamp(&mut self) {
        match self {
            Self::Extrude { height, .. } => {
                *height = signed_size(*height, MAX_SIZE_MM, MIN_SIZE_MM)
            }
            Self::Revolve { degrees, .. } => *degrees = signed_size(*degrees, 360.0, 1.0),
            Self::Hatch(hatch) => hatch.clamp(),
            Self::Sweep { .. } | Self::Loft { .. } => {}
        }
        self.others_mut().iter_mut().for_each(Sketch::clamp);
    }

    /// How far it is pulled up from the sheet, when that is all that makes it high.
    fn height_mut(&mut self) -> Option<&mut f32> {
        match self {
            Self::Extrude { height, .. } => Some(height),
            Self::Hatch(hatch) => Some(&mut hatch.height),
            Self::Revolve { .. } | Self::Sweep { .. } | Self::Loft { .. } => None,
        }
    }

    /// The same, with what is measured across the sheet stretched by these factors, but not
    /// the other sketches.
    fn stretched(&self, by: Vec3) -> Self {
        match self {
            Self::Hatch(hatch) => Self::Hatch(hatch.stretched(by)),
            Self::Extrude { .. }
            | Self::Revolve { .. }
            | Self::Sweep { .. }
            | Self::Loft { .. } => self.clone(),
        }
    }
}

/// A sketch made into a solid.
#[derive(Clone, Debug, PartialEq)]
pub struct SketchSolid {
    /// Drawn on the body's own X and Y; its plane is not used.
    sketch: Sketch,
    making: Making,
    result: Surface,
    /// The middle of the result, seen from the middle of the sheet.
    middle: Vec3,
    /// How much the result was stretched since.
    scale: Vec3,
}

impl SketchSolid {
    /// Works the solid out.
    pub fn of(mut sketch: Sketch, mut making: Making, scale: Vec3) -> Result<Self, String> {
        sketch.clamp();
        making.clamp();
        sketch.plane = BasePlane::Plate.into();
        sketch.solid = None;
        let mesh = match &making {
            Making::Hatch(hatch) => hatch.mesh(&sketch)?,
            Making::Extrude { .. }
            | Making::Revolve { .. }
            | Making::Sweep { .. }
            | Making::Loft { .. } => exact::sketch_mesh(&sketch, &making)?,
        };
        check_triangles(mesh.triangles().len()).map_err(|e| e.to_string())?;
        let (result, middle) = Surface::checked(mesh)?;
        let solid = Self {
            sketch,
            making,
            result,
            middle,
            scale: Vec3::new(1.0, 1.0, 1.0),
        };
        let size = scaled(solid.size(), scale);
        Ok(solid.with_size(size))
    }

    pub fn sketch(&self) -> &Sketch {
        &self.sketch
    }

    pub fn making(&self) -> &Making {
        &self.making
    }

    /// How it is made, with the numbers that can be measured on it as it is now: the lines
    /// of a stretched hatch are wider.
    pub fn seen_making(&self) -> Making {
        self.making.stretched(self.scale)
    }

    /// How much it was stretched since it was made. The height of an extrusion or a hatch
    /// changes instead.
    pub fn scale(&self) -> Vec3 {
        self.scale
    }

    /// How much it was stretched, when that is the same every way.
    pub fn even_scale(&self) -> Option<f32> {
        let by = self.scale;
        let same = |a: f32, b: f32| (a - b).abs() <= 1e-4 * a;
        let upright = match self.making {
            Making::Extrude { .. } | Making::Hatch(_) => true,
            Making::Revolve { .. } | Making::Sweep { .. } | Making::Loft { .. } => same(by.x, by.z),
        };
        (same(by.x, by.y) && upright).then_some(by.x)
    }

    /// The middle of the unstretched result, seen from the middle of the sheet.
    pub fn middle(&self) -> Vec3 {
        self.middle
    }

    /// Width, depth and height.
    pub fn size(&self) -> Vec3 {
        scaled(self.result.size(), self.scale)
    }

    /// The finished shape.
    pub fn mesh(&self) -> Mesh {
        self.result.stretched(self.scale)
    }

    /// The box around the finished shape once it is turned.
    pub(super) fn bounds(&self, rotation: Vec3) -> Bounds {
        self.result.bounds_when(self.scale, rotation)
    }

    /// The same made this size.
    pub fn with_size(&self, size: Vec3) -> Self {
        let mut new = Self {
            scale: factors(self.result.size(), size),
            ..self.clone()
        };
        if let Some(height) = new.making.height_mut() {
            let by = Vec3::new(1.0, 1.0, std::mem::replace(&mut new.scale.z, 1.0));
            if by.z != 1.0 {
                *height *= by.z;
                new.middle.z *= by.z;
                new.result = Surface::centred(new.result.stretched(by)).0;
            }
        }
        new
    }

    /// The mirror image, left to right.
    pub fn mirrored(&self) -> Self {
        let mut new = self.clone();
        new.sketch.mirror();
        if let Making::Revolve { about, degrees } = &mut new.making {
            match about {
                Spindle::X => {}
                Spindle::Y | Spindle::Guide => *degrees = -*degrees,
            }
        }
        for other in new.making.others_mut() {
            other.mirror();
            let plane = &mut other.plane;
            plane.base = plane.base + plane.normal() * std::mem::take(&mut plane.offset);
            plane.base.x = -plane.base.x;
            plane.rotation = rotation_mirrored(plane.rotation, 0, 0);
        }
        new.result = self.result.mirrored(0);
        new.middle.x = -new.middle.x;
        new
    }

    /// Where the sheet is when the solid is this body.
    fn sheet(&self, body: &Body) -> Workplane {
        let from_middle = scaled(self.middle, self.scale).turned(body.rotation);
        Workplane {
            base: body.position - from_middle,
            offset: 0.0,
            rotation: body.rotation,
        }
    }
}

impl Body {
    /// Makes the solid anew in another way, with numbers as in `seen_making`; its sketch
    /// stays where it is. Gives the reason when it can't be.
    pub fn set_making(&mut self, making: Making) -> Result<(), String> {
        let BodyKind::Sketch(solid) = &self.kind else {
            return Ok(());
        };
        let sheet = solid.sheet(self);
        let by = solid.scale;
        let making = making.stretched(Vec3::new(1.0 / by.x, 1.0 / by.y, 1.0));
        if matches!(&making, Making::Hatch(h) if h.is_out_of_range()) {
            return Err("The lines can't be that size on a hatch stretched this much.".into());
        }
        let new = SketchSolid::of(solid.sketch.clone(), making, by)?;
        self.position = sheet.point(scaled(new.middle, new.scale));
        self.kind = BodyKind::Sketch(new);
        Ok(())
    }
}

/// Another sketch's plane as seen from this one's.
fn seen_from(sheet: &Workplane, sketch: &Sketch) -> Sketch {
    let away = sketch.placed(Vec2::default()) - sheet.point(Vec3::default());
    let along = |i| away.dot(sheet.axis(i));
    let mut sketch = sketch.clone();
    sketch.plane = Workplane {
        base: Vec3::new(along(0), along(1), along(2)),
        offset: 0.0,
        rotation: rotation_undone(sheet.rotation, sketch.plane.rotation),
    };
    sketch
}

/// The opposite of `seen_from`.
fn put_back(sheet: &Workplane, sketch: &Sketch) -> Workplane {
    Workplane {
        base: sheet.point(sketch.placed(Vec2::default())),
        offset: 0.0,
        rotation: rotation_inside(sheet.rotation, sketch.plane.rotation),
    }
}

/// The box around these shapes.
fn around(shapes: &[(&Body, &Evaluated)]) -> Bounds {
    let corners = shapes
        .iter()
        .flat_map(|(_, s)| [s.bounds.min, s.bounds.max]);
    Bounds::of(corners)
}

impl Design {
    fn sketch(&self, id: SketchId) -> Result<&Sketch, String> {
        let found = self.sketches.iter().find(|s| s.id == id);
        found.ok_or_else(|| "The sketch is not there any more.".into())
    }

    /// Makes a body of a sketch, which goes into it. Gives the body's id, or the reason why
    /// it can't be made.
    pub fn extrude(&mut self, sketch: SketchId, height: f32, both: bool) -> Result<BodyId, String> {
        self.make_solid(sketch, Making::Extrude { height, both }, &[])
    }

    /// As `extrude`, but turns the sketch about a line in it.
    pub fn revolve(
        &mut self,
        sketch: SketchId,
        about: Spindle,
        degrees: f32,
    ) -> Result<BodyId, String> {
        self.make_solid(sketch, Making::Revolve { about, degrees }, &[])
    }

    /// As `extrude`, but fills the closed areas of the sketch with lines.
    pub fn hatch(&mut self, sketch: SketchId, hatch: Hatch) -> Result<BodyId, String> {
        self.make_solid(sketch, Making::Hatch(hatch), &[])
    }

    /// As `extrude`, but leads the sketch along the line in another one, which goes into the
    /// body too.
    pub fn sweep(&mut self, sketch: SketchId, path: SketchId) -> Result<BodyId, String> {
        let sheet = self.sketch(sketch)?.plane;
        let line = Box::new(seen_from(&sheet, self.sketch(path)?));
        self.make_solid(sketch, Making::Sweep { path: line }, &[path])
    }

    /// As `extrude`, but stretches the sketch on through other ones, in the order in which
    /// they lie. They go into the body too.
    pub fn loft(
        &mut self,
        sketch: SketchId,
        through: &[SketchId],
        straight: bool,
    ) -> Result<BodyId, String> {
        let sheet = self.sketch(sketch)?.plane;
        let mut others = Vec::new();
        for id in through {
            others.push(seen_from(&sheet, self.sketch(*id)?));
        }
        let far = |s: &Sketch| s.plane.base.length();
        others.sort_by(|a, b| far(a).total_cmp(&far(b)));
        let making = Making::Loft {
            through: others,
            straight,
        };
        self.make_solid(sketch, making, through)
    }

    fn make_solid(
        &mut self,
        id: SketchId,
        making: Making,
        others: &[SketchId],
    ) -> Result<BodyId, String> {
        let sketch = self.sketch(id)?.clone();
        let (plate, sheet) = (sketch.plate, sketch.plane);
        let solid = SketchSolid::of(sketch, making, Vec3::new(1.0, 1.0, 1.0))?;
        let body = BodyId(self.take_id());
        self.bodies.push(Body {
            plate,
            name: solid.making.label().into(),
            position: sheet.point(solid.middle),
            rotation: sheet.rotation,
            kind: BodyKind::Sketch(solid),
            ..Body::new(body, plate, Primitive::DEFAULTS[0])
        });
        self.sketches
            .retain(|s| s.id != id && !others.contains(&s.id));
        Ok(body)
    }

    /// Lays the sketch of a body out to be changed: `follow_sketch` brings the changes to
    /// the body. Gives the sketch's id, or the reason why it can't be.
    pub fn edit_sketch_of(&mut self, id: BodyId) -> Result<SketchId, String> {
        if let Some(open) = self.sketches.iter().find(|s| s.solid == Some(id)) {
            return Ok(open.id);
        }
        let mut sketch = self.first_sketch_of(id)?;
        sketch.solid = Some(id);
        let new = sketch.id;
        self.put_sketch(sketch);
        // Unless it was scaled, the body is already what the sketch makes.
        let kind = self.body(id).map(|b| &b.kind);
        if matches!(kind, Some(BodyKind::Sketch(solid)) if solid.scale.x != 1.0) {
            self.follow_sketch(new)?;
        }
        Ok(new)
    }

    /// The sketch of a body, where it is now and as large as it is now.
    fn first_sketch_of(&self, id: BodyId) -> Result<Sketch, String> {
        let body = self.body(id).ok_or("The object is not there any more.")?;
        let BodyKind::Sketch(solid) = &body.kind else {
            return Err("It was not made from a sketch.".into());
        };
        let by = solid.scale;
        if solid.even_scale().is_none() {
            return Err("A shape that is stretched unevenly can't go back to its sketch.".into());
        }
        let blank = self.blank_sketch();
        let mut sketch = Sketch {
            id: blank.id,
            plate: body.plate,
            plane: solid.sheet(body),
            solid: None,
            ..solid.sketch.clone()
        };
        sketch.scale(by.x.into());
        Ok(sketch)
    }

    /// Takes a body apart into the sketches it was made from, and gives their ids.
    pub fn back_to_sketches(&mut self, id: BodyId) -> Result<Vec<SketchId>, String> {
        let first = self.first_sketch_of(id)?;
        let (sheet, plate) = (first.plane, first.plate);
        let mut sketches = vec![first];
        if let Some(BodyKind::Sketch(solid)) = self.body(id).map(|b| &b.kind) {
            for other in solid.making.others() {
                let by = solid.scale.x;
                let mut other = other.clone();
                other.plane.base = other.plane.base * by;
                other.scale(by.into());
                other.plane = put_back(&sheet, &other);
                sketches.push(other);
            }
        }
        self.sketches.retain(|s| s.solid != Some(id));
        self.bodies.retain(|b| b.id != id);
        let mut ids = Vec::new();
        for mut sketch in sketches {
            sketch.id = SketchId(self.take_id());
            (sketch.plate, sketch.solid) = (plate, None);
            ids.push(sketch.id);
            self.sketches.push(sketch);
        }
        Ok(ids)
    }

    /// Adds a sketch on the plate with the outline of these bodies seen from above, where
    /// they stand. The bodies stay. Gives the sketch's id, or the reason why it can't be.
    pub fn outline_to_sketch(&mut self, ids: &[BodyId], scene: &Scene) -> Result<SketchId, String> {
        let shapes = self.finished(ids, scene)?;
        let meshes = shapes.iter().map(|(_, shape)| &shape.mesh);
        let pieces = flat::pieces(&flat::from_above(meshes)?.0);
        check_lines(pieces.len())?;
        // The outline has its corner at zero.
        let corner = around(&shapes).min;
        let mut sketch = self.blank_sketch();
        sketch.plane = BasePlane::Plate.into();
        sketch.add_in_place(&pieces);
        for point in &mut sketch.points {
            *point = *point + Vec2::new(corner.x.into(), corner.y.into());
        }
        let id = sketch.id;
        self.put_sketch(sketch);
        Ok(id)
    }

    /// Puts one flat rectangle, as large as the box around these bodies, in their place. It
    /// has the colour of the first solid among them, and is a hole when all of them are.
    /// Gives its id, or the reason why it can't be.
    pub fn replace_by_rectangle(
        &mut self,
        ids: &[BodyId],
        scene: &Scene,
    ) -> Result<BodyId, String> {
        let shapes = self.finished(ids, scene)?;
        let around = around(&shapes);
        let part = Part::rectangle(around.size())?;
        let mut bodies = shapes.iter().map(|(body, _)| *body);
        let first = bodies
            .clone()
            .find(|b| !b.hole)
            .or(shapes.first().map(|s| s.0));
        let first = first.ok_or("Select a shape first.")?;
        let new = Body {
            name: part.values().sort().label.into(),
            position: around.center(),
            colour: first.colour,
            hole: first.hole,
            print: shared_print(bodies.clone()),
            bundle: first
                .bundle
                .filter(|b| bodies.all(|m| m.bundle == Some(*b))),
            kind: BodyKind::Part(part),
            ..Body::new(BodyId(self.next_id), first.plate, Primitive::DEFAULTS[0])
        };
        self.next_id += 1;
        self.hand_notes_over(ids, &new);
        let is_gone = |b: &Body| ids.contains(&b.id);
        let at = self.bodies.iter().position(is_gone).unwrap_or_default();
        self.bodies.retain(|b| !is_gone(b));
        self.sketches
            .retain(|s| s.solid.is_none_or(|b| !ids.contains(&b)));
        let id = new.id;
        self.bodies.insert(at, new);
        Ok(id)
    }

    /// These bodies with their finished shapes, or the reason why one has none.
    fn finished<'a>(
        &'a self,
        ids: &[BodyId],
        scene: &'a Scene,
    ) -> Result<Vec<(&'a Body, &'a Evaluated)>, String> {
        let shape = |body: &'a Body| match (scene.error(body.id), scene.body(body.id)) {
            (None, Some(shape)) => Ok((body, shape)),
            (Some(why), _) => Err(format!("\"{}\" can't be used: {why}", body.title())),
            (None, None) => Err(format!("\"{}\" has no finished shape.", body.title())),
        };
        let bodies = ids.iter().filter_map(|id| self.body(*id));
        bodies.map(shape).collect()
    }

    /// Makes the body that a sketch belongs to anew from it. While that can't be done, as
    /// with an open outline, the body stays as it was and the reason is given.
    pub fn follow_sketch(&mut self, id: SketchId) -> Result<(), String> {
        let sketch = self.sketch(id)?.clone();
        let Some(body) = sketch.solid.and_then(|id| self.body_mut(id)) else {
            return Ok(());
        };
        let BodyKind::Sketch(solid) = &body.kind else {
            return Ok(());
        };
        // The sketch has the size of the body; what goes with it gets that too.
        let mut making = solid.seen_making();
        let by = solid.scale.x;
        for other in making.others_mut() {
            other.plane.base = other.plane.base * by;
            other.scale(by.into());
        }
        let sheet = sketch.plane;
        let new = SketchSolid::of(sketch, making, Vec3::new(1.0, 1.0, 1.0))?;
        body.position = sheet.point(new.middle);
        body.rotation = sheet.rotation;
        body.kind = BodyKind::Sketch(new);
        Ok(())
    }

    /// Puts away the sketches that were laid out to change a body and are worked into it.
    pub fn put_sketches_away(&mut self) {
        let bodies = &self.bodies;
        self.sketches.retain(|s| {
            let body = s.solid.and_then(|id| bodies.iter().find(|b| b.id == id));
            let drawn = |s: &Sketch| (s.points.clone(), s.curves.clone(), s.rules.clone());
            let same = |solid: &SketchSolid| drawn(&solid.sketch) == drawn(s);
            !matches!(body.map(|b| &b.kind), Some(BodyKind::Sketch(solid)) if same(solid))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::feature::Feature;
    use super::super::kernel::{Kernel, RustManifold};
    use super::super::notes::Anchor;
    use super::super::parts::{Values, SORTS};
    use super::super::sketch::MAX_PARTS;
    use super::super::{file, DesignDoc};
    use super::*;
    use std::f64::consts::PI;

    fn at(x: f64, y: f64) -> Vec2 {
        Vec2::new(x, y)
    }

    /// Adds a sketch on this plane.
    fn draw(design: &mut Design, plane: Workplane, lines: impl Fn(&mut Sketch)) -> SketchId {
        let mut sketch = design.blank_sketch();
        sketch.plane = plane;
        lines(&mut sketch);
        let id = sketch.id;
        design.put_sketch(sketch);
        id
    }

    fn circle(sketch: &mut Sketch, middle: Vec2, radius: f64) {
        let middle = sketch.point(middle);
        sketch.add(Form::Circle { middle, radius });
    }

    /// A 40 x 20 plate with a round hole of 5 mm in radius, its corner on the origin.
    fn plate(sketch: &mut Sketch) {
        sketch.add_rectangle(at(0.0, 0.0), at(40.0, 20.0));
        circle(sketch, at(10.0, 10.0), 5.0);
    }

    const PLATE: f64 = 800.0 - 25.0 * PI;

    fn lifted(plane: BasePlane, offset: f32) -> Workplane {
        Workplane {
            offset,
            ..plane.into()
        }
    }

    fn assert_solid(design: &Design, id: BodyId, volume: f64, min: Vec3, max: Vec3) {
        let solid = design.body(id).expect("a body").solid();
        let solid = solid.expect("a closed solid");
        let found = solid.volume();
        assert!((found / volume - 1.0).abs() < 5e-3, "{found}, not {volume}");
        let bounds = solid.to_mesh().bounds();
        let far = (bounds.min - min).length().max((bounds.max - max).length());
        assert!(far < 0.1, "{bounds:?}");
    }

    fn v(x: f32, y: f32, z: f32) -> Vec3 {
        Vec3::new(x, y, z)
    }

    #[test]
    fn test_an_extrusion_stands_where_it_was_drawn() {
        for (height, both, low, high) in [
            (6.0, false, 0.0, 6.0),
            (-6.0, false, -6.0, 0.0),
            (6.0, true, -3.0, 3.0),
        ] {
            let mut d = Design::default();
            let sketch = draw(&mut d, BasePlane::Front.into(), plate);
            let id = d.extrude(sketch, height, both).expect("a solid");
            assert!(d.sketches.is_empty());
            // The front plane faces the front, which is towards -Y.
            let (min, max) = (v(0.0, -high, 0.0), v(40.0, -low, 20.0));
            assert_solid(&d, id, PLATE * 6.0, min, max);
        }
    }

    #[test]
    fn test_every_kind_of_curve_and_several_areas_are_extruded() {
        let mut d = Design::default();
        let sketch = draw(&mut d, BasePlane::Plate.into(), |s| {
            // Half a disc, and a rounded blob.
            let [middle, from, to] =
                [at(0.0, 0.0), at(10.0, 0.0), at(-10.0, 0.0)].map(|p| s.point(p));
            s.add(Form::Arc { middle, from, to });
            s.add(Form::Line { from, to });
            let ring = [
                at(40.0, 0.0),
                at(30.0, 10.0),
                at(20.0, 0.0),
                at(30.0, -10.0),
            ];
            let mut through: Vec<usize> = ring.iter().map(|p| s.point(*p)).collect();
            through.push(through[0]);
            s.add(Form::Spline { through });
        });
        let points = d.sketches[0].flattened(2, 0.01);
        let blob: f64 = points.windows(2).map(|w| w[0].cross(w[1]) / 2.0).sum();
        let id = d.extrude(sketch, 5.0, false).expect("a solid");
        let area = 50.0 * PI + blob;
        let (min, max) = (v(-10.0, -10.0, 0.0), v(40.0, 10.0, 5.0));
        assert_solid(&d, id, area * 5.0, min, max);
    }

    #[test]
    fn test_a_revolved_ring_has_the_right_volume() {
        for (about, degrees) in [
            (Spindle::Y, 360.0),
            (Spindle::Y, -90.0),
            (Spindle::Guide, 180.0),
        ] {
            let mut d = Design::default();
            let sketch = draw(&mut d, BasePlane::Front.into(), |s| {
                s.add_rectangle(at(10.0, 0.0), at(15.0, 4.0));
                let guide = s.add_path(&[at(0.0, -5.0), at(0.0, 5.0)], false);
                s.curves[guide[0]].guide = true;
            });
            let id = d.revolve(sketch, about, degrees).expect("a ring");
            let volume = PI * (225.0 - 100.0) * 4.0 * f64::from(degrees.abs()) / 360.0;
            let found = d
                .body(id)
                .expect("a body")
                .solid()
                .expect("closed")
                .volume();
            assert!((found / volume - 1.0).abs() < 5e-3, "{found} {volume}");
        }
        let mut d = Design::default();
        let sketch = draw(&mut d, BasePlane::Plate.into(), |s| {
            s.add_rectangle(at(-1.0, 0.0), at(15.0, 4.0));
        });
        let across = d.revolve(sketch, Spindle::Y, 360.0);
        assert!(across.is_err_and(|e| e.contains("crosses")));
        assert_eq!(d.sketches.len(), 1);
        assert!(d.revolve(sketch, Spindle::Guide, 90.0).is_err());
    }

    #[test]
    fn test_a_pipe_is_led_along_a_bent_line() {
        let mut d = Design::default();
        let ring = draw(&mut d, BasePlane::Plate.into(), |s| {
            circle(s, at(0.0, 0.0), 4.0);
            circle(s, at(0.0, 0.0), 2.0);
        });
        // Up, a quarter turn, and on to the right. Drawn from its far end.
        let path = draw(&mut d, BasePlane::Front.into(), |s| {
            s.add_path(&[at(50.0, 40.0), at(20.0, 40.0)], false);
            let [middle, from, to] =
                [at(20.0, 20.0), at(20.0, 40.0), at(0.0, 20.0)].map(|p| s.point(p));
            s.add(Form::Arc { middle, from, to });
            s.add_path(&[at(0.0, 20.0), at(0.0, 0.0)], false);
        });
        let id = d.sweep(ring, path).expect("a pipe");
        let volume = 12.0 * PI * (20.0 + 10.0 * PI + 30.0);
        assert_solid(&d, id, volume, v(-4.0, -4.0, 0.0), v(50.0, 4.0, 44.0));
        assert!(d.sketches.is_empty());
    }

    #[test]
    fn test_a_loft_goes_through_every_sketch() {
        let square = |side: f64| {
            move |s: &mut Sketch| {
                s.add_rectangle(at(-side, -side), at(side, side));
            }
        };
        let mut d = Design::default();
        let low = draw(&mut d, BasePlane::Plate.into(), square(10.0));
        let high = draw(&mut d, lifted(BasePlane::Plate, 20.0), square(5.0));
        let id = d.loft(low, &[high], true).expect("a loft");
        // A pyramid without its top.
        let volume = 20.0 / 3.0 * (400.0 + 100.0 + 200.0);
        assert_solid(&d, id, volume, v(-10.0, -10.0, 0.0), v(10.0, 10.0, 20.0));
        // Given out of order, smooth, and with a hole through all of it.
        let round = |r: f64| {
            move |s: &mut Sketch| {
                circle(s, at(0.0, 0.0), r);
                circle(s, at(0.0, 0.0), 2.0);
            }
        };
        let mut d = Design::default();
        let ids = [(0.0, 10.0), (30.0, 10.0), (15.0, 6.0)]
            .map(|(z, r)| draw(&mut d, lifted(BasePlane::Plate, z), round(r)));
        let id = d.loft(ids[0], &ids[1..], false).expect("a loft");
        let solid = d.body(id).expect("a body").solid().expect("closed");
        let (least, most) = ((36.0 - 4.0) * PI * 30.0, (100.0 - 4.0) * PI * 30.0);
        assert!((least..most).contains(&solid.volume()));
        // One without a hole can't go with it.
        let ids = [low, high].map(|_| draw(&mut d, BasePlane::Plate.into(), square(3.0)));
        let bored = draw(&mut d, lifted(BasePlane::Plate, 9.0), plate);
        assert!(d
            .loft(ids[0], &[bored], true)
            .is_err_and(|e| e.contains("holes")));
    }

    #[test]
    fn test_a_solid_is_changed_through_its_numbers_size_and_sketch() {
        let mut d = Design::default();
        let sketch = draw(&mut d, BasePlane::Plate.into(), plate);
        let id = d.extrude(sketch, 5.0, false).expect("a solid");
        let height = |height| Making::Extrude {
            height,
            both: false,
        };
        let body = d.body_mut(id).expect("a body");
        body.set_making(height(8.0)).expect("higher");
        assert_solid(&d, id, PLATE * 8.0, v(0.0, 0.0, 0.0), v(40.0, 20.0, 8.0));
        // Pulling its top up changes the height; making it larger scales the sketch.
        let body = d.body_mut(id).expect("a body");
        body.resize(v(80.0, 40.0, 10.0));
        let BodyKind::Sketch(solid) = &body.kind else {
            panic!("no longer a sketch");
        };
        assert_eq!(solid.making(), &height(10.0));
        assert_solid(
            &d,
            id,
            PLATE * 40.0,
            v(-20.0, -10.0, 0.0),
            v(60.0, 30.0, 10.0),
        );
        let edited = d.edit_sketch_of(id).expect("its sketch");
        assert_eq!(d.edit_sketch_of(id), Ok(edited), "only once");
        let mut sketch = d.sketch(edited).expect("a sketch").clone();
        assert!((sketch.points[1].x - 80.0).abs() < 1e-3);
        let hole = sketch.curves.len() - 1;
        sketch.remove(&[hole]);
        d.put_sketch(sketch.clone());
        d.follow_sketch(edited).expect("a plain plate");
        assert_solid(&d, id, 32000.0, v(-20.0, -10.0, 0.0), v(60.0, 30.0, 10.0));
        // With a gap in the outline the body waits, and so does the sketch.
        let whole = sketch.clone();
        sketch.remove(&[0]);
        d.put_sketch(sketch);
        assert!(d.follow_sketch(edited).is_err_and(|e| e.contains("open")));
        d.put_sketches_away();
        assert_eq!(d.sketches.len(), 1);
        assert_solid(&d, id, 32000.0, v(-20.0, -10.0, 0.0), v(60.0, 30.0, 10.0));
        d.put_sketch(whole);
        d.put_sketches_away();
        assert!(d.sketches.is_empty());
    }

    #[test]
    fn test_edges_of_an_extrusion_are_rounded_also_when_it_is_larger() {
        let mut d = Design::default();
        let sketch = draw(&mut d, BasePlane::Plate.into(), plate);
        let id = d.extrude(sketch, 5.0, false).expect("a solid");
        let body = d.body_mut(id).expect("a body");
        body.resize(v(80.0, 40.0, 30.0));
        let edges = vec![v(1.0, 1.0, 0.0)];
        body.features = vec![Feature::Fillet { radius: 4.0, edges }];
        let volume = (PLATE * 4.0 - 16.0 * (1.0 - PI / 4.0)) * 30.0;
        assert_solid(&d, id, volume, v(-20.0, -10.0, 0.0), v(60.0, 30.0, 30.0));
        let body = d.body_mut(id).expect("a body");
        body.resize(v(80.0, 41.0, 30.0));
        assert!(body.solid().is_err_and(|e| e.contains("unevenly")));
        assert!(d.edit_sketch_of(id).is_err());
    }

    #[test]
    fn test_solids_come_back_from_the_file_and_from_their_mirror_image() {
        let mut d = Design::default();
        let slanted = Workplane::facing(v(10.0, 0.0, 5.0), v(1.0, -2.0, 1.0).normalized());
        let profile = draw(&mut d, slanted, plate);
        d.extrude(profile, 7.0, false).expect("a solid");
        let ring = draw(&mut d, BasePlane::Front.into(), |s| {
            s.add_rectangle(at(10.0, 0.0), at(15.0, 4.0));
        });
        d.revolve(ring, Spindle::Y, 100.0).expect("a solid");
        let foot = draw(&mut d, slanted, |s| circle(s, at(1.0, 2.0), 3.0));
        let mut above = slanted;
        above.offset = 12.0;
        let top = draw(&mut d, above, |s| circle(s, at(6.0, 2.0), 4.0));
        d.loft(foot, &[top], true).expect("a solid");
        let bar = draw(&mut d, BasePlane::Front.into(), |s| {
            circle(s, at(1.0, 1.0), 1.0)
        });
        let path = draw(&mut d, BasePlane::Side.into(), |s| {
            s.add(Form::Arc {
                middle: 1,
                from: 0,
                to: 2,
            });
            s.points = vec![at(0.0, 1.0), at(0.0, 21.0), at(20.0, 21.0)];
        });
        d.sweep(bar, path).expect("a solid");

        let back = file::from_json(&file::to_json(&d)).expect("a design");
        assert_eq!(file::to_json(&back), file::to_json(&d));
        let volume = |b: &Body| b.solid().expect("closed").volume();
        for (now, was) in back.bodies.iter().zip(&d.bodies) {
            assert!((now.bounds().min - was.bounds().min).length() < 1e-3);
            let mut mirrored = was.clone();
            mirrored.mirror(0, 0.0);
            // What it is made of is mirrored as well, not just its surface.
            let (seen, kind) = (mirrored.bounds(), mirrored.kind.clone());
            let BodyKind::Sketch(solid) = kind else {
                panic!("no longer a sketch");
            };
            mirrored
                .set_making(solid.making().clone())
                .expect("a solid");
            // Round parts are not cut into the same triangles. The loft is truly 464.96;
            // on macOS the two are 464.82 and 462.35.
            let (now, before) = (volume(&mirrored), volume(was));
            assert!(
                (now / before - 1.0).abs() < 1e-2,
                "{}: {now} {before}",
                was.name
            );
            let again = mirrored.bounds();
            let far = (again.min - seen.min).length() + (again.max - seen.max).length();
            assert!(far < 0.05, "{}: {again:?} {seen:?}", was.name);
        }
        // Taken apart, the sketches are where they were drawn.
        let id = d.bodies[2].id;
        let sketches = d.back_to_sketches(id).expect("two sketches");
        assert_eq!((sketches.len(), d.bodies.len()), (2, 3));
        let place = |s: &Sketch, p| s.placed(p);
        let first = (slanted, at(1.0, 2.0));
        for (sketch, (plane, p)) in d.sketches.iter().zip([first, (above, at(6.0, 2.0))]) {
            let own = v(p.x as f32, p.y as f32, 0.0);
            let far = (place(sketch, sketch.points[0]) - plane.point(own)).length();
            assert!(far < 1e-2, "{far}");
        }
        assert!(DesignDoc::new(d).is_ok());
    }

    /// The design with its shapes worked out.
    fn worked_out(design: Design) -> (DesignDoc, Scene) {
        let (mut doc, mut scene) = (DesignDoc::default(), Scene::default());
        doc.edit(|d| *d = design).expect("valid");
        scene.settle(&doc);
        (doc, scene)
    }

    fn values(id: &str) -> Values {
        Values::new(SORTS.iter().find(|s| s.id == id).expect("a sort"))
    }

    fn round(radius: f32) -> Primitive {
        Primitive::Cylinder {
            radius,
            height: 6.0,
            sides: 64,
        }
    }

    fn bounds_on_plate(sketch: &Sketch) -> (Vec2, Vec2) {
        let places = (0..sketch.curves.len()).flat_map(|i| sketch.flattened(i, 1e-4));
        let (xs, ys): (Vec<f64>, Vec<f64>) = places.map(|p| (p.x, p.y)).unzip();
        let least = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
        let most = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        (at(least(&xs), least(&ys)), at(most(&xs), most(&ys)))
    }

    #[test]
    fn test_a_text_becomes_a_sketch() {
        let mut design = Design::default();
        let text = values("text");
        let foot = Vec3::new(20.0, -30.0, 0.0);
        let id = design.add_part_at(text, foot, 0.0, false).expect("a text");
        let (doc, scene) = worked_out(design);
        let was = scene.body(id).expect("worked out").clone();
        let mut design = doc.design().clone();
        let sketch = design.outline_to_sketch(&[id], &scene).expect("a sketch");
        assert_eq!(design.bodies.len(), 1, "the text stays");
        let made = design.extrude(sketch, was.bounds.size().z, false);
        let made = design.body(made.expect("closed outlines")).expect("a body");
        let solid = made.solid().expect("a solid");
        // The arcs go round a little outside of the text's short straight sides.
        let volume = solid.volume();
        assert!((volume / was.volume - 1.0).abs() < 2e-3, "{volume}");
        let text = RustManifold::from_mesh(&was.mesh).expect("solid").shadow();
        for (one, other) in [(solid.shadow(), text.clone()), (text, solid.shadow())] {
            let outside = one.without(&other.grown_round(0.02, 32)).area();
            assert!(outside < 1e-6, "{outside}");
        }
        assert!((made.bounds().center() - was.bounds.center()).length() < 1e-2);
    }

    #[test]
    fn test_round_parts_stay_round() {
        let mut design = Design::default();
        let id = design.add_primitive(round(10.0));
        design.body_mut(id).expect("a body").position = Vec3::new(30.0, 12.0, 3.0);
        let (doc, scene) = worked_out(design);
        let mut design = doc.design().clone();
        // On the plate, wherever the workplane is.
        design.workplane = Some(lifted(BasePlane::Front, 5.0));
        let id = design.outline_to_sketch(&[id], &scene).expect("a sketch");
        let sketch = design.sketch(id).expect("in the design");
        assert_eq!(sketch.plane, BasePlane::Plate.into());
        let [curve] = sketch.curves.as_slice() else {
            panic!("{:?}", sketch.curves);
        };
        let Form::Circle { middle, radius } = curve.form else {
            panic!("{curve:?}");
        };
        assert!((radius - 10.0).abs() < 1e-3);
        assert!((sketch.points[middle] - at(30.0, 12.0)).length() < 1e-3);
    }

    #[test]
    fn test_a_turned_mesh_keeps_its_place() {
        let mut design = Design::default();
        let id = design.add_primitive(round(10.0));
        let body = design.body_mut(id).expect("a body");
        body.position = Vec3::new(-41.0, 17.0, 20.0);
        body.rotation = Vec3::new(35.0, 20.0, 70.0);
        body.kind = BodyKind::Mesh(Surface::centred(body.kind.mesh()).0);
        let (doc, scene) = worked_out(design);
        let mut design = doc.design().clone();
        let bounds = scene.body(id).expect("worked out").bounds;
        let id = design.outline_to_sketch(&[id], &scene).expect("a sketch");
        let (low, high) = bounds_on_plate(design.sketch(id).expect("a sketch"));
        let on_plate = |p: Vec3| at(p.x.into(), p.y.into());
        assert!((low - on_plate(bounds.min)).length() < 1e-2, "{low:?}");
        assert!((high - on_plate(bounds.max)).length() < 1e-2, "{high:?}");
    }

    #[test]
    fn test_too_many_parts_are_refused() {
        let mesh = Mesh::joined((0..=MAX_PARTS / 4).map(|i| {
            let place = Vec3::new((i % 100) as f32, (i / 100) as f32, 0.0) * 2.0;
            Mesh::cube(Vec3::new(1.0, 1.0, 1.0)).moved(place)
        }));
        let mut design = Design::default();
        let id = design.add_primitive(round(10.0));
        design.body_mut(id).expect("a body").kind = BodyKind::Mesh(Surface::centred(mesh).0);
        let (doc, scene) = worked_out(design);
        let mut design = doc.design().clone();
        let why = design
            .outline_to_sketch(&[id], &scene)
            .expect_err("refused");
        assert!(why.contains("too many for a sketch"), "{why}");
        assert_eq!(design, *doc.design());
    }

    #[test]
    fn test_to_rectangle() {
        use crate::settings_registry::Value;
        let mut design = Design::default();
        let ids = [20.0, 40.0].map(|x| {
            let id = design.add_primitive(round(10.0));
            let body = design.body_mut(id).expect("a body");
            body.position = Vec3::new(x, 5.0, 8.0);
            body.colour = [1, 2, 3];
            body.print.set("walls", Value::Count(5));
            id
        });
        let (mut doc, scene) = worked_out(design);
        let made = doc
            .edit(|d| d.replace_by_rectangle(&ids, &scene))
            .expect("valid");
        let made = made.expect("a rectangle");
        let [body] = doc.design().bodies.as_slice() else {
            panic!("one body");
        };
        assert_eq!((body.id, body.colour, body.hole), (made, [1, 2, 3], false));
        assert_eq!(body.print.get("walls"), Some(Value::Count(5)));
        let BodyKind::Part(part) = &body.kind else {
            panic!("a flat shape");
        };
        assert_eq!(part.values().sort().id, "flat-rectangle");
        assert!((body.kind.size() - Vec3::new(40.0, 20.0, 6.0)).length() < 1e-3);
        assert!((body.position - Vec3::new(30.0, 5.0, 8.0)).length() < 1e-3);
    }

    #[test]
    fn test_a_box_too_large_for_a_rectangle_is_refused() {
        let mut design = Design::default();
        let ids = [-600.0, 600.0].map(|x| {
            let id = design.add_primitive(round(10.0));
            design.body_mut(id).expect("a body").position.x = x;
            id
        });
        let (doc, scene) = worked_out(design);
        let mut design = doc.design().clone();
        let why = design
            .replace_by_rectangle(&ids, &scene)
            .expect_err("refused");
        assert!(why.contains("1000 mm"), "{why}");
        assert_eq!(design, *doc.design());
    }

    #[test]
    fn test_a_rectangle_takes_over_notes_bundle_and_place() {
        let mut design = Design::default();
        let ids = [0.0, 30.0, 60.0].map(|x| {
            let id = design.add_primitive(round(10.0));
            design.body_mut(id).expect("a body").position.x = x;
            id
        });
        design.bundle(&ids);
        let bundle = design.body(ids[0]).expect("a body").bundle;
        assert!(bundle.is_some());
        let noted = Vec3::new(30.0, 0.0, 3.0);
        let anchor = Anchor::on(design.body(ids[1]).expect("a body"), noted);
        design.add_note(anchor, "Here");
        design.body_mut(ids[0]).expect("a body").hole = true;
        design.body_mut(ids[1]).expect("a body").colour = [9, 8, 7];
        let (mut doc, scene) = worked_out(design);
        let made = doc.edit(|d| d.replace_by_rectangle(&ids[..2], &scene));
        let made = made.expect("valid").expect("a rectangle");
        let design = doc.design();
        assert_eq!(design.bodies[0].id, made, "at the first one's place");
        assert_eq!(design.bodies[0].bundle, bundle);
        assert_eq!(design.bodies[0].colour, [9, 8, 7], "of the first solid");
        let [note] = design.notes.as_slice() else {
            panic!("the note is gone");
        };
        let (_, at) = design.note_place(note).expect("on the rectangle");
        assert!((at - noted).length() < 1e-3, "{at:?}");
    }

    #[test]
    fn test_a_rectangle_can_be_as_thin_as_its_smallest_size() {
        for x in [0.0, 12.3, -77.7, 101.0] {
            let mut design = Design::default();
            let id = design.add_primitive(Primitive::Box {
                x: 0.01,
                y: 20.0,
                z: 5.0,
            });
            design.body_mut(id).expect("a body").position.x = x;
            let (doc, scene) = worked_out(design);
            let mut design = doc.design().clone();
            assert!(design.replace_by_rectangle(&[id], &scene).is_ok(), "at {x}");
        }
    }

    #[test]
    fn test_a_replaced_body_takes_its_open_sketch_along() {
        let mut design = Design::default();
        let sketch = draw(&mut design, BasePlane::Plate.into(), plate);
        let id = design.extrude(sketch, 5.0, false).expect("a solid");
        design.edit_sketch_of(id).expect("its sketch");
        let (doc, scene) = worked_out(design);
        let mut design = doc.design().clone();
        design.replace_by_rectangle(&[id], &scene).expect("made");
        assert!(design.sketches.is_empty());
    }
}

//! Reliefs: height maps made from pictures, with a flat foot, upright sides and a top that
//! follows how dark the picture is.
//!
//! A relief keeps only how high each sample of it is. Its mesh, which can have a million
//! triangles, is made each time it is asked for, so that is best left to the scene's thread.

use super::body::{Body, BodyKind};
use super::underlay::Picture;
use super::{BodyId, Design};
use crate::geometry::{Bounds, Vec3};
use crate::model::Mesh;
use image::imageops::{resize, FilterType};
use image::{ImageBuffer, Luma};
use std::sync::Arc;

/// The most samples that a relief is made of.
pub const MOST_SAMPLES: usize = 250_000;
/// The least height of a relief's thinnest place, in mm.
pub const LEAST_HEIGHT: f64 = 0.2;
/// The most that a side or a height can be, in mm.
pub const MOST_MM: f64 = 1000.0;
/// The least and most samples to an inch.
pub const PPI: [f64; 2] = [1.0, 1000.0];
/// The least width or depth, in mm.
const LEAST_MM: f64 = 0.1;
const INCH_MM: f64 = 25.4;

/// How greys are made of only two heights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Dither {
    /// Not at all: the height follows the grey.
    #[default]
    None,
    /// High where it is darker than a limit.
    Threshold,
    FloydSteinberg,
    Atkinson,
    Bayer,
}

impl Dither {
    pub const ALL: [Self; 5] = [
        Self::None,
        Self::Threshold,
        Self::FloydSteinberg,
        Self::Atkinson,
        Self::Bayer,
    ];

    /// What to call it in the window.
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None, smooth heights",
            Self::Threshold => "Threshold",
            Self::FloydSteinberg => "Floyd-Steinberg",
            Self::Atkinson => "Atkinson",
            Self::Bayer => "Bayer",
        }
    }

    /// Its name in a project file.
    pub fn key(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Threshold => "threshold",
            Self::FloydSteinberg => "floyd",
            Self::Atkinson => "atkinson",
            Self::Bayer => "bayer",
        }
    }
}

/// What can be set on a relief.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    /// Its width in mm. The depth follows from the picture.
    pub x: f64,
    /// How high it is where the picture is white, in mm.
    pub low: f64,
    /// How high it is where the picture is black, in mm.
    pub high: f64,
    /// Samples to an inch.
    pub ppi: f64,
    /// High where the picture is light instead.
    pub invert: bool,
    pub dither: Dither,
    /// With `Dither::Threshold`: from this brightness on (0 to 255) it is low.
    pub threshold: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            x: 100.0,
            low: 0.8,
            high: 3.0,
            ppi: 63.5,
            invert: false,
            dither: Dither::None,
            threshold: 127,
        }
    }
}

impl Settings {
    /// Brings the numbers into range, for a picture this many times as deep as wide.
    fn clamp(&mut self, form: f64) {
        let new = Self::default();
        let fit = |v: f64, new: f64, least: f64, most: f64| match v.is_finite() {
            true => v.clamp(least, most),
            false => new,
        };
        // Neither side may leave the range. A picture so long that one has to is as wide as
        // it can be.
        let most = MOST_MM.min(MOST_MM / form);
        self.x = fit(self.x, new.x, LEAST_MM.max(LEAST_MM / form).min(most), most);
        self.low = fit(self.low, new.low, LEAST_HEIGHT, MOST_MM);
        self.high = fit(self.high, new.high, self.low, MOST_MM).max(self.low);
        self.ppi = fit(self.ppi, new.ppi, PPI[0], PPI[1]);
    }
}

/// How many samples a relief of this size has across and back, and whether that is fewer
/// than asked for.
pub fn samples(x: f64, y: f64, ppi: f64) -> (usize, usize, bool) {
    let count = |mm: f64| (mm / INCH_MM * ppi).round().max(2.0);
    let (across, back) = (count(x), count(y));
    let most = MOST_SAMPLES as f64;
    if across * back <= most {
        return (across as usize, back as usize, false);
    }
    let by = (most / (across * back)).sqrt();
    let across = (across * by).floor().clamp(2.0, most / 2.0);
    let back = (back * by).floor().clamp(2.0, (most / across).floor());
    let across = across.min((most / back).floor());
    (across as usize, back as usize, true)
}

/// How dark each sample is, from 0 to 255, in rows from the back.
#[derive(Debug, PartialEq, Eq)]
struct Grid {
    across: usize,
    back: usize,
    /// Whether there are fewer samples than asked for.
    reduced: bool,
    levels: Vec<u8>,
    most: u8,
}

impl Grid {
    fn of(picture: &Picture, settings: &Settings) -> Self {
        let (across, back, reduced) = samples(settings.x, settings.x * form(picture), settings.ppi);
        let (wide, high) = picture.pixels().dimensions();
        let dark: ImageBuffer<Luma<f32>, Vec<f32>> =
            ImageBuffer::from_fn(wide, high, |x, y| Luma([picture.darkness(x, y)]));
        let dark = resize(&dark, across as u32, back as u32, FilterType::Triangle);
        let level = |d: &f32| {
            let level = (d.clamp(0.0, 1.0) * 255.0).round() as u8;
            if settings.invert {
                255 - level
            } else {
                level
            }
        };
        let mut levels: Vec<u8> = dark.as_raw().iter().map(level).collect();
        dither(&mut levels, across, settings);
        Self {
            most: levels.iter().copied().max().unwrap_or(0),
            across,
            back,
            reduced,
            levels,
        }
    }
}

// The ways to dither are from gcodekit6 (crates/gcodekit6-camtools/src/laser_engraver.rs),
// Copyright (c) 2024-2026 Tim Hawkins and GCodeKit Contributors, Copyright (c) 2026 feveal,
// under the MIT licence, whose terms are those in the LICENSE file of this program.

/// Leaves only 0 and 255 in rows of levels this long, unless the settings say otherwise.
fn dither(levels: &mut [u8], across: usize, settings: &Settings) {
    /// How far across and back a part of the error goes, and how large a part.
    type Share = (isize, usize, f32);
    const FLOYD_STEINBERG: [Share; 4] = [
        (1, 0, 7.0 / 16.0),
        (-1, 1, 3.0 / 16.0),
        (0, 1, 5.0 / 16.0),
        (1, 1, 1.0 / 16.0),
    ];
    const EIGHTH: f32 = 1.0 / 8.0;
    const ATKINSON: [Share; 6] = [
        (1, 0, EIGHTH),
        (2, 0, EIGHTH),
        (-1, 1, EIGHTH),
        (0, 1, EIGHTH),
        (1, 1, EIGHTH),
        (0, 2, EIGHTH),
    ];
    const BAYER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    let black = |dark: bool| if dark { 255 } else { 0 };
    let shares: &[Share] = match settings.dither {
        Dither::None => return,
        Dither::Threshold => {
            let limit = settings.threshold;
            levels.iter_mut().for_each(|l| *l = black(255 - *l < limit));
            return;
        }
        Dither::Bayer => {
            for (i, l) in levels.iter_mut().enumerate() {
                let limit = BAYER[i / across % 4][i % across % 4] * 16 + 8;
                *l = black(255 - *l < limit);
            }
            return;
        }
        Dither::FloydSteinberg => &FLOYD_STEINBERG,
        Dither::Atkinson => &ATKINSON,
    };
    let mut wanted: Vec<f32> = levels.iter().map(|l| f32::from(*l)).collect();
    for i in 0..levels.len() {
        levels[i] = black(wanted[i] > 127.0);
        let error = wanted[i] - f32::from(levels[i]);
        for (x, y, share) in shares {
            let to = (i % across).checked_add_signed(*x).filter(|x| *x < across);
            let to = to.map(|x| (i / across + y) * across + x);
            if let Some(next) = to.and_then(|to| wanted.get_mut(to)) {
                *next += error * share;
            }
        }
    }
}

/// How many times as deep as wide a picture is.
fn form(picture: &Picture) -> f64 {
    let (wide, high) = picture.pixels().dimensions();
    f64::from(high.max(1)) / f64::from(wide.max(1))
}

/// A picture as a height map.
#[derive(Clone, Debug)]
pub struct Relief {
    picture: Arc<Picture>,
    settings: Settings,
    /// Whether it is the mirror image, left to right, of the picture.
    mirrored: bool,
    grid: Arc<Grid>,
}

impl PartialEq for Relief {
    /// The grid follows from the rest.
    fn eq(&self, other: &Self) -> bool {
        self.settings == other.settings
            && self.mirrored == other.mirrored
            && (Arc::ptr_eq(&self.picture, &other.picture) || self.picture == other.picture)
    }
}

impl Relief {
    /// A relief of this picture. Settings that are out of range are brought into it.
    pub fn of(picture: Arc<Picture>, mut settings: Settings) -> Self {
        settings.clamp(form(&picture));
        Self {
            grid: Arc::new(Grid::of(&picture, &settings)),
            picture,
            settings,
            mirrored: false,
        }
    }

    /// The same picture with other settings.
    pub fn with(&self, mut settings: Settings) -> Self {
        settings.clamp(form(&self.picture));
        let heights_only = Settings {
            low: self.settings.low,
            high: self.settings.high,
            ..settings
        };
        let mut new = self.clone();
        if heights_only != self.settings {
            new.grid = Arc::new(Grid::of(&self.picture, &settings));
        }
        new.settings = settings;
        new
    }

    pub fn picture(&self) -> &Arc<Picture> {
        &self.picture
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn is_mirrored(&self) -> bool {
        self.mirrored
    }

    /// The mirror image, left to right.
    pub fn mirrored(&self) -> Self {
        Self {
            mirrored: !self.mirrored,
            ..self.clone()
        }
    }

    /// Whether it has fewer samples than its resolution asks for.
    pub fn is_reduced(&self) -> bool {
        self.grid.reduced
    }

    /// How far its samples are apart, in mm.
    pub fn spacing(&self) -> f64 {
        self.settings.x / (self.grid.across - 1) as f64
    }

    /// How high it is at a level, in mm.
    fn height(&self, level: u8) -> f64 {
        let Settings { low, high, .. } = self.settings;
        low + (high - low) * f64::from(level) / 255.0
    }

    /// Width, depth and height.
    pub fn size(&self) -> Vec3 {
        let Settings { x, .. } = self.settings;
        let y = x * form(&self.picture);
        Vec3::new(x as f32, y as f32, self.height(self.grid.most) as f32)
    }

    /// The same made this size. Its width and depth stay in proportion: the one that changes
    /// most counts. Both heights change with its height, as far as both can.
    pub fn with_size(&self, size: Vec3) -> Self {
        let now = self.size();
        let (x, y, z) = (size.x / now.x, size.y / now.y, size.z / now.z);
        let far = |by: f32| by.max(1.0 / by);
        let by = f64::from(if far(y) > far(x) { y } else { x });
        let settings = self.settings;
        let up = f64::from(z).clamp(LEAST_HEIGHT / settings.low, MOST_MM / settings.high);
        self.with(Settings {
            x: settings.x * by,
            low: settings.low * up,
            high: settings.high * up,
            ..settings
        })
    }

    /// The same samples stretched by these factors, of which X and Y are the same; `None`
    /// when its settings would leave their range.
    pub(super) fn stretched(&self, by: Vec3) -> Option<Self> {
        let (across, up) = (f64::from(by.x), f64::from(by.z));
        let now = self.settings;
        let wanted = Settings {
            x: now.x * across,
            low: now.low * up,
            high: now.high * up,
            ppi: now.ppi / across,
            ..now
        };
        let made = self.with(wanted);
        (*made.settings() == wanted && made.grid.across == self.grid.across).then_some(made)
    }

    /// The points of the top, in rows from the back, with the relief's middle at the origin.
    fn top(&self) -> impl Iterator<Item = Vec3> + '_ {
        let half = self.size() * 0.5;
        let grid = &*self.grid;
        let part = |i: usize, count: usize| i as f32 / (count - 1) as f32 * 2.0 - 1.0;
        let side = if self.mirrored { -1.0 } else { 1.0 };
        grid.levels.iter().enumerate().map(move |(i, level)| {
            let (across, back) = (i % grid.across, i / grid.across);
            Vec3::new(
                half.x * part(across, grid.across) * side,
                -half.y * part(back, grid.back),
                self.height(*level) as f32 - half.z,
            )
        })
    }

    /// The closed surface, with its middle at the origin: a grid of points for the top, the
    /// same below, and a wall around them.
    pub fn mesh(&self) -> Mesh {
        let Grid { across, back, .. } = *self.grid;
        let foot = -self.size().z * 0.5;
        let top: Vec<Vec3> = self.top().collect();
        let below = |i: usize| Vec3 { z: foot, ..top[i] };
        let last = (back - 1) * across;
        let mut triangles = Vec::with_capacity(4 * top.len());
        for row in (0..last).step_by(across) {
            for i in row..row + across - 1 {
                let (a, b, c, d) = (i + across, i + across + 1, i + 1, i);
                for [a, b, c] in [[a, b, c], [a, c, d]] {
                    triangles.push([top[a], top[b], top[c]]);
                    triangles.push([below(a), below(c), below(b)]);
                }
            }
        }
        // Anticlockwise from the front left corner.
        let front = last..last + across - 1;
        let right = (1..back).rev().map(|r| (r + 1) * across - 1);
        let behind = (1..across).rev();
        let left = (0..back - 1).map(|r| r * across);
        let mut around: Vec<usize> = front.chain(right).chain(behind).chain(left).collect();
        around.push(last);
        for ends in around.windows(2) {
            let (a, b) = (ends[0], ends[1]);
            triangles.push([below(a), below(b), top[b]]);
            triangles.push([below(a), top[b], top[a]]);
        }
        if self.mirrored {
            triangles.iter_mut().for_each(|t| t.swap(1, 2));
        }
        let half = self.size() * 0.5;
        let bounds = Bounds {
            min: half * -1.0,
            max: half,
        };
        Mesh::with_bounds(triangles, bounds)
    }

    /// The box around it once it is turned like this, about its middle. Quick, unlike asking
    /// its mesh.
    pub(super) fn bounds(&self, rotation: Vec3) -> Bounds {
        let half = self.size() * 0.5;
        let sides = [-half.x, half.x].into_iter();
        let corners = sides.flat_map(|x| [-half.y, half.y].map(|y| Vec3::new(x, y, -half.z)));
        let [x, y, z] = [(1.0, 0.0, 0.0), (0.0, 1.0, 0.0), (0.0, 0.0, 1.0)]
            .map(|(x, y, z)| Vec3::new(x, y, z).turned(rotation));
        let turned = |p: Vec3| x * p.x + y * p.y + z * p.z;
        if rotation.x == 0.0 && rotation.y == 0.0 {
            // Upright: all that is above the foot's corners is their height.
            let both = corners.flat_map(|c| [c, Vec3 { z: half.z, ..c }]);
            return Bounds::of(both.map(turned));
        }
        Bounds::of(corners.chain(self.top()).map(turned))
    }
}

impl Body {
    /// Gives a relief other settings; its foot stays where it is.
    pub fn set_relief(&mut self, relief: Relief) {
        let taller = relief.size().z - self.kind.size().z;
        let up = Vec3::new(0.0, 0.0, taller / 2.0).turned(self.rotation);
        self.position = self.position + up;
        self.kind = BodyKind::Relief(relief);
    }
}

impl Design {
    /// Adds a relief standing on the workplane, or at the middle of the active plate.
    pub fn add_relief(&mut self, name: String, relief: Relief) -> BodyId {
        let middle = Vec3::new(0.0, 0.0, relief.size().z / 2.0);
        let id = self.add_body(name, BodyKind::Relief(relief), middle);
        let plane = self.workplane;
        if let (Some(plane), Some(body)) = (plane, self.body_mut(id)) {
            plane.place(body);
        }
        id
    }
}

#[cfg(test)]
pub mod tests {
    use super::super::body::BodyKind;
    use super::super::group::{combine, GroupOp};
    use super::super::kernel::{is_watertight, Kernel, RustManifold};
    use super::super::primitive::Primitive;
    use super::super::{Design, DesignDoc};
    use super::*;
    use image::{Rgba, RgbaImage};

    const DITHERS: [Dither; 4] = [
        Dither::Threshold,
        Dither::FloydSteinberg,
        Dither::Atkinson,
        Dither::Bayer,
    ];

    pub fn picture(wide: u32, high: u32, grey: impl Fn(u32, u32) -> u8) -> Picture {
        let pixels = RgbaImage::from_fn(wide, high, |x, y| {
            let v = grey(x, y);
            Rgba([v, v, v, 255])
        });
        Picture::of(pixels).expect("a picture")
    }

    /// One sample for each pixel, 1 mm apart.
    fn relief(picture: Picture, change: impl Fn(&mut Settings)) -> Relief {
        let mut settings = Settings {
            x: f64::from(picture.pixels().width()),
            ppi: 25.4,
            ..Settings::default()
        };
        change(&mut settings);
        Relief::of(Arc::new(picture), settings)
    }

    /// The heights of the top, above the foot.
    fn heights(relief: &Relief) -> Vec<f32> {
        let foot = relief.size().z / 2.0;
        let mesh = relief.mesh();
        let top = mesh.triangles().iter().flatten().map(|p| p.z + foot);
        let mut heights: Vec<f32> = top.filter(|z| *z > 0.1).collect();
        heights.sort_by(f32::total_cmp);
        heights.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        heights
    }

    fn volume(relief: &Relief) -> f64 {
        RustManifold::from_mesh(&relief.mesh())
            .expect("a closed solid")
            .volume()
    }

    #[test]
    fn test_plain_pictures() {
        let clear = || {
            let pixels = RgbaImage::from_pixel(40, 20, Rgba([0, 0, 0, 0]));
            Picture::of(pixels).expect("a picture")
        };
        let (black, white) = (|| picture(40, 20, |_, _| 0), || picture(40, 20, |_, _| 255));
        for (made, invert, high) in [
            (black(), false, 3.0),
            (white(), false, 0.8),
            (clear(), false, 0.8),
            (black(), true, 0.8),
            (white(), true, 3.0),
        ] {
            let relief = relief(made, |s| s.invert = invert);
            let size = relief.size();
            assert_eq!((size.x, size.y), (40.0, 20.0));
            assert!((size.z - high).abs() < 1e-5, "{size:?}");
            let whole = 800.0 * f64::from(high);
            assert!((volume(&relief) / whole - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn test_every_dither_gives_a_closed_solid() {
        let pictures = [
            |x: u32, _: u32| (x * 6) as u8,
            |x: u32, y: u32| if (x + y).is_multiple_of(2) { 0 } else { 255 },
        ];
        for grey in pictures {
            for dither in [Dither::None].into_iter().chain(DITHERS) {
                let relief = relief(picture(40, 30, grey), |s| s.dither = dither);
                let mesh = relief.mesh();
                assert!(is_watertight(&mesh), "{dither:?}");
                let made = volume(&relief);
                assert!(made > 1200.0 * 0.8 && made < 1200.0 * 3.0, "{made}");
                // What is said without the mesh is so.
                let bounds = mesh.bounds();
                assert_eq!(bounds.size(), relief.size());
                assert!(bounds.center().length() < 1e-5);
            }
        }
    }

    #[test]
    fn test_dithering_uses_two_heights() {
        let slope = || picture(40, 30, |x, _| (x * 6) as u8);
        assert!(heights(&relief(slope(), |_| {})).len() > 30);
        for dither in DITHERS {
            let found = heights(&relief(slope(), |s| s.dither = dither));
            assert_eq!(found.len(), 2, "{dither:?} {found:?}");
            assert!((found[0] - 0.8).abs() < 1e-4 && (found[1] - 3.0).abs() < 1e-4);
        }
    }

    #[test]
    fn test_dithering_keeps_the_darkness() {
        for grey in [64, 128, 192] {
            for dither in [Dither::FloydSteinberg, Dither::Bayer] {
                let relief = relief(picture(80, 80, |_, _| grey), |s| s.dither = dither);
                let dark = relief.grid.levels.iter().filter(|l| **l == 255).count();
                let share = dark as f64 / relief.grid.levels.len() as f64;
                let wanted = 1.0 - f64::from(grey) / 255.0;
                assert!((share - wanted).abs() < 0.03, "{dither:?} {grey} {share}");
            }
        }
    }

    #[test]
    fn test_the_threshold_is_the_darkest_light() {
        let slope = || picture(256, 2, |x, _| x as u8);
        let dark = |threshold| {
            let relief = relief(slope(), |s| {
                (s.dither, s.threshold) = (Dither::Threshold, threshold);
            });
            let row = &relief.grid.levels[..256];
            row.iter().filter(|l| **l == 255).count()
        };
        assert_eq!((dark(100), dark(200)), (100, 200));
    }

    #[test]
    fn test_the_number_of_samples_is_limited() {
        assert_eq!(samples(100.0, 100.0, 63.5), (250, 250, false));
        let (across, back, reduced) = samples(300.0, 300.0, 1000.0);
        assert!(reduced && across * back <= MOST_SAMPLES && across * back > 240_000);
        for (x, y) in [(1000.0, 0.1), (0.1, 1000.0), (1000.0, 3.0), (0.01, 0.01)] {
            let (across, back, _) = samples(x, y, 1000.0);
            assert!(across >= 2 && back >= 2 && across * back <= MOST_SAMPLES);
        }
        let large = relief(picture(300, 300, |_, _| 90), |s| s.ppi = 1000.0);
        assert!(large.is_reduced());
        assert!(large.spacing() > 0.5);
    }

    #[test]
    fn test_the_picture_is_the_right_way_up() {
        let corner = picture(40, 30, |x, y| if x < 10 && y < 10 { 0 } else { 255 });
        let relief = relief(corner, |_| {});
        let thick = |mesh: &Mesh| {
            let points = mesh.triangles().iter().flatten();
            let high = Bounds::of(points.filter(|p| p.z > 1.0).copied());
            high.center()
        };
        let at = thick(&relief.mesh());
        assert!(at.x < -10.0 && at.y > 5.0, "{at:?}");
        let at = thick(&relief.mirrored().mesh());
        assert!(at.x > 10.0 && at.y > 5.0, "{at:?}");
        assert!(is_watertight(&relief.mirrored().mesh()));
        assert_eq!(relief.mirrored().mirrored(), relief);
    }

    #[test]
    fn test_a_relief_keeps_its_form_and_stands_still_when_it_is_changed() {
        let mut design = Design::default();
        let slope = picture(40, 20, |x, _| (x * 6) as u8);
        let id = design.add_relief("Slope".into(), relief(slope, |_| {}));
        let body = design.body_mut(id).expect("the relief");
        assert_eq!(body.name, "Slope");
        assert!(body.bounds().min.z.abs() < 1e-5);
        body.rotation.z = 30.0;
        for size in [Vec3::new(80.0, 20.0, 3.0), Vec3::new(40.0, 40.0, 3.0)] {
            let mut wide = body.clone();
            wide.resize(size);
            assert!((wide.kind.size() - Vec3::new(80.0, 40.0, 3.0)).length() < 1e-4);
            assert!(wide.bounds().min.z.abs() < 1e-5);
        }
        let BodyKind::Relief(now) = &body.kind else {
            panic!("no relief");
        };
        let mut settings = *now.settings();
        settings.high = 6.0;
        let new = now.with(settings);
        body.set_relief(new);
        assert!(body.bounds().min.z.abs() < 1e-5);
        assert!((body.bounds().max.z - 6.0).abs() < 1e-5);
        // Twice as high: both heights.
        body.resize(Vec3::new(40.0, 20.0, 12.0));
        let BodyKind::Relief(now) = &body.kind else {
            panic!("no relief");
        };
        let settings = now.settings();
        assert!((settings.low - 1.6).abs() < 1e-5 && (settings.high - 12.0).abs() < 1e-5);
        // Said without the mesh, and with it.
        let (said, seen) = (body.bounds(), body.placed_mesh().bounds());
        assert!((said.min - seen.min).length() < 1e-4 && (said.max - seen.max).length() < 1e-4);
    }

    #[test]
    fn test_settings_are_kept_in_range() {
        let odd = relief(picture(40, 20, |_, _| 0), |s| {
            *s = Settings {
                x: f64::NAN,
                low: -3.0,
                high: 0.1,
                ppi: 1e9,
                ..*s
            }
        });
        let s = odd.settings();
        assert_eq!((s.x, s.low, s.high, s.ppi), (100.0, 0.2, 0.2, 1000.0));
        assert!(is_watertight(&odd.mesh()));
        // As deep as anything can be, not as wide.
        let high = relief(picture(10, 100, |_, _| 0), |s| s.x = 900.0);
        assert!((high.size().y - 1000.0).abs() < 1e-2 && (high.size().x - 100.0).abs() < 1e-2);
    }

    #[test]
    fn test_intersect_with_a_circle_clips_it() {
        let mut design = Design::default();
        let id = design.add_relief("Black".into(), relief(picture(40, 40, |_, _| 0), |_| {}));
        let cutter = design.add_primitive(Primitive::Cylinder {
            radius: 10.0,
            height: 20.0,
            sides: 128,
        });
        let bodies: Vec<_> = [id, cutter]
            .iter()
            .filter_map(|id| design.body(*id).cloned())
            .collect();
        let made = combine(GroupOp::Intersect, &bodies).expect("a shape");
        let group = design.group(&[id, cutter], made).expect("a group");
        let solid = design.body(group).expect("the group").solid();
        let volume = solid.expect("a solid").volume();
        let wanted = 100.0 * std::f64::consts::PI * 3.0;
        assert!((volume / wanted - 1.0).abs() < 0.005, "{volume}");
    }

    #[test]
    fn test_the_window_does_not_wait_for_a_relief() {
        let mut doc = DesignDoc::default();
        let large = relief(picture(500, 500, |x, y| (x ^ y) as u8), |_| {});
        let id = doc
            .edit(|d| d.add_relief("Large".into(), large))
            .expect("valid");
        let start = std::time::Instant::now();
        for _ in 0..20 {
            doc.design().body(id).expect("the relief").bounds();
        }
        // The mesh would take far longer than this.
        assert!(start.elapsed().as_secs_f64() < 1.0, "{:?}", start.elapsed());
    }

    #[test]
    fn test_the_outline_of_many_dots_is_a_box() {
        use super::super::outline::Edges;
        let eye = Vec3::new(100.0, -300.0, 200.0);
        let dots = relief(picture(160, 160, |_, _| 128), |s| s.dither = Dither::Bayer);
        assert!(Edges::of(&dots.mesh()).around(eye).is_none());
        let mut design = Design::default();
        let id = design.add_relief("Dots".into(), dots);
        let body = design.body_mut(id).expect("the relief");
        body.rotation = Vec3::new(10.0, 0.0, 30.0);
        let frame = body.frame(body.bounds());
        let lines = Edges::of(&frame).around(eye).expect("lines");
        assert_eq!(lines.len(), 1);
        // It is turned like the relief.
        let (frame, seen) = (frame.bounds(), body.placed_mesh().bounds());
        assert!((frame.min - seen.min).length() < 3.0 && (frame.max - seen.max).length() < 3.0);
    }

    /// Thin lines in a large picture, which grow lighter with fewer samples.
    fn line_art() -> Relief {
        let lines = picture(
            1000,
            700,
            |x, y| if x % 97 < 3 || y % 91 < 3 { 0 } else { 255 },
        );
        Relief::of(Arc::new(lines), Settings::default())
    }

    #[test]
    fn test_the_foot_stays_when_a_side_is_dragged() {
        let sides = [
            // A side, and an upper and a lower corner.
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(-1.0, -1.0, 1.0),
            Vec3::new(1.0, -1.0, -1.0),
        ];
        for (side, tilt) in sides.into_iter().flat_map(|s| [(s, 0.0), (s, 180.0)]) {
            for wide in [30.0, 170.0] {
                let mut design = Design::default();
                let id = design.add_relief("Lines".into(), line_art());
                let body = design.body_mut(id).expect("the relief");
                body.rotation.x = tilt;
                let was = body.kind.size();
                let by = wide / was.x;
                let size = Vec3::new(was.x * by, was.y * by, was.z);
                super::super::tools::resize(body, size, side);
                assert!(
                    (body.kind.size().z - was.z).abs() > 1e-3,
                    "lighter or darker"
                );
                let low = body.bounds().min.z;
                assert!(low.abs() < 1e-4, "{side:?} {tilt} {wide}: {low}");
            }
        }
    }

    #[test]
    fn test_squeezing_a_relief_keeps_its_form() {
        let slope = relief(picture(40, 20, |x, _| (x * 6) as u8), |_| {});
        for (high, back) in [(0.01, 3.0), (0.3, 3.0), (1e6, 3.0)] {
            let size = |z| Vec3::new(40.0, 20.0, z);
            let made = slope.with_size(size(high)).with_size(size(back));
            let s = made.settings();
            assert!(
                (s.low - 0.8).abs() < 1e-4 && (s.high - 3.0).abs() < 1e-4,
                "{s:?}"
            );
        }
        assert!(slope.with_size(Vec3::new(40.0, 20.0, 0.01)).settings().low >= LEAST_HEIGHT);
    }

    #[test]
    fn test_ungrouping_leaves_a_relief_as_it_was_seen() {
        // A tenth is too low, and 30 times too wide.
        for (by, kept) in [
            (0.1, false),
            (0.5, true),
            (1.0, true),
            (1.2, true),
            (30.0, false),
        ] {
            let mut design = Design::default();
            let id = design.add_relief("Lines".into(), line_art());
            let block = design.add_primitive(Primitive::DEFAULTS[0]);
            let bodies: Vec<_> = design.bodies.clone();
            let made = combine(GroupOp::Join, &bodies).expect("a shape");
            let group = design.group(&[id, block], made).expect("a group");
            let body = design.body_mut(group).expect("the group");
            body.kind = body.kind.with_size(body.kind.size() * by);
            design.ungroup(group);
            let body = &design.bodies.iter().find(|b| b.name == "Lines");
            let size = body.expect("the relief").kind.size();
            let wanted = line_art().size() * by;
            assert!(
                (size - wanted).length() < 1e-3 * by.max(1.0),
                "{by}: {size:?} {wanted:?}"
            );
            let relief = matches!(body.expect("it").kind, BodyKind::Relief(_));
            assert_eq!(relief, kept, "{by}");
        }
    }
}

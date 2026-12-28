//! A picture that lies on a sketch's sheet, to draw over or to trace the dark parts of.

use super::sketch::Vec2;
use crate::contour::contour_lines;
use crate::geometry::Point2;
use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, RgbaImage};
use std::io::Cursor;
use std::path::Path;
use std::sync::Arc;

/// The largest file that is read, and the most pixels it can hold.
const MAX_FILE: u64 = 64 << 20;
const MAX_FILE_PIXELS: u64 = 100_000_000;
/// Pictures are kept with at most this many pixels each way.
const MAX_PIXELS: u32 = 1024;
/// How far a traced line may be from the edge in the picture, in pixels.
const WITHIN_PIXELS: f64 = 0.3;
/// Dark spots smaller than this many pixels are left out.
const SPOT_PIXELS: f64 = 12.0;
/// The most lines that one tracing may give.
const MAX_LINES: usize = 3000;
/// How wide a new picture is, in mm.
const WIDTH_MM: f64 = 100.0;

/// A picture, and the PNG file it is saved as.
#[derive(Debug, PartialEq, Eq)]
pub struct Picture {
    pixels: RgbaImage,
    png: Vec<u8>,
}

/// Whether a picture this wide and high can be read.
fn check_pixels((wide, high): (u32, u32)) -> Result<(), String> {
    if u64::from(wide) * u64::from(high) > MAX_FILE_PIXELS {
        return Err("A picture has more than 100 million pixels.".into());
    }
    Ok(())
}

impl Picture {
    /// Reads a PNG or JPEG file and makes it smaller when it is large.
    pub fn read(path: &Path) -> Result<Self, String> {
        let not_read = |e: &dyn std::fmt::Display| format!("It can't be read as a picture: {e}");
        let size = std::fs::metadata(path).map_err(|e| not_read(&e))?.len();
        if size > MAX_FILE {
            return Err("It is larger than 64 MB.".into());
        }
        let bytes = std::fs::read(path).map_err(|e| not_read(&e))?;
        let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format();
        let decoder = reader.map_err(|e| not_read(&e))?.into_decoder();
        let mut decoder = decoder.map_err(|e| not_read(&e))?;
        check_pixels(decoder.dimensions())?;
        // Phones say in the file which way up a photo is.
        let turned = decoder.orientation().map_err(|e| not_read(&e))?;
        let mut image = DynamicImage::from_decoder(decoder).map_err(|e| not_read(&e))?;
        image.apply_orientation(turned);
        if image.width().max(image.height()) > MAX_PIXELS {
            image = image.resize(MAX_PIXELS, MAX_PIXELS, FilterType::Triangle);
        }
        Self::of(image.into_rgba8())
    }

    /// The picture in a PNG file's bytes.
    pub fn from_png(png: Vec<u8>) -> Result<Self, String> {
        let not_read = |e| format!("A picture in it can't be read: {e}");
        let reader = ImageReader::with_format(Cursor::new(&png), ImageFormat::Png);
        let decoder = reader.into_decoder().map_err(not_read)?;
        check_pixels(decoder.dimensions())?;
        let image = DynamicImage::from_decoder(decoder).map_err(not_read)?;
        let pixels = image.into_rgba8();
        Ok(Self { pixels, png })
    }

    pub(super) fn of(pixels: RgbaImage) -> Result<Self, String> {
        let mut png = Vec::new();
        let written = pixels.write_to(&mut Cursor::new(&mut png), ImageFormat::Png);
        written.map_err(|e| format!("The picture can't be kept: {e}"))?;
        Ok(Self { pixels, png })
    }

    pub fn png(&self) -> &[u8] {
        &self.png
    }

    pub fn pixels(&self) -> &RgbaImage {
        &self.pixels
    }

    /// How dark a pixel is, from 0 for white (or nothing) to 1 for black.
    pub(super) fn darkness(&self, x: u32, y: u32) -> f32 {
        let [r, g, b, a] = self.pixels.get_pixel(x, y).0.map(|v| f32::from(v) / 255.0);
        a * (1.0 - (0.299 * r + 0.587 * g + 0.114 * b))
    }
}

/// Where a picture lies on the sheet, and how clearly it shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Underlay {
    pub picture: Arc<Picture>,
    pub middle: Vec2,
    /// In mm. The height follows from it.
    pub width: f64,
    /// From 0, not seen, to 1.
    pub opacity: f32,
}

impl Underlay {
    pub fn new(picture: impl Into<Arc<Picture>>) -> Self {
        Self {
            picture: picture.into(),
            middle: Vec2::default(),
            width: WIDTH_MM,
            opacity: 0.5,
        }
    }

    /// The side of one pixel, in mm.
    fn pixel(&self) -> f64 {
        self.width / f64::from(self.picture.pixels.width().max(1))
    }

    pub fn height(&self) -> f64 {
        self.pixel() * f64::from(self.picture.pixels.height())
    }

    /// The place on the sheet of a place in the picture, both from 0 to 1, with `down`
    /// counted from the top.
    pub fn placed(&self, across: f64, down: f64) -> Vec2 {
        let from_middle = Vec2::new((across - 0.5) * self.width, (0.5 - down) * self.height());
        self.middle + from_middle
    }

    /// The picture as seen in a mirror, left to right, at the other side of the sheet.
    pub fn mirror(&mut self) {
        self.middle.x = -self.middle.x;
        let flipped = image::imageops::flip_horizontal(&self.picture.pixels);
        // INTENTIONAL: what was written as a PNG once can be written again.
        if let Ok(picture) = Picture::of(flipped) {
            self.picture = Arc::new(picture);
        }
    }

    /// The outlines of the parts that are darker than `level` (0 to 1), as corners on the
    /// sheet; each is closed.
    pub fn traced(&self, level: f32) -> Result<Vec<Vec<Vec2>>, String> {
        let (wide, high) = self.picture.pixels.dimensions();
        // One white pixel all around closes what touches the border. Rows are counted from
        // the bottom, as the sheet's Y goes.
        let inside =
            |i: usize, size: u32| u32::try_from(i).ok()?.checked_sub(1).filter(|i| *i < size);
        let dark = |i: usize, j: usize| match (inside(i, wide), inside(j, high)) {
            (Some(x), Some(y)) => self.picture.darkness(x, high - 1 - y) - level,
            _ => -level,
        };
        let lines = contour_lines(
            Point2::new(-0.5, -0.5),
            1.0,
            wide as usize + 1,
            high as usize + 1,
            &dark,
        );
        let corner = self.placed(0.0, 1.0);
        let mut outlines = Vec::new();
        let mut count = 0;
        for line in lines {
            let mut line: Vec<Vec2> = line
                .iter()
                .map(|p| Vec2::new(f64::from(p.x), f64::from(p.y)))
                .collect();
            // It ends where it starts.
            line.pop();
            if area(&line).abs() < SPOT_PIXELS {
                continue;
            }
            let line = squared(&simpler(&line, WITHIN_PIXELS));
            count += line.len();
            if line.len() > 2 {
                let place = |p: &Vec2| corner + *p * self.pixel();
                outlines.push(line.iter().map(place).collect());
            }
        }
        match count {
            0 => Err("Nothing in the picture is that dark.".into()),
            n if n > MAX_LINES => Err(format!(
                "That gives {n} lines, which is too many. Try another darkness or a plainer picture."
            )),
            _ => Ok(outlines),
        }
    }
}

/// The area inside a closed outline; negative when it goes clockwise.
fn area(outline: &[Vec2]) -> f64 {
    let next = outline.iter().cycle().skip(1);
    outline
        .iter()
        .zip(next)
        .map(|(a, b)| a.cross(*b))
        .sum::<f64>()
        / 2.0
}

/// A closed outline with only the corners needed to stay this near to it (the method of
/// Douglas and Peucker).
fn simpler(outline: &[Vec2], within: f64) -> Vec<Vec2> {
    let far = |from: Vec2| {
        let off = |i: &usize| (outline[*i] - from).length();
        (0..outline.len()).max_by(|a, b| off(a).total_cmp(&off(b)))
    };
    // Two places far apart are sure to be corners.
    let Some((a, b)) = outline
        .first()
        .and_then(|p| far(*p))
        .and_then(|a| Some((a, far(outline[a])?)))
        .filter(|(a, b)| a != b)
    else {
        return outline.to_vec();
    };
    let (a, b) = (a.min(b), a.max(b));
    let around: Vec<Vec2> = outline[a..].iter().chain(&outline[..=a]).copied().collect();
    let mut stays = vec![false; around.len()];
    let last = around.len() - 1;
    for i in [0, b - a, last] {
        stays[i] = true;
    }
    let mut parts = vec![(0, b - a), (b - a, last)];
    while let Some((from, to)) = parts.pop() {
        let (start, along) = (around[from], around[to] - around[from]);
        let off = |i: usize| match along.length() {
            0.0 => (around[i] - start).length(),
            long => (along.cross(around[i] - start) / long).abs(),
        };
        let furthest = (from + 1..to).max_by(|a, b| off(*a).total_cmp(&off(*b)));
        if let Some(i) = furthest.filter(|i| off(*i) > within) {
            stays[i] = true;
            parts.extend([(from, i), (i, to)]);
        }
    }
    // The last one is the first again.
    let corners = around.iter().zip(&stays).take(last);
    corners
        .filter(|(_, stays)| **stays)
        .map(|(p, _)| *p)
        .collect()
}

/// A closed outline with its corners put back: a square one is cut off by a pixel when it
/// is traced.
fn squared(outline: &[Vec2]) -> Vec<Vec2> {
    const CUT: f64 = 1.5;
    const LONG: f64 = 4.0;
    let n = outline.len();
    let at = |i: usize| outline[i % n];
    let long = |i: usize| (at(i + 1) - at(i)).length() > LONG;
    // Where the lines before and after a short one would meet.
    let corner = |i: usize| {
        let (before, after) = (at(i) - at(i + n - 1), at(i + 1) - at(i + 2));
        let is_cut = (at(i + 1) - at(i)).length() < CUT && long(i + n - 1) && long(i + 1);
        let along = (at(i + 1) - at(i)).cross(after) / before.cross(after);
        let met = at(i) + before * along;
        (is_cut && along.is_finite() && (met - at(i)).length() < CUT).then_some(met)
    };
    let place = |i: usize| match (corner(i), corner(i + n - 1)) {
        (Some(met), _) => Some(met),
        (None, Some(_)) => None,
        (None, None) => Some(at(i)),
    };
    (0..n).filter_map(place).collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use image::Rgba;

    /// A black square of 40 by 40 pixels with a round hole of radius 10, left of the middle
    /// in a white picture of 100 by 60 pixels.
    pub fn picture() -> Picture {
        let black = |x: u32, y: u32| {
            let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
            let hole = (x - 30.0).hypot(y - 30.0) < 10.0;
            (10.0..50.0).contains(&x) && (10.0..50.0).contains(&y) && !hole
        };
        let pixels = RgbaImage::from_fn(100, 60, |x, y| match black(x, y) {
            true => Rgba([0, 0, 0, 255]),
            false => Rgba([255, 255, 255, 255]),
        });
        Picture::of(pixels).expect("a picture")
    }

    fn close(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-9
    }

    #[test]
    fn test_a_picture_lies_where_it_is_put_and_keeps_its_form() {
        let mut underlay = Underlay::new(picture());
        underlay.width = 50.0;
        underlay.middle = Vec2::new(10.0, -5.0);
        assert_eq!(underlay.height(), 30.0);
        assert!(close(underlay.placed(0.0, 0.0), Vec2::new(-15.0, 10.0)));
        assert!(close(underlay.placed(1.0, 1.0), Vec2::new(35.0, -20.0)));
        underlay.mirror();
        assert!(close(underlay.placed(0.0, 0.0), Vec2::new(-35.0, 10.0)));
        assert_eq!(underlay.picture.darkness(60, 12), 1.0);
        assert_eq!(underlay.picture.darkness(40, 12), 0.0);
    }

    #[test]
    fn test_dark_parts_are_traced_with_their_holes() {
        let mut underlay = Underlay::new(picture());
        underlay.width = 200.0;
        let mut outlines = underlay.traced(0.5).expect("outlines");
        outlines.sort_by(|a, b| area(b).abs().total_cmp(&area(a).abs()));
        let areas: Vec<f64> = outlines.iter().map(|o| area(o).abs()).collect();
        assert_eq!(areas.len(), 2);
        assert!((areas[0] / 6400.0 - 1.0).abs() < 1e-6, "{areas:?}");
        let round = std::f64::consts::PI * 400.0;
        assert!((areas[1] / round - 1.0).abs() < 0.05, "{areas:?}");
        assert_eq!(outlines[0].len(), 4, "{:?}", outlines[0]);
        let left = outlines[0].iter().map(|p| p.x).fold(f64::MAX, f64::min);
        assert!((left + 80.0).abs() < 1e-3, "{left}");
        // White is darker than nothing, but not than this.
        let blank = RgbaImage::from_pixel(8, 8, Rgba([255; 4]));
        let blank = Underlay::new(Picture::of(blank).expect("a picture"));
        assert!(blank.traced(0.5).is_err());
    }

    #[test]
    fn test_large_photos_are_made_smaller() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/temp/underlay");
        std::fs::create_dir_all(&dir).expect("a folder");
        let path = dir.join("large.jpg");
        let large = image::RgbImage::from_pixel(3000, 1500, image::Rgb([200, 0, 0]));
        large.save(&path).expect("written");
        let picture = Picture::read(&path).expect("a picture");
        assert_eq!(picture.pixels.dimensions(), (1024, 512));
        let again = Picture::from_png(picture.png.clone()).expect("a picture");
        assert_eq!(again, picture);
        assert!(check_pixels((20_000, 20_000)).is_err());
        assert!(check_pixels((10_000, 10_000)).is_ok());
        // Cut off, too many pixels, or too large a file.
        let whole = std::fs::read(&path).expect("read");
        std::fs::write(&path, &again.png[..again.png.len() / 2]).expect("written");
        assert!(Picture::read(&path).is_err_and(|e| e.contains("picture")));
        let mut huge = whole;
        let size = huge.windows(4).position(|w| w == [0x0b, 0xb8, 0x03, 0x01]);
        let size = size.expect("its width") - 2;
        huge[size..size + 4].copy_from_slice(&[0xff, 0xff, 0xff, 0xff]);
        std::fs::write(&path, huge).expect("written");
        assert!(Picture::read(&path).is_err_and(|e| e.contains("million")));
        let file = std::fs::File::create(&path).expect("made");
        file.set_len(65 << 20).expect("room");
        assert!(Picture::read(&path).is_err_and(|e| e.contains("64 MB")));
        std::fs::write(&path, b"no picture").expect("written");
        assert!(Picture::read(&path).is_err_and(|e| e.contains("picture")));
        // INTENTIONAL: leftovers in target/temp do no harm.
        let _ = std::fs::remove_dir_all(&dir);
    }
}

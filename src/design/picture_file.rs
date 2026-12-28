//! Flat files of the design's solids: their outline from above, and the view of them.

use super::io::Shape;
use super::lineart::{self, Line, Place};
use super::outline::Edges;
use super::paint;
use super::{dxf, flat, svg};
use crate::model::Triangle;
use crate::raster::{self, Solid};
use crate::view3d::{Camera, View};
use eframe::egui::{Color32, Rect};
use std::io::Cursor;

/// A kind of flat file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlatFormat {
    OutlineSvg,
    OutlineDxf,
    ViewSvg,
    ViewPng,
}

impl FlatFormat {
    pub const ALL: [Self; 4] = [
        Self::OutlineSvg,
        Self::OutlineDxf,
        Self::ViewSvg,
        Self::ViewPng,
    ];

    /// The file name ending, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            Self::OutlineSvg | Self::ViewSvg => "svg",
            Self::OutlineDxf => "dxf",
            Self::ViewPng => "png",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::OutlineSvg => "Outline SVG",
            Self::OutlineDxf => "Outline DXF",
            Self::ViewSvg => "View SVG",
            Self::ViewPng => "View PNG",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Self::OutlineSvg | Self::OutlineDxf => {
                "What the shapes cover seen from above, at true size, with real arcs and circles"
            }
            Self::ViewSvg => "The edges you see in the view now, as lines",
            Self::ViewPng => "The shapes as you see them now, as a picture without background",
        }
    }
}

/// Where the shapes are seen from, and the size of the view.
pub struct Seen {
    pub camera: Camera,
    /// In points.
    pub rect: Rect,
    pub pixels_per_point: f32,
}

/// The shapes as a file of this kind.
pub fn write(format: FlatFormat, shapes: &[Shape], seen: &Seen) -> Result<Vec<u8>, String> {
    let outline = || flat::from_above(shapes.iter().map(Shape::mesh));
    match format {
        FlatFormat::OutlineSvg => {
            let (outlines, size) = outline()?;
            Ok(svg::write(&outlines, size).into_bytes())
        }
        FlatFormat::OutlineDxf => Ok(dxf::write(&outline()?.0).into_bytes()),
        FlatFormat::ViewSvg => {
            let size = [seen.rect.width(), seen.rect.height()];
            Ok(svg::write_lines(&lines(shapes, seen), size).into_bytes())
        }
        FlatFormat::ViewPng => png(shapes, seen),
    }
}

/// The edges of the shapes that can be seen.
fn lines(shapes: &[Shape], seen: &Seen) -> Vec<Line> {
    // How far something must be in front to hide an edge, in mm.
    const IN_FRONT_MM: f64 = 0.05;
    let view = View::new(&seen.camera, seen.rect);
    let place = |p| -> Option<Place> {
        let (at, depth) = view.project(p)?;
        let at = at - seen.rect.min;
        Some([at.x.into(), at.y.into(), 1.0 / f64::from(depth)])
    };
    let mut edges = Vec::new();
    let mut triangles = Vec::new();
    for mesh in shapes.iter().map(Shape::mesh) {
        let drawing = Edges::of(mesh).drawing(view.eye);
        edges.extend(
            drawing
                .iter()
                .filter_map(|[a, b]| Some([place(*a)?, place(*b)?])),
        );
        let faces_eye = |t: &&Triangle| {
            let normal = (t[1] - t[0]).cross(t[2] - t[0]);
            normal.dot(view.eye - t[0]) > 0.0
        };
        let facing = mesh.triangles().iter().filter(faces_eye);
        triangles.extend(facing.filter_map(|[a, b, c]| Some([place(*a)?, place(*b)?, place(*c)?])));
    }
    let near = triangles.iter().flatten().map(|p| p[2]).fold(0.0, f64::max);
    lineart::cut_up(&edges, &triangles, IN_FRONT_MM * near * near).seen
}

/// The shapes as a picture with the pixels of the view.
fn png(shapes: &[Shape], seen: &Seen) -> Result<Vec<u8>, String> {
    // Painted this many times larger and then made smaller, for smooth edges.
    const FINER: usize = 2;
    let pieces: Vec<_> = shapes
        .iter()
        .flat_map(|s| paint::pieces(s.mesh(), s.colour(), s.paint()))
        .collect();
    let solids: Vec<Solid> = pieces
        .iter()
        .map(|([r, g, b], triangles)| Solid {
            triangles,
            color: Color32::from_rgb(*r, *g, *b),
        })
        .collect();
    let size = seen.rect.size() * seen.pixels_per_point;
    let size = [size.x, size.y].map(|n| (n.round() as usize).max(1));
    let fine = raster::paint(
        &seen.camera,
        seen.rect,
        size.map(|n| n * FINER),
        &solids,
        None,
    );
    let mut picture = image::RgbaImage::new(size[0] as u32, size[1] as u32);
    for (x, y, pixel) in picture.enumerate_pixels_mut() {
        let mut sum = [0u32; 4];
        for i in 0..FINER * FINER {
            let (x, y) = (
                x as usize * FINER + i % FINER,
                y as usize * FINER + i / FINER,
            );
            let color = fine.pixels[y * fine.size[0] + x].to_array();
            for (sum, part) in sum.iter_mut().zip(color) {
                *sum += u32::from(part);
            }
        }
        // The solids are opaque, so the sums are of the painted pixels alone.
        let painted = (sum[3] / 255).max(1);
        let [r, g, b] = [0, 1, 2].map(|i| (sum[i] / painted) as u8);
        *pixel = image::Rgba([r, g, b, (sum[3] / (FINER * FINER) as u32) as u8]);
    }
    let mut file = Cursor::new(Vec::new());
    picture
        .write_to(&mut file, image::ImageFormat::Png)
        .map_err(|e| format!("The picture can't be written: {e}"))?;
    Ok(file.into_inner())
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::super::io;
    use super::super::scene::Scene;
    use super::*;
    use crate::design::{Design, DesignDoc};
    use eframe::egui::{pos2, vec2};

    fn seen() -> Seen {
        Seen {
            camera: Camera::for_plate(220.0, 220.0),
            rect: Rect::from_min_size(pos2(30.0, 20.0), vec2(300.0, 200.0)),
            pixels_per_point: 1.5,
        }
    }

    fn shapes() -> Vec<Shape> {
        let mut design = Design::default();
        fixture::named("box").expect("a fixture")(&mut design);
        let doc = DesignDoc::new(design).expect("a design");
        let mut scene = Scene::default();
        scene.settle(&doc);
        io::shapes(&doc, &scene, None).expect("shapes")
    }

    #[test]
    fn test_a_picture_has_the_pixels_of_the_view_and_a_clear_background() {
        let file = write(FlatFormat::ViewPng, &shapes(), &seen()).expect("a picture");
        let picture = image::load_from_memory(&file)
            .expect("a PNG file")
            .to_rgba8();
        assert_eq!(picture.dimensions(), (450, 300));
        assert_eq!(picture.get_pixel(0, 0).0[3], 0);
        assert!(picture.pixels().any(|p| p.0[3] == 255));
    }

    #[test]
    fn test_the_lines_of_a_box_are_its_near_edges() {
        let lines = lines(&shapes(), &seen());
        // The camera looks at its front and its top, which share one of their edges.
        assert_eq!(lines.len(), 7, "{lines:?}");
    }

    #[test]
    fn test_every_kind_is_written() {
        for format in FlatFormat::ALL {
            let file = write(format, &shapes(), &seen()).expect("a file");
            assert!(!file.is_empty(), "{format:?}");
        }
        assert!(write(FlatFormat::OutlineDxf, &[], &seen()).is_err());
    }
}

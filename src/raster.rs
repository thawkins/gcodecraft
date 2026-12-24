//! Solid shapes painted into a picture with a depth per pixel, so that shapes that overlap
//! or cut through each other hide exactly what they should. (`view3d::draw_objects` sorts
//! whole triangles instead, which is only right for shapes that stand apart.)

use crate::geometry::Vec3;
use crate::model::Triangle;
use crate::view3d::{shade, Camera, View, NEAREST};
use eframe::egui::{Color32, ColorImage, Pos2, Rect};

/// How much nearer see-through shapes count as, so that one lying exactly on a solid's
/// face shows instead of flickering.
const GLASS_NEARER: f32 = 1.0005;

/// One shape to paint.
pub struct Solid<'a> {
    pub triangles: &'a [Triangle],
    /// Opaque shapes hide what is behind them; see-through ones tint it, but only
    /// the nearest of them at each pixel.
    pub color: Color32,
}

/// Stripes on faces that lean out too far to print without support.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hatch {
    /// How far from upright a face can lean out, in degrees.
    pub angle: f32,
    pub color: Color32,
    /// How wide each stripe is, in pixels.
    pub stripe: usize,
}

impl Hatch {
    /// Whether a face that faces `normal` leans out too far.
    fn covers(&self, normal: Vec3) -> bool {
        -normal.z > self.angle.to_radians().sin()
    }
}

/// Paints `solids` as the camera sees them in `rect`, on a clear picture of `size`
/// pixels (width and height) that covers `rect`; opaque ones with `hatch`, if given.
pub fn paint(
    cam: &Camera,
    rect: Rect,
    size: [usize; 2],
    solids: &[Solid<'_>],
    hatch: Option<Hatch>,
) -> ColorImage {
    let (clear, opaque): (Vec<&Solid>, Vec<&Solid>) =
        solids.iter().partition(|s| s.color.a() < u8::MAX);
    let mut picture = Layer::new(size);
    picture.add(cam, rect, &opaque, hatch);
    if !clear.is_empty() {
        let mut glass = Layer::new(size);
        glass.add(cam, rect, &clear, None);
        picture.cover_with(&glass);
    }
    ColorImage::new(size, picture.pixels)
}

/// The nearest surface at each pixel.
struct Layer {
    size: [usize; 2],
    /// One over the distance from the eye: 0 where there is nothing.
    nearness: Vec<f32>,
    pixels: Vec<Color32>,
}

impl Layer {
    fn new(size: [usize; 2]) -> Self {
        let count = size[0] * size[1];
        Self {
            size,
            nearness: vec![0.0; count],
            pixels: vec![Color32::TRANSPARENT; count],
        }
    }

    fn add(&mut self, cam: &Camera, rect: Rect, solids: &[&Solid<'_>], hatch: Option<Hatch>) {
        let view = View::new(cam, rect);
        let light = cam.light_dir();
        let scale = [
            self.size[0] as f32 / rect.width(),
            self.size[1] as f32 / rect.height(),
        ];
        for solid in solids {
            for t in solid.triangles {
                let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalized();
                if normal.dot(t[0] - view.eye) > 0.0 {
                    continue;
                }
                let color = shade(solid.color, normal, light);
                // What lies on the plate is carried by it.
                const ON_PLATE: f32 = 0.01;
                let stripes =
                    hatch.filter(|hatch| hatch.covers(normal) && t.iter().any(|p| p.z > ON_PLATE));
                let corners: Vec<[f32; 3]> = in_front(&view, t)
                    .into_iter()
                    .filter_map(|p| view.project(p))
                    .map(|(p, depth): (Pos2, f32)| {
                        [
                            (p.x - rect.min.x) * scale[0],
                            (p.y - rect.min.y) * scale[1],
                            1.0 / depth,
                        ]
                    })
                    .collect();
                for i in 2..corners.len() {
                    self.fill([corners[0], corners[i - 1], corners[i]], color, stripes);
                }
            }
        }
    }

    /// Fills the pixels whose middle is inside a triangle of (x, y, nearness) corners,
    /// where nothing nearer is there yet.
    fn fill(&mut self, [a, b, c]: [[f32; 3]; 3], color: Color32, hatch: Option<Hatch>) {
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        if area == 0.0 || !area.is_finite() {
            return;
        }
        // The pixels whose middles lie between two edges of the picture.
        let span = |lo: f32, hi: f32, end: usize| {
            let first = (lo - 0.5).ceil().max(0.0) as usize;
            let past = ((hi - 0.5).floor() + 1.0).clamp(0.0, end as f32) as usize;
            first..past
        };
        let low = |i: usize| a[i].min(b[i]).min(c[i]);
        let high = |i: usize| a[i].max(b[i]).max(c[i]);
        // How the nearness changes from pixel to pixel: evenly, across a flat face.
        let (nb, nc) = (b[2] - a[2], c[2] - a[2]);
        let across = (nb * (c[1] - a[1]) - nc * (b[1] - a[1])) / area;
        let down = (nc * (b[0] - a[0]) - nb * (c[0] - a[0])) / area;
        for y in span(low(1), high(1), self.size[1]) {
            let py = y as f32 + 0.5;
            // The stretch of this row inside the triangle, from the edges it crosses.
            let (mut left, mut right) = (f32::MAX, f32::MIN);
            for (p, q) in [(a, b), (b, c), (c, a)] {
                if (p[1] <= py) != (q[1] <= py) {
                    // Always worked out from the upper end, so that the neighbour across
                    // this edge gets the very same number and no gap opens between them.
                    let (p, q) = if p[1] <= q[1] { (p, q) } else { (q, p) };
                    let x = p[0] + (q[0] - p[0]) * ((py - p[1]) / (q[1] - p[1]));
                    left = left.min(x);
                    right = right.max(x);
                }
            }
            for x in span(left.max(low(0)), right.min(high(0)), self.size[0]) {
                let nearness = a[2] + across * (x as f32 + 0.5 - a[0]) + down * (py - a[1]);
                let i = y * self.size[0] + x;
                if nearness > self.nearness[i] {
                    self.nearness[i] = nearness;
                    let striped = hatch.filter(|h| (x + y) / h.stripe.max(1) % 2 == 0);
                    self.pixels[i] = striped.map_or(color, |h| h.color);
                }
            }
        }
    }

    /// Lays see-through `glass` over this layer where it is not hidden.
    fn cover_with(&mut self, glass: &Self) {
        for (i, near) in glass.nearness.iter().enumerate() {
            if *near > 0.0 && near * GLASS_NEARER >= self.nearness[i] {
                self.pixels[i] = self.pixels[i].blend(glass.pixels[i]);
            }
        }
    }
}

/// The part of a triangle far enough in front of the eye to be drawn: up to four corners.
fn in_front(view: &View, t: &Triangle) -> Vec<Vec3> {
    // A little past the limit, so that rounding can't put a new corner before it.
    let depth = |p: Vec3| (p - view.eye).dot(view.forward) - NEAREST * 1.01;
    let mut kept = Vec::with_capacity(4);
    for i in 0..3 {
        let (p, q) = (t[i], t[(i + 1) % 3]);
        let (dp, dq) = (depth(p), depth(q));
        if dp >= 0.0 {
            kept.push(p);
        }
        if (dp >= 0.0) != (dq >= 0.0) {
            kept.push(p + (q - p) * (dp / (dp - dq)));
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Mesh;
    use eframe::egui::vec2;

    const SIZE: [usize; 2] = [400, 300];
    const RED: Color32 = Color32::from_rgb(255, 0, 0);
    const BLUE: Color32 = Color32::from_rgb(0, 0, 255);

    fn block(size: Vec3, at: Vec3) -> Vec<Triangle> {
        let mut mesh = Mesh::cube(size);
        for v in mesh.triangles.iter_mut().flatten() {
            *v = *v + at;
        }
        mesh.triangles
    }

    fn view() -> (Camera, Rect) {
        let rect = Rect::from_min_size(Pos2::new(20.0, 10.0), vec2(400.0, 300.0));
        (Camera::for_plate(220.0, 220.0), rect)
    }

    /// The picture's colour where the camera sees `p`.
    fn color_at(p: Vec3, solids: &[Solid<'_>]) -> Color32 {
        let (cam, rect) = view();
        let (at, _) = cam.project(p, rect).expect("in front of the camera");
        let (x, y) = ((at.x - rect.min.x) as usize, (at.y - rect.min.y) as usize);
        paint(&cam, rect, SIZE, solids, None).pixels[y * SIZE[0] + x]
    }

    #[test]
    fn test_only_faces_beyond_the_angle_are_hatched() {
        let hatch = Hatch {
            angle: 50.0,
            color: BLUE,
            stripe: 4,
        };
        for (degrees, expected) in [(45.0f32, false), (60.0, true), (90.0, true)] {
            let (sin, cos) = degrees.to_radians().sin_cos();
            assert_eq!(hatch.covers(Vec3::new(cos, 0.0, -sin)), expected);
            assert!(!hatch.covers(Vec3::new(cos, 0.0, sin)));
        }
        // Seen from below, a block in the air has stripes, and one on the plate has none.
        let (mut cam, rect) = view();
        cam.pitch = -40.0;
        let stripes = |up: f32| {
            let slab = block(Vec3::new(80.0, 80.0, 20.0), Vec3::new(0.0, 0.0, up));
            let solid = Solid {
                triangles: &slab,
                color: RED,
            };
            let picture = paint(&cam, rect, SIZE, &[solid], Some(hatch));
            picture.pixels.iter().filter(|c| **c == BLUE).count()
        };
        assert!(stripes(5.0) > 1000);
        assert_eq!(stripes(0.0), 0);
    }

    /// Sorting whole triangles gets this wrong: the slab's top is on average nearer the
    /// eye than the small block standing at its back.
    #[test]
    fn test_a_small_block_shows_on_a_large_slab() {
        let slab = block(Vec3::new(200.0, 200.0, 5.0), Vec3::default());
        let small = block(Vec3::new(10.0, 10.0, 10.0), Vec3::new(0.0, 60.0, 5.0));
        let solids = [
            Solid {
                triangles: &small,
                color: RED,
            },
            Solid {
                triangles: &slab,
                color: BLUE,
            },
        ];
        let on_block = color_at(Vec3::new(0.0, 60.0, 14.9), &solids);
        assert!(on_block.r() > 0 && on_block.b() == 0, "{on_block:?}");
        let on_slab = color_at(Vec3::new(0.0, -60.0, 5.0), &solids);
        assert!(on_slab.b() > 0 && on_slab.r() == 0, "{on_slab:?}");
    }

    #[test]
    fn test_see_through_shapes_tint_what_is_behind_and_are_hidden_by_solids() {
        let slab = block(Vec3::new(100.0, 100.0, 20.0), Vec3::default());
        let glass = Color32::from_rgba_premultiplied(0, 100, 0, 100);
        // Its top is level with the slab's, and the rest of it is inside.
        let level = block(Vec3::new(20.0, 20.0, 15.0), Vec3::new(0.0, 0.0, 5.0));
        let top = Vec3::new(0.0, 0.0, 20.0);
        let c = color_at(
            top,
            &[
                Solid {
                    triangles: &level,
                    color: glass,
                },
                Solid {
                    triangles: &slab,
                    color: BLUE,
                },
            ],
        );
        assert!(c.g() > 0 && c.b() > 0 && c.a() == 255, "{c:?}");
        let inside = block(Vec3::new(20.0, 20.0, 5.0), Vec3::new(0.0, 0.0, 5.0));
        let c = color_at(
            top,
            &[
                Solid {
                    triangles: &inside,
                    color: glass,
                },
                Solid {
                    triangles: &slab,
                    color: BLUE,
                },
            ],
        );
        assert_eq!(c.g(), 0, "{c:?}");
    }

    #[test]
    fn test_faces_are_filled_without_gaps() {
        let (mut cam, rect) = view();
        cam.yaw = 33.0;
        let slab = block(Vec3::new(120.0, 120.0, 20.0), Vec3::default());
        let picture = paint(
            &cam,
            rect,
            SIZE,
            &[Solid {
                triangles: &slab,
                color: RED,
            }],
            None,
        );
        for row in picture.pixels.chunks(SIZE[0]) {
            let painted: Vec<usize> = (0..row.len()).filter(|x| row[*x].a() > 0).collect();
            if let (Some(first), Some(last)) = (painted.first(), painted.last()) {
                assert_eq!(last - first + 1, painted.len());
            }
        }
    }

    #[test]
    fn test_a_shape_reaching_behind_the_camera_is_still_drawn() {
        let long = block(Vec3::new(20.0, 2000.0, 5.0), Vec3::default());
        let solids = [Solid {
            triangles: &long,
            color: RED,
        }];
        assert!(color_at(Vec3::new(0.0, 0.0, 5.0), &solids).a() > 0);
    }
}

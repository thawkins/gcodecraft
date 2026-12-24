# Design Tab gcodekit6 Parity Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the Design tab the object types, object properties and tools of the gcodekit6 Designer, as printable solids.

**Architecture:** Every gcodekit6 shape becomes a 2D `Outline` that the existing geometry kernel extrudes to a solid. The outline code is pure geometry with no UI, so it comes first. A new body kind then carries it through the document, viewport, Properties card and Prepare handoff that [DESIGN_TAB_PLAN.md](DESIGN_TAB_PLAN.md) builds.

**Tech Stack:** Rust 2021, egui/eframe 0.36, `manifold-rust` 0.19.10, `ttf-parser` 0.25, `fontdb` 0.23, `usvg` 0.45, `image` 0.25.

**Spec:** [DESIGN_PARITY_SPEC.md](DESIGN_PARITY_SPEC.md) (FR-16 to FR-21, PA1 to PA7), on top of [DESIGN_TAB_SPEC.md](DESIGN_TAB_SPEC.md).

## Refit to main, 2026-12-24

`main` finished M3 to M7 while P1 was built. The owner's rule is to favour what comes from main, so:

- P1's own outline and flat-shape code (`flat.rs`, `trait Flat`, `Kernel::extrude`, the `clipper2-rust` dependency) was dropped in the merge. Main's `Section`, `Kernel::raised` and `Kernel::shadow` do that work. It stays in the history at `42869f8`.
- P2 is rewritten below on main's table of parts.
- **P3 to P16 are not refitted yet. Compare each with main before it starts.** Main already has at least: gears and GT2 pulleys, text, several sorts of holes and plates (`src/design/parts/`), sketches with extrude, SVG and DXF import, bundles, arrays, alignment, several plates, and command search. Names in P3 to P16 such as `Outline`, `ProfileShape` and `ProfileBody` do not exist.

## Global Constraints

- Start from `main`, which has the parent plan's M0 to M7 since 2026-12-24. Where this plan and main overlap, main's code is used.
- In main, `src/design/section.rs` holds flat areas, `flat.rs` finds arcs for SVG and DXF export, and `outline.rs` draws silhouettes.
- Code that only later tasks call carries `#[cfg_attr(not(test), expect(dead_code, reason = "..."))]` naming that task, which removes it.
- Single binary crate, no `lib.rs`. Tests go in the inline `#[cfg(test)] mod tests` of each module, as in the parent plan (rule 4).
- `slicer.rs`, `pipeline.rs`, `gcode.rs` and existing G-code assertions are not edited.
- Only `draw.rs`, `tools.rs`, `view.rs` and `snap.rs` in `src/design/` may import `egui`.
- Millimetres, Z up, plate centre at the origin, degrees, counter-clockwise positive.
- Curves are divided so that no chord is more than 0.01 mm from the curve.
- No `unsafe`, no `.unwrap()`/`.expect()` on user-facing paths, no `_` arms on project enums. Source comments and UI strings are ASCII.
- Code ported from gcodekit6 (MIT OR Apache-2.0) names its source file in the commit message and keeps gcodekit6's MIT notice in a comment. Nothing comes from Layerling.
- `cargo fmt` after every `.rs` edit. Before each commit: `cargo clippy --all-targets -- -D warnings` and `timeout 1500 cargo nextest run`, both clean.
- Stage files by name. Commit only; never push.

## Review Focus

1. **Self-crossing polyline** (a figure of eight): it makes a closed solid or a clear message, never a panic or an open mesh. Test in P1.
2. **Offset, fillet or chamfer too large for the shape**: the last good solid stays, with the reason shown. Tests in P2 and P5.
3. **A field still being typed in when the selection changes or the object is deleted**: the value goes to the original object, or nowhere, with a notice. Test in P7.
4. **A project opened on a computer without the chosen font**: the text still shows, in the built-in font, with a warning, and the stored family name does not change. Tests in P4 and P5.
5. **Very large or damaged images and SVG files**: refused or reduced with a message, without freezing the window. Tests in P12 and P15.

## Order

| Stage | Tasks | Needs from the parent plan |
|---|---|---|
| A. Geometry | P1, P2, P3, P4 | Nothing beyond the kernel module that exists now |
| B. On screen | P5, P6, P7 | P5: M0.3, M0.4, M1.6. P6: M0.5, M1.5. P7: M1.3 |
| C. Operations | P8, P9, P10, P11 | P8: M1.4. All: M1.5 |
| D. Pictures, print, files | P12, P13, P14, P15 | P14: M1.7 |
| E. Finish | P16 | All of the above |

Stage A can run alongside the parent plan's M0. In stage D the tasks do not depend on each other,
except that P12 uses P8's groups. P5 covers M4.3's extrude (revolve stays there), P8 covers M2.8's
bundles, and P15 covers M4.7; mark those parent tasks when each parity task lands.

---

### Task P1: Outlines, 2D operations and extrusion (done, then replaced by main)

**Files:**
- Create: `src/design/flat.rs`
- Modify: `src/design/kernel.rs`, `src/design/mod.rs` (module line only)

**Interfaces:**
- Produces, in `flat.rs`:
  - `pub type P2 = [f64; 2];`
  - `pub struct Contour { pub points: Vec<P2>, pub closed: bool }`
  - `pub struct Outline { pub contours: Vec<Contour> }`
  - `Outline::area(&self) -> f64`, `bounds(&self) -> Option<(P2, P2)>`, `is_open(&self) -> bool` (any contour open), `centred(self) -> (Self, P2)` (the moved outline and its old centre), `even_odd(self) -> Self` (outer contours counter-clockwise, holes clockwise, by nesting depth)
  - `pub fn arc_steps(radius: f64, turn_degrees: f64) -> usize` (0.01 mm rule, at least 8 per full circle)
  - `pub fn shift_open(points: &[P2], distance: f64) -> Vec<P2>` (positive to the left, mitred joins)
- Produces, in `kernel.rs`:
  - `pub trait Flat: Sized { fn from_outline(o: &Outline) -> Self; fn to_outline(&self) -> Outline; fn union(&self, o: &Self) -> Self; fn difference(&self, o: &Self) -> Self; fn intersection(&self, o: &Self) -> Self; fn offset(&self, distance: f64) -> Self; fn stroke(points: &[P2], width: f64) -> Self; fn is_empty(&self) -> bool; }`
  - `Kernel` gains `type Flat: Flat;`, `fn extrude(flat: &Self::Flat, height: f64) -> Result<Self, String>` and `fn shadow(&self) -> Self::Flat`
  - `pub struct RustFlat(CrossSection)` implements `Flat`

Kernel notes, checked against 0.19.10: extrude with `Manifold::from_impl(constructors::extrude(&polygons, height, 0, 0.0, Vec2::new(1.0, 1.0)))`; offset with `offset_with_params(d, 1, 2.0, segments)` (1 = round joins); a stroke is `CrossSection::compose` of one `hull_cross_sections` of two circles per segment; `project()` gives the shadow. `CrossSection::new` uses the positive fill rule, so `from_outline` first fills all contours together even-odd with `clipper2-rust` (already in the tree through `manifold-rust`); winding and contour order do not matter.

- [x] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_plate_with_a_hole` | 20 x 10 outline with a 3 mm radius circle inside, extruded 5: volume = 5 x (200 - 9 pi) within 0.1 %, watertight (`assert_watertight` exists in `kernel.rs`) |
| `test_island_inside_a_hole` | squares of 30, 20 and 10, one inside the other, all wound the same way: `even_odd` area = 900 - 400 + 100 |
| `test_offset_grows_with_round_corners` | 20 x 10 offset by 1: bounds 22 x 12, area = 260 + pi within 0.1 % |
| `test_offset_past_the_middle_is_empty` | 20 x 10 offset by -6: `is_empty()`, and `extrude` returns `Err` |
| `test_stroke_has_round_ends_and_joins` | (0,0), (10,0), (10,10), width 2: one contour, bounds -1 to 11 on both axes |
| `test_blind_pocket_flush_with_the_top` | 20 x 10 x 5 block minus a 3 mm radius, 2 mm deep pocket: volume = 1000 - 18 pi within 0.1 %, watertight |
| `test_crossing_polyline_is_solid_or_refused` | closed (0,0), (10,10), (10,0), (0,10): `extrude` gives a watertight solid or `Err`; never panics |
| `test_shift_open_moves_left` | (0,0) to (10,0) shifted 3: (0,3) to (10,3); shifted -3: y = -3 |
| `test_shadow_of_a_block` | shadow of a 20 x 10 x 5 block: area 200 |
| `test_circle_chords_stay_within_tolerance` | `arc_steps(r, 360)` for r = 1, 10, 100: r x (1 - cos(pi / n)) is at most 0.01 |

- [x] **Step 2:** Run `cargo nextest run -E 'test(design::)'`. Expected: the new tests fail to compile.
- [x] **Step 3:** Implement the interfaces above.
- [x] **Step 4:** Run the same command. Expected: PASS, including the existing 12 kernel cases.
- [x] **Step 5:** Commit: `feat: add 2D outlines and extrusion to the design kernel`.

---

### Task P2: Flat shapes as parts

Refitted on 2026-12-24 to what `main` has. A flat shape is a `Sort` in main's table of parts, so its
button, property fields, presets, undo, project file, groups, holes and handoff come from code that
is there already. Paths are left out: main's sketches with extrude are the paths of this plan.

**Files:**
- Create: `src/design/parts/profiles.rs`
- Modify: `src/design/parts.rs` (module, `SORTS`, `Part::with_size`), `src/design/parts/shaping.rs` only if a helper there needs a finer curve, `FEATURES.md`, `CHANGELOG.md`

**Interfaces:**
- Consumes from main: `Section` (`filled`, `outlines`, `without`, `all_of`, `grown`, `area`), `Vec2`, `Sort`, `Field`, `What`, `Values`, `mm`, `count`, and `raised`, `corners`, `polygon` in `shaping.rs`. No new geometry type, trait or dependency.
- Produces:
  - six statics of the family `"Flat shapes"`, which stand first in `SORTS`: `RECTANGLE` (id `flat-rectangle`), `CIRCLE` (`flat-circle`), `ELLIPSE` (`flat-ellipse`), `LINE` (`flat-line`), `TRIANGLE` (`flat-triangle`), `POLYGON` (`flat-polygon`), all with `hole: false` and `tall: Some("height")`
  - `pub(super) enum CornerCut { Round(f64), Flat(f64) }` and `pub(super) fn cut_corners(outline: &[Vec2], cut: CornerCut) -> Vec<Vec2>`
  - `pub(super) fn finished(outline: Vec<Vec2>, v: &Values) -> Result<Section, String>`: fillet, chamfer, offset, then Keep original (P3 uses it)

| Shape | Its own fields (key, label, new value) |
|---|---|
| Rectangle | `x` "Width" 40, `y` "Depth" 20, `radius` "Corner radius" 0, `slot` "Slot" No/Yes: No |
| Circle | `diameter` "Diameter" 20 |
| Ellipse | `x` "Width" 40, `y` "Depth" 20 |
| Line | `length` "Length" 40, `line` "Line width" 2 |
| Triangle | `x` "Width" 40, `y` "Depth" 20, `corner` "Right angle" Front left/Front right/Back left/Back right: Front left |
| Polygon | `diameter` "Diameter" 20 (corner to corner), `sides` "Sides" 3 to 256: 6 |

Every shape then has `height` "Height" 10, `offset` "Offset" 0 (may be below 0) and `keep` "Keep original" No/Yes: No.
Rectangle, triangle and polygon also have `fillet` "Corner fillet" 0 and `chamfer` "Corner chamfer" 0, before the offset.
Sizes, line width and height are at least 0.01 mm.

Rules:

- Curves are divided so that no chord is more than 0.01 mm from the curve.
- Corner radius is limited to half the smaller side; Slot uses exactly that half.
- `cut_corners` treats each corner that turns 15 degrees or more. For a round, the tangent length is `radius * tan(turn / 2)`; for a flat, it is the distance itself. Both are limited to half of each neighbouring edge.
- Keep original with an offset other than 0 leaves the band between the two outlines; with offset 0 it changes nothing. An inward offset that leaves nothing gives the "no area" reason with or without it.
- A line has round ends. Its offset moves it sideways, positive to the left (towards +Y); with Keep original both lines are there.
- When nothing is left, the reason contains "no area".
- Sizing a flat shape in the view changes its own numbers, so that the overall size is the asked one within 0.01 mm, whatever its fillet, chamfer, offset and Keep original: width and depth for rectangle, ellipse and triangle; for circle and polygon the diameter, so that the side that changed most matches; for a line, X changes the length and the width stays. When no numbers in range give that size, it stops at the nearest size found, and its height still follows. Known limit: with an inward offset, most often together with a large chamfer or fillet, a triangle or rectangle can stop short of a reachable size when sized in the view, and now and then the other side moves too; an ellipse with an inward offset pulled past zero can stay as it was, height included; typed numbers always work. The other parts keep the behaviour they have.

- [x] **Step 1: Write the failing tests** (in `profiles.rs`; `area` is volume divided by height)

| Test | Asserts |
|---|---|
| `test_rectangle_corner_radius` | 20 x 10, radius 2: area = 200 - (4 - pi) x 4 within 0.1 % |
| `test_slot_uses_half_the_smaller_side` | 50 x 20, slot, radius 5: area = 30 x 20 + 100 pi within 0.1 % |
| `test_corner_radius_is_limited` | 20 x 10, radius 50, not slot: same area as radius 5 |
| `test_chamfer_cuts_four_corners` | 20 x 10, chamfer 2: area = 192 |
| `test_fillet_matches_corner_radius` | 20 x 10, fillet 2: area as in the first test |
| `test_curves_stay_within_a_hundredth` | circle of 200 mm: every edge's middle is at least 99.99 from the centre; the same for the outside of a 1 mm square grown by 100 |
| `test_keep_original_makes_a_wall` | 20 x 10, offset 1, keep: area = 60 + pi within 0.1 %; offset -1, keep: area = 200 - 18 x 8 |
| `test_keep_original_without_offset_changes_nothing` | area 200 |
| `test_line_offset_and_keep` | 10 mm line, width 1: area = 10 + pi / 4 within 0.1 %; offset 3 moves its middle to y = 3; with keep: two pieces |
| `test_too_large_offset_gives_a_reason` | 20 x 10, offset -6: `Err` text contains "no area" |
| `test_sizing_changes_the_numbers` | through `Body::resize`: rectangle to 30 x 12 x 5; circle to 30 x 30: diameter 30; polygon keeps its sides; line to twice its X keeps its width |
| `test_triangle_right_angle_corner` | each choice puts the right angle at that corner |
| `test_flat_numbers_are_kept_in_range` | sides 2 becomes 3, 9999 becomes 256; size 0 becomes 0.01; NaN becomes the new value |

`test_every_part_is_closed_in_every_size_and_comes_back_from_the_file` in `parts.rs` covers saving and closed solids once the sorts are in `SORTS`.

- [x] **Step 2:** Run `cargo nextest run -E 'test(design::parts)'`. Expected: fails to compile.
- [x] **Step 3:** Implement.
- [x] **Step 4:** Run `cargo nextest run -E 'test(design)'`. Expected: PASS.
- [x] **Step 5:** Look at `gcodecraft --design --screenshot`; add a line on the shapes to `FEATURES.md` and `CHANGELOG.md`.
- [x] **Step 6:** Commit: `feat: add flat shapes with corner, offset and wall settings to the Design tab`.

---

### Task P3: Gears, sprockets, pulleys and brackets

**Files:**
- Create: `src/design/mechanical.rs`
- Modify: `src/design/shapes.rs`, `src/design/mod.rs`

**Interfaces:**
- Consumes: P1, P2.
- Produces:
  - `ProfileShape` variants `Gear { module: f64, teeth: u32, pressure_angle: f64, bore_radius: f64 }`, `Sprocket { pitch: f64, teeth: u32, roller_diameter: f64, bore_radius: f64 }`, `Pulley { pitch: f64, teeth: u32, bore_radius: f64 }` (belt width is `ProfileBody::height`)
  - `pub const GEAR_MODULES: [f64; 13]`, `PRESSURE_ANGLES: [f64; 3]`, `CHAIN_STANDARDS: [ChainStandard; 12]`, `BELT_PROFILES: [BeltProfile; 9]`, copied from gcodekit6 `standards.rs`
  - `chain_standard(pitch, roller) -> Option<&'static ChainStandard>`, `belt_profile(pitch) -> Option<&'static BeltProfile>`, `roller_for_pitch(pitch: f64) -> f64`
  - `gear(..)`, `sprocket(..)`, `pulley(..)`, `l_bracket(x, y, thickness, hole_diameter, hole_spacing)`, `u_bracket(..)`, each `-> Outline`

Port the outline maths from gcodekit6 `parametric_shapes.rs`, without `lyon`.

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_gear_sizes` | module 2, 20 teeth, 20 degrees: largest radius 22, smallest 17.5, both within 0.01 |
| `test_gear_tooth_count` | crossing the pitch radius 20 going outward happens 20 times |
| `test_sprocket_sizes` | pitch 12.7, 15 teeth, roller 7.95: largest radius 32.93 within 0.01 |
| `test_pulley_sizes` | pitch 5.08, 20 teeth: largest radius 16.17, smallest 14.90, within 0.01 |
| `test_bore_is_a_hole` | gear with bore radius 5: two contours, solid watertight |
| `test_bore_is_kept_inside_the_teeth` | bore radius 30 on that gear is limited to below 17.5 |
| `test_low_tooth_counts_stay_solid` | gears of 3, 4, 5 and 8 teeth at 14.5, 20 and 25 degrees: watertight, or `Err` with a reason |
| `test_roller_for_pitch` | 6.35 gives 3.30; 12.7 gives 8.51; 10.0 gives 6.25 |
| `test_standards_lookup` | (12.7, 7.95) is "ANSI 40..."; (12.7, 7.0) is `None`; belt 5.08 is "XL..." |
| `test_bracket_holes` | L-bracket preset has 3 holes, U-bracket 4; both watertight at 20 mm |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(design::)'`. Expected: fails to compile.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run again. Expected: PASS.
- [ ] **Step 5:** Commit: `feat: add gear, sprocket, pulley and bracket outlines`.

---

### Task P4: Text outlines

**Files:**
- Create: `src/design/text.rs`
- Modify: `src/design/shapes.rs`, `src/design/mod.rs`, `Cargo.toml` (`ttf-parser`, `fontdb`)

**Interfaces:**
- Consumes: P1, P2.
- Produces:
  - `ProfileShape::Text(TextShape)`; `pub struct TextShape { pub content: String, pub family: String, pub bold: bool, pub italic: bool, pub size_mm: f64 }`
  - `pub const MM_PER_PT: f64 = 25.4 / 72.0;`
  - `pub fn families() -> &'static [String]` ("Sans" first, then the installed families, sorted; read once)
  - `pub struct TextOutline { pub outline: Outline, pub font_missing: bool }`
  - `pub fn text_outline(t: &TextShape) -> Result<TextOutline, String>`
  - `pub fn set_fallback_font(bytes: &'static [u8])`, called once from `App` start-up with a font from `egui::FontDefinitions::default()`, so `text.rs` needs no `egui`

Glyphs overlap in some fonts, so even-odd filling is wrong here. If a glyph's signed area is negative, reverse all its contours, then union the glyphs through `Flat`. `Flat::from_outline` fills even-odd, so P4 adds `Flat::from_wound(o: &Outline) -> Self` with the positive fill rule for glyphs; P15 uses it for SVG paths whose fill rule is nonzero. Bold or italic that the family lacks falls back to its regular face.

- [ ] **Step 1: Write the failing tests** (all with the fallback font)

| Test | Asserts |
|---|---|
| `test_letters_keep_their_holes` | "O" has 2 contours, "8" has 3, "B" has 3 |
| `test_text_size_scales` | size 20 is twice as wide as size 10 within 0.1 % |
| `test_text_is_one_solid_per_letter` | "Hi" extruded 2 mm: watertight, volume above 0 |
| `test_missing_font_is_reported` | family "No Such Font": outline equals the fallback's, `font_missing` is true, and the shape still says "No Such Font" |
| `test_blank_or_unprintable_text` | "" and "   " give `Err`; a character the font lacks does not panic |
| `test_two_lines` | "a\nb" is taller than "a" |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(design::)'`. Expected: fails to compile.
- [ ] **Step 3:** Implement. Add both crates to the parent plan's dependency table with their licences.
- [ ] **Step 4:** Run again. Expected: PASS.
- [ ] **Step 5:** Commit: `feat: add text outlines for the Design tab (ttf-parser, fontdb)`.

---

### Task P5: Profile bodies in the document, evaluation and project file

**Files:**
- Modify: `src/design/body.rs`, `src/design/scene.rs`, `src/design/mod.rs`, `src/project.rs`

**Needs:** M0.3, M0.4 and M1.6.

**Interfaces:**
- Consumes: P1 to P4; `Body`, `BodyKind`, the evaluation job and the design JSON from the parent plan.
- Produces:
  - `BodyKind::Profile(ProfileBody)`; `Body.print: Overrides`
  - `pub fn profile_to_json(p: &ProfileBody) -> Json`, `pub fn profile_from_json(raw: &Json) -> Result<ProfileBody, String>` with the keys of spec 8.3
  - a per-body warning text beside the evaluation status, used for a missing font

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_every_shape_round_trips` | one body of each `ProfileShape` variant, all properties changed from their defaults: parse(serialise) is equal |
| `test_profile_acts_as_a_hole` | circle profile hole in a rectangle profile group: expected volume |
| `test_failed_profile_keeps_its_last_mesh` | offset -6 on 20 x 10: status failed, mesh unchanged, handoff refused |
| `test_turned_profile_keeps_its_sizes` | rotate by 30 degrees: `size()` is still 20 x 10 |
| `test_unknown_shape_is_reported` | `"shape": "spiral"` loads the other bodies, names the bad one, and keeps the raw block |
| `test_out_of_range_numbers_are_limited` | height -1, teeth 0, sides 1: valid limits, no panic |
| `test_missing_font_name_survives_saving` | load, save: the family name is unchanged |
| `test_project_without_design_is_unchanged` | the existing version 1 and 2 fixtures keep the same JSON |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(design::) + test(project::)'`. Expected: the new tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run again. Expected: PASS.
- [ ] **Step 5:** Add the kinds to FR-2.3 in DESIGN_TAB_SPEC. Commit: `feat: keep profile bodies in the design and project file`.

---

### Task P6: Drawing tools

**Files:**
- Create: `src/design/draw.rs`
- Modify: `src/app/design_ui.rs`, `src/tool_icons.rs`, `src/theme.rs` (ghost and guide colours, if absent)

**Needs:** P5, M0.5 and M1.5.

**Interfaces:**
- Produces:
  - `pub enum DrawTool { Rectangle, Circle, Ellipse, Line, Triangle, Polygon, Polyline, Text, Gear, Sprocket }` with `ALL` and `label()`
  - `pub enum DesignTool { Select(gizmo::Tool), Pan, Draw(DrawTool) }`
  - `pub struct NewShape { pub pocket: bool, pub height: f64, pub line_width: f64, pub z: f64 }`, default `{ false, 10.0, 2.0, 0.0 }`
  - `pub struct Drawn { pub shape: ProfileShape, pub centre: P2, pub rotation_z: f64 }`
  - `pub fn from_drag(tool: DrawTool, start: P2, end: P2, equal: bool) -> Option<Drawn>`
  - `pub struct Polyline` with `click(p)`, `finish(closed: bool) -> Option<Drawn>`, `cancel()`
  - `pub fn workplane_point(cam: &Camera, at: Pos2, rect: Rect, z: f64) -> Option<P2>` (built on `Camera::ray`)
  - `pub fn solid_under(doc: &DesignDoc, footprint: &Outline) -> Option<BodyId>` for FR-17.8

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_drag_makes_each_shape` | drag (0,0) to (20,10): rectangle 20 x 10 at (10,5); circle diameter 10; polygon diameter 10 with 6 sides; gear module 2, 20 teeth; sprocket 12.7, 15 teeth, roller 7.95 |
| `test_short_drag_makes_nothing` | (0,0) to (0.5,0.5): `None` for every tool |
| `test_drag_direction_does_not_matter` | the same rectangle from any corner; the triangle's right angle is at the start corner |
| `test_equal_sides_and_line_steps` | equal: rectangle 10 x 10; line to (10,9) becomes 45 degrees |
| `test_polyline_open_closed_and_cancel` | 3 clicks then open: a 3-point open path; closed; cancel gives nothing; 1 click then finish gives `None` |
| `test_workplane_point_follows_z` | points at z = 0 and z = 20, projected with `Camera::project`, come back within 0.05 mm; a ray away from the plane gives `None` |
| `test_pocket_joins_the_solid_below` | pocket over one solid: one group, one undo step, tops level |
| `test_pocket_over_none_or_two_stays_alone` | no group; status text says it cuts nothing |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(design::) + test(app::)'`. Expected: the new tests fail.
- [ ] **Step 3:** Implement, with icons drawn by the painter as in `tool_icons.rs` and the Add Text dialog in `widgets::dialog_frame`.
- [ ] **Step 4:** Run again. Expected: PASS.
- [ ] **Step 5:** Take `--screenshot target/temp/draw.png --design --design-fixture profiles` at the minimum window size and look at it: no tool is clipped.
- [ ] **Step 6:** Commit: `feat: add the drawing tools to the Design tab`.

---

### Task P7: Properties card sections

**Files:**
- Create: `src/app/design_props.rs`
- Modify: `src/app/design_ui.rs`, `src/app.rs` (module line)

**Needs:** P5 and M1.3.

**Interfaces:**
- Produces:
  - `pub(super) struct PendingEdit { field: Field, text: String, targets: Vec<BodyId> }`
  - `pub(super) enum Field { .. }`, one variant per text field in spec 5.1 to 5.3
  - `fn apply_field(doc: &mut DesignDoc, targets: &[BodyId], field: Field, text: &str) -> Result<(), &'static str>`
  - `fn shown_value(doc: &DesignDoc, selection: &[BodyId], field: Field) -> Option<String>` (`None` when the field does not apply, `"---"` when values differ)

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_fields_offered_per_shape` | the table of spec 5.2: for example a gear has no Size X or Y, a circle has no Corner, a stroke has Line width |
| `test_edit_lands_on_the_first_selection` | type a height for A, select B, commit: A changes, B does not |
| `test_edit_of_a_deleted_object` | nothing changes; a notice is set |
| `test_bad_input_changes_nothing` | "abc", "", "-5" for height and "2" for teeth: `Err`, document equal, no undo step |
| `test_lock_aspect` | 20 x 10 locked, X set to 40: Y is 20 and Z is unchanged |
| `test_belt_width_is_height` | setting either changes both |
| `test_chain_choice_sets_two_values` | ANSI 40: pitch 12.7 and roller 7.95 in one undo step |
| `test_chamfer_clears_fillet` | fillet 2, then chamfer 1: fillet 0 |
| `test_start_depth_moves_the_pocket` | top at 5, start depth 1, depth 2: the pocket spans z = 2 to 4 |
| `test_several_objects` | mixed heights show `---`; setting one changes all; a typed rotation of 90 turns both about the common centre |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(app::)'`. Expected: the new tests fail.
- [ ] **Step 3:** Implement with `widgets::settings_grid` and `widgets::row`.
- [ ] **Step 4:** Run again. Expected: PASS.
- [ ] **Step 5:** Take a screenshot of the card for a rectangle, a gear and a text at 340 px panel width and check that no label is cut off.
- [ ] **Step 6:** Commit: `feat: add shape properties to the Design tab`.

---

### Task P8: Combine, bundle, mirror, align and the Objects card

**Files:**
- Create: `src/design/ops.rs`
- Modify: `src/design/feature.rs`, `src/app/design_ui.rs`

**Needs:** P5, M1.4 and M1.5.

**Interfaces:**
- Produces:
  - `pub enum GroupOp { Union, Difference, Intersection, Mask }` on boolean groups (`Mask` is evaluated in P12)
  - `pub enum AlignTo { Left, CentreX, Right, Front, CentreY, Back, Bottom, CentreZ, Top }`
  - `pub enum Flip { LeftRight, FrontBack }`
  - `pub enum Reorder { First, Up, Down, Last }`
  - `pub fn combine(doc, ids, op) -> Result<GroupId, &'static str>`, `bundle(doc, ids) -> Result<GroupId, &'static str>`, `align(doc, ids, to)`, `flip(doc, ids, how)`, `reorder(doc, ids, how) -> Result<(), &'static str>`; `doc: &mut DesignDoc`, `ids: &[BodyId]`

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_difference_cuts_from_the_first` | A 20 cube, B 10 cube inside it, both solids: volume 7000; after moving B first, the result is empty and reported |
| `test_combine_keeps_the_originals` | after Union, editing a member changes the result |
| `test_combine_needs_two` | one object: `Err`, no undo step |
| `test_bundle_moves_together` | moving the bundle moves both; each still evaluates alone |
| `test_align_each_way` | every `AlignTo` gives equal edges or centres within 0.01 mm on two different-sized boxes, one of them rotated |
| `test_flip_twice_is_unchanged` | rotated text and a triangle: flipping twice gives an equal document |
| `test_flip_swaps_sides` | text "L" flipped left-right: its solid is the mirror image and watertight |
| `test_reorder_keeps_groups_together` | moving a member out of its group's block is refused |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(design::)'`. Expected: the new tests fail.
- [ ] **Step 3:** Implement; add the operations bar, the Alt keys of spec 6.4 and Ctrl+G / Ctrl+Shift+G.
- [ ] **Step 4:** Run again. Expected: PASS. Check a screenshot of the bar and the Objects card.
- [ ] **Step 5:** Commit: `feat: combine, bundle, mirror and align design objects`.

---

### Task P9: Clipboard, rotate and array

**Files:**
- Modify: `src/design/ops.rs`, `src/app/design_ui.rs`

**Needs:** P8.

**Interfaces:**
- Produces:
  - `pub struct Clipboard { bodies: Vec<Body>, groups: Vec<Group> }`
  - `pub fn copy(doc, ids) -> Clipboard`, `paste(doc, clip, centre: P2) -> Result<Vec<BodyId>, &'static str>`, `duplicate(doc, ids, by: P2) -> Result<Vec<BodyId>, &'static str>`, `turn(doc, ids, degrees: f64)`
  - `pub enum ArraySpec { Linear { count: usize, step: [f64; 3] }, Grid { rows: usize, columns: usize, layers: usize, step: [f64; 3] }, Circular { count: usize, centre: P2, degrees: f64 } }`
  - `pub fn array(doc, ids, spec: &ArraySpec) -> Result<Vec<BodyId>, &'static str>`

Defaults from gcodekit6: linear count 3, step 10, 0; grid 2 x 2, step 10, 0; circular count 3, centre 0, 0, 360 degrees. New: Z step 0 and 1 layer. For a full circle the angle step is `degrees / count`; for less it is `degrees / (count - 1)`.

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_paste_makes_new_ids_and_groups` | a pasted group is separate from the original; all ids are unique |
| `test_paste_centres_on_the_point` | the copies' common centre is the given point |
| `test_cut_then_paste` | object count is unchanged; two undo steps |
| `test_array_counts_and_places` | linear 3 at 10: x = 0, 10, 20; grid 2 x 3 x 2: 12 objects; circular 4 over 360: 90 degrees apart; circular 3 over 90: 45 degrees apart |
| `test_array_limit` | 1 x 2001: `Err`, document unchanged |
| `test_array_is_one_undo_step` | one undo gives the original document |
| `test_turn_about_the_common_centre` | two boxes turned by 90: the centre stays, positions swap axes |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(design::)'`. Expected: the new tests fail.
- [ ] **Step 3:** Implement; add the context menu (Cut to Array) and the Array dialog. A right-click that did not drag opens the menu; right-drag still pans.
- [ ] **Step 4:** Run again. Expected: PASS.
- [ ] **Step 5:** Commit: `feat: add clipboard, rotate and array to the Design tab`.

---

### Task P10: Path editing

**Files:**
- Modify: `src/design/ops.rs`, `src/app/design_ui.rs`

**Needs:** P9.

**Interfaces:**
- Produces: `pub fn to_path(doc, ids) -> Result<BodyId, &'static str>`, `to_rectangle(doc, ids) -> Result<BodyId, &'static str>`, `divide(doc, id, at: P2, tolerance: f64) -> Result<Vec<BodyId>, &'static str>`, `join(doc, a: BodyId, b: BodyId) -> Result<BodyId, &'static str>`, `outline_of_mesh(doc, id) -> Result<BodyId, &'static str>`

Port the rules from gcodekit6 `designer_state/path_edit.rs` and `model/path_edit.rs`. Endpoints match within 0.01 mm.

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_text_to_path_keeps_the_solid` | same volume within 0.1 % |
| `test_convert_keeps_rotation_and_place` | a rotated rectangle's bounds do not move |
| `test_convert_refuses_mixed_heights` | `Err`, document unchanged |
| `test_to_rectangle` | a circle of diameter 20 becomes 20 x 20 |
| `test_divide_open_and_closed` | an open path of 4 points at point 2: two paths; a closed one becomes one open path; a click far from any vertex: `Err` |
| `test_join` | end to start, and end to end (one reversed); no shared end: `Err`; both ends shared: `Err`; different line width: `Err` |
| `test_outline_of_mesh` | a 20 x 10 x 5 mesh gives a path of area 200 |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(design::)'`. Expected: the new tests fail.
- [ ] **Step 3:** Implement; add the menu entries, disabled with a reason when they do not apply.
- [ ] **Step 4:** Run again. Expected: PASS.
- [ ] **Step 5:** Commit: `feat: convert, divide and join design paths`.

---

### Task P11: Shape Gallery and view controls

**Files:**
- Modify: `src/design/mechanical.rs` (presets), `src/design/snap.rs` (create it if M2.1 has not), `src/view3d.rs` (`Camera::fit` and a grid spacing for `draw_plate`), `src/app/design_ui.rs`

**Needs:** P6.

**Interfaces:**
- Produces:
  - `pub struct Preset { pub name: &'static str, pub hint: &'static str, pub pocket: bool, pub make: fn() -> ProfileBody }`, `pub const PRESETS: [Preset; 6]` (values in spec 6.5)
  - `pub struct GridSettings { pub show: bool, pub spacing: f64, pub snap: bool, pub step: f64 }`, default `{ true, 10.0, true, 1.0 }`
  - `pub fn snap_point(p: P2, g: &GridSettings) -> P2`
  - `Camera::fit(&mut self, bounds: &Bounds, rect: Rect)`

`draw_plate` has other callers. Prepare and Preview must draw exactly as before.

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_presets_are_solid` | all six extrude to watertight solids with the heights of spec 6.5; only the slot is a pocket |
| `test_snap_point` | step 1: (1.4, 1.6) gives (1, 2); step 0 or snap off: unchanged |
| `test_fit_shows_every_corner` | after `fit`, all 8 corners project inside the view, for a small box, a tall box and an off-centre box |
| `test_fit_of_nothing` | an empty design fits the plate |
| `test_escape_drops_the_ghost` | no object is added, no undo step |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(design::) + test(view3d::) + test(app::)'`. Expected: the new tests fail.
- [ ] **Step 3:** Implement; add the status bar readout.
- [ ] **Step 4:** Run again. Expected: PASS. Compare Prepare screenshots before and after: identical.
- [ ] **Step 5:** Commit: `feat: add the shape gallery and view controls`.

---

### Task P12: Image reliefs and masks

**Files:**
- Create: `src/design/relief.rs`
- Modify: `src/design/body.rs`, `src/design/scene.rs`, `src/project.rs`, `src/app/design_ui.rs`, `src/app/design_props.rs`

**Needs:** P7 and P8.

**Interfaces:**
- Produces:
  - `pub enum Dither { None, Threshold, FloydSteinberg, Atkinson, Bayer }`
  - `pub struct Relief { pub image: ImageId, pub x: f64, pub y: f64, pub min_height: f64, pub max_height: f64, pub ppi: f64, pub invert: bool, pub dither: Dither, pub threshold: u8 }`, defaults from spec 7.1, threshold 127
  - `pub const MAX_SAMPLES: usize = 250_000;`
  - `pub fn grid_size(x: f64, y: f64, ppi: f64) -> (usize, usize, bool)` (columns, rows, whether it was reduced)
  - `pub fn heights(gray: &image::GrayImage, r: &Relief) -> Vec<f32>` and `pub fn relief_mesh(heights: &[f32], columns: usize, rows: usize, x: f64, y: f64) -> Mesh`
  - `BodyKind::Relief(Relief)`

The mesh is a grid of points for the top, the same grid at z = 0, and a wall around the edge.

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_flat_gray_image` | all black: a block of `max_height`; all white: `min_height`; inverted: swapped |
| `test_mesh_is_closed_for_every_dither` | a gradient with each `Dither`: `Kernel::from_mesh` accepts it |
| `test_checkerboard_is_closed` | alternating samples, which touch only at corners: accepted |
| `test_dithering_uses_two_heights` | every height is the minimum or the maximum, except with `None` |
| `test_sample_limit` | 300 x 300 mm at 1000 PPI: at most 250,000 samples, reduced = true |
| `test_image_is_the_right_way_up` | an image with a dark top-left corner is thick at -X, +Y |
| `test_mask_clips_to_the_boundary` | black 40 x 40 relief with a 20 mm circle: volume = 100 pi x `max_height` within 0.5 %; Ungroup gives both back equal |
| `test_mask_needs_a_relief_and_a_closed_shape` | two reliefs, an open path, or a text: `Err` |
| `test_damaged_image_is_refused` | cut-off PNG bytes: `Err`, document unchanged |
| `test_image_is_saved_once` | two copies of one relief: one image entry; round trip equal |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(design::) + test(project::)'`. Expected: the new tests fail.
- [ ] **Step 3:** Implement. Decoding runs in the background job. Refuse files over 64 MB and images over 100 million pixels before decoding them.
- [ ] **Step 4:** Run again. Expected: PASS.
- [ ] **Step 5:** Commit: `feat: turn images into printable reliefs`.

---

### Task P13: Hatches

**Files:**
- Modify: `src/design/shapes.rs`, `src/design/body.rs`, `src/design/scene.rs`, `src/project.rs`, `src/app/design_ui.rs`, `src/app/design_props.rs`

**Needs:** P7.

**Interfaces:**
- Produces: `pub enum HatchDirection { Horizontal, Vertical }`, `pub struct Hatch { pub outline: Outline, pub direction: HatchDirection, pub lines_per_inch: f64, pub line_width: f64, pub height: f64 }`, `Hatch::flat<F: Flat>(&self) -> Result<F, String>`, `BodyKind::Hatch(Hatch)`, `ops::hatch(doc, id) -> Result<BodyId, &'static str>`

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_hatch_fills_a_square` | 20 x 20, line 1, spacing 2: area 200 within 5 %; bounds inside the square |
| `test_hatch_leaves_holes_empty` | a ring outline: no line inside the hole |
| `test_hatch_direction` | horizontal lines are longer in X, vertical in Y |
| `test_hatch_limits` | width at least the spacing: `Err`; over 2000 lines: `Err` |
| `test_hatch_needs_a_closed_path` | open path: `Err` "Only a closed path can be hatched"; the source path is kept |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(design::)'`. Expected: the new tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run again. Expected: PASS.
- [ ] **Step 5:** Commit: `feat: add hatch fills to the Design tab`.

---

### Task P14: Print settings that travel to Prepare

**Files:**
- Modify: `src/app/design_props.rs`, `src/design/io.rs` (the handoff from M1.7), `src/overrides.rs`

**Needs:** P7 and M1.7.

**Interfaces:**
- Consumes: `Overrides`, `per_object_settings()`, `Body.print`.
- Produces: `Overrides::merged(&self, on_top: &Overrides) -> Overrides`; `fn handoff_overrides(previous: &Overrides, sent_before: &Overrides, design: &Overrides) -> Overrides`. `PlacedObject.source_design` also records the overrides last sent, so that a setting removed in Design is removed in Prepare too.

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_first_send_carries_the_settings` | infill 40 arrives in `PlacedObject.overrides` |
| `test_resend_keeps_prepare_settings` | infill 40 from Design, walls 5 set in Prepare, send again: both are present |
| `test_design_wins_for_its_own_keys` | Prepare changed infill to 10, send again: 40 |
| `test_setting_removed_in_design` | infill cleared in Design, send again: gone; walls 5 stays |
| `test_group_uses_its_own_settings` | member infill 40, group infill 20: the sent object has 20 |
| `test_use_plate_settings_clears_overrides` | the switch empties them in one undo step |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(overrides::) + test(design::) + test(app::)'`. Expected: the new tests fail.
- [ ] **Step 3:** Implement, drawing the rows with the existing `settings_registry` widgets.
- [ ] **Step 4:** Run again. Expected: PASS, and every existing G-code test is unchanged.
- [ ] **Step 5:** Commit: `feat: set per-object print settings in the Design tab`.

---

### Task P15: SVG and DXF import

**Files:**
- Create: `src/design/import2d.rs`
- Modify: `src/app/design_ui.rs`, `src/app/dialogs.rs`, `Cargo.toml` (`usvg`, `default-features = false`)

**Needs:** P6.

**Interfaces:**
- Produces: `pub struct Imported { pub outlines: Vec<Outline>, pub skipped: Vec<(String, usize)> }`, `pub fn read_svg(bytes: &[u8]) -> Result<Imported, String>`, `pub fn read_dxf(bytes: &[u8]) -> Result<Imported, String>`

SVG: physical units are used when the file has them, otherwise 96 px per inch; Y is flipped; one outline per path element, using its fill rule. DXF: ASCII only; LINE, ARC, CIRCLE, ELLIPSE, LWPOLYLINE (with bulges), POLYLINE, SPLINE and INSERT; `$INSUNITS` sets the scale, millimetres if it is absent. Loose DXF segments whose ends meet within 0.01 mm are joined, then nested closed contours become one outline with holes.

Filling time grows with the number of crossings: a 2,001-point star in which nearly every edge crosses every other took 30 s in P1's review. Refuse or reduce such a file, or fill it away from the window's thread, and test it.

- [ ] **Step 1: Write the failing tests** (fixtures as string constants)

| Test | Asserts |
|---|---|
| `test_svg_square_with_hole` | 40 mm square, 10 mm radius hole: area = 1600 - 100 pi within 0.1 % |
| `test_svg_units_and_transform` | `width="1in"` with a matching `viewBox`: 25.4 mm; a rotated group is applied |
| `test_svg_is_not_upside_down` | a mark at the top of the page has the larger Y |
| `test_dxf_square_with_hole` | four LINEs and a CIRCLE: one outline, 2 contours, same area |
| `test_dxf_bulge_and_inches` | a half-circle bulge has the right area; `$INSUNITS` 1 scales by 25.4 |
| `test_unsupported_content_is_counted` | SVG text and DXF HATCH appear in `skipped` with counts |
| `test_damaged_files` | cut-off SVG, binary DXF, empty file: `Err` with a reason; a block that inserts itself stops |
| `test_import_is_one_undo_step` | one undo removes every imported body |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(design::)'`. Expected: fails to compile.
- [ ] **Step 3:** Implement on a background thread. Refuse files over 64 MB and more than 2000 outlines.
- [ ] **Step 4:** Run again. Expected: PASS. Let the three-OS CI job build `usvg` before relying on it.
- [ ] **Step 5:** Commit: `feat: import SVG and DXF outlines into the Design tab (usvg)`.

---

### Task P16: Acceptance and documents

**Files:**
- Modify: `src/design/mod.rs` (demo fixtures), `docs/DESIGN_TAB_SPEC.md`, `docs/DESIGN_TAB_PLAN.md`, `SPEC.md`, `FEATURES.md`, `README.md`, `QUICKSTART.md`, `CHANGELOG.md`

- [ ] **Step 1:** Add a test per acceptance scenario, `test_pa1_...` to `test_pa7_...`, that builds the design through the public operations, sends it and checks the pass condition of spec section 10. PA1, PA3 and PA6 also slice.
- [ ] **Step 2:** Run `timeout 1500 cargo nextest run`. Expected: PASS, with no existing test changed.
- [ ] **Step 3:** Walk through spec sections 5 and 6 row by row in the running app. Record any row that is missing or different, and fix it or change the spec.
- [ ] **Step 4:** Apply spec section 9 to the parent specification, and mark M2.7, M2.8, M4.3, M4.7, M5.4, M5.5 and M5.7 as done, partly done or replaced in the parent plan.
- [ ] **Step 5:** Update the user documents with screenshots. Commit: `docs: describe the Design tab's drawing tools`.

---

## Coverage

| Spec | Tasks |
|---|---|
| FR-16 profile bodies | P1, P2, P3, P4, P5, P14 |
| FR-17 drawing | P6 |
| FR-18 properties | P3, P7 |
| FR-19 operations | P8, P9, P10 |
| FR-20 library, view, files | P11, P15 |
| FR-21 images, hatches, print settings | P12, P13, P14 |
| Section 6.6 mesh outline | P10 |
| PA1 to PA7 | P16 |

## Checkpoints

1. **After P4:** every gcodekit6 outline extrudes to a closed solid in tests. Nothing is visible yet.
2. **After P7:** shapes can be drawn, edited, saved and reopened. Stop here for a hands-on look before the operations.
3. **After P11:** the gcodekit6 toolbox, operations bar and context menu are covered, except Hatch and Mask.
4. **After P16:** all acceptance scenarios pass.

# Design Tab gcodekit6 Parity Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add to the Design tab what the gcodekit6 Designer has and `main` does not, as printable solids.

**Architecture:** Main's own structures carry everything. A ready-made shape is a `Sort` in the table of `src/design/parts.rs`, which gives it a button, property fields, presets, undo, saving, groups, holes and the handoff. Free outlines are main's sketches, and flat areas are `Section`. Only image reliefs need a new body kind.

**Tech Stack:** Rust 2021, egui/eframe 0.36, `manifold-rust`, `skrifa`, `roxmltree`, `image` 0.25; P4 adds `fontdb` 0.23 (MIT).

**Spec:** [DESIGN_PARITY_SPEC.md](DESIGN_PARITY_SPEC.md), on top of [DESIGN_TAB_SPEC.md](DESIGN_TAB_SPEC.md).

## Checked against main, 2026-12-24

P3 to P16 were compared with the code at `c18a11d` (main `0c2ebef` merged). What main already does is dropped, also where main does it in another way. The earlier text of these tasks is in the history at `0d3790a`.

### Status

| Task | Now |
|---|---|
| P1 Outlines and extrusion | Replaced by main |
| P2 Flat shapes | Done |
| P3 Sprocket, timing belts, brackets | Done |
| P4 Text | Done |
| P5 Profile bodies and project file | **Dropped** |
| P6 Drawing tools | Done |
| P7 Properties | Done |
| P8 Combine, bundle, align, Objects card | **Dropped**; its keys move to P9 |
| P9 Clipboard, turns and keys | Done |
| P10 Outline to sketch | Done |
| P11 View | Done; gallery and grid settings dropped |
| P12 Image reliefs | Done; mask dropped |
| P13 Hatches | Done, as a way to make a solid from a sketch |
| P14 Print settings in Design | Done |
| P15 SVG and DXF | Done, for the kinds of content main left out |
| P16 Acceptance and documents | Done |
| P17 Tree supports in Prepare | Done; added 2026-12-25 at the user's request |
| P18 Shorter Properties card | Done; added 2026-12-25 at the user's request |

### Dropped, and where main has it

| Asked for | In main |
|---|---|
| Spur gear with module, teeth, pressure angle, bore | `parts/gears.rs` "Gear". It starts at 6 teeth, not 3 |
| GT2 pulley | `parts/pulleys.rs`, with accurate teeth |
| Slot preset | "Rectangle" with Slot (P2) |
| Text as a solid, letter holes, size | `parts/writing.rs` "Text"; the size is the letter height in mm, not points |
| Profile bodies in document, undo, project file, handoff | `BodyKind::Part` and `BodyKind::Sketch` |
| Keeping a design that can't be read | The whole design is kept aside and written back unchanged (FR-12.4) |
| Polyline, closed and open paths | Sketch tool (K) with Extrude; Sweep an outline along an open line |
| Draw at Z | Workplane with an offset (W) |
| Pan tool | Right-drag pans |
| Position, size, turn, sides, start depth of one shape | Properties card; "Left, front, bottom" gives the bottom of a pocket |
| Live preview while offset or chamfer changes | The solid itself follows the dragged number |
| Union, Intersection | Group (G), Intersect |
| Difference | Mark the later shapes as holes (H) and Group, or Punch |
| Bundle, ungroup, mirror, align | `bundle.rs`, `place.rs`; the first selected shape stays in place when aligning |
| Objects card: rename, hide, lock, order | `design_ui/tree.rs`, rows are dragged |
| Duplicate, Delete | Ctrl+D, Alt-drag, Del |
| Line, grid and circle arrays | `array.rs`, adjustable afterwards. Repeating an array gives layers; several shapes are grouped first |
| Divide and Join | Sketch lines are separate pieces and join where their ends meet; Trim cuts them |
| Shape Gallery | "Add" buttons, sizes in a list, command search (Ctrl+K), My shapes |
| Grid on/off, spacing, snap step | Detail slider; the step follows the zoom; Alt switches snapping off |
| Fit to plate | Home |
| Image mask | Intersect a relief with any upright shape |
| SVG and DXF lines, arcs, circles, polylines, paths | `svg.rs`, `dxf.rs`, opened as sketches |

## Global Constraints

- Where this plan and main overlap, main's code is used. Fetch `origin/main` before each task and check the task's items again.
- Single binary crate, no `lib.rs`. Tests go in the inline `#[cfg(test)] mod tests` of each module, as in the parent plan (rule 4).
- `slicer.rs`, `pipeline.rs`, `gcode.rs` and existing G-code assertions are not edited.
- Millimetres, Z up, plate centre at the origin, degrees, counter-clockwise positive.
- Curves are divided so that no chord is more than 0.01 mm from the curve.
- No `unsafe`, no `.unwrap()`/`.expect()` on user-facing paths, no new `_` arms on project enums. Source comments and identifiers are ASCII.
- Code ported from gcodekit6 (MIT OR Apache-2.0) names its source file in the commit message and keeps gcodekit6's MIT notice in a comment. Nothing comes from Layerling.
- A new body kind or field must load older project files unchanged.
- `cargo fmt` after every `.rs` edit. Before each commit: `cargo clippy --all-targets -- -D warnings` and `timeout 1500 cargo nextest run`, both clean.
- Each task adds its line to `FEATURES.md` and `CHANGELOG.md`.
- Stage files by name. Commit only; never push.

## Review Focus

1. **A project opened on a computer without the chosen font**: the text shows in the built-in font with a warning, and the stored name does not change. Test in P4.
2. **Ctrl+C, X or V while typing in a field**: the field gets it, not the design. Test in P9.
3. **A field still being typed in when the selection changes**: the value goes to the shapes it was typed for, or nowhere. Test in P7.
4. **Very large or damaged images**: refused or reduced with a message, without freezing the window. Test in P12.
5. **A DXF block that inserts itself, or thousands of copies**: refused with a message. Test in P15.

## Order

The tasks do not depend on each other and can be done in any order, one at a time, except that
P16 is last, after P17 and P18. They are listed by number. P9 and P11 are the smallest.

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

### Task P3: Sprocket, timing belts and brackets

Done 2026-12-24. The bracket holes go through the faces of the walls, so the brackets can be
screwed on. In gcodekit6's flat outline they would run along the height.

**Files:**
- Create: `src/design/parts/brackets.rs`
- Modify: `src/design/parts/gears.rs`, `src/design/parts/pulleys.rs`, `src/design/parts.rs` (`mod`, `SORTS`)

**Interfaces:**
- Consumes: `Sort`, `Preset`, `mm`, `count`, `Section`, `raised`.
- Produces four sorts, all `hole: false`:

| Sort | Id | Fields (new value) | Presets |
|---|---|---|---|
| `gears::SPROCKET` | `sprocket` | `pitch` 12.7, `teeth` 3 to 500 (15), `roller` 7.95, `width` 7, `bore` 5 | the 12 chains of gcodekit6 `standards.rs`, setting pitch and roller |
| `pulleys::TIMING` "Timing pulley (simple teeth)" | `timing-pulley` | `pitch` 5.08, `teeth` 6 to 500 (20), `width` 9.4, `bore` 5 | the 8 belts of `standards.rs` other than GT2, setting the pitch |
| `brackets::ANGLE` "L-bracket" | `l-bracket` | `x` 80, `y` 60, `thick` 5, `hole` 2.5, `spacing` 15, `height` 20 | none |
| `brackets::CHANNEL` "U-bracket" | `u-bracket` | `x` 100, `y` 40, `thick` 5, `hole` 2.5, `spacing` 15, `height` 20 | none |

- `gears::SPUR` gains presets for the 13 modules 0.5, 0.6, 0.7, 0.8, 1, 1.25, 1.5, 2, 2.5, 3, 4, 5, 6, with `preset_keys: &["module"]`.

`bore` and `hole` are diameters, as in main's parts. gcodekit6 stores bore radii, so those are doubled here; its bracket holes are diameters already.
Both new wheels use main's 5 mm bore, as gcodekit6's 10 mm does not fit the MXL preset.
Port the outlines from gcodekit6 `parametric_shapes.rs`, without `lyon`. The timing teeth are
gcodekit6's approximation, 1.27 mm deep for every belt; the label says so.

- [x] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_sprocket_sizes` | pitch 12.7, 15 teeth, roller 7.95: largest radius 32.93 within 0.01 |
| `test_timing_pulley_sizes` | pitch 5.08, 20 teeth: largest radius 16.17, smallest 14.90, within 0.01 |
| `test_a_bore_past_the_teeth_is_refused` | sprocket above with bore 70: `Err` "The bore is too wide." |
| `test_low_tooth_counts` | sprockets of 3, 4, 5, 8 and 500 teeth are closed; a roller over 0.8 x pitch is refused |
| `test_chain_preset_sets_pitch_and_roller` | "ANSI 25" sets 6.35 and 3.30 |
| `test_brackets_have_holes_through_the_faces_of_their_walls` | L-bracket has 2 holes in each wall; U-bracket 2 in the front and 1 in each side |
| `test_module_preset_keeps_the_teeth` | 24 teeth, preset "1.5": module 1.5, teeth 24 |

`test_every_part_is_closed_in_every_size_and_comes_back_from_the_file` covers closed solids and saving.

- [x] **Step 2:** Run `cargo nextest run -E 'test(design::parts)'`. Expected: fails to compile.
- [x] **Step 3:** Implement.
- [x] **Step 4:** Run again. Expected: PASS. Look at a `--design --screenshot` picture of the buttons.
- [x] **Step 5:** Commit: `feat: add sprocket, timing pulley and brackets to the Design tab`.

---

### Task P4: Installed fonts, bold, italic and several lines

**Files:**
- Create: `src/design/fonts.rs`
- Modify: `src/design/parts/writing.rs`, `src/design/parts.rs`, `src/design/file.rs`, `src/app/design_ui/parts.rs`, `Cargo.toml` (`fontdb` 0.23)

**Interfaces:**
- Produces, in `fonts.rs`: `pub fn families() -> &'static [String]` (sorted, read once), `pub fn is_installed(family: &str) -> bool`, `pub fn data(family: &str, bold: bool, italic: bool) -> Option<(Arc<Vec<u8>>, u32)>` (file bytes and face number, kept after the first read).
- Produces, in `parts.rs`: `What::Family` and `Values::family(&self) -> &str`, `set_family(&mut self, &str)`. An empty name means the built-in font of the existing Font field.
- Text and Name tag gain `family` "Installed font", `bold` No/Yes and `italic` No/Yes. The Text field takes several lines; lines are centred, 1.4 letter heights apart.

Glyphs are still read with `skrifa`. A family without a bold or italic face uses its regular one. Bold and Italic apply only to an installed font.

- [x] **Step 1: Write the failing tests** (none may need a certain font to be installed)

| Test | Asserts |
|---|---|
| `test_a_missing_family_uses_the_built_in_font` | family "No Such Font": same mesh as an empty family; `family()` still says "No Such Font" |
| `test_the_family_name_survives_saving` | write and read: the name is unchanged |
| `test_an_older_text_opens_unchanged` | a saved part without `family`, `bold`, `italic`: same mesh as now |
| `test_two_lines` | letter height 10: "A\nA" is 14 mm taller than "A", with twice its volume |
| `test_lines_round_a_circle_are_refused` | "a\nb" over a circle: `Err` with a reason |
| `test_every_installed_family_gives_a_solid_or_a_reason` | the first 5 of `families()`: closed solid or `Err`, no panic |

- [x] **Step 2:** Run `cargo nextest run -E 'test(design)'`. Expected: fails to compile.
- [x] **Step 3:** Implement. The Properties card shows "This font is not installed here" in the warning colour when `is_installed` is false.
- [x] **Step 4:** Run again. Expected: PASS. Add `fontdb` and its licence to the parent plan's table.
- [x] **Step 5:** Commit: `feat: use installed fonts, bold, italic and several lines in text (fontdb)`.

---

### Task P5: Profile bodies in the document (dropped)

Main's `BodyKind::Part` and `BodyKind::Sketch` do this.

---

### Task P6: Drag out a flat shape

**Files:**
- Create: `src/design/draw.rs`
- Modify: `src/design/tools.rs`, `src/design/mod.rs`, `src/app/design_ui.rs`, `src/tool_icons.rs`

**Interfaces:**
- Consumes: the six flat sorts of P2, `Workplane`, `combine`, `Design::group`.
- Produces, in `draw.rs` (no `egui`):
  - `pub struct NewShape { pub pocket: bool, pub height: f64, pub line: f64 }`, default `{ false, 10.0, 2.0 }`
  - `pub struct Drawn { pub values: Values, pub middle: Vec2, pub degrees: f64 }`
  - `pub fn from_drag(sort: &'static Sort, from: Vec2, to: Vec2, equal: bool, new: &NewShape) -> Option<Drawn>`
  - `pub fn add(design: &mut Design, drawn: &Drawn, pocket: bool) -> Result<BodyId, String>`
  - `pub fn cut(doc: &DesignDoc, solids: &[Subject], drawn: &Drawn) -> Result<Cut, String>`, run on a thread: finds the solid under the outline and cuts the pocket out of it
- Produces: a Draw tool that remembers which of the six shapes it draws. The buttons that add a shape with one click stay.

Rules: a drag of less than 1 mm makes nothing. Shift gives equal sides, and turns a line in steps of 45 degrees. The shape stands on the workplane. A pocket is a hole; over exactly one visible, unlocked solid it is grouped with it in the same undo step, tops level. Otherwise it stays alone, and the status bar says that it cuts nothing until it is grouped.

- [x] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_a_drag_makes_each_shape` | (0,0) to (20,10): rectangle 20 x 10 with its middle at (10,5); circle and polygon of diameter 10; line of 22.36 at 26.57 degrees |
| `test_a_short_drag_makes_nothing` | (0,0) to (0.5,0.5): `None` for all six |
| `test_the_drag_direction_does_not_matter` | the same rectangle from any corner; the triangle's right angle is at the start |
| `test_shift_makes_sides_equal_and_steps_a_line` | rectangle 10 x 10; line to (10,9) at 45 degrees |
| `test_a_pocket_joins_the_solid_below` | one group, one undo step, volume = solid minus pocket |
| `test_a_pocket_over_none_or_two_stays_alone` | no group; the status text says so |
| `test_drawing_on_an_upright_workplane` | the shape stands on that plane |

- [x] **Step 2:** Run `cargo nextest run -E 'test(design)'`. Expected: fails to compile.
- [x] **Step 3:** Implement, with a live outline and its size while dragging.
- [x] **Step 4:** Run again. Expected: PASS. Look at a screenshot at the smallest window size: no tool is cut off.
- [x] **Step 5:** Commit: `feat: drag out flat shapes on the plate`.

---

### Task P7: Properties of several shapes, and Lock aspect

**Files:**
- Create: `src/app/design_ui/several.rs`
- Modify: `src/app/design_ui/properties.rs`

Today the card only says how many objects are selected.

**Interfaces:**
- Produces:
  - `pub(super) fn shared<T: PartialEq + Copy>(values: impl Iterator<Item = T>) -> Option<T>` (`None` when they differ)
  - fields for several shapes: position of their common box, Rotate Z about its middle, Colour, Hole, and every part field that all of them have. A field whose values differ shows `---`; setting it changes all of them in one undo step. Locked shapes stop the change, as elsewhere.
  - a "Lock X to Y" box beside Size, off at first and kept while the program runs: typing X or Y changes the other in proportion; Z stays

- [x] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_shared_values` | equal heights give the value; mixed ones `None` |
| `test_setting_a_mixed_height_changes_all` | two rectangles of 5 and 8: both 6 after one step; undo gives 5 and 8 |
| `test_only_common_fields_are_offered` | rectangle and circle: Height and Offset, no Diameter |
| `test_typed_turn_goes_about_the_common_middle` | two boxes, 90 degrees: the middle stays, their places swap axes |
| `test_locked_x_and_y` | 20 x 10 x 5, X to 40: 40 x 20 x 5 |
| `test_a_field_left_open_changes_the_shapes_it_was_typed_for` | type for A, select B: B is unchanged |

- [x] **Step 2:** Run `cargo nextest run -E 'test(design_ui)'`. Expected: the new tests fail.
- [x] **Step 3:** Implement.
- [x] **Step 4:** Run again. Expected: PASS.
- [x] **Step 5:** Commit: `feat: change the properties of several shapes at once`.

---

### Task P8: Combine, bundle, mirror, align and the Objects card (dropped)

Main has all of it. The keys for aligning are in P9.

---

### Task P9: Clipboard, quick turns and keys

**Files:**
- Create: `src/design/clipboard.rs`
- Modify: `src/design/mod.rs`, `src/design/shortcut.rs`, `src/app/design_ui/commands.rs`, `src/app/design_ui/properties.rs`, `src/app/design_ui/marks.rs` (right-click menu)

**Interfaces:**
- Produces:
  - `pub struct Clipboard`, a design with only the copied shapes, `Design::copy(&self, ids: &[BodyId]) -> Clipboard`, `Design::paste(&mut self, from: &Clipboard, middle: Option<Vec2>) -> Vec<BodyId>` (new ids; without a place, 10 mm to the right and back)
  - `Design::turn_together(&mut self, ids: &[BodyId], degrees: f32)`, about the upright line through their common middle
  - commands Cut (Ctrl+X), Copy (Ctrl+C), Paste (Ctrl+V), Turn 45 left, 45 right, 90 left, 90 right, 180, and the six Align commands with Alt+L, R, T (back), O (front), C (middle X), V (middle Y); Bundle gets Ctrl+G
  - Cut, Copy, Paste and the turns in the right-click menu; Paste there uses the clicked place

egui reports Ctrl+C, X and V as `Event::Copy`, `Cut` and `Paste`, not as keys, so `Shortcut::pressed` must read those too. The clipboard belongs to the program, not the system. It works between design plates.

- [x] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_paste_makes_new_ids_and_bundles` | a pasted bundle is separate from the first; all ids differ |
| `test_paste_goes_to_the_place` | the copies' common middle is the given point |
| `test_cut_then_paste` | the same number of shapes; two undo steps |
| `test_paste_on_another_plate` | the copies are on the active plate |
| `test_copy_keys_do_nothing_while_typing` | with a text field in use, the design does not change |
| `test_turn_about_the_common_middle` | two boxes by 90: the middle stays, places swap axes |
| `test_no_two_commands_have_the_same_keys` | over all commands |

- [x] **Step 2:** Run `cargo nextest run -E 'test(design)'`. Expected: fails to compile.
- [x] **Step 3:** Implement.
- [x] **Step 4:** Run again. Expected: PASS.
- [x] **Step 5:** Commit: `feat: add cut, copy, paste, quick turns and align keys to the Design tab`.

---

### Task P10: Outline to sketch, and to a rectangle

**Files:**
- Modify: `src/design/flat.rs`, `src/design/solid.rs`, `src/app/design_ui/commands.rs`, `src/app/design_ui/marks.rs`

This is gcodekit6's Convert to Path, Convert to Rectangle and "STL shadow".

**Interfaces:**
- Consumes: `flat::from_above`, which finds round parts again, `Sketch::add_pieces`, `flat-rectangle` of P2.
- Produces:
  - `pub fn pieces(outlines: &[Outline]) -> Vec<Piece>` in `flat.rs`
  - `Design::outline_to_sketch(&mut self, ids: &[BodyId], scene: &Scene) -> Result<SketchId, String>`: a new sketch on the plate with the outline from above, where it stands; the shapes stay
  - `Design::replace_by_rectangle(&mut self, ids: &[BodyId], scene: &Scene) -> Result<BodyId, String>`: replaces them by one flat rectangle as large as their common box

- [x] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_a_text_becomes_a_sketch` | extruding the sketch by the text's height gives its volume within 0.2 %, as arcs are rounder than the text's mesh; no edge is off by more than 0.02 mm |
| `test_round_parts_stay_round` | a cylinder gives one circle |
| `test_a_turned_mesh_keeps_its_place` | the sketch's bounds are the body's bounds from above |
| `test_too_many_parts_are_refused` | more than `MAX_PARTS`: `Err`, design unchanged |
| `test_to_rectangle` | two 20 mm circles side by side: one rectangle 40 x 20 with their height; one undo step |

- [x] **Step 2:** Run `cargo nextest run -E 'test(design)'`. Expected: fails to compile.
- [x] **Step 3:** Implement.
- [x] **Step 4:** Run again. Expected: PASS.
- [x] **Step 5:** Commit: `feat: turn a shape's outline into a sketch`.

---

### Task P11: Fit, zoom keys and pointer place

**Files:**
- Modify: `src/view3d.rs`, `src/app/design_ui.rs`, `src/app/design_ui/commands.rs`

**Interfaces:**
- Produces: `Camera::fit(&mut self, bounds: &Bounds, rect: Rect)` (keeps the direction of view); commands "Fit to shapes" (the selection, or all shapes, or the plate when there are none), "Zoom in" (+) and "Zoom out" (-); the pointer's X and Y on the workplane at the lower left of the view, in the chosen units, from the plate's corner like the Properties card. The Detail slider hides it with the numbers.

Prepare and Preview do not change.

- [x] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_fit_shows_every_corner` | a small, a tall and an off-centre box: all 8 corners inside the view |
| `test_fit_of_nothing_shows_the_plate` | the plate's 4 corners are inside the view |
| `test_fit_keeps_the_direction` | yaw and pitch unchanged |
| `test_the_pointer_place_is_from_the_plate_corner` | the middle of a 250 mm plate reads 125, 125 |

- [x] **Step 2:** Run `cargo nextest run -E 'test(view3d) + test(design)'`. Expected: fails to compile.
- [x] **Step 3:** Implement.
- [x] **Step 4:** Run again. Expected: PASS.
- [x] **Step 5:** Commit: `feat: fit the Design view to its shapes and show the pointer's place`.

---

### Task P12: Image reliefs

**Files:**
- Create: `src/design/relief.rs`, `src/app/design_ui/reliefs.rs`
- Modify: `src/design/body.rs`, `src/design/file.rs`, `src/design/mod.rs`, `src/app/design_ui.rs`, `src/app/design_ui/properties.rs`

**Interfaces:**
- Consumes: `underlay::Picture` (reads PNG and JPEG, kept in the project as PNG), `Surface::checked`.
- Produces:
  - `pub enum Dither { None, Threshold, FloydSteinberg, Atkinson, Bayer }`
  - `pub struct Relief { picture: Arc<Picture>, x: f64, low: f64, high: f64, ppi: f64, invert: bool, dither: Dither, threshold: u8, .. }` with the values of spec 7.1; Y follows from the picture
  - `pub const MOST_SAMPLES: usize = 250_000;` and `pub fn samples(x: f64, y: f64, ppi: f64) -> (usize, usize, bool)` (across, back, whether it was reduced)
  - `BodyKind::Relief(Relief)`

The mesh is a grid of points for the top, the same grid at z = 0, and a wall round the edge. It is worked out off the window's thread. Clipping a relief to a shape is main's Intersect.

- [x] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_plain_pictures` | black: a block of `high`; white or see-through: `low`; inverted: swapped |
| `test_every_dither_gives_a_closed_solid` | a gradient, and a checkerboard whose dots touch only at corners |
| `test_dithering_uses_two_heights` | only `low` and `high`, except with `None` |
| `test_the_number_of_samples_is_limited` | 300 x 300 mm at 1000 PPI: at most 250,000, reduced |
| `test_the_picture_is_the_right_way_up` | a dark top left corner is thick at -X, +Y |
| `test_intersect_with_a_circle_clips_it` | black 40 x 40 and a 20 mm cylinder: 100 pi x `high` within 0.5 % |
| `test_a_damaged_picture_is_refused` | cut-off PNG: `Err`, design unchanged |
| `test_a_relief_comes_back_from_the_file` | equal after write and read; two copies store one picture |

- [x] **Step 2:** Run `cargo nextest run -E 'test(design)'`. Expected: fails to compile.
- [x] **Step 3:** Implement. Refuse files over 64 MB and pictures over 100 million pixels before decoding.
- [x] **Step 4:** Run again. Expected: PASS.
- [x] **Step 5:** Commit: `feat: turn pictures into printable reliefs`.

---

### Task P13: Hatches

**Files:**
- Modify: `src/design/solid.rs`, `src/design/file.rs`, `src/app/design_ui/solids.rs`

**Interfaces:**
- Produces: `Making::Hatch { height: f32, line: f32, per_inch: f32, upright: bool }` with label "Hatch", `Design::hatch(&mut self, sketch: SketchId, ..) -> Result<BodyId, String>`, a Hatch button beside Extrude and its fields in the card. New values: height 0.6, line 0.8, spacing twice the line.

The lines are clipped to the sketch's closed areas with `Section::common`. A shape is hatched by way of P10's sketch.

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_hatch_fills_a_square` | 20 x 20, line 1, spacing 2: area 200 within 5 %, bounds inside the square |
| `test_hatch_leaves_holes_empty` | a ring: nothing inside the hole |
| `test_hatch_direction` | level lines are longer in X, upright ones in Y |
| `test_hatch_limits` | line not less than the spacing, or more than 2000 lines: `Err` with a reason |
| `test_hatch_of_an_open_line_is_refused` | the sketch's own "no closed outline" reason |
| `test_a_hatch_follows_its_sketch_and_file` | changing the sketch changes it; equal after write and read |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(design)'`. Expected: fails to compile.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run again. Expected: PASS.
- [ ] **Step 5:** Commit: `feat: fill a sketch with hatch lines`.

---

### Task P14: Print settings in the Design tab

Main can give an object its own print settings in Prepare and keeps them when the design is sent again. What is missing is setting them on the shape in Design.

**Files:**
- Modify: `src/design/body.rs`, `src/design/file.rs`, `src/design/handoff.rs`, `src/overrides.rs`, `src/model.rs`, `src/app/design_ui/properties.rs`

**Interfaces:**
- Consumes: `Overrides`, `per_object_settings()`.
- Produces: `Body.print: Overrides`; `PlacedObject.design_print: Overrides` (what Design last sent); `pub fn sent_again(prepare: &Overrides, before: &Overrides, design: &Overrides) -> Overrides` in `handoff.rs`. The card gets a "Use plate settings" box; unticked, it has the same list as "Settings for this object" in Prepare, to which any of the ten settings can be added.

A setting made in Design wins over Prepare. One removed in Design is removed. One made only in Prepare stays. A group uses its own settings, not its members'. It starts with those that all its solids share, so cutting, stretching or repeating a shape keeps them. **Decided 2026-12-25:** ungrouping hands what was changed on the group to its solids.

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_the_first_sending_carries_the_settings` | infill 40 arrives |
| `test_prepare_settings_stay` | infill 40 from Design, walls 5 from Prepare, sent again: both |
| `test_design_wins_for_its_own_settings` | Prepare changed infill to 10, sent again: 40 |
| `test_a_setting_removed_in_design_goes` | infill gone, walls 5 stays |
| `test_a_group_uses_its_own_settings` | member 40, group 20: 20 |
| `test_older_projects_have_no_design_settings` | loads as empty; the same JSON is written |
| `test_a_group_takes_the_print_settings_its_solids_share` | cut, repeated, and mixed ones |
| `test_ungrouping_hands_over_the_print_settings_of_the_group` | set, removed, mixed, a hole, an array |
| `test_a_piece_left_of_a_cut_knows_what_design_set` | one piece left in Prepare, setting removed in Design |
| `test_a_shape_gets_print_settings_of_its_own` | the box and the list, one undo step each |
| `test_what_design_last_set_is_undone_and_saved_with_the_plate` | undo in Prepare, unsaved changes |
| `test_own_print_settings_need_a_new_slice_but_no_new_shape` | only settings changed, sent again |
| `test_the_list_stays_when_its_last_setting_is_removed` | until another shape is selected |
| `test_only_what_is_printed_has_print_settings` | none for a hole; a locked shape can't be changed |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(overrides) + test(design)'`. Expected: fails to compile.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run again. Expected: PASS, and every G-code test is unchanged.
- [ ] **Step 5:** Commit: `feat: set an object's print settings in the Design tab`.

---

### Task P15: The rest of DXF and SVG

**Files:**
- Modify: `src/design/dxf.rs`, `src/design/svg.rs`, `src/design/pieces.rs`

Main leaves out DXF ellipses, splines and blocks, and SVG `use`, and names them in the status bar.

**Interfaces:**
- Produces: DXF ELLIPSE, SPLINE and INSERT (moved, scaled, turned, rows and columns, blocks in blocks), and SVG `use` of an element or `symbol` in the same file, all as `Piece`s. Curves stay within `WITHIN_MM`. Writing, hatches and pictures are still left out and named.

- [x] **Step 1: Write the failing tests** (files as string constants)

| Test | Asserts |
|---|---|
| `test_a_dxf_ellipse` | 40 x 20: area 200 pi within 0.1 %; half of one ends at the right points |
| `test_a_dxf_spline` | a degree 3 spline with known points passes them within 0.02 mm |
| `test_a_dxf_block` | a square inserted twice, once turned and doubled: right places and areas |
| `test_a_block_that_inserts_itself_stops` | `Err` or left out, with a reason; no endless loop |
| `test_too_many_copies_are_refused` | 1000 x 1000 rows and columns: `Err` before they are made |
| `test_svg_use` | a rectangle used at another place, and a `symbol` with a `viewBox` |
| `test_svg_use_of_itself_stops` | no endless loop |
| `test_other_dxf_splines` | a round one with weights stays arcs, one that goes round, one with only the places it goes through, one with wrong knots |
| `test_a_dxf_block_in_a_block_and_round_things_in_it` | a circle stays one when sized evenly; stretched ones are ellipses |
| `test_many_splines_still_fit_in_a_sketch` | straight ones are one line each; 50 outlines of 40 mm fit |
| `test_a_spline_too_large_to_draw_is_refused_early` | far corners, and ones that are no numbers |
| `test_a_spline_that_bends_both_ways_stays_near` | 0.02 mm all along an S |
| `test_a_spline_with_only_the_places_it_goes_through` | open, with its end directions, closed |
| `test_curves_in_blocks_and_other_units` | sized, turned and mirrored, in cm |
| `test_what_does_not_belong_to_the_part_is_left_out` | paper space, blocks in other files |
| `test_groups_in_groups_without_end_are_refused` | no crash |

Ellipses in DXF stay within 0.005 mm, not only `WITHIN_MM`: the area of a 40 x 20 one needs it for 0.1 %.
A symbol is not cut off at its edge, and its `refX` and `refY` are not used.

- [x] **Step 2:** Run `cargo nextest run -E 'test(design::dxf) + test(design::svg)'`. Expected: the new tests fail.
- [x] **Step 3:** Implement.
- [x] **Step 4:** Run again. Expected: PASS.
- [x] **Step 5:** Commit: `feat: read DXF ellipses, splines and blocks, and SVG use`.

---

### Task P16: Acceptance and documents

**Files:**
- Modify: `docs/DESIGN_TAB_SPEC.md`, `docs/DESIGN_PARITY_SPEC.md`, `SPEC.md`, `README.md`, `QUICKSTART.md`, `CHANGELOG.md`

- [x] **Step 1:** Add tests `test_pa1_...` to `test_pa7_...` that build each scenario of spec section 10 through the public operations. PA1, PA3 and PA6 also slice.
- [x] **Step 2:** Run `timeout 1500 cargo nextest run`. Expected: PASS, with no existing test changed.
- [x] **Step 3:** Go through spec sections 3, 5 and 6 row by row in the running program. Fix a row that is wrong, or correct the spec.
- [x] **Step 4:** Apply spec section 9 to the parent specification, and update the user documents.
- [x] **Step 5:** Commit: `docs: describe the Design tab's gcodekit6 tools`.

**What it showed:** PA1 found a fault that was in main's slicer already: `order_open_paths` lost every line of a small solid area far from the nozzle, so the pocket had no floor. Fixed on its own, with `test_no_line_is_lost_when_the_nozzle_is_far_from_all_of_them`.

---

### Task P17: Tree supports in Prepare

Not in gcodekit6. **Decided 2026-12-25:** tree supports are to work in Prepare, where they are chosen already (Support > Style: Tree). Nothing is added to the Design tab. For this task only, `src/slicer/tree.rs` and its call in `src/slicer.rs` may be changed.

**What was wrong:** nothing was made under sloping undersides, because a tip had to keep the whole XY gap right under the slope it holds up; a branch that could not stay clear ended and left the part above it in the air; joined branches grew past the branch diameter, so trees could take more plastic than the grid.

| Test | Asserts |
|---|---|
| `test_tree_supports_hold_up_a_sloping_underside` | under a ball, as high as the grid does, on all sides, touching nothing |
| `test_no_tree_branch_hangs_in_the_air` | a ball, a table and the bridge test model: every branch stands on another, a raft or the model |
| `test_tree_supports_stand_on_a_sloping_model` | a slab over slopes of 2 to 70 degrees is held up, with every branch standing on the slope or the plate |
| `test_trees_stand_on_a_gentle_slope_rather_than_slide_down_it` | no branch goes past the foot of a slope of 20, 35 or 45 degrees |
| `test_overhangs_above_each_other_all_have_trees` | a slab over a ball, and the bridge test model, with thin and thick branches |
| `test_tree_supports_keep_any_top_gap` | top gaps up to 2 mm, overhang angles up to 80 degrees |
| `test_enforcers_put_trees_under_steep_faces` | faces 5 to 40 degrees from upright in an enforcer, with no branch in the model |
| `test_tree_supports_keep_the_bottom_gap` | 0.6 and 2 mm above a plate and slopes |
| `test_trees_stand_on_a_slope_with_a_foot_as_wide_as_a_tip` | at least 1 mm wide |
| `test_a_tall_table_takes_less_plastic_with_trees` | at least a fifth less than the grid |
| `test_tree_supports_keep_clear_of_the_model_sides` | changed: a tip right under its overhang may be nearer than the XY gap |

---

### Task P18: Shorter Properties card

Not in gcodekit6. The card has a row for each number, so it is taller than the window for most shapes. Values that belong together share a row.

**Files:**
- Modify: `src/app/design_ui/properties.rs`, `src/app/design_ui/several.rs`, `src/app/design_ui/pivot.rs`

**Interfaces:**
- Produces: `xyz_field(ui, label, value: &mut Vec3, what: AxisValue) -> bool` in `properties.rs`, which says whether one changed. **Decided 2026-12-25 from pictures of three layouts:** each field has its axis in front as a letter in the axis' colour.

| Now | Then |
|---|---|
| Position X, Y, Z | Position: X Y Z |
| Size X, Y, Lock X to Y, Z | Size: X Y Z, with the lock right below it |
| Rotate X, Y, Z | Rotate: X Y Z |
| Pivot X, Y, Z | Pivot: X Y Z |
| Array Step X, Y (Z) | Step: X Y (Z) |
| Several shapes: the same rows | the same, with a mixed value still shown as mixed |

- The rows wrap when the panel is too narrow, and nothing is cut off, also in inches with three decimals.
- What a field does stays as it is: dragging, typing, Tab from X to Y to Z, the lock, and one undo step for each change.

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `test_position_size_and_rotation_take_a_row_each` | the X, Y and Z fields of each have the same height on screen |
| `test_the_card_is_shorter` | for a box, at least 6 rows less than before |
| `test_nothing_is_cut_off_in_a_narrow_panel` | the least panel width, inches, -1234.567: every field lies inside the panel |
| `test_each_field_changes_only_its_own_axis` | wide and narrow, one undo step each |
| `test_several_shapes_move_along_one_axis_at_a_time` | with angles that differ, still shown as mixed |
| `test_a_drag_goes_on_when_the_number_gets_longer` | nothing moves on the card meanwhile |
| `test_a_click_after_typing_a_long_number_goes_where_it_was_aimed` | X typed, then Z clicked |
| `test_the_first_panel_has_room_for_a_row` | all units, numbers up to 300 mm |
| `test_each_step_of_an_array_has_its_own_field` | a line and a grid |
| `test_tab_goes_from_x_to_y_to_z` | typing a size, Tab, the next one |

- [ ] **Step 2:** Run `cargo nextest run -E 'test(design_ui)'`. Expected: the new tests fail.
- [ ] **Step 3:** Implement.
- [ ] **Step 4:** Run again. Expected: PASS. Look at the card on screen for a box, an array, a relief and several shapes.
- [ ] **Step 5:** Commit: `feat: put X, Y and Z on one row in the Properties card`.

---

## Coverage

| Spec | Task |
|---|---|
| Section 3, object types | P3, P4, P12, P13 |
| Section 4, requirements marked with a task | that task |
| Section 10, PA1 to PA7 | P16 |
| FR-23.1 and FR-23.2, not from gcodekit6 | P17, P18 |

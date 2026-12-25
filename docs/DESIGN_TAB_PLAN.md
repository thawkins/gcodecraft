# GcodeCraft Design tab plan

Date: 2026-12-24. Baseline: GcodeCraft 0.0.1-alpha.5. The specification is
[DESIGN_TAB_SPEC.md](DESIGN_TAB_SPEC.md); its requirement IDs (FR-x.y) are cited
below. The gcodekit6 parity tasks (P1 to P16) are in
[DESIGN_PARITY_PLAN.md](DESIGN_PARITY_PLAN.md).

## Rules for every task

1. **G-code stays unchanged.** The slicer (`slicer.rs`), `pipeline.rs`,
   `gcode.rs` and the existing G-code assertions are not edited or weakened. A
   design reaches the slicer only as `model::Mesh` plus `PlacedObject`, exactly
   like an imported model.
2. **Style is GcodeCraft's.** Every colour comes from `theme.rs`, every card
   from `widgets::card`, every two-column row from `widgets::settings_grid` /
   `widgets::row`, grouped settings from the accent-bar `group` pattern, and
   floating viewport panels from the `tool_bar` frame. No new fonts; egui
   default fonts only. Source comments and UI strings are ASCII.
3. **Licence hygiene (spec section 2).** Nothing is copied or adapted from the
   Layerling repository (AGPL-3.0-only): no source, identifiers, comments,
   icons, images, translations, tables or model files. Only MIT/Apache-2.0
   compatible crates are added, and each new dependency names its licence in
   the commit message and in the dependency table below.
4. **Done means:**
   * new unit tests in the module's inline `#[cfg(test)] mod tests` pass under
     `timeout 1500 cargo nextest run` (AGENTS.md asks for tests under a `tests/`
     directory and forbids new inline test modules; this binary-only crate has
     no `tests/` directory and keeps tests inline in every module, so the plan
     follows the repo's practice and records the divergence in the PR
     description);
   * `cargo clippy --all-targets` has zero warnings;
   * `cargo fmt --check` passes (run `cargo fmt` after every `.rs` edit);
   * no `.unwrap()`/`.expect()` on user-facing paths, no `unsafe`, exhaustive
     matches on project enums;
   * UI changes have a screenshot check through `--screenshot OUT.png --design
     [--design-fixture NAME]` (task M0.6), saved under `target/temp/`;
   * documentation touched by the task is updated (`FEATURES.md`, `README.md`,
     `QUICKSTART.md`, `CHANGELOG.md`, spec status notes).
5. **Project files.** Every design field is saved and loaded in `.gcodecraft`
   files. Missing or wrong-typed values fall back to defaults. Projects with no
   design keep the version and JSON shape written today (`ONE_PLATE_VERSION` 1
   for one plate, `VERSION` 2 for several plates); a project with a design is
   written as version 3, and `project::VERSION` is raised to 3 as the
   newer-file threshold.
6. **Estimates** are working days for one developer with an agent; each task is
   one commit, or one PR. Stage files by name; commit only; never push.

## Global constraints

- Single binary crate `gcodecraft` (no `lib.rs`, no workspace crates):
  new code goes in `src/design/` and `src/app/design_ui.rs`.
- `src/design/` modules except `tools.rs`, `view.rs` and `snap.rs` must not
  import `egui`, matching how `slicer`, `model`, `geometry` and `formats` stay
  UI-free today.
- Coordinates: millimetres, Z-up, plate centre at the origin, rotations in
  degrees; plate size from the current `Printer`.
- Background work follows the existing `start_slice`/`poll_slice` pattern
  (`src/app.rs`): `std::thread`, `mpsc::channel`, `Arc<AtomicU32>` progress,
  polled at the top of `App::ui`.
- Every geometry operation behind the `design::kernel::Kernel` trait, so the
  kernel can be replaced without touching the document, UI or scene tests.

## Dependency table (to fill at each spike, licences verified there)

| Crate | Licence (verify) | Used for | Added at | Verified on Linux/macOS/Windows |
|---|---|---|---|---|
| `manifold-rust` 0.19.10 | Apache-2.0 | CSG booleans, extrusion, hull | M0.1 (tests only until M0.5) | yes / yes / yes |
| `skrifa` 0.44 | MIT or Apache-2.0 | Outlines of letters (was already built in through `eframe`) | M5.7 | yes / yes / yes |
| `epaint_default_fonts` 0.36 | MIT or Apache-2.0, fonts under OFL-1.1 and UFL-1.0 | The window's own fonts, for text as solids (was already built in through `eframe`) | M5.7 | yes / yes / yes |
| `fontdb` 0.23 | MIT | Finds the installed fonts, for text as solids | Parity plan P4 | yes / not yet / not yet |
| `cadrum` 0.9.3 with OpenCASCADE 8.0.2 | MIT, with LGPL-2.1 and exception for OpenCASCADE; allowed by the owner | fillet, chamfer, shell, offset, STEP | M3.1 | yes / yes / yes |

## Milestone overview

| Milestone | Theme | Requirements | Estimate | Version | Status |
|---|---|---|---|---|---|
| M0 | Foundations and kernel spike | FR-1.1..1.3, FR-1.6, FR-2.1..2.5, FR-4.x | 12-17 days | 0.1.0 | Done 2026-12-24 |
| M1 | Core modelling and handoff | FR-1.4..1.5, FR-2.6..2.7, FR-3.1..3.3, FR-5.1..5.5, FR-6.1..6.3, FR-6.5..6.6, FR-6.8, FR-11.1..11.2, FR-12.1..12.8, FR-13.1..13.8, FR-14.1..14.3 | 20-27 days | 0.2.0 | Done 2026-12-24 |
| M2 | Layout and precision | FR-5.6..5.8, FR-5.10, FR-6.4, FR-6.7 | 15-21 days | 0.3.0 | Done 2026-12-24 |
| M3 | Edge treatments and body ops | FR-7.1..7.9 | 18-25 days | 0.4.0 | Done 2026-12-24 |
| M4 | Sketches and body creation | FR-2.3 (sketch), FR-8.1..8.7 | 17-23 days | 0.5.0 | Done 2026-12-24 |
| M5 | Fitting parts and print checks | FR-3.4, FR-9.1..9.6, FR-10.1..10.4 | 22-29 days | 0.6.0 | Done 2026-12-24 |
| M6 | Print preparation and export | FR-2.6, FR-7.10, FR-10.5..10.6, FR-11.2..11.7 | 14-19 days | 0.7.0 | Done 2026-12-24 |
| M7 | Polish and parity | FR-3.5, FR-5.9, FR-14.4, FR-15.1..15.4 | 11-15 days | 0.8.0 | Done 2026-12-24 |

The task estimates add up to 152 working days (129-176 across the range
bounds). M1 is the first independently useful release: a model can be built,
saved and sliced. M0 and M1 are the critical path; M4 and M5 can start only
after their kernel decisions.

## M0: Foundations and kernel spike (0.1.0)

Goal: a Design tab opens before Prepare, holds a validated document, evaluates
a primitive through the chosen kernel off the UI thread, and draws it in the
GcodeCraft viewport.

| ID | Task | Done when | Est. |
|---|---|---|---|
| M0.1 | **Geometry kernel spike.** Done 2026-12-24: `manifold-rust` chosen (spec section 7.1). Add each candidate crate (`manifold3d`, `csgrs`) to `Cargo.toml` in turn (no new crate or workspace member) with a spike test in `src/design/kernel.rs`, build and run it in the three-OS CI matrix, and keep only the chosen one behind the `Kernel` trait. Run the 12-case boolean suite from spec section 9.1 (coincident faces, touching boxes, tangent hole, enclosed void, nested group, thin sliver, tiny feature, non-manifold rejection, deterministic order, large operands timing, watertightness, volume check). Record the decision with measured numbers in spec section 7.1 and the dependency table. | CI builds the chosen crate on all three OS; decision recorded; licence confirmed MIT-compatible. | 3 |
| M0.2 | **Design tab shell.** Done 2026-12-24. Add `Mode::Design` ordered before `Mode::Prepare` (`src/app.rs`), the Design entry first in the label array and widen the centred tab rect (`src/app/prepare_ui.rs:46`, 360 px) to at least 460 px so four 104 px tabs fit, re-checking the right-side buttons at the minimum window width; the dispatch branch in `App::ui`, a right panel of empty `widgets::card` cards, an empty design viewport reusing `Camera` and `draw_plate`, and the `--design` flag. | Screenshot of the tab strip shows Design first and no clipped tab; tab-order unit test on the label array; Prepare, Preview and Device views unchanged apart from the wider tab strip. | 2 |
| M0.3 | **Design document model.** Done 2026-12-24. Create `src/design/mod.rs`, `primitive.rs`, `body.rs`: ids, plates, bodies, transforms, primitive params, selection type, validation (unique ids, resolved references, cycle rejection, clamping) and the FR-2.5 limits (2000 bodies, depth 32, 2M triangles) reported as errors, revision counter. Register the modules in `src/main.rs`. | Unit tests: validate accepts a valid document, rejects duplicate ids, dangling groups and cycles; clamping of sizes/rotations; limit breach gives an error. | 2.5 |
| M0.4 | **Kernel trait and evaluation pipeline.** Done 2026-12-24. Create `src/design/kernel.rs` (trait + chosen implementation adapter) and `src/design/scene.rs` (dirty tracking, background `EvalJob` thread + channel + progress, mesh cache, bounds, volume, watertight check). Primitives evaluate to `model::Mesh` triangle soup. | Tests: each primitive's volume and bounds within tolerance; watertight check passes; a superseded job does not install stale results; app remains responsive in manual check. | 3 |
| M0.5 | **Design viewport rendering.** Done 2026-12-24; `src/raster.rs` paints the bodies with a depth per pixel, because `view3d`'s sorting by triangle draws overlapping solids wrongly. `src/design/view.rs`: draw evaluated bodies on top of `view3d` (solid shading, hole tint + dashed outline, selection and hover outlines), picking with tolerance, draw cache keyed by camera + document revision. | Tests: picking returns the front-most body; cache rebuilds on revision change only. Screenshot of one box on the plate with selection outline. | 2.5 |
| M0.6 | **Design screenshot driver.** Done 2026-12-24. Extend `--screenshot` (`src/main.rs:5`, `:71`) with `--design` and `--design-fixture NAME`: open on the Design tab, load a built-in demo document (one box at first; later fixtures grow with each milestone), draw, save the PNG and quit. | Test: `--screenshot target/temp/shot.png --design --design-fixture box` writes a PNG and exits; without `--design` the current behaviour is unchanged. | 1.5 |

## M1: Core modelling and handoff (0.2.0)

Goal: build a bracket from a box and a cylindrical hole, save it in a project,
send it to Prepare and slice it. This is the first usable release (spec
acceptance scenario A1).

| ID | Task | Done when | Est. |
|---|---|---|---|
| M1.1 | **Primitive library and Shapes card.** Done 2026-12-24, with plain undo and redo on the Design page; M1.5 adds step names. Box, Cylinder, Cone, Sphere, Tube, Torus, Wedge, Prism/Pyramid parameter types with defaults; Shapes card grid with icons in the style of `tool_icons`; click adds at plate centre, selected. | Tests: default params, bounds/volume of each primitive; adding from the card adds one body and selects it; undo removes it. Screenshot of the card. | 2.5 |
| M1.2 | **Design gizmo transforms.** Done 2026-12-24; moves have no snapping yet (M2), so Alt only leaves out the 0.1 mm and 15 degree steps. Move (X/Y plus new Z arrow), Scale (uniform corner handles plus per-axis faces; Ctrl toggles uniform / per-axis), Rotate rings (15 degree steps, Ctrl free); drag maths reusing `gizmo` helpers (`ring_turn`, `scale_ratio`, `screen_angle`); one undo step per drag; Alt-drag copies; Alt suspends snapping; Shift axis lock. | Tests: drag maths for move/scale/rotate; Ctrl toggles scale mode and frees rotation; Alt-drag adds a copy; undo restores the prior transform. Screenshot of handles on a selected body. | 3 |
| M1.3 | **Properties card.** Done 2026-12-24. Position X/Y/Z (centre or left/front reference toggle), Size X/Y/Z, Rotation X/Y/Z, colour swatches, Hole toggle, rename, duplicate, delete, lock, visibility; exact numeric commit as one undo step. | Tests: numeric edit changes bounds as expected; invalid values clamp; hole toggle flips rendering class. Screenshot. | 2.5 |
| M1.4 | **Holes, grouping and booleans.** Done 2026-12-24; a group is a body that holds its members (spec 5.1). Hole subtraction inside a group, boolean Group (union solids, subtract holes), Ungroup (bake or dissolve), Intersect, Mirror (copy or flip), nested groups evaluated inside-out through the kernel trait. Add the 12-case robustness suite as permanent tests. | Tests: cube minus cylinder equals expected volume; nested group; coincident faces; intersect; mirror; ungroup bakes to one body. Watertight on every result. | 4 |
| M1.5 | **Design undo/redo and history integration.** Done 2026-12-24. `History<DesignState>` wiring, named steps ("Moved Box", "Grouped 3 objects"), Ctrl+Z/Ctrl+Y/Ctrl+Shift+Z scoped to Design, shared Edit menu acting on the active tab, `design_dirty` in the unsaved-changes fingerprint and New/Open/close prompts. | Tests: every edit type undoes to an equal fingerprint and redoes; unsaved prompt appears after a design edit; shortcuts inactive outside Design. | 2.5 |
| M1.6 | **Project persistence.** Done 2026-12-24, in `src/design/file.rs`; `PlacedObject.source_design` comes with M1.7, which first needs it. `src/project.rs`: optional `design` block; the writer emits version 1 (one plate, no design), 2 (several plates, no design) or 3 (a design) and `project::VERSION` becomes the newer-file threshold 3; lenient load with a warning keeps the raw `design` value aside until the user confirms discarding it or it is written back unchanged; `DesignDoc` serialise/parse equality; imported mesh assets via the existing base64 f32 codec; `PlacedObject.source_design` optional field. | Tests: design round trip equal; version 1 and version 2 fixtures unchanged and byte-identical in shape; corrupt design loads empty with a warning and the raw block is preserved on save until confirmed; `file_version > 3` flags a version 4 fixture as newer while the build's own version 3 output is not flagged; imported mesh asset written once per body, derived meshes never written. | 2.5 |
| M1.7 | **Send to Prepare handoff.** Done 2026-12-24; the button is in the view above the hint line, where Prepare has its own. `src/design/handoff.rs`: evaluated solids -> `Mesh` -> `PlacedObject` on mapped plates, create missing Prepare plates, replace previously sent objects carrying over overrides/ranges/modifiers, refuse on dirty/failed/non-watertight, run fit check, record one Prepare undo step, cancel any running slice and invalidate the preview; "Send to Prepare" top-bar button, and Slice in Design sends first. | Tests: handoff maps plate/name/position; re-send replaces 1:1 and keeps overrides; manual Prepare objects untouched; refusal leaves Prepare unchanged; one Ctrl+Z in Prepare restores the prior objects; a running slice is cancelled and the preview is stale. Acceptance A1 slices to valid G-code. | 3 |
| M1.8 | **Design import and export STL/OBJ/3MF.** Done 2026-12-24 in `src/design/io.rs`; 3MF colours are written as materials and not read back, and bodies have no filament of their own yet. Import STL/OBJ/3MF as mesh bodies with `repair::repair` and a status report; export selection or scene to STL, 3MF (names, colours, filament index) and OBJ (with colours), with join vs keep-overlapping option. | Tests: STL/OBJ/3MF round trip bounds and volume; 3MF multi-object stays separate; export selection only. | 2.5 |
| M1.9 | **Docs and acceptance demo.** Done 2026-12-24; the demo is `--design-fixture bracket --preview`. Update `FEATURES.md`, `README.md`, `QUICKSTART.md`, `CHANGELOG.md`; scripted demo (bracket from box + cylinder hole + group, send, slice); screenshots. | All existing tests pass; acceptance scenario A1 recorded with a screenshot; docs describe the Design tab. | 1 |

## M2: Layout and precision (0.3.0)

Goal: parts sit exactly where they should: snapping, workplanes, set-down on
faces, align, guides, measurements, arrays (spec acceptance scenario A2).

| ID | Task | Done when | Est. |
|---|---|---|---|
| M2.1 | **Snapping engine.** Done 2026-12-24; sizing evenly from a corner, and sides of a shape turned off the plate's directions, do not snap. `src/design/snap.rs`: plate grid (1 mm, finer close in), plate centre, body bounding edges and centres; visual guide line; Alt suspends; Shift axis lock; resize snapping to faces and inside walls, corner handles snap both sides. | Tests: each snap target wins at the expected distance; Alt suspends; Shift locks; corner snap adjusts two axes. Screenshot of a snap guide. | 3 |
| M2.2 | **Workplane tool.** Done 2026-12-24; the design has one workplane at a time, imported models ignore it, and sketches (M4) will keep their own. `src/design/workplane.rs`: place on a planar face, base plane, or typed offset; placing and adding shapes aligned to it; saved in the document; indicator drawn on the plate. | Tests: ray-hit face gives the plane's origin/normal; a shape added on a workplane is positioned in that plane; round trip. | 2.5 |
| M2.3 | **Set down on faces.** Done 2026-12-24 in `src/design/place.rs`; clicking a face of the selection itself lays that face on the plate, as in Prepare. Face tool picks the face under the pointer and rests the selection on it (including sloped), keeping upright; Shift sinks it with the top flush. | Tests: setting down each face of a rotated box lands it on that face; Shift sink puts the top at the face height. | 2 |
| M2.4 | **Align and align faces.** Done 2026-12-24 in `src/design/place.rs`; the body selected first stays, and faces are put against each other, turning the first body if needed. Move selection's bounds edges or centres to the selection's reference along X/Y/Z; align-a-face-to-a-face with optional gap; centre middles in the same step. | Tests: each align mode gives coincident bounds within 0.01 mm; gap applied; centres align. | 2.5 |
| M2.5 | **Reference points and guide lines.** Done 2026-12-24 in `src/design/marks.rs`; corners and edges are the ones nearest to the click, and sloping guide lines are drawn but not snapped to. Right-click menu to mark centre, corners and edge midpoints; drag or type coordinates; guide lines parallel to top-face edges at an offset; both saved and used as snap targets. | Tests: marks save/load, snapping hits them, guide offset correct. | 2 |
| M2.6 | **Measure tools.** Done 2026-12-24 in `src/design/measure.rs`, as one Measure tool (T) with three rulers. Tape measure, framing square and protractor overlays snapping to corners/edges, showing distance/angle; readout in the status bar. | Tests: distance and angle maths; snapping picks the right corner. Screenshot of an overlay. | 2 |
| M2.7 | **Multi-select, arrays and pivot.** Done 2026-12-24 in `src/design/array.rs`, `tools.rs` and `design_ui/pivot.rs`; an array is a group with one member and a pattern, and several shapes are sized evenly only. Multi-selection transform; Array (linear, grid, circular) as an editable pattern feature; per-body pivot (type or drag, snaps to corners/midpoints/face centres, saved). | Tests: array counts and spacing; transform applies to all selected; pivot round trip and rotation about pivot. | 2.5 |
| M2.8 | **Bundles and object tree.** Done 2026-12-24 in `src/design/bundle.rs` and `design_ui/tree.rs`. Non-boolean Bundle group (moves/copies as one, children editable); object tree card with parent/child rows, reorder, hide/lock columns. | Tests: bundle moves children together and survives save/load; tree order matches document. Screenshot of the tree. | 1.5 |

## M3: Edge treatments and body ops (0.4.0)

Goal: finish edges and reshape solids (spec acceptance scenario A3). Opens with
the B-rep kernel decision (spec section 7.2).

| ID | Task | Done when | Est. |
|---|---|---|---|
| M3.1 | **B-rep kernel spike and decision.** Done 2026-12-24: OpenCASCADE through `cadrum`, with fillet, chamfer and shell worked out and saved (`src/design/exact.rs`, `feature.rs`). Evaluate OCCT bindings and `truck-*` (plus mesh approximation as fallback) on: build on three OS, licence, fillet/chamfer on a box edge and cylinder rim, shell, offset, STEP write/read, determinism, size. Record the decision in spec section 7.2 and the dependency table. | Decision recorded; CI builds the selected dependency or the fallback path is confirmed; licence checked. | 4 |
| M3.2 | **Edge and face selection UI.** Done 2026-12-24 as the Edges tool (E), `src/app/design_ui/edges.rs`; it picks edges, not whole loops. Hover highlight of the nearest edge/loop or face of the selected body, click to toggle in the selected set, Ctrl/Shift extends; drawn in the design view. | Tests: hit-test picks the expected edge of a box and rim of a cylinder; selection draws. Screenshot. | 2 |
| M3.3 | **Fillet feature.** Done 2026-12-24 with M3.2. Radius, convex or concave, selected edges; stored as an editable/removable feature; recompute on parameter edit; failure reported on the body without losing the last good mesh. | Tests: box fillet volume within tolerance and watertight; edit radius changes result; remove restores original; concave case. | 4 |
| M3.4 | **Chamfer feature.** Done 2026-12-24 with M3.2. Distance, convex or concave, editable and removable, same feature plumbing as fillet. | Tests: 45 degree chamfer volume; edit and remove. | 1.5 |
| M3.5 | **Shell/hollow.** Done 2026-12-24 with M3.2. A flat face that runs on into a rounded edge can't be left open; the message says to hollow first. Wall thickness and one or more open faces; inner offset computed by the kernel. | Tests: hollow box volume matches wall thickness; open-face variant opens the picked face; watertight. | 3 |
| M3.6 | **Split, offset and stretch.** Done 2026-12-24 in `src/design/cut.rs` and `design_ui/cutting.rs`: each makes a group that holds the original, so it can be adjusted or taken apart. Offset is not for imported meshes. Split at a chosen plane keeping either or both sides (each closed, resting on plate); offset grow/shrink; stretch region beyond a plane. | Tests: split cube gives two closed half volumes; offset changes bounds by the amount; stretch moves one end. | 3 |
| M3.7 | **Delete face, punch/cut-out, hull, adapter.** Done 2026-12-24 (hull with M3.6): `src/design/adapter.rs`, `cut.rs`, `exact.rs`. Deleting works where the picked faces leave whole openings in flat faces, as a hole, pocket or boss does. A punch is another shape; sketches come with M4. Delete a picked face; punch through with a sketch or body; convex hull of a selection; adapter between two profiles; simplify mesh within a tolerance keeping sharp edges and hole rims. | Tests: hull volume/bounds; punch hole present; simplify reduces triangles while bounds hold; delete face reports kernel outcome. | 3 |
| M3.8 | **Docs and screenshots.** Done 2026-12-24; A3 is `test_a_box_is_rounded_and_hollowed_and_put_back`. Document edge treatments in `FEATURES.md` and spec status; screenshots of fillet, shell and edge selection. | Acceptance A3 recorded; tests and clippy clean. | 1 |

## M4: Sketches and body creation (0.5.0)

Goal: draw exact 2D profiles and turn them into solids (spec acceptance
scenario A4).

| ID | Task | Done when | Est. |
|---|---|---|---|
| M4.1 | **Sketch data model.** Done 2026-12-24. `src/design/sketch.rs`: points, line segments, arcs, circles, rectangles, polygons, splines; constraints/dimensions data; serialisation and round trip; profile loop detection with holes. | Tests: loop detection finds outer + hole; round trip equality; invalid open loops reported. | 2.5 |
| M4.2 | **Sketch editor.** Done 2026-12-24: `src/design/drawing.rs`, `src/app/design_ui/sketching.rs`. Smooth curves can't be trimmed. Draw tools on the active workplane with snapping and live length/angle readout, typed exact length/angle, delete and trim; entered from a Sketch tool or by editing an existing sketch. | Tests: drawing maths on an arbitrary workplane; typed length places the endpoint exactly; trim joins remaining curves. Screenshot of a sketch. | 4 |
| M4.3 | **Extrude and revolve.** Done 2026-12-24: `src/design/solid.rs`, `exact.rs`, `src/app/design_ui/solids.rs`. A4 is `test_a_drilled_plate_and_a_ring_are_made_from_sketches`. Extrude a closed profile by a depth (both directions option); revolve a profile about an axis by an angle; both create or update a body and stay editable features. | Tests: extruded rectangle volume; revolved ring volume within tolerance; edit depth recomputes. | 3 |
| M4.4 | **Sweep and loft.** Done 2026-12-24, in the same files. A sweep follows a path that lies in one plane. Sweep a profile along a path curve; loft between two or more profiles; option for ruled vs smooth. | Tests: swept circle volume against length; loft between two squares gives expected volume bounds; watertight. | 3 |
| M4.5 | **Constraints and dimensions.** Done 2026-12-24: `src/design/solver.rs`. Points are joined by dropping one on another, not by a constraint. Length, angle, coincidence and equal constraints with a small solver; editing a dimension updates geometry; over-constrained sketches reported. | Tests: solver returns expected positions for each constraint type; over-constrained case is reported, not looped. | 4 |
| M4.6 | **Image underlay trace.** Done 2026-12-24: `src/design/underlay.rs`. "Trace" draws lines around the parts darker than a level. Place an image on the workplane with scale and opacity, trace it into lines using the existing image decode path. | Test: underlay placement transform; save/load keeps image reference; screenshot. | 1.5 |
| M4.7 | **SVG and DXF import as sketches.** Done 2026-12-24: `src/design/pieces.rs`, `svg.rs` (with the `roxmltree` crate), `dxf.rs`. Polylines are read too; blocks, splines, ellipses and writing in DXF, and `use`, writing and pictures in SVG, are left out and named in the status bar. Parse SVG paths and DXF line/arc/circle entities into sketch curves, approximating curves within a tolerance. | Tests: a square with a circle hole in each format imports with expected area; arcs kept where possible. | 2 |

## M5: Fitting parts and print checks (0.6.0)

Goal: generate the parts that must fit together and check the design before
slicing (spec acceptance scenario A5).

| ID | Task | Done when | Est. |
|---|---|---|---|
| M5.1 | **Threads, screws and nuts.** **Done 2026-12-24.** `src/design/parts.rs`: thread generator for ISO metric, UNC/UNF, G and NPT on a stud or inside a hole, with pitch/diameter presets and clearance; screw and nut presets. | Tests: thread profile pitch and depth for each standard; stud and matching nut clear by the set clearance; volume within tolerance. | 4 |
| M5.2 | **Insert and magnet holes.** **Done 2026-12-24.** Heat-set insert and magnet hole presets (diameter/depth from table, clearance, optional bottom slot). | Tests: hole diameter/depth match preset; saved with feature params. | 1.5 |
| M5.3 | **Lids, hinges, cable chain.** **Done 2026-12-24.** Snap, latch and gasket lids; print-in-place hinge; cable chain link generator with count. | Tests: lid fits the box opening with the set gap; hinge knuckles rotate without overlap in the clearance check; chain link count. | 3.5 |
| M5.4 | **Gears.** **Done 2026-12-24.** Spur gear and worm with throated worm wheel from module, teeth and pressure angle; correct tooth profile and bore. | Tests: tooth count, pitch diameter and outer diameter match formulas; two meshing gears' centres equal the sum of pitch radii. | 3 |
| M5.5 | **Pulleys.** **Done 2026-12-24.** GT2, V-groove and rope pulleys with optional thrust ring and bearing seat; tooth count or groove profile parameters. | Tests: pitch circumference matches teeth x pitch; groove dimensions; bearing seat diameter. | 2.5 |
| M5.6 | **Clearance check and support rib.** **Done 2026-12-24.** Minimum gap and collision marking between selected parts; rib under a chosen lower face of a tilted part. | Tests: two boxes with a known gap report it; overlapping pair flags collision; rib bounds touch the face. | 2 |
| M5.7 | **Helper shape library.** **Done 2026-12-24.** Gridfinity bin and baseplate, hole patterns, springs, vases, name tags, text and text along a curve, cookie cutters, molds, fan parts, pattern/stencil plates. Each is a parametric body with its Parameters card. | Tests for one representative of each family (bounds/volume or feature count); library card grouped; screenshots. | 4 |
| M5.8 | **Print check and analysis.** **Done 2026-12-24.** `src/design/check.rs`: thin walls for nozzle diameter, floating/poorly supported parts, overhangs over the support angle, open meshes, out-of-plate parts; per-layer analysis at the current layer height; click focuses the view; findings listed in the Print check card. | Tests: thin-wall plate flagged, supported part not, floating part flagged, open mesh flagged; layer analysis order bottom-up. Screenshot of findings. | 3.5 |
| M5.9 | **Overhang display and estimates.** **Done 2026-12-24.** Hatch faces steeper than the support angle; volume, mass and filament length using the Prepare filament density/diameter. | Tests: overhang classification on a known slope; mass matches volume x density; filament length matches cross-section. Screenshot. | 1.5 |

## M6: Print preparation and export (0.7.0)

Goal: multiple plates, colours and exchange formats (spec acceptance scenario
A6).

| ID | Task | Done when | Est. |
|---|---|---|---|
| M6.1 | **Design plates.** **Done 2026-12-24.** Several design plates with the printer bed outline, active plate switching, bodies assigned to the plate they stand on, arrange on plates; plate bar matching Prepare's look. | Tests: assigning a body to a plate; arrange adds plates as needed; save/load. Screenshot. | 2.5 |
| M6.2 | **Colour painting and multicolour.** **Done 2026-12-24.** Paint a body or its faces with a colour; assign colours to printer filament indices; colour shown in the view and kept in the model. | Tests: colours survive save/load; export maps colour to filament index. | 2.5 |
| M6.3 | **Colour export formats.** **Done 2026-12-24.** 3MF with names, colours and filament number; OBJ with colours; keep-overlapping option; one-click 3MF export of the active plate. | Tests: exported 3MF/OBJ contain names and colours; keep-overlapping writes whole bodies. | 2.5 |
| M6.4 | **SVG, DXF and PNG export.** **Done 2026-12-24.** Top view as SVG/DXF with true arcs and circles; current view as SVG line art; current view as PNG. | Tests: exported square/round profile dimensions match; SVG/DXF parse back to the expected area; PNG size matches view. | 2 |
| M6.5 | **STEP import/export and make exact.** **Done 2026-12-24.** Gated on M3.1: write solids as STEP and read STEP into bodies; make-exact rebuilds a mesh as a body; if the chosen kernel lacks it, the menu entries are disabled with a reason. | Tests: STEP round trip volume within tolerance (if available); disabled state otherwise. Decision recorded in spec section 7.2. | 3 |
| M6.6 | **1:1 drawing export (PDF/SVG).** **Done 2026-12-24.** Front, top and right views in first-angle layout, bordered sheet, title block, hidden edges, overall dimensions, hole tables; page sizes A4/A3/Letter/Tabloid, multi-page for larger drawings. | Tests: view projection coordinates; drawing dimensions at 1:1; dimensions and hole tables present (SVG first; PDF included if the writer is added in this task). | 3 |
| M6.7 | **Notes.** **Done 2026-12-24.** Text notes anchored to a point or body, shown in the view, saved with the design. | Tests: note position/round trip; toggling visibility. | 1 |

Note: M6.6 added a small PDF writer (lines and text) in `src/design/sheet.rs`.

## M7: Polish and parity (0.8.0)

Goal: the workflow comforts that make the tab pleasant to use (spec acceptance
scenario A7).

| ID | Task | Done when | Est. |
|---|---|---|---|
| M7.1 | **Imperial units.** **Done 2026-12-24.** Display and numeric entry in inches as fractions or decimals; grid steps in inches; all design fields convert on display only. | Tests: round-trip mm <-> inch displays; fraction parsing/formatting; grid labels. | 2 |
| M7.2 | **Command search (Ctrl+K).** **Done 2026-12-24.** Search over tools, shapes and commands by name; Enter runs the command; shortcut shown beside entries. | Tests: search finds Fillet and Box; Enter runs the action. Screenshot. | 2 |
| M7.3 | **Detail level and view modes.** **Done 2026-12-24.** Slider hides aids in steps (notes, labels, dimensions, guides, axis arrows, grid), hold-to-peek; focus/presentation modes hiding panels with Esc to return. | Tests: detail level maps to visibility flags; presentation mode hides panels. Screenshots. | 2 |
| M7.4 | **History view.** **Done 2026-12-24.** Scrub earlier states without changing the document; export or fork from a scrubbed state. | Tests: scrub shows an earlier fingerprint; export uses that state; document unchanged. | 1.5 |
| M7.5 | **Custom shortcuts, favourites and custom shapes.** **Done 2026-12-24.** Rebind commands, favourite shapes/tools shown in a bar beside File, save a shape to the library and insert it again (FR-3.5). | Tests: binding round trip; favourite action runs; custom shape round trip. | 2.5 |
| M7.6 | **Final docs and parity checklist.** **Done 2026-12-24.** Update spec appendix statuses, `FEATURES.md`, `README.md`, `QUICKSTART.md`, `CHANGELOG.md`; run the full acceptance list. | All acceptance scenarios pass; suite, clippy and fmt clean. | 1 |
| M7.7 | **Own-axes drag for turned parts.** **Done 2026-12-24.** Holding J while dragging moves or rotates a turned body along its own axes instead of the plate axes (FR-5.9). | Tests: J-drag on a 90 degree turned box moves along its local X; without J it moves along the plate axes. | 1.5 |

## Order and checkpoints

1. **After M0:** Design tab opens before Prepare; a primitive evaluates on a
   background job and draws; the screenshot driver works; existing tests
   unchanged.
2. **After M1:** acceptance A1 passes: a bracket built from a box and a
   cylinder hole, grouped, saved in a project, sent to Prepare and sliced.
3. **After M2:** acceptance A2 passes: flush placement via snapping and align,
   workplane on a face, shape set down on a slope.
4. **After M3:** acceptance A3 passes: filleted, hollowed box with editable and
   removable features.
5. **After M4:** acceptance A4 passes: sketch with hole, extrude and revolve.
6. **After M5:** acceptance A5 passes: matching thread pair, spur gear,
   clearance check, print check.
7. **After M6:** acceptance A6 passes: two plates, colour export, 3MF/SVG/PNG
   output, STEP status recorded.
8. **After M7:** acceptance A7 passes; parity checklist in the spec appendix
   marked.

Re-plan M3, M4, M5 and M6 after the M3.1 B-rep kernel decision, because the
available kernel changes what those milestones can deliver.

## Risks

| Risk | Mitigation |
|---|---|
| B-rep kernel (fillet/chamfer/shell/STEP) is missing or too heavy | M3.1 spike before any edge-treatment work; CSG-only fallback; unavailable features disabled with a reason rather than shipped broken |
| CSG kernel does not build on a platform | Settled at M0.1: `manifold-rust` is pure Rust and passes on all three OS; `manifold3d` is the fallback behind the same trait |
| Layerling's feature surface is far larger than the estimate | Milestone gates; M1 independently useful; Appendix A priorities; cut M6.6/M6.5 first |
| Design data breaks older projects | Version 3 only when design present; version 1/2 output untouched; raw design block kept aside on load failure; fixtures in tests |
| Viewport slows with heavy meshes | Revision-keyed draw cache, tessellation tolerance, simplify, background evaluation |
| Licence contamination | Clean-room rule enforced in review; dependency table records licences |

## Not planned

AI/MCP bridge, AI notes, shared server/browser storage, start-page design
library with folders and backup, 28-language translations, 3D mouse/tablet,
the Layerling `postMessage` embedding protocol, online update notices. These are
outside this specification (section 1.2); revisit only on a new request.

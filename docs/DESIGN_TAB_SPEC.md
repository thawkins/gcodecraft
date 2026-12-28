# GcodeCraft Design tab specification

Status: built, 2026-12-24 (M0 to M7). Baseline: GcodeCraft `0.0.1-alpha.5`.

This document specifies a top-level **Design** tab for GcodeCraft that adds
model creation and editing, matching the functional scope of the Layerling CAD
package (https://github.com/henmedia/layerling), implemented natively in Rust
and styled to match GcodeCraft. The implementation plan is in
[DESIGN_TAB_PLAN.md](DESIGN_TAB_PLAN.md).
The gcodekit6 object types, properties and tools are added by
[DESIGN_PARITY_SPEC.md](DESIGN_PARITY_SPEC.md); its section 9 lists what it changed here.

Related documents: [SPEC.md](../SPEC.md), [FEATURES.md](../FEATURES.md),
[README.md](../README.md), [MECHANICS.md](../MECHANICS.md),
[PCGAPPLAN.md](PCGAPPLAN.md).

## 1. Purpose and scope

Today GcodeCraft imports STL, OBJ and 3MF models, arranges them on plates,
slices them and sends the job to a printer. It cannot create or edit a model.
This specification adds a **Design** tab, placed before **Prepare**, in which a
user builds a solid model from primitives (Tinkercad style: shapes, holes,
group, ungroup), shapes its edges, generates print-fitting parts, and then
sends the result to **Prepare**, where the existing slicer handles it as
ordinary plate objects.

### 1.1 Goals

- G1: create and edit a printable model without leaving GcodeCraft.
- G2: the Design tab looks and behaves like the rest of GcodeCraft (same theme,
  top bar, cards, panels, camera, shortcuts where they do not clash).
- G3: design and slice in one flow: a finished design becomes plate objects and
  slices with the existing pipeline, which needs no changes.
- G4: designs are saved inside `.gcodecraft` project files and survive
  reopen, undo/redo and New/Open/Save/close prompts.
- G5: existing Prepare, Preview and Device behaviour and all G-code output stay
  unchanged.

### 1.2 Non-goals (v1)

- No embedded web view, embedded browser, Node/Next.js runtime, or dependency
  on a running Layerling server. Everything runs in the native egui app.
- No browser storage, shared server folders, accounts, multi-user editing or
  cloud features.
- No MCP/AI bridge, AI notes, or online update notices.
- No parametric CAD timeline and no assemblies (Layerling itself has neither).
- No 28-language translation work and no 3D mouse, tablet or pen support in v1.
- No full B-rep CAD replacement for a dedicated CAD program; exact B-rep
  features (STEP, true-arc fillets) are gated behind the kernel decision in
  section 7.

### 1.3 Decisions and assumptions

| # | Decision | Note |
|---|---|---|
| D1 | Clean-room, native Rust implementation; GcodeCraft licence stays MIT | See section 2; no Layerling code, text, icons or assets are reused |
| D2 | Single binary crate, new `src/design/` modules and `src/app/design_ui.rs` | Matches the repo's current layout; no new crate |
| D3 | Geometry kernel chosen by the M0.1 spike: `manifold-rust` (Apache-2.0), a pure-Rust port of the Manifold kernel | Section 7.1; fallback `manifold3d`, the C++ original |
| D4 | Coordinates: millimetres, Z-up, origin at plate centre, rot in degrees | Same as `model.rs`, `view3d.rs` |
| D5 | Tab order: Design, Prepare, Preview, Device; default start tab stays Prepare | Existing behaviour preserved; optional `--design` flag opens Design |
| D6 | Explicit "Send to Prepare" button; pressing Slice in Design sends first, then slices | Section 4.13 |
| D7 | Project files gain an optional `design` block; a project with a design is written as format version 3 | Section 5.2 |
| D8 | Design has its own undo history, separate from the Prepare plate history | Same `history::History<T>` type |
| D9 | Tests stay in inline `#[cfg(test)] mod tests` blocks of each module | Matches this repo's practice (binary-only crate, no `tests/` directory); AGENTS.md's `tests/` layout is a recorded divergence |
| D10 | A design plate maps to the Prepare plate with the same index at handoff | Section 4.13 |

Assumptions to confirm with the maintainer are listed in section 12.

## 2. Licensing and provenance

Layerling is licensed **AGPL-3.0-only**. GcodeCraft is licensed **MIT**. Copying
Layerling source code, assets or generated data into GcodeCraft would make the
combined work a derivative of AGPL code and break GcodeCraft's MIT licence, and
would contradict the clean-room statement in README.md.

Therefore:

- **L1**: No Layerling source, identifiers, comments, icons, images, model
  files, translations or generated tables are copied or adapted. Requirements
  come only from Layerling's public user-facing description (README, user
  guide feature list) and general CAD/3D-printing practice.
- **L2**: Only MIT/Apache-2.0-compatible third-party crates are added. Each new
  dependency is recorded with its licence in the commit message and in the
  plan's dependency table.
- **L3**: The Manifold kernel (Apache-2.0) and its Rust bindings are used
  directly from their own upstream; Layerling's use of the same upstream kernel
  is not a reason to treat the code as shared.
- **L4**: GcodeCraft's MIT licence, README clean-room statement and copyright
  notices stay unchanged.
- **L5**: Feature names in the UI are plain descriptive terms ("box",
  "cylinder", "fillet", "group"). No Layerling brand name or logo is used in the
  application.

## 3. User experience

### 3.1 Top-level navigation

The existing tab table (`Mode` in `src/app.rs`, the label array in
`src/app/prepare_ui.rs`) gains a fourth entry, listed first:

```
[Design] [Prepare] [Preview] [Device]
```

- The Design tab is labelled "Design", uses the same button styling as the
  other tabs (`theme::ACCENT_DARK` fill when selected, 16 pt strong label,
  104 x 32 minimum size), and appears before "Prepare".
- `Mode` gains a `Design` variant, ordered before `Prepare`.
- The app still starts on Prepare unless the `--design` command-line flag is
  given.
- The right side of the top bar shows **Send to Prepare** in Design mode
  (replacing "Export G-code"/"Export X3G" for that tab). The left File and Edit
  menus stay shared; their entries act on the current tab.
- The tab area in `top_bar` (`src/app/prepare_ui.rs`, today a centred rect
  360 px wide) is widened to hold four tabs of 104 px with 10 px spacing (at
  least 460 px), and the right-side buttons are re-checked against it at the
  minimum window width so nothing clips.
- Switching tabs does not discard anything; the design lives in app state and
  is part of the unsaved-changes fingerprint.

### 3.2 Design tab layout

```
+-----------------------------------------------------------------------------+
| GcodeCraft  File Edit   [Design] Prepare Preview Device   [Send to Prepare] |
+-----------------------------------------------------------------------------+
| +---------+                                                  +------------+ |
| |tool bar |               design viewport                    | right      | |
| | Select  |   plate (printer bed), grid, axis arrows,       | panel      | |
| | Move    |   solids, translucent holes, selection gizmo,  |            | |
| | Scale   |   snap guides, measurements                     | Document   | |
| | Rotate  |                                                  | Objects    | |
| | Face    |                                                  | Properties | |
| | Group   |                                                  | Library    | |
| | ...     |                                                  | Features   | |
| +---------+                                                  | Check      | |
|                                                              +------------+ |
+-----------------------------------------------------------------------------+
| status bar (hints, evaluation progress, warnings)                           |
+-----------------------------------------------------------------------------+
```

- The right panel uses the same resizable panel as Prepare (`430.0` default,
  `340.0..=640.0` range) and the shared `widgets::card` cards.
- The viewport reuses `view3d::Camera` and `view3d::draw_plate` so orbiting,
  panning, zooming and the plate look identical to Prepare.

### 3.3 Panels and cards

Right panel, top to bottom:

1. **Design** card: design name, plate selector (same tab look as Prepare's
   plate tabs), active plate, units (mm).
2. **Objects** card: tree of bodies and groups (parent/child), with visibility,
   lock and hole toggles, rename and delete; multi-selection highlighted.
3. **Properties** card for the selection: exact numeric fields for position
   X/Y/Z, size X/Y/Z, rotation X/Y/Z, colour swatches, "Hole" toggle,
   "Ungroup" for a group, "Lock"/"Unlock", per-body pivot (M2).
4. **Shapes** card: grid of shape buttons (primitives, then helpers). A click
   adds the shape at the plate centre (or on the active workplane / under the
   pointer).
5. **Feature** card: parameters of the selected feature (fillet radius,
   chamfer distance, shell wall thickness, extrude depth, ...), with edit and
   remove.
6. **Print check** card: volume, surface area, estimated weight and filament,
   and the list of findings; clicking a finding focuses the view.

### 3.4 Viewport

- Plate: the current GcodeCraft printer's `bed_x` x `bed_y`, `max_z` volume
  outline, 10 mm grid, "front" label, axis arrows at the front-left corner
  (red X, green Y, blue Z, using the existing gizmo axis colours).
- Solids: flat-shaded with the existing shading formula and `theme::OBJECT`;
  selected bodies `theme::OBJECT_SELECTED` plus the selection outline and
  handles from `gizmo.rs`; the hovered body gets a light outline.
- Holes: translucent accent tint plus a dashed outline, so they are not
  distinguishable by colour alone.
- Dragged previews use a ghost tint; snap guides are dashed lines; reference
  points, guide lines and measurement annotations draw above geometry.
- Evaluation in progress: the previous mesh stays visible; the status bar
  shows a progress indicator (the Prepare slice progress pattern).
- Invalid/failed feature: the body keeps its last good mesh and is listed in
  the status bar and the print check card with the reason; export refuses it.

### 3.5 Tool bar and input

Left floating tool strip, styled like Prepare's `tool_bar`
(`Frame` fill `theme::PANEL`, corner radius 8, 10 pt margin) with
`tool_icons::draw`-style icons and key badges:

| Tool | Key | Action |
|---|---|---|
| Select | F1/Esc | pick, box-less selection, multi-select with Ctrl/Shift |
| Move | M | drag on the workplane; Z arrow moves vertically |
| Scale | S | corner handles scale uniformly, face handles scale one axis; Ctrl toggles uniform / per-axis |
| Draw | D | drag a flat shape out on the plate or the workplane, as a solid or as a pocket |
| Rotate | R | rings around X/Y/Z, 15 degree steps; hold Ctrl for free rotation |
| Face | F | pick a face to lay the selection down on, or to place a new shape / workplane |
| Workplane | W | place the workplane on a face or base plane, offset it |
| Hole | H | toggle the selection to hole (or solid) |
| Group / Ungroup | G / Ctrl+Shift+G | boolean group (solid + holes), dissolve a group |
| Measure | T | tape, framing square and protractor between picked points |
| Edges | E | pick edges and faces of the selected body for fillet, chamfer and hollow |
| Align | A | align bounds/centres on X/Y/Z, align faces (M2) |
| Mirror | - | mirror the selection (copy or flip) |
| Undo / Redo | Ctrl+Z / Ctrl+Y | named steps in the tooltip |

Mouse and modifier behaviour (matching Prepare where it exists):

- Left click selects the front-most body (holes included when visible).
- Left drag on empty space or with the orbit modifier orbits like Prepare.
- Alt+drag from a body copies it while moving.
- Alt held during any drag suspends snapping; Shift locks a move or scale drag
  to one axis; Ctrl toggles uniform / per-axis scaling or frees rotation.
- Ctrl or Shift click adds to or removes from the selection (Shift only while
  clicking, not while dragging).
- Each modifier has one job: Alt = copy or suspend snapping, Shift = axis lock
  (drag) or extend selection (click), Ctrl = scale/rotation mode or extend
  selection (click).
- Typing into a numeric field applies on Enter or focus loss and is one undo
  step.

### 3.6 Handoff to Prepare

"Sending" converts the evaluated visible solids of a design plate into
ordinary Prepare plate objects:

1. Groups and holes are evaluated first. Solids become triangle-soup `Mesh`
   values in millimetres, Z-up, resting at or above z = 0, with the body's
   placement on the design plate mapped to plate coordinates.
2. Design plate `n` maps to Prepare plate `n` (plate 0 is the first plate).
   Missing Prepare plates are created with the current printer's bed size.
3. Each solid becomes a `PlacedObject` on that plate and goes through the
   normal plate cache, fit check and slicer pipeline. Nothing in the slicer,
   `pipeline.rs` or `gcode.rs` changes.
4. Any Prepare objects previously produced from the same design plate are
   replaced. Their Prepare-side per-object overrides, height ranges and
   modifier volumes are carried over to the replacement when counts match by
   source body id; manually imported objects, and copies made in Prepare, are
   never touched.
5. Handoff is all-or-nothing per plate. If evaluation is still running, a body
   failed, or a result is not watertight, the Prepare plate is left as it was
   and the Design tab reports why.
6. Each prepared object records its source (`design plate`, `body id`) in the
   project, so a later send updates the same object.
7. The status bar reports the number of objects sent, and which of them were set
   down on the plate because they floated above or reached below it.
8. In Prepare the objects are ordinary plate objects: movable, rotatable,
   scalable, splittable, with overrides and modifiers. Editing them in Prepare
   does not change the design.

### 3.7 Appearance rules

- All colours come from `theme.rs`; new design-only constants (hole tint, ghost,
  guide, invalid) are added there, not hard-coded in UI code.
- Cards use `widgets::card`; two-column property rows use `widgets::settings_grid`
  and `widgets::row`; grouped settings use `settings_ui::group`'s accent bar.
- Font sizes: 15 pt card titles, 16 pt top-bar tabs, 17 pt page headings,
  18 pt app title, dim text with `theme::TEXT_DIM`.
- Floating viewport panels: `Frame::new().fill(theme::PANEL).corner_radius(8)`
  with a 6-10 pt margin, matching `tool_bar` and `printer_box`.
- No new font files; egui's default proportional and monospace fonts only.
- Source comments and UI strings are ASCII (no emoji, no box-drawing
  characters).
- Dialogs (file pickers, confirmations) reuse `widgets::dialog_frame` and
  `app/dialogs.rs`.

## 4. Functional requirements

Priority is the milestone in the plan (M0-M7). "M7+" means polish or deferred.

### 4.1 Shell and navigation

| ID | Requirement | Phase |
|---|---|---|
| FR-1.1 | A top-level tab labelled "Design" exists in the tab strip, ordered before "Prepare"; the tab array is the single source of its order. | M0 |
| FR-1.2 | `Mode::Design` routes to its own right panel, viewport overlays, tool strip and status hints without changing Prepare, Preview or Device rendering. | M0 |
| FR-1.3 | Existing tabs, their order and their default (Prepare) are unchanged; `--design` opens on Design. | M0 |
| FR-1.4 | Design edits survive tab switches, are included in the unsaved-changes check, and are saved, discarded or cancelled through the existing New/Open/close prompts. | M1 |
| FR-1.5 | Design keyboard shortcuts act only while the Design tab is active and the pointer is not in a text field. | M1 |
| FR-1.6 | `--screenshot OUT.png --design [--design-fixture NAME]` loads a built-in demo design, draws the Design tab and saves a PNG, so UI checks are scriptable. With `--preview` the demo is also sent to Prepare and sliced. | M0 |

### 4.2 Document model

| ID | Requirement | Phase |
|---|---|---|
| FR-2.1 | A design holds plates, bodies, groups, features, sketches, workplanes, guides, reference points and notes, each with stable ids. | M0 |
| FR-2.2 | Every body has: id, name, kind, parameters, transform (position, rotation, scale as required by kind), colour, hole flag, visible flag, locked flag. | M0 |
| FR-2.3 | Body kinds: primitive, imported mesh, sketch-derived solid, generated part and relief (a height map of a picture). | M0/M4/M5, relief in parity P12 |
| FR-2.4 | Loading or editing rejects duplicate ids, dangling references and feature cycles without panicking; the offending item is reported. | M0 |
| FR-2.5 | Limits: at most 2000 bodies per design, group nesting depth 32, 2 million triangles per evaluated body; exceeding a limit gives an error, not a hang. | M1 |
| FR-2.6 | Several design plates exist; the active plate's bed outline is the current printer's bed; bodies belong to the plate they stand on. | M0/M6 |
| FR-2.7 | Design plates and bodies are independent of Prepare plates until handoff. | M1 |

### 4.3 Primitives and shape library

| ID | Requirement | Phase |
|---|---|---|
| FR-3.1 | Primitives with exact parameters: Box (X, Y, Z), Cylinder (radius/diameter, height, sides), Cone (bottom and top radius, height), Sphere (radius/diameter), Tube (outer and inner radius, height), Torus (outer radius, tube radius), Wedge (X, Y, Z), Prism/Pyramid (base, sides, height). | M1 |
| FR-3.2 | A Shapes card lists available shapes as buttons with icons; clicking adds the shape at the plate centre or the active workplane, selected, with default size. | M1 |
| FR-3.3 | An imported STL, OBJ or 3MF becomes a mesh body; mesh repair (`repair::repair`) runs on import and reports what changed. | M1 |
| FR-3.4 | A helper library of parametric parts and tools: Gridfinity bins and baseplates, hole patterns, springs, vases, name tags, text and text along a curve, cookie cutters, molds, fan parts, patterns/stencils. The flat shapes (rectangle or slot, circle, ellipse, line, triangle, polygon), sprockets, timing pulleys and L- and U-brackets are among them. | M5, parity P2 and P3 |
| FR-3.5 | A shape can be saved to the library as a reusable custom shape and inserted again. | M7 |

### 4.4 Viewport and picking

| ID | Requirement | Phase |
|---|---|---|
| FR-4.1 | The design viewport draws the printer plate, grid, volume outline, axis arrows, bodies, holes, selection, hover, workplane, guides and measurement overlays. | M0 |
| FR-4.2 | Orbit, pan and zoom behave exactly as in Prepare (same `Camera`, same mouse and wheel handling). | M0 |
| FR-4.3 | Clicking selects the front-most visible body under the pointer, with a small pick tolerance; holes are pickable when visible. | M0 |
| FR-4.4 | The viewport redraws the bodies from a cached picture keyed by camera, view size, document revision and finished shapes. | M0 |
| FR-4.5 | When a body's evaluation changes, its mesh is updated without blocking the UI thread. | M0 |

### 4.5 Transforms and interaction

| ID | Requirement | Phase |
|---|---|---|
| FR-5.1 | Move, Scale and Rotate tools draw handles and drag exactly like Prepare's gizmo, extended with a vertical (Z) move arrow and per-axis scale handles. | M1 |
| FR-5.2 | The Properties card accepts exact numbers for position, size and rotation; values apply live, are clamped to sane ranges and each committed edit is one undo step. | M1 |
| FR-5.3 | Position is shown from the body's centre by default, with a switch to left/front-edge reference. | M1 |
| FR-5.4 | Alt+drag copies a body while moving; Alt held during any drag suspends snapping; Shift locks a move or scale drag to one axis; Ctrl toggles uniform / per-axis scaling and frees rotation. | M1 |
| FR-5.5 | Duplicate (Ctrl+D), Delete (Del), hide/show, lock/unlock and rename work on the selection. | M1 |
| FR-5.6 | Multi-selection (Ctrl/Shift click) transforms all selected bodies together. | M2 |
| FR-5.7 | Snapping while moving: plate grid (1 mm, finer at close zoom), plate centre, bounding-box edges and centres of other bodies; a visible guide marks the snap. | M2 |
| FR-5.8 | Snapping while resizing: handles stop at faces and inside walls of other bodies; corner handles snap both sides. | M2 |
| FR-5.9 | Dragging a rotated body moves it along the plate when the default mode is on, and along its own axes while J is held or "own axes" is selected. | M7 |
| FR-5.10 | A per-body pivot can be set (type X/Y/Z or drag), snaps to corners, edge midpoints and face centres, and is saved with the design. | M2 |

### 4.6 Grouping, booleans and patterns

| ID | Requirement | Phase |
|---|---|---|
| FR-6.1 | Toggling a body to a hole makes it subtract from solids in the same group instead of appearing as a solid; holes outside a group do not print and are hidden at handoff. | M1 |
| FR-6.2 | Group combines its members by boolean operations: solid members union, hole members subtract; nested groups are evaluated inside-out. | M1 |
| FR-6.3 | Ungroup dissolves a group into its members, placed as they were seen in it; Merge bakes a boolean group's result into a single body. | M1 |
| FR-6.4 | A bundle (non-boolean group) moves, copies and deletes as one unit and keeps its children editable. | M2 |
| FR-6.5 | Intersect keeps only the overlap of the selected bodies. | M1 |
| FR-6.6 | Mirror flips the selection in place along X, Y or Z, or adds a mirrored copy against its right, back or top side. | M1 |
| FR-6.7 | Array creates linear, grid and circular copies with count and spacing; the copies stay editable as a pattern feature. | M2 |
| FR-6.8 | Booleans are robust for coincident faces, tangent bodies, fully enclosed holes and non-manifold input (rejected with a message); results are watertight and deterministic. | M1 |

### 4.7 Edge treatments and body operations

| ID | Requirement | Phase |
|---|---|---|
| FR-7.1 | Edge selection: hovering highlights the nearest edge (or edge loop) of the selected body; clicking adds or removes it from the selected set; Ctrl/Shift extends. | M3 |
| FR-7.2 | Fillet rounds selected edges by a given radius, convex or concave; the feature stays in the document and can be edited or removed later. | M3 |
| FR-7.3 | Chamfer bevels selected edges by a given distance, convex or concave, editable and removable. | M3 |
| FR-7.4 | Shell/hollow creates an even wall thickness, with one or more open faces chosen by the user. | M3 |
| FR-7.5 | Split cuts a body at a chosen plane and keeps either or both sides, each closed and resting on the plate. | M3 |
| FR-7.6 | Offset grows or shrinks a body; stretch moves a region beyond a plane. | M3 |
| FR-7.7 | Delete face removes a picked face and heals or opens the body as appropriate for the kernel. | M3 |
| FR-7.8 | Punch/cut-out uses a sketch profile or body to cut through a part; hull wraps the selection in a convex hull; adapter connects two differently sized profiles. | M3 |
| FR-7.9 | Simplify mesh reduces triangles while keeping sharp edges and hole rims within a tolerance. | M3 |
| FR-7.10 | Make exact rebuilds an imported mesh as an exact body (planes, cylinders, cones, spheres, tori), subject to the B-rep kernel decision. | M6 |

### 4.8 Sketches and body creation

| ID | Requirement | Phase |
|---|---|---|
| FR-8.1 | A 2D sketch lives on a workplane and holds points, line segments, arcs, circles, rectangles, polygons and splines. | M4 |
| FR-8.2 | The sketch editor draws on the grid with snapping and accepts exact typed lengths and angles; deleting and trimming work. | M4 |
| FR-8.3 | Profiles are found from closed loops, with holes; extruding a profile creates a solid of a given depth (both directions option). | M4 |
| FR-8.4 | Revolve turns a profile about a chosen axis by an angle; sweep follows a path; loft connects profiles. | M4 |
| FR-8.5 | Sketch dimensions and constraints (length, angle, coincidence, equal) can be edited and the sketch re-solves. | M4 |
| FR-8.6 | A photo or image can be placed as an underlay on the workplane and traced into sketch lines. | M4 |
| FR-8.7 | SVG and DXF files import as sketch profiles (curves approximated within a tolerance, arcs kept where possible). DXF ellipses, splines and blocks and SVG `use` are read too. | M4, parity P15 |

### 4.9 Fitting-part generators

| ID | Requirement | Phase |
|---|---|---|
| FR-9.1 | Threads on a cylinder or inside a hole: ISO metric coarse/fine, UNC/UNF, G (BSPP) and NPT, with pitch and diameter presets and a tolerance value. | M5 |
| FR-9.2 | Screws and nuts from presets, tapped holes, heat-set insert holes and magnet holes. | M5 |
| FR-9.3 | Lids that snap, latch or take a gasket groove; print-in-place hinge; cable chain links. | M5 |
| FR-9.4 | Gears (spur and worm with throated worm wheel) by module, teeth, pressure angle; GT2, V-groove and rope pulleys with optional thrust ring and bearing seat. | M5 |
| FR-9.5 | Clearance check between selected parts reports the minimum gap and marks places that collide. | M5 |
| FR-9.6 | Support rib adds a printable rib under a chosen lower face of a tilted part. | M5 |

### 4.10 Print checks and presentation

| ID | Requirement | Phase |
|---|---|---|
| FR-10.1 | Volume, surface area, estimated mass and filament length for the selection, plate and whole design, using the Prepare filament's density and diameter. | M5 |
| FR-10.2 | Overhang display marks faces steeper than the printer's support angle (default 45 degrees) with a hatch. | M5 |
| FR-10.3 | Print check reports thin walls for the nozzle diameter, floating or poorly supported parts, overhangs, open meshes and parts outside the plate, each with a location and a fix hint. | M5 |
| FR-10.4 | Print analysis slices the design at the current layer height and lists findings bottom-up; clicking a finding opens the view at that height with the place marked. | M5 |
| FR-10.5 | Colour painting assigns colours per face or per body; colours are kept for 3MF/OBJ export. | M6 |
| FR-10.6 | Notes can be anchored to a point or body and are saved with the design. | M6 |

### 4.11 Import and export

| ID | Requirement | Phase |
|---|---|---|
| FR-11.1 | Import STL (binary and ASCII), OBJ and 3MF into Design as mesh bodies, reusing `model::Mesh` and `formats.rs`; 3MF objects stay separate bodies where the file defines them. | M1 |
| FR-11.2 | Export the selection or all visible bodies to STL, 3MF (names, colours, filament index) and OBJ (with colours); optionally keep overlapping bodies whole instead of joining/subtracting them. | M1/M6 |
| FR-11.3 | Export the top view as SVG or DXF with true arcs and circles; optionally export the current view as SVG line art. | M6 |
| FR-11.4 | Export the current view as a PNG. | M6 |
| FR-11.5 | Export STEP and import STEP when the B-rep kernel is available (otherwise reported as unavailable, never a partial file). | M6 |
| FR-11.6 | Export a 1:1 drawing as PDF or SVG: front, top and right views with a bordered sheet, title block, hidden edges, overall dimensions and hole tables. | M6 |
| FR-11.7 | Export a 3MF plate for a single design plate in one click. | M6 |

### 4.12 Persistence and project integration

| ID | Requirement | Phase |
|---|---|---|
| FR-12.1 | The `.gcodecraft` JSON gains an optional top-level `design` object; it is written only when the design has content. | M1 |
| FR-12.2 | A project containing a design is written as project version 3; design-free projects keep the version written today (1 for a single plate via `ONE_PLATE_VERSION`, 2 for several plates) and their current JSON shape. | M1 |
| FR-12.3 | Older builds reading a version 3 project flag it as from a newer GcodeCraft through their existing `is_from_newer_version` check and warn that saving drops the design. `project::VERSION`, the newer-file threshold, is raised to 3, while the writer emits 1 (one plate, no design), 2 (several plates, no design) or 3 (a design), so the build never flags its own files and design-free output stays unchanged; a file with no `version` key still defaults to the threshold as today. | M1 |
| FR-12.4 | Loading is lenient: a missing, wrong-typed or corrupt `design` block loads as an empty design with a status warning while the original `design` value is kept aside; saving is blocked until the user confirms discarding it, or writes the raw block back unchanged. Unknown keys are ignored. | M1 |
| FR-12.5 | Bodies, features, sketches and plates round-trip exactly (tested by serialise/parse equality and a geometry equality check). | M1 |
| FR-12.6 | Imported mesh assets use the existing base64 f32 mesh encoding and each is written once per design; evaluated (derived) meshes are not saved and are recomputed on load. | M1 |
| FR-12.7 | Undo history is not stored in the project; only the current design state is. | M1 |
| FR-12.8 | `src/project.rs` remains the only place that reads or writes project JSON. | M1 |

### 4.13 Design to Prepare handoff

| ID | Requirement | Phase |
|---|---|---|
| FR-13.1 | A "Send to Prepare" button at the bottom right of the Design view, below "Slice plate", performs the handoff; pressing Slice on the Design tab sends first and then slices. While shapes are still being worked out, Slice waits for them, and the older slice can't be printed or exported meanwhile. | M1 |
| FR-13.2 | Handoff evaluates the active design plate (or all plates when chosen), turns each solid into a `Mesh` and a `PlacedObject`, and maps design plate n to Prepare plate n, creating missing Prepare plates at the current printer bed. | M1 |
| FR-13.3 | Objects previously sent from the same design plate are replaced, carrying over their Prepare-side overrides, height ranges and modifiers; other Prepare objects are untouched. A print setting made on the shape in Design wins over the Prepare value of the same setting. The whole handoff is recorded as one step in the Prepare undo history, so Ctrl+Z in Prepare restores the previous objects. | M1 |
| FR-13.4 | Handoff is refused, with a reason shown in Design and nothing changed in Prepare, when evaluation is incomplete, a body is invalid, or a result mesh is not watertight. | M1 |
| FR-13.5 | Sent objects record their source (design plate and body ids) in `PlacedObject` and in the project, so a re-send updates them in place. | M1 |
| FR-13.6 | Sent objects behave as ordinary Prepare objects: arrange, move, scale, rotate, lay flat, cut, split, per-object overrides and modifiers all work unchanged. | M1 |
| FR-13.7 | The handoff runs the existing fit-on-plate check and reports over-size bodies before slicing. | M1 |
| FR-13.8 | A slice job running when a handoff starts is cancelled and its result discarded; the preview keeps the previous G-code marked stale until the plate is sliced again, and the new objects start with no slice result (`slice_is_current` false). | M1 |
| FR-13.9 | When a shape changed in Design after it was sent, Prepare, Preview and the Device page say so, as does the question before printing. | M1 |

### 4.14 Undo, redo and history

| ID | Requirement | Phase |
|---|---|---|
| FR-14.1 | Every design edit (add, delete, transform, parameter change, hole toggle, group, ungroup, mirror, array, feature add/edit/remove, plate change) is undoable and redoable. | M1 |
| FR-14.2 | Undo and redo tooltips name the step ("Moved Box", "Grouped 3 objects", "Fillet Box (2 mm)"); at least 100 steps are kept. | M1 |
| FR-14.3 | Ctrl+Z, Ctrl+Y and Ctrl+Shift+Z work on the Design tab; the shared Edit menu entries act on the active tab's history. | M1 |
| FR-14.4 | A history view can look back at any earlier state without changing the document and export or fork from it. | M7 |

### 4.15 Commands and customisation

| ID | Requirement | Phase |
|---|---|---|
| FR-15.1 | A command search (Ctrl+K) finds tools, shapes and commands by name and runs them. | M7 |
| FR-15.2 | The view has a detail-level control that hides aids in steps (notes, labels, dimensions, guides, axis arrows, grid), and hold-to-peek. | M7 |
| FR-15.3 | Focus and presentation modes hide panels while keeping the viewport and a minimal bar; Esc restores the editor. | M7 |
| FR-15.4 | Units can be millimetres or inches for display and numeric entry, with fraction or decimal inches. | M7 |

## 5. Data model

### 5.1 Rust model (new `src/design/`)

```
DesignDoc {
  name, units, active_plate: PlateId,
  plates: Vec<DesignPlate>,        // id, name
  bodies: Vec<Body>,               // id, name, plate, kind, transform, colour,
                                   // hole, visible, locked, pivot, bundle,
                                   // features
  bundles: Vec<Bundle>,            // id, name
  sketches: Vec<Sketch>,           // id, name, plate, plane, points, curves, rules
  workplane: Option<Workplane>,    // base, offset, rotation; none = the plate
  marks: Vec<Mark>,                // reference points and guide lines
  notes: Vec<Note>,
}
```

- `BodyId`, `SketchId` and `PlateId` are opaque ids
  serialised as short strings; references are by id, never by array position,
  including the document's `active_plate`. The design-plate-to-Prepare-plate
  mapping at handoff (FR-13.2) is an ordering rule between the two plate lists,
  not a reference inside the document.
- `BodyKind`: `Primitive(Primitive)`, `Mesh(Surface)`, `Group(Group)`,
  `Sketch(SketchSolid)`, `Part(Part)`.
- A part (screw, thread, lid, hinge, gear, ...) is one of the `SORTS` in `src/design/parts.rs`.
  A sort names its fields with their limits, its bought sizes, and how its solid is worked
  out from the numbers; the Parts card, the Properties card and the file all follow from
  that. The file keeps only the sort, the numbers and the text of a sort that has one.
- A group is itself a body, so it is moved, sized, coloured, copied and made a
  hole like any other. It owns its member bodies, placed from its middle, and
  their finished shape, so nothing can be in two groups or inside itself. An
  array is a group with one member and a `Pattern` that says where the copies go.
- Each plate has its own coordinates, and the view, the Objects card, the checks and the
  exports are about the active one. Showing another plate is neither an undo step nor a
  change to save. Bodies in a group are on their group's plate.
- Paint on a face is kept as a point on it, the way it faces and a colour, so it is found
  again when the shape has other measurements. It does not count as part of the shape:
  painting needs no new geometry. The design keeps the filament numbers that were chosen;
  other colours are numbered in the order they come up.
- A 3MF file says which filament each object and painted triangle has in three ways: as
  materials (the standard), as `paint_color` and `Metadata/model_settings.config` for Orca
  Slicer and Bambu Studio, and as `slic3rpe:mmu_segmentation` and
  `Metadata/Slic3r_PE_model.config` for PrusaSlicer.
- A body's `pivot`, the point it turns about, is kept as a share of its size, so
  it stays at its corner or middle when the body is sized.
- A bundle (non-boolean group) is only a name: its bodies stay in the document's
  list, next to each other, and each says which bundle it is in. A bundle can't
  hold another bundle.
- A split, offset, stretched or hull shape is a group with an `op` of its own (a split
  one: a plain group with a block as a hole), so the original stays in it.
- A body's `features` (`Fillet`, `Chamfer`, `Shell`, ...) are worked into its shape in
  order, and stay adjustable. Each names its edges or faces by a point on them, kept as a
  share of the body's size, so they are found again when the body is sized.
- A sketch keeps the plane it was drawn on. Its curves name points of the sketch, so
  curves that share a point are joined there. Rectangles and polygons are lines, whose
  angles are fixed. When something changes, its rules (sizes, angles, equal) are solved
  again with as little movement as possible; a change they don't allow is refused.
  A picture under it (`underlay`) is saved as a PNG of at most 1024 pixels each way.
- A body made from sketches holds them, with how it was made (`Making`: extrude, revolve,
  sweep, loft); they leave the document's list. To change one, a copy goes back to the list
  with the body's id as its `solid`, and the body follows it while its outline is closed.
- Imported meshes are stored once in a design-level mesh table keyed by id.
- Derived meshes are cached per body against a revision counter; they are not
  part of the document that is saved, except imported mesh assets.

### 5.2 Project JSON

Written inside the existing `.gcodecraft` JSON object (see `src/project.rs`):

```json
{
  "format": "gcodecraft-project",
  "version": 3,
  "design": {
    "version": 1,
    "name": "Bracket",
    "units": "mm",
    "active_plate": "p0",
    "plates": [ { "id": "p0", "name": "Plate 1" } ],
    "bodies": [
      {
        "id": "b1", "name": "Box", "plate": "p0", "kind": "primitive",
        "shape": "box", "params": { "x": 20.0, "y": 20.0, "z": 10.0 },
        "position": [0.0, 0.0, 5.0], "rotation": [0.0, 0.0, 0.0],
        "colour": "#4a90e2", "hole": false, "visible": true, "locked": false,
        "features": [ { "kind": "fillet", "size": 2.0, "at": [[1.0, 1.0, 0.0]] } ]
      },
      {
        "id": "b4", "name": "Group", "plate": "p0", "kind": "group",
        "op": "join", "scale": [1.0, 1.0, 1.0], "members": [ ... ], ...
      },
      { "id": "b7", "name": "Solid", "plate": "p0", "kind": "mesh",
        "mesh": "m1", ... },
      { "id": "b8", "name": "Hex screw", "plate": "p0", "kind": "part",
        "part": "hex-screw", "params": { "diameter": 8.0, "pitch": 1.25, ... }, ... }
    ],
    "sketches": [
      {
        "id": "s9", "name": "Sketch 1", "plate": "p0",
        "plane": { "base": [0.0, 0.0, 0.0], "offset": 0.0, "rotation": [0.0, 0.0, 0.0] },
        "points": [[0.0, 0.0], [20.0, 0.0]],
        "curves": [ { "kind": "line", "points": [0, 1] },
                    { "kind": "circle", "points": [0], "radius": 5.0 } ],
        "rules": [ { "kind": "size", "of": [0], "mm": 20.0 } ]
      }
    ],
    "workplane": { "base": [0.0, -10.0, 5.0], "offset": 0.0, "rotation": [90.0, 0.0, 0.0] },
    "guides": [],
    "notes": [ { "id": "n9", "text": "Glue here", "body": "b2", "at": [0.5, 0.0, 1.0] } ],
    "meshes": [ { "id": "m1", "mesh": "<base64 f32 triangles>" } ]
  },
  "objects": [ ... ]
}
```

- A project with no design omits `design` and keeps the version written today
  (`ONE_PLATE_VERSION` = 1 for one plate, `VERSION` = 2 for several plates) and
  the current JSON shape byte-for-byte.
- `notes`, `sketches` and `guides` (the marks) are written when there are any, and `workplane` when it is not on the plate.
- A design that can't be read is reported, kept in the project and saved again as
  it was, until the user starts a new design. A group's shape is worked out again
  on opening.
- The design block has its own `"version"` for future migrations, independent
  of the project version.
- `PlacedObject` in `objects` gains an optional `source_design` object
  (`plate`, `body` ids) written only for objects produced by handoff.

### 5.3 Validation and limits

- Ids are unique and references resolve.
- Numbers are clamped on load (sizes above 0 and at most 100000 mm, rotation
  finite, radii positive).
- Limits: 2000 bodies, 32 nesting depth, 2M triangles per evaluated body.
  Exceeding one gives a clear message and refuses the action.

## 6. Architecture

### 6.1 Modules

| File | Responsibility |
|---|---|
| `src/design/mod.rs` | `DesignDoc`, ids, plates, selection, validation, revision counter |
| `src/design/primitive.rs` | Primitive parameter types and default sizes |
| `src/design/body.rs` | `Body`, `BodyKind`, transforms, hole/visibility rules |
| `src/design/group.rs` | Groups: joining, cutting and intersecting bodies, ungrouping, mirroring |
| `src/design/file.rs` | Writes and reads the project file's `design` block |
| `src/design/steps.rs` | Names undo steps from how the design changed |
| `src/design/handoff.rs` | Sends finished solids to Prepare as plate objects |
| `src/design/feature.rs` | Features: what a body's shape is changed by afterwards |
| `src/design/exact.rs` | Exact shapes for features (OpenCASCADE) |
| `src/design/kernel.rs` | Geometry kernel trait and the selected implementation adapter |
| `src/design/scene.rs` | Evaluation job (thread + mpsc + progress), derived mesh cache, bounds/volume |
| `src/design/sketch.rs` | Sketch data and finding its closed outlines |
| `src/design/sketch_file.rs` | Sketches in the project file |
| `src/design/solid.rs` | Solids made from sketches, and changing them |
| `src/design/drawing.rs` | What each click in a sketch adds, snapping, typed sizes, trimming |
| `src/design/workplane.rs` | Workplanes: face or base-plane placement, offset, shape alignment (UI-free) |
| `src/design/snap.rs` | Grid, body-edge, centre, guide snapping and hit maths |
| `src/design/tools.rs` | Design tools: handle sets, drag maths, edge/face picking |
| `src/design/plates.rs` | Adding, removing and filling the design's plates |
| `src/design/paint.rs` | Colours on faces, and the filament of each colour |
| `src/design/parts.rs` | Parametric parts: their fields, bought sizes and values |
| `src/design/mold.rs` | The two halves of a mold around a shape |
| `src/design/parts/` | How each family is worked out (threads, fasteners, pockets, boxes, hinges, gears, pulleys) |
| `src/design/check.rs` | Print check layer by layer, gaps and collisions, estimates |
| `src/design/section.rs` | Level cuts through solids, to compare layers |
| `src/design/rib.rs` | The rib under a sloping face |
| `src/app/design_ui/checking.rs` | The Print check card |
| `src/design/io.rs` | Design import/export (STL/OBJ/3MF/STEP); the file formats themselves are in `src/formats.rs`, and STEP is in `exact.rs` |
| `src/design/picture_file.rs` | Flat files: the outline from above as SVG or DXF, the view as SVG or PNG |
| `src/design/flat.rs` | The outline of solids from above, with true arcs and circles |
| `src/design/sheet.rs` | 1:1 drawings with three views, sizes and a hole table, as PDF or SVG |
| `src/design/notes.rs` | Notes pinned to a place or a body |
| `src/design/units.rs` | Showing and reading lengths in mm, inches or fractions |
| `src/design/shortcut.rs` | Keys that run a command |
| `src/design/library.rs` | Saved shapes, each a file in the `shapes` settings folder |
| `src/design/settings.rs` | How a person likes the Design page, in `design.json` |
| `src/design/lineart.rs` | Which parts of a drawing's lines can be seen |
| `src/raster.rs` | Paints solids into a picture with a depth per pixel, so overlapping bodies hide each other correctly |
| `src/design/outline.rs` | A body's outline as seen from the eye |
| `src/design/shape_icon.rs` | Line drawings of the shapes for the Shapes card |
| `src/design/view.rs` | Design-specific drawing on top of `view3d` (holes, guides, workplane) |
| `src/app/design_ui.rs` | Design tab UI: top-bar additions, right panel, tool strip, overlays |
| `src/app/design_ui/properties.rs` | Properties card and the actions on the selected shapes |
| `src/app/design_ui/viewing.rs` | The View card, the length fields, focus and presentation |
| `src/app/design_ui/commands.rs` | All commands by name: search, keys and favourites |
| `src/app/design_ui/looking.rs` | Looking back at earlier states |
| `src/app/design_ui/own_shapes.rs` | The My shapes card |
| `src/theme.rs` | New design colours added as constants |
| `src/app.rs` | `Mode::Design`, design state, routing in `App::ui` |
| `src/app/prepare_ui.rs` | Tab label array gets the Design entry |
| `src/project.rs` | `design` block read/write, version 3, `source_design` on objects |
| `src/history.rs` | Reused for `History<DesignState>` |
| `src/model.rs` | Reused `Mesh`, `PlacedObject`; `source_design` field added |

`src/design/*` modules do not import `egui` except `tools.rs`, `view.rs`,
`snap.rs` where UI geometry is needed; the document, kernel, scene, check and
io modules stay UI-free so they can be unit tested without a window, as the
slicer and model modules are today.

### 6.2 App state additions

```
design: design::DesignDoc
design_view: design::ViewState        // active tool, selection, hover, workplane
design_history: history::History<DesignState>
design_job: Option<design::EvalJob>   // background evaluation
design_meshes: design::Evaluated      // per-body mesh, bounds, volume, status
design_snap: Option<design::SnapHit>
design_dirty: bool
```

- `DesignState` is the undo snapshot: the document (with `Arc`-shared mesh
  data), plate and selection.
- Background evaluation mirrors `start_slice`/`poll_slice` (`app.rs`): a thread
  computes the dirty bodies and sends the result over `mpsc`, progress through
  an `AtomicU32`; a newer edit cancels or supersedes the running job. Polling
  happens at the top of `App::ui` beside `poll_slice` and `poll_file_dialog`.

### 6.3 Evaluation flow

1. An edit marks the affected bodies and their dependants dirty and bumps the
   revision.
2. The evaluation job topologically orders dirty features, runs kernel
   operations inside-out (groups: union solids, subtract holes), tessellates to
   `Mesh` (triangle soup, mm) and reports per-body status.
3. On completion the app installs the new meshes, updates the scene cache and
   refreshes the print-check card.
4. Handoff uses the installed meshes; if anything is dirty or failed, it asks
   for evaluation first and refuses until it succeeds.

### 6.4 Reuse of existing code

| Existing item | Use in Design |
|---|---|
| `view3d::Camera` (with its public `project` method), `draw_plate` | Same camera, plate, grid and projection |
| `view3d::ObjectDrawCache`, `draw_objects_cached` | Per-body draw cache keyed by camera + revision |
| `gizmo::{Tool, Handle, pick, draw, ring_turn, scale_ratio}` patterns | Handles and drag maths; add Z move and per-axis scale |
| `model::{Mesh, Triangle, PlacedObject}` | Handoff output and mesh I/O |
| `formats::{parse_obj, load_3mf}`, `model::load_stl` | Design import |
| `repair::repair` | Mesh repair on import |
| `slicer::offset_left`, `slicer::convex_hull`; `cut::ear_clip` once widened to `pub(crate)` | 2D offsets, hulls and triangulation for profiles |
| `history::History<T>` | Design undo/redo |
| `theme`, `widgets::{card, settings_grid, row, dialog_frame}`, `settings_ui::group` | Styling |
| `dialogs::ask_file`, `fsutil` | File pickers and atomic writes |
| `pipeline::slice_plate_grouped` | Unchanged, driven from sent plate objects |

`view3d::View` is private (`src/view3d.rs:107`) and is not reused; the design view
uses `Camera` directly. Widening `cut::ear_clip` (`src/cut.rs:277`) from private to
`pub(crate)` is the only exception to not editing existing modules, and is only
done if a task needs it.

## 7. Geometry kernel

The design tab needs, in order: exact primitive tessellation, robust boolean
union/subtract/intersect, 2D profile extrusion and related operations, and
later edge treatments (fillet, chamfer, shell, offset) and exact B-rep
(STEP, make-exact).

### 7.1 Phase 1-2 kernel (CSG)

**Decision (M0.1, 2026-12-24): `manifold-rust` 0.19.10.** Measured in the three-OS CI job
(Linux / macOS / Windows, test builds, one run):

| | `manifold-rust` 0.19.10 | `manifold3d` 0.5.1 |
|---|---|---|
| Cases passed, of 12 | 12 / 12 / 12 | 12 / 12 / 12 |
| Two 89,400-triangle balls, cut | 0.53 / 0.50 / 0.74 s | 0.32 / 0.42 / 0.52 s |
| 100 holes, cut one by one | 0.94 / 0.74 / 1.46 s | 0.07 / 0.09 / 0.11 s |
| Build needs | Rust only | git, CMake, C++ compiler, a source download |

`manifold-rust` is slower on many small cuts but needs no C++ build, so it was kept.
`csgrs` 0.20.1 could not be tried: its dependency `core2` 0.4.0 was yanked. `manifold3d`
is the fallback.

The spike compared:

| Candidate | Licence (verify) | Notes |
|---|---|---|
| `manifold3d` crate (safe bindings to Manifold) | Apache-2.0 | f64 booleans, 2D cross-sections, extrusion, hull, SDF; needs a C++ toolchain to build; the same kernel family Layerling uses |
| `manifold-rust` (Manifold ported to Rust) | Apache-2.0 | Same algorithms as Manifold, no C++ build step, no unsafe code; found during the spike |
| `csgrs` (pure Rust BSP CSG) | MIT (verify) | No C++ build step; slower and less robust on coincident faces |

Selection criteria, in order: builds on Linux, macOS and Windows in CI; licence
compatible with MIT; robust on the 12-case boolean suite (coincident faces,
touching boxes, tangent hole, enclosed void, nested group, thin sliver, tiny
feature, non-manifold rejection, etc.); deterministic output; speed; binary
size.

The chosen kernel sits behind `design::kernel::Kernel`, so it can be swapped
without touching the document model, UI or tests of the scene layer.

### 7.2 Edge treatments and B-rep

**Decision (M3.1, 2026-12-24): OpenCASCADE 8.0.2, through the `cadrum` 0.9.3 crate.** The
project owner allowed its LGPL-2.1 licence (NFR-7). `src/design/exact.rs` is the only code
that uses it: it builds the exact shape of a body from its basic shapes and groups, and
works the body's features into that. Bodies without features never touch it.

Manifold has no fillet, chamfer or STEP, and shells or offsets only by moving a ball
over the whole surface (below). The trial ran 17 shapes and checked their volumes (fillets and
chamfers on one edge, on all edges, at a corner, on a cylinder rim, hole rim, inner
corner, boss root and pipe joint; three shells; three offsets), one fillet and one shell
that cannot fit, and a STEP file written and read back. The pipe joint has no simple exact
volume; there the first two libraries agree within 0.01 mm3:

| | OpenCASCADE 8.0.2 (`cadrum` 0.9.3) | `BREP_kernel` 0.41.0 | `monstertruck` 0.4.3 (follows `truck`) |
|---|---|---|---|
| Licence | LGPL-2.1 with exception; `cadrum` itself MIT | Own terms, not open source as usual: changes must be handed over with their copyright | Apache-2.0 |
| Shapes right, of 17, Linux / macOS / Windows | 17 / 17 / 17 | 17 / 17 / 17 | Linux only: wrong or refused for several edges together and poor on rims; no shell or solid offset |
| 60 random parts, every edge rounded / hollowed (Linux) | 60 / 60 | 60 / 60 | not tried |
| Meshes watertight | all | all | not all |
| Fillet that cannot fit | error | error | error |
| Shell that cannot fit | unchanged body, no error | unchanged body, no error | |
| STEP written and read back | same volume | same volume, also reads the OpenCASCADE file | not tried |
| Same result twice | yes; meshes differ slightly between systems | yes; meshes differ slightly between systems | not tried |
| Clean build in CI, Linux / macOS / Windows | 0.9 / 1.3 / 1.9 min | 6.1 / 7.8 / 8.7 min | 0.6 min (local) |
| Test program, stripped (Linux) | 28 MB | 28 MB | 3 MB |
| Build needs | A C++ compiler and a 22 MB prebuilt OpenCASCADE download from the crate author's GitHub releases, or CMake to build it from source | Rust only | Rust only |

`truck` itself was not run: its last release is from September 2024 and `monstertruck`
continues it. `BREP_kernel` was first published in August 2026.

What using OpenCASCADE asks for: every download carries its licence text with a notice
that says where its source is and how to build with another version of it
(`docs/licenses/opencascade.txt`); GcodeCraft's own code stays MIT. CI and release builds
take the compiled library from a fixed download that is checked against a known SHA-256
(`.github/actions/opencascade`); other builds let `cadrum` download it. A shell that does
not fit is not reported by the library, so the volume is checked after it.

Edge treatments apply to bodies made in the Design tab and to shapes from STEP files, not
to a group that was stretched unevenly. A mesh of up to 2000 triangles can be made exact: each
flat part becomes one face, and round places stay flat pieces. Making round faces again from
a mesh was not tried.

**STEP** (M6.5) is read and written by OpenCASCADE. Each body is written whole, with its
colour; bodies without an exact shape get flat faces, or an error that names them when they
have too many. `cadrum` does not pass on names. A shape from a STEP file keeps its exact form
in the project file (OpenCASCADE's own, next to the triangles) and through moving, turning,
mirroring and even scaling. Stretched unevenly it becomes a mesh.

**The fallback without a new library** was not needed. `manifold-rust` can cut fillets and chamfers on
single straight edges and round rims with ready-made cutters (within 0.1 % of the exact
volume, about 10 ms). Offsets, closed shells and rounding of all edges work with a ball
moved over the surface: under 0.5 s for a box, but 6 s for a cylinder and 26 to 54 s for a
box with one hole. Edges that meet, pipe joints and STEP
would not have been possible.

## 8. Non-functional requirements

| ID | Requirement |
|---|---|
| NFR-1 | Interaction stays responsive: with 200 bodies and 500k triangles the Design viewport redraws at 30 fps or better on a 2020 laptop class machine; a UI frame never blocks on geometry longer than 16 ms. |
| NFR-2 | Typical CSG operation (two bodies under 100k triangles) completes in under 250 ms median and 2 s p95 on the reference machine; slower work shows progress and can be superseded by a newer edit. |
| NFR-3 | Deterministic: the same document evaluates to the same mesh bytes in the same order; golden tests pin this. |
| NFR-4 | Robust: malformed project data, degenerate meshes, failed booleans, out-of-range numbers and oversized designs produce messages, never panics or hangs. No `.unwrap()`/`.expect()` on user-facing paths; no `unsafe`. |
| NFR-5 | Portable: CI runs `cargo check --all-targets` and `cargo nextest run` on Linux, macOS and Windows, and `cargo fmt --all -- --check`, `cargo clippy --all-targets -- -D warnings` and the release build on Linux only (as `.github/workflows/ci.yml` does today); the selected geometry kernel must also build inside the three-OS check and test job. |
| NFR-6 | Local-first: no network access, accounts, telemetry or background downloads. |
| NFR-7 | Licence hygiene: MIT-compatible dependencies only, and OpenCASCADE under the LGPL-2.1 with its exception (section 7.2), recorded with their licence; no Layerling code or assets (section 2). |
| NFR-8 | Accessibility: every action has a keyboard shortcut and a tooltip; holes, selection and errors are distinguishable without relying on colour alone. |
| NFR-9 | Style: ASCII-only source comments and UI strings; GcodeCraft theme constants; zero compiler and clippy warnings. |
| NFR-10 | Project safety: a project written without a design is byte-identical to today's format; a project with a design is flagged as newer by older builds, which warn that saving drops the design, so a version 3 file is never silently rewritten as version 1 or 2. |

## 9. Testing and acceptance

### 9.1 Test types

- **Unit tests** (inline `#[cfg(test)] mod tests` beside each module): document
  validation, id references, cycle rejection, primitive bounds and volume,
  transform maths, snapping, group/hole evaluation, undo/redo equality, load
  clamping.
- **Kernel suite**: the 12-case boolean robustness set, run against the chosen
  kernel and kept as regression tests; watertightness check (every edge shared
  by exactly two triangles) on every result.
- **Golden tests**: JSON of a small design fixture; tessellation checksums of
  primitives; handoff result mapping (plate, name, position, overrides
  preserved).
- **Project compatibility**: version 1 and version 2 fixtures load unchanged;
  a design project writes version 3; a version 3 project with a corrupt
  `design` block loads with a warning and an empty design, its raw value kept
  aside; the newer-version check (threshold 3) flags a version 4 fixture and
  does not flag the build's own version 3 output.
- **UI checks**: screenshots via `--screenshot OUT.png --design
  [--design-fixture NAME]` (FR-1.6, plan task M0.6) for the Design tab layout,
  a selected body, a hole, a group and the print-check card.
- **Regression**: the existing test suite (which asserts on G-code text, not
  golden files) passes unchanged; the slicer is not edited.

### 9.2 Acceptance scenarios

| ID | Scenario | Pass condition |
|---|---|---|
| A1 (M1) | Build a bracket: add a box, add a cylinder, make it a hole inside a group with the box, position it, send to Prepare, slice. | Prepare shows one bracket object; the slice completes; the cylinder hole appears in the preview; G-code is valid. |
| A2 (M2) | Place two parts flush using snapping and align, set a workplane on a face, set a shape down on a slope. | Bodies end up flush within 0.01 mm; workplane and face placement survive save/reopen. |
| A3 (M3) | Round the four vertical edges of a box (fillet), then hollow it with an open top. | Result is watertight, wall thickness matches, feature can be edited and removed. |
| A4 (M4) | Sketch a profile with a hole, extrude it, revolve a second profile. | Solids match expected volume within tolerance; sketches round-trip. |
| A5 (M5) | Generate a metric thread on a stud and a matching tapped hole; generate a spur gear; run clearance check. | Threads mate with the set clearance; gear teeth count matches; clearance check reports the gap. |
| A6 (M6) | Two design plates; arrange, colour, export 3MF with colours and a 1:1 PNG/SVG view; STEP if available. | Files open in other tools; colours and plate assignment kept; STEP export is either valid or clearly reported unavailable. |
| A7 (M7) | Switch to inches, use command search to run Fillet, scrub history, hide aids with detail level. | Display and entry in inches; commands run; earlier state exported without changing current; aids hide in order. |

## 10. Risks and mitigations

| Risk | Impact | Mitigation |
|---|---|---|
| B-rep fillets/shell/STEP are much harder than CSG | M3/M6 scope slips | Kernel spike before M3; ship CSG-only shaping meanwhile; clearly report unavailable features |
| C++ kernel build breaks a platform or CI | Cannot ship | Settled by the M0.1 spike: the chosen kernel is pure Rust and passes on all three OS |
| Scope explosion (Layerling has 100+ tools) | Never ships | Milestone gates; M1 is independently useful; priority table in Appendix A |
| Project format regression | Lost designs or old files break | Version 3 only when design present; fixtures; lenient load with the raw design block kept aside |
| Performance of CPU-painted viewport with heavy meshes | Sluggish UI | Draw cache keyed by revision, tessellation tolerance settings, simplify, background evaluation |
| Licence contamination | MIT licence broken | Clean-room rule (section 2), dependency licence check at each task |
| Undo memory growth | High memory use | Share `Arc` mesh data between snapshots; limit steps to 100; drop cached projections |

## 11. Appendix A: Layerling capability map

Source: Layerling public README and user guide feature list (accessed
2026-12-24). "Out" means not planned in this specification.

| Layerling capability group | Examples | Phase | Status 2026-12-24 |
|---|---|---|---|
| Build plate and scene | plate, grid, handles, exact position/size, axis arrows, pivot, lighting, fast mode | M0/M1/M2 | Done, except lighting choices and a fast mode |
| Shapes and editing | 100+ shapes, holes, group/ungroup/bundle, Alt-drag copy, align, snap, set down on faces, workplanes, mirror, array, hide/lock, folders | M1/M2 | Done with 9 basic shapes and the ready-made parts, not 100+; bundles take the place of folders |
| Edge finishing | fillet, chamfer, concave, edit/remove later | M3 | Done; inner edges are rounded and bevelled as outer ones are |
| Sketch and body ops | exact sketch, extrude, revolve, sweep, loft, image trace, hollow, split, stretch, offset, punch, hull, adapter, intersect, delete face | M3/M4 | Done |
| Fitting parts | threads (metric, UNC/UNF, G, NPT), screws, nuts, inserts, magnets, lids, hinges, cable chain, gears, pulleys, clearance check, support rib | M5 | Done |
| Ready-made helpers | Gridfinity, Raspberry Pi cut-outs, fans, springs, vases, hole patterns, textures, molds, cookie cutters, flexi figures, name tags, text, pattern plates | M5 | Done, except Raspberry Pi cut-outs, surface textures and flexi figures |
| Print preparation | plates, overhangs, print check, print analysis, colour painting, filament estimate | M5/M6 | Done; painted colours go into files, but GcodeCraft's own slicer does not print them |
| Import/export | STL/OBJ/3MF/SVG/DXF/STEP in; STL/3MF/OBJ/STEP/SVG/DXF/PNG/PDF out; make exact; simplify mesh | M1/M3/M4/M6 | Done |
| Measurement and guides | reference points, guide lines, tape measure, protractor, pinned sizes | M2 | Done; a measured size is not pinned to the shape |
| Workflow niceties | history view, command search, custom shortcuts, ribbon, favourites, units, detail level, focus and presentation modes, interactive help, notes | M6/M7 | Done, except interactive help; the tool strip takes the place of a ribbon |
| Not planned | AI/MCP bridge, shared server/browser storage, start-page folders/backup, 28 languages, 3D mouse/tablet, embedding postMessage protocol, update notice | Out | Not planned |

## 12. Open questions

- Q1: Should a brand-new empty project open on the Design tab, or keep Prepare
  as the start tab? This spec keeps Prepare and adds `--design`.
- Q2: Is the automatic send-before-slice acceptable, or should sending always
  be an explicit button click? This spec does both (button and slice-in-Design).
- Q3: Is STEP import/export required in the first release, or can it follow
  the B-rep kernel decision? This spec treats it as gated at M6.
- Q4: Are imperial units needed at launch? This spec puts them in M7.
- Q5: Should design plates be independent of Prepare plates (index-mapped at
  handoff, as specified), or share one plate model?
- Q6: Which release version should carry the first usable Design tab? This
  plan assumes 0.2.0, the version its milestone table gives M1.

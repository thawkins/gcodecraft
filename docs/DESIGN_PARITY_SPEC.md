# Design tab: gcodekit6 Designer parity specification

Status: built, 2026-12-25. Approved 2026-12-24, and fitted to `main` the same day (main `0c2ebef`, gcodekit6
`2.0.0-alpha.11` at `03307142`). Main's own Design tab does much of what this document asked
for; where it does, main's way applies. "Main" in the tables means that it is there already, and
P2 to P15 name the task of the plan that adds or added it.

This document extends [DESIGN_TAB_SPEC.md](DESIGN_TAB_SPEC.md) so that the Design tab
offers the object types, object properties and tools of the gcodekit6 Designer. The
plan is [DESIGN_PARITY_PLAN.md](DESIGN_PARITY_PLAN.md). Where the two specifications
differ, section 9 says which one applies.

## 1. Purpose

The gcodekit6 Designer draws flat outlines and cuts them with a CNC machine or a laser.
GcodeCraft builds solids and prints them. The Design tab keeps gcodekit6's way of
working (pick a shape, drag it out, set exact properties, combine, align, repeat), and
gives every outline a height, so that the result is a printable solid.

### 1.1 Goals

- PG1: every gcodekit6 object type can be made in the Design tab, or this document
  says why not.
- PG2: every property in the gcodekit6 Properties pane has a direct counterpart, a 3D or
  printing equivalent, or a stated reason for leaving it out (section 5).
- PG3: every gcodekit6 drawing tool, canvas operation and context-menu command is
  accounted for in the same way (section 6).
- PG4: the 3D features already specified (primitives, holes, groups, handoff) keep working
  on the new objects without special cases.

### 1.2 Out of scope

- G-code, toolpaths, feeds, spindle and laser power in the Design tab. GcodeCraft's slicer
  makes the G-code from the Prepare plate.
- Reading gcodekit6 design files (`.gckd`, `.gck5`).
- Changes to `slicer.rs`, `pipeline.rs` or `gcode.rs`.
- gcodekit6's separate CAM tool pages (box maker, puzzles, and so on). They are not part of its
  Designer tab.

### 1.3 Decisions

| # | Decision | Reason |
|---|---|---|
| PD1 | A gcodekit6 shape becomes a **flat shape**: a ready-made part of main's table with a height. A path becomes a sketch that is extruded | Main's parts and sketches already have fields, undo, saving, groups and handoff |
| PD2 | gcodekit6's Operation (Profile / Pocket) becomes **Solid / Pocket**, stored in the body's existing hole flag | A profile cut leaves the part inside the outline; a pocket removes material to a depth |
| PD3 | A line gets a **line width** and becomes a raised or sunk stroke with round ends. An open polyline is a sketch line, which an outline is swept along | An open outline has no area. The width stands for the tool or laser width that made the cut visible |
| PD4 | Sizes change the shape's own numbers (width, diameter, sides), not a scale factor | Same as gcodekit6; the Properties card always shows real sizes |
| PD5 | Toolpath settings are not copied. Settings with a printing equivalent map to the per-object print settings GcodeCraft already has | `src/overrides.rs` lists ten settings a part can override; speeds are plate-wide by design |
| PD6 | Images become **reliefs** (height maps). Shades become **hatches** (raised or sunk parallel lines) | Darkness and scan lines are what those objects put on the material; height is the printed equivalent |
| PD7 | gcodekit6 code may be ported | It is MIT OR Apache-2.0, compatible with GcodeCraft's MIT licence as long as its notice is kept with the ported code. The clean-room rule in DESIGN_TAB_SPEC section 2 concerns Layerling only |
| PD8 | gcodekit6's geometry crates (`csgrs`, `cavalier_contours`, `lyon`) are not added | `manifold-rust` has 2D booleans, offsets and extrusion. `csgrs` needs a yanked crate, which gcodekit6 works around with a git patch |

## 2. How a flat design becomes solid

| gcodekit6 (2D) | Design tab (3D) |
|---|---|
| Canvas with X right, Y up | Active workplane: the plate, a face or an upright plane, with an offset |
| Shape outline | Outline of a flat shape, or a sketch |
| Material thickness | The body's height (Z) |
| Start depth below the stock top | Distance from the top of the solid down to the top of the pocket |
| Pocket depth | Height of the pocket body |
| Rotation angle | Rotation about Z; X and Y rotation also exist |
| Position X, Y (centre) and -Z | Position X, Y (centre) and Z (bottom), all in mm |
| Drawing order | Order in the Objects card. It has no visual effect |
| Stock width, height, thickness | The printer's plate and maximum height |
| Machine mode (Laser 2D / CNC 3D) | None. All objects are always available |

## 3. Object types

| gcodekit6 object | Design tab object | Where |
|---|---|---|
| Rectangle, circle, ellipse, triangle, polygon | Flat shapes | P2, done |
| Line | Flat line with a line width | P2, done |
| Polyline / Path | Sketch, extruded; an open line is swept | Main |
| Text | Text | Main; installed fonts, bold, italic and lines in P4, done |
| Gear | Gear, from 6 teeth | Main; list of modules in P3, done |
| Sprocket | Sprocket: pitch, teeth, roller, width, bore | P3, done |
| Timing pulley | GT2 pulley | Main; the other belts in P3, done |
| Slot | Rectangle with Slot | P2, done |
| L-bracket, U-bracket | Ready-made parts | P3, done |
| Raster image | Relief | P12, done; section 7.1 |
| Image mask | Intersect a relief with a shape | Main and P12, done |
| Shade | Hatch, made from a sketch | P13, done; section 7.3 |
| Imported STL shadow | The STL itself, plus Outline to sketch | Main, and P10, done |

A gcodekit6 gear and sprocket store a bore radius but their panel does not show it. The
Design tab shows the bore, as a diameter, because a printed gear needs one.

## 4. Functional requirements

Requirement numbers continue from DESIGN_TAB_SPEC. Numbers that are missing here were dropped
because main covers them; the plan lists each one with its place in main.

| ID | Requirement | Task |
|---|---|---|
| FR-16.2 | A flat shape is its outline after the corner radius or slot, then the fillet, the chamfer and the offset, raised by its height. | P2, done |
| FR-16.3 | Curves are divided so that no chord is more than 0.01 mm from the true curve. | P2, done |
| FR-16.5 | If the numbers leave no area, the shape stays as it was and the reason is shown. | P2, done |
| FR-17.2 | Dragging on the workplane draws a flat shape in the dragged box, with a live outline and its size. A drag under 1 mm makes nothing. | P6, done |
| FR-17.3 | Shift makes a drawn shape equal-sided and turns a line in 45 degree steps. | P6, done |
| FR-17.7 | The Draw tool's options say what new shapes get: Solid or Pocket, height (10 mm at first) and line width (2 mm at first). | P6, done |
| FR-17.8 | A pocket drawn over exactly one visible, unlocked solid is grouped with it in the same undo step, tops level. Otherwise it is added alone, and the status bar says that it cuts nothing until it is grouped. | P6, done |
| FR-18.4 | With several shapes selected, position acts on their common box, a typed turn goes about its middle, and a value that differs shows `---`. A change applies to all of them in one undo step, and to the shapes it was typed for. | P7, done |
| FR-18.6 | Standard gear modules, chains and belts are offered as lists. Other values can be typed. | P3, done |
| FR-18.7 | X and Y can be locked to each other while a size is typed. | P7, done |
| FR-19.5 | Cut, Copy and Paste. Paste puts the copies' middle on the point that was right-clicked, or 10 mm to the right and back when the keyboard is used. | P9, done |
| FR-19.6 | Turn by 45 and 90 (each way) and 180 degrees from the right-click menu, about the upright line through the selection's middle. Two turns of 45 degrees do the same as one of 90. | P9, done |
| FR-19.8 | Outline to sketch, and To rectangle. | P10, done |
| FR-20.3 | Zoom in, zoom out and fit to shapes. | P11, done |
| FR-20.4 | The view shows the pointer's X and Y on the workplane, from the plate's corner; also Z when there is a workplane. | P11, done |
| FR-20.5 | DXF ellipses, splines and blocks, and SVG `use`, open with the rest of the drawing. What is still left out is named. | P15, done |
| FR-21.1 | PNG and JPEG files become reliefs with the properties of section 7.1. | P12, done |
| FR-21.3 | The closed areas of a sketch can be filled with a hatch (section 7.3). | P13, done |
| FR-21.4 | A Print settings section holds per-object settings that travel with the object to Prepare (section 5.4). | P14, done |
| FR-22.1 | Text can use an installed font, bold, italic and several lines. When the font is not installed, a built-in one is used, a warning is shown and the stored name is kept. | P4, done |
| FR-23.1 | Tree supports work in Prepare: under sloping undersides too, never standing on nothing, and with less plastic than the grid under a wide overhang (not from gcodekit6). | P17, done |
| FR-23.2 | In the Properties card, values that belong together, such as X, Y and Z, share a row (not from gcodekit6). | P18, done |

## 5. Property map

"Same" means the same meaning and limits as gcodekit6.

### 5.1 Position, size and rotation

| gcodekit6 property | Design tab | Where |
|---|---|---|
| X, Y | Position X, Y, of the middle or of the left, front and bottom | Main |
| (-Z), start depth, pocket depth | Position Z and Size Z of the hole | Main |
| Width, height | Size X, Size Y. "Height" always means Z | Main |
| Lock Aspect | Lock X to Y | P7, done |
| Rotation angle | Rotate Z (and X, Y) | Main |

### 5.2 Shape

| Section | Properties | Where |
|---|---|---|
| Rectangle | Corner radius (at most half the smaller side), Slot | P2, done |
| Path | Corners and closing are changed in the sketch | Main |
| Text | Content, font, letter height in mm instead of points | Main; bold, italic, installed fonts and lines in P4, done |
| Polygon | Sides, 3 to 256 | P2, done |
| Gear | Module, teeth, pressure angle, bore | Main; list of modules in P3, done |
| Sprocket | Chain list, pitch, teeth (3 to 500), roller diameter, width, bore | P3, done |
| Timing pulley | Belt list, pitch, teeth (6 to 500), belt width, bore | P3, done |

A chain from the list sets both the pitch and the roller diameter. gcodekit6 keeps a second table
for a typed pitch that disagrees with its own list, so a typed pitch leaves the roller alone here.

### 5.3 Geometry operations and line width

| gcodekit6 property | Design tab (P2, done) | Notes |
|---|---|---|
| Offset | Offset | Positive grows, negative shrinks. A line moves sideways, positive to the left |
| Keep original | Keep original | The solid is the band between the two outlines; for a line, both strokes. Has no effect at offset 0 |
| Chamfer | Corner chamfer | Cuts the corners seen from above |
| Fillet (path corner radius) | Corner fillet | On rectangle, triangle and polygon |
| Tool diameter / laser width | Line width | Lines only |

Edges at the top and bottom are rounded with main's Edges tool. A corner that turns less than 15
degrees counts as part of a curve and is left alone. A fillet or chamfer uses at most half of each
neighbouring edge.

### 5.4 Cutting settings to print settings (P14)

Main has per-object settings in Prepare and keeps them when a design is sent again. P14 adds them
to the shape itself.

The Print settings section follows gcodekit6's "Use global values" pattern: a switch
**Use plate settings** (on at first). When it is off, settings are added from a list, as in
"Settings for this object" in Prepare, so that the card stays short.

| gcodekit6 setting | Design tab | Why |
|---|---|---|
| Use global values | Use plate settings | Same idea |
| Operation: Profile / Pocket | Hole box (H) | Section 2; in main |
| Raster fill (%) | Infill density | How full the inside is |
| Strategy: Raster / Offset / Adaptive | Infill pattern | How the inside is filled; the slicer's own pattern names are used |
| Passes, step in | Walls | How many times the outline is followed |
| Step down | Top layers, Bottom layers | Layer height is one value for the whole plate, so it stays in Prepare |
| Ramp angle, continuous Z, safe Z | None | Cutter entry and clearance moves do not exist in printing |
| Feed rate, laser speed, spindle speed, laser power | None per object | Speeds and temperatures are plate-wide in GcodeCraft; set them in Prepare |
| Tool diameter | Line width (strokes only) | Section 5.3 |

The section also shows the other settings a part can already override in Prepare: ironing,
fuzzy skin, infill overlap, elephant foot and hole compensation.

Rules at handoff:

- The object's Design settings are written to `PlacedObject.overrides`.
- On a later send, a setting made in Design replaces the Prepare value for the same key.
  Settings made only in Prepare are kept, as FR-13.3 requires.
- A boolean group prints as one part, so it has its own Print settings; those of its members
  are not used, and the card says so. It starts with those all its solids share,
  and ungrouping hands what was changed on it to its solids.
- A new group takes over what Prepare had set on its solids: settings, nozzle, height ranges
  and modifiers, the last two moved to where the solid stands in the group. Where two solids
  differ, the first one's value is used and the status bar says so. A group merged before it
  is sent does the same.
- Shapes taken out of a group take over what Prepare had set on the group. Height ranges and
  modifiers go only to the shapes they touch. A copied or pasted shape starts anew.

## 6. Tool and command map

### 6.1 Toolbox

| gcodekit6 | Design tab | Where |
|---|---|---|
| Select | Move, Scale, Rotate, Face and other tools | Main |
| Pan | Right-drag | Main |
| Rectangle, Circle, Line, Ellipse, Triangle, Polygon | One click adds the shape; the Draw tool drags it out | P2 and P6, done |
| Polyline | Sketch tool (K) | Main |
| Text, Gear | One click adds it | Main |
| Sprocket | One click adds it | P3, done |
| Shape Gallery | Buttons with size lists, command search, My shapes | Main |
| Laser 2D / CNC 3D | None (section 2) | - |
| Tool settings, Stock settings | Options of the Draw tool; the printer sets the plate | P6, done |
| Generate G-Code, Show Toolpaths | Send to Prepare and Slice; the Preview tab | Main |
| Frame | None: it traces the job with a laser | - |
| Show Grid, grid spacing, snap | Detail slider; the snap step follows the zoom; Alt leaves snapping out | Main |

### 6.2 Operations

| gcodekit6 | Design tab | Where |
|---|---|---|
| Union, Diff, Inter | Group, holes with Group (or Punch), Intersect; the parts stay editable | Main |
| Group, Ungroup | Bundle, Ungroup | Main |
| Mirror, Align | Mirror X, Y, Z; Align sides and middles with the first shape | Main |
| Image Mask | Intersect | Main |
| Duplicate, Delete, Array | The same; an array stays adjustable | Main |
| Cut, Copy, Paste, Rotate | The same | P9, done |
| Convert to Path, Convert to Rectangle | Outline to sketch, To rectangle | P10, done |
| Divide, Join | Sketch lines are separate pieces, and join where their ends meet | Main |
| Shade | Hatch | P13, done |

### 6.3 Keys

| Action | gcodekit6 | Design tab |
|---|---|---|
| Duplicate, delete, ungroup | Ctrl+D, Del, Ctrl+Shift+G | Same, in main |
| Cut, copy, paste | Ctrl+X, C, V | Same, P9, done |
| Group | Ctrl+G | Ctrl+G makes a bundle, P9, done; G joins shapes, in main |
| Align left, right, back, front, middle X, middle Y | Alt+L, R, T, O, C, V | Same, P9, done |
| Zoom | + and - | Same, P11, done |
| Fit | F | No key at first: F picks the Face tool |

The keys of every command but Undo and Redo can be changed in the command search.

### 6.4 Files

| gcodekit6 | Design tab | Where |
|---|---|---|
| SVG, DXF | Open as sketches | Main; ellipses, splines, blocks and `use` in P15, done |
| STL (its shadow) | The mesh, and Outline to sketch | Main, and P10, done |
| Raster image | Relief; or an underlay to trace | P12, done; main |
| Export SVG | Outline as SVG or DXF, and more | Main |
| PDF, EPS | Not planned | - |

## 7. Images and hatches

### 7.1 Relief

A relief is a height map: a flat bottom, vertical sides, and a top whose height follows the
image.

| gcodekit6 image property | Relief property | Notes |
|---|---|---|
| Width, height (aspect locked) | Size X, Y (aspect locked) | 100 mm wide at first |
| Min power, max power (%) | Minimum height, Maximum height (mm) | 0.8 and 3.0 at first; minimum at least 0.2, maximum at least the minimum |
| Invert | Invert | Off: dark areas are thick, so the print shows the image when lit from behind |
| Resolution (PPI) | Resolution (PPI) | 1 to 1000; 63.5 at first, one sample every 0.4 mm |
| Dithering, halftone threshold | The same | None gives smooth heights. Threshold, Floyd-Steinberg, Atkinson and Bayer use only the two heights |
| Feed rate, travel rate | None | Section 5.4 |
| Scan direction, bidirectional | None | The slicer chooses the paths |

- A relief is limited to 250,000 samples (about 1 million triangles). Above that the sample
  spacing grows and the card says so. Measured with `manifold-rust` 0.19.10 in a release
  build, one run on the development machine: a relief that size took 1.3 s to load and 1.2 s
  to clip; 2 million triangles took 2.8 s and 2.4 s.
- Neighbouring samples are joined by slopes, never by separate blocks. The top is one
  surface, so dithered dots that touch at a corner still make a closed solid.
- A warning shows when a sample is smaller than the nozzle and dithering is on.
- "Image" on the Shapes card, "Relief from a picture" in the command search, "Open model" and
  a dropped file open a window with the picture, which asks whether to make a relief of it
  (width, minimum and maximum height) or to put it under a sketch. While the Sketch tool is
  in use, an opened or dropped picture goes under the sketch without asking.
- A new relief follows the mouse until the view is clicked. Enter puts it in the middle of the
  plate or the workplane, and Escape leaves it out.
- The image file's bytes are stored once in the design. Transparent pixels count as white.

### 7.2 Mask

There is no separate command. Intersect a relief with any upright shape at least as high as it is;
moving either one changes the result, and Ungroup gives both back. A relief whose group
was stretched beyond what its settings allow comes back as a plain solid.

### 7.3 Hatch

A hatch fills the closed areas of a sketch with parallel lines. It is a way to make a solid from a
sketch, beside Extrude, and follows changes to the sketch.

| gcodekit6 shade property | Hatch property | Notes |
|---|---|---|
| Power (%) | Height (mm) | 0.6 at first |
| Resolution (PPI, lines per inch) | Lines per inch, with the spacing shown in mm | Spacing is 25.4 / value. At first, twice the line width |
| Scan direction | Direction: horizontal or vertical | Same |
| Feed rate, travel rate | None | Section 5.4 |
| - | Line width | 0.8 mm at first; must be less than the spacing |
| - | Hole box | Raised lines, or grooves |

More than 2000 lines is refused with a message.

## 8. Architecture

| Need | Main's structure |
|---|---|
| Sprocket, timing pulley, brackets, text | A `Sort` in `src/design/parts.rs` |
| Flat areas and offsets | `Section` |
| Free outlines, imports, hatches | `Sketch`, `Piece`, `Making` in `solid.rs` |
| Reliefs | A new `BodyKind::Relief` with main's `Picture`, which the project file already stores |
| Print settings | `Overrides` from `src/overrides.rs`, in `Body` |

The project file gains fields inside the `design` block. Outside it, an object sent to Prepare
also says which of its print settings came from Design (`source_design.print`). A merged or
ungrouped body names the bodies it was made from, and where they stood, in `origins`. Older
files load unchanged. A file with a kind or part that is not known keeps main's behaviour: the
whole design is set aside unchanged, and a warning says why.

New dependency: `fontdb` 0.23 (MIT), to find installed fonts (P4). `skrifa` in main reads the
letters. No font file is added.

## 9. Changes to the existing specification

These are in the parent specification now.

| Item | Change |
|---|---|
| FR-2.3 | Body kinds gain relief (P12, done) |
| FR-3.4 | Flat shapes, sprocket, timing pulley and brackets join the ready-made parts |
| FR-8.7 | DXF ellipses, splines and blocks, and SVG `use`, are read |
| FR-13.3 | Print settings made in Design win over those made in Prepare for the same setting |
| Section 3.5 | The tool strip gains Draw |

## 10. Acceptance

The tests `test_pa1_...` to `test_pa7_...` in `src/app/design_ui/parity.rs` do these.

| ID | Scenario | Pass condition |
|---|---|---|
| PA1 | Drag out a 60 x 40 rectangle 5 mm high, set its corner radius to 4, drag a 10 mm circle pocket on it, 2 mm deep, send and slice. | One part; its volume is right within 0.5 %; the pocket has a floor in Preview |
| PA2 | Add a sprocket, choose ANSI 25, 24 teeth and bore 5, save and reopen. | Pitch 6.35 and roller 3.30; all values are kept |
| PA3 | Put two lines of bold text in an installed font on a plate, group, slice. | One closed solid; letters with holes keep them |
| PA4 | Select three flat shapes of different heights, type one height, copy them and paste them on another plate. | All six have the height; one undo removes the copies |
| PA5 | Open a DXF with a block and an ellipse, extrude it, turn it by 90 degrees, make a sketch of its outline. | The outline has the same area within 0.1 % |
| PA6 | Turn a photo into a relief, intersect it with a cylinder, slice. | A round relief; closed mesh |
| PA7 | Set infill 40 % on one of two shapes, send, change its walls in Prepare, send again. | Infill 40 % and the walls from Prepare are both kept |

## 11. Risks

| Risk | Mitigation |
|---|---|
| Main moves on while tasks wait | Each task starts with a fetch and a new comparison |
| Text differs between computers | Built-in font with a warning; tests need no installed font |
| Large reliefs are slow | Limit on samples, work off the window's thread, and the note in 7.1 |

## 12. Confirmed choices

The maintainer confirmed these choices on 2026-12-24.

- PQ1: Keep original makes a wall between the two outlines (5.3). gcodekit6 cuts along both.
- PQ2: A pocket drawn over a solid is grouped with it automatically (FR-17.8).
- PQ3: Images and shades become reliefs and hatches (section 7) and are not left out.
- PQ4: PDF and EPS import are left out for now (6.4).
- Where main already does something, main's way is kept and the item is dropped here.

# Design tab: gcodekit6 Designer parity specification

Status: approved, 2026-12-24. Baselines: GcodeCraft `0.0.1-alpha.6` plus the empty
Design tab (commit `5cdaf97`),
and gcodekit6 `2.0.0-alpha.11` (commit `03307142`).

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
| PD1 | A gcodekit6 shape becomes a **profile body**: a 2D outline with a height, standing on a workplane | One new body kind covers all outline shapes, and the kernel already extrudes |
| PD2 | gcodekit6's Operation (Profile / Pocket) becomes **Solid / Pocket**, stored in the body's existing hole flag | A profile cut leaves the part inside the outline; a pocket removes material to a depth |
| PD3 | Lines and open polylines get a **line width** and become raised or sunk strokes with round ends | An open outline has no area. The width stands for the tool or laser width that made the cut visible |
| PD4 | Sizes change the shape's own numbers (width, diameter, sides), not a scale factor | Same as gcodekit6; the Properties card always shows real sizes |
| PD5 | Toolpath settings are not copied. Settings with a printing equivalent map to the per-object print settings GcodeCraft already has | `src/overrides.rs` lists ten settings a part can override; speeds are plate-wide by design |
| PD6 | Images become **reliefs** (height maps). Shades become **hatches** (raised or sunk parallel lines) | Darkness and scan lines are what those objects put on the material; height is the printed equivalent |
| PD7 | gcodekit6 code may be ported | It is MIT OR Apache-2.0, compatible with GcodeCraft's MIT licence as long as its notice is kept with the ported code. The clean-room rule in DESIGN_TAB_SPEC section 2 concerns Layerling only |
| PD8 | gcodekit6's geometry crates (`csgrs`, `cavalier_contours`, `lyon`) are not added | `manifold-rust` has 2D booleans, offsets and extrusion. `csgrs` needs a yanked crate, which gcodekit6 works around with a git patch |

## 2. How a flat design becomes solid

| gcodekit6 (2D) | Design tab (3D) |
|---|---|
| Canvas with X right, Y up | Active workplane: the plate, raised by an optional **Draw at Z** value. Faces follow with task M2.2 |
| Shape outline | Outline of a profile body |
| Material thickness | The body's height (Z) |
| Start depth below the stock top | Distance from the top of the solid down to the top of the pocket |
| Pocket depth | Height of the pocket body |
| Rotation angle | Rotation about Z; X and Y rotation also exist |
| Position X, Y (centre) and -Z | Position X, Y (centre) and Z (bottom), all in mm |
| Drawing order | Order in the Objects card. It has no visual effect, but the first object is the one Difference cuts from |
| Stock width, height, thickness | The printer's plate and maximum height |
| Machine mode (Laser 2D / CNC 3D) | None. All objects are always available |

## 3. Object types

| gcodekit6 object | Design tab object | Parameters |
|---|---|---|
| Rectangle | Rectangle profile | X, Y, corner radius, slot mode |
| Circle | Circle profile | diameter |
| Ellipse | Ellipse profile | X, Y |
| Line | Stroke | length, line width |
| Triangle | Right-triangle profile | X, Y, corner that holds the right angle |
| Polygon | Regular polygon profile | outer diameter, sides |
| Polyline / Path | Path profile (closed) or stroke (open) | points, closed, line width when open |
| Text | Text profile | content, font, bold, italic, size |
| Gear | Spur gear profile | module, teeth, pressure angle, bore radius |
| Sprocket | Sprocket profile | pitch, teeth, roller diameter, bore radius |
| Timing pulley | Pulley profile | pitch, teeth, belt width, bore radius |
| L-bracket, U-bracket, slot | Presets that make a path or a rectangle | section 6.5 |
| Raster image | Relief | section 7.1 |
| Image mask | Relief with a boundary | section 7.2 |
| Shade | Hatch | section 7.3 |
| Imported STL shadow | The STL itself as a mesh body, plus **Outline** to get its shadow | section 6.6 |

A gcodekit6 gear and sprocket store a bore radius but their panel does not show it. The
Design tab shows it, because a printed gear needs a bore.

## 4. Functional requirements

Requirement numbers continue from DESIGN_TAB_SPEC. "Task" refers to the parity plan.

### 4.1 Profile bodies (FR-16)

| ID | Requirement | Task |
|---|---|---|
| FR-16.1 | A profile body holds one shape from section 3, a height above 0, and the corner, offset and line-width properties of section 5. It uses the transform, hole, visible, locked, colour and group fields every body has. | P5 |
| FR-16.2 | Its solid is the outline after the corner radius or slot, then the fillet, then the chamfer, then the offset, extruded by the height. | P1, P2 |
| FR-16.3 | Outlines may have holes and islands. Curves are divided so that no chord is more than 0.01 mm from the true curve. | P1 |
| FR-16.4 | An open outline is widened to its line width with round ends and joins, then extruded. | P1 |
| FR-16.5 | If the properties leave no area (for example an inward offset past the middle), the body keeps its last good mesh, shows the reason, and cannot be sent to Prepare. | P5 |
| FR-16.6 | Rotation or mirroring never changes a profile body's own sizes, so its size fields stay editable when it is rotated. (gcodekit6 locks them.) | P5, P7 |
| FR-16.7 | Profile bodies save, load, undo, group, act as holes and hand off to Prepare exactly as primitives do. | P5, P14 |

### 4.2 Drawing (FR-17)

| ID | Requirement | Task |
|---|---|---|
| FR-17.1 | The tool strip has Rectangle, Circle, Ellipse, Line, Triangle, Polygon, Polyline, Text, Gear and Sprocket beside the Select tools. Exactly one tool is active, and its name is shown. | P6 |
| FR-17.2 | Dragging on the workplane draws the shape in the dragged box, with a live outline and its size. A drag under 1 mm makes nothing. | P6 |
| FR-17.3 | Shift makes a rectangle or ellipse equal-sided and turns a line in 45 degree steps. | P6 |
| FR-17.4 | Polyline: clicks add points, Enter finishes it open, double-click or right-click finishes it closed, Esc cancels. | P6 |
| FR-17.5 | Text: a click opens the Add Text dialog; Add places the text centred on the click. The font, size and style are remembered while the app runs. | P6 |
| FR-17.6 | A drawing tool stays active until another tool or Esc is chosen. While it is active, a left drag draws; right-drag still pans, and Alt+left drag turns the view. | P6 |
| FR-17.7 | The tool options show what new shapes get: Solid or Pocket, height (10 mm at first), line width (2 mm at first) and Draw at Z (0 mm at first). A button sets Draw at Z to the top of the selection. | P6 |
| FR-17.8 | A new pocket whose footprint lies over exactly one visible, unlocked, ungrouped solid is grouped with that solid in the same undo step, its top level with the solid's top. Otherwise it is added alone, and the status bar says that it cuts nothing until it is grouped. | P6 |
| FR-17.9 | A Pan tool pans with the left button. | P6 |

### 4.3 Properties card (FR-18)

| ID | Requirement | Task |
|---|---|---|
| FR-18.1 | The card shows the sections of section 5 that apply to the selection, in that order. | P7 |
| FR-18.2 | A field applies on Enter or when it loses the keyboard, as one undo step, to the objects that were selected when typing began, even if the selection has changed since. | P7 |
| FR-18.3 | Input that is not a number, or is out of range, shows a message under the field and changes nothing. | P7 |
| FR-18.4 | With several objects selected, position and size act on their common box, a typed rotation turns the whole selection, and a value that differs shows `---`. A change applies to every selected object that has the property. | P7 |
| FR-18.5 | Offset and chamfer show a live outline in the warning colour while they are typed. | P7 |
| FR-18.6 | Standard gear modules, pressure angles, chains and belts are offered as lists, with "Custom" for other values. | P3, P7 |

### 4.4 Operations (FR-19)

| ID | Requirement | Task |
|---|---|---|
| FR-19.1 | Union, Difference and Intersection need two or more objects and make a boolean group. Difference cuts the later objects, in Objects card order, from the first. | P8 |
| FR-19.2 | Group (Ctrl+G) makes a bundle that keeps its members separate, as in gcodekit6. The boolean group of DESIGN_TAB_SPEC keeps its key, G. | P8 |
| FR-19.3 | Mirror left-right and front-back flip the selection about its centre. | P8 |
| FR-19.4 | Align left, right, front, back, centre X and centre Y, plus bottom, top and centre Z. Two or more objects are needed; the target is the selection's common box. | P8 |
| FR-19.5 | Cut, Copy, Paste, Duplicate and Delete. Paste centres the copies on the point that was right-clicked, or offsets them by 10 mm when the keyboard is used. | P9 |
| FR-19.6 | Rotate by 90, 45 (each way) and 180 degrees from the context menu, about Z and the selection's centre. | P9 |
| FR-19.7 | Array: linear, grid and circular, with gcodekit6's fields and defaults, plus a Z spacing for linear and a layer count and spacing for grid. A result over the 2000-body limit is refused before anything is made. | P9 |
| FR-19.8 | Convert to Path, Convert to Rectangle, Divide (at the vertex right-clicked) and Join (two open paths with one matching end). | P10 |
| FR-19.9 | Each operation is one named undo step, and is disabled with a reason in its tooltip when the selection does not suit it. | P8-P10 |
| FR-19.10 | The Objects card shows each object's type, operation, name and group; it selects, renames, hides, locks, and moves objects first, up, down or last. | P8 |

### 4.5 Library, view and files (FR-20)

| ID | Requirement | Task |
|---|---|---|
| FR-20.1 | A Shape Gallery offers the six presets of section 6.5. The chosen shape follows the pointer as a ghost until a click places it; Esc drops it. | P11 |
| FR-20.2 | View controls: show grid, grid spacing (1, 5, 10, 25, 50 mm), snap on or off, and snap step (0 to 10 mm, 1 mm at first). | P11 |
| FR-20.3 | Zoom in, zoom out, fit to objects and fit to plate. | P11 |
| FR-20.4 | The status bar shows the pointer's X, Y on the workplane, the selection's centre, and the snap state. | P11 |
| FR-20.5 | SVG and DXF import as path profiles, keeping holes and real size, in one undo step. Content that is not supported is counted and reported. | P15 |

### 4.6 Images, hatches and print settings (FR-21)

| ID | Requirement | Task |
|---|---|---|
| FR-21.1 | PNG and JPEG files import as reliefs with the properties of section 7.1. | P12 |
| FR-21.2 | A relief and one closed boundary combine into a masked relief (section 7.2). | P12 |
| FR-21.3 | A closed path can be given a hatch (section 7.3). | P13 |
| FR-21.4 | A Print settings section holds per-object overrides that travel with the object to Prepare (section 5.4). | P14 |

## 5. Property map

"Same" means the same meaning and limits as gcodekit6.

### 5.1 Position, size and rotation

| gcodekit6 property | Design tab | Notes |
|---|---|---|
| X, Y | Position X, Y | Same: centre of the selection's box |
| (-Z), start depth | Position Z; for a pocket in a group, also **Start depth** | Start depth is measured from the top of the group's solids. Editing it moves the pocket. At least 0 |
| Pocket depth (not in gcodekit6's panel) | **Depth** of a pocket, **Height** of a solid | Above 0 |
| Width | Size X | Same |
| Height | Size Y | Labelled X, Y, Z so that "height" always means Z |
| - | Size Z | New |
| Lock Aspect | Lock aspect | Links X and Y only. Always on for circles, polygons, text and images |
| Rotation angle | Rotation Z (and X, Y) | Same for Z |

Size X and Y are hidden for gears, sprockets and pulleys, as in gcodekit6: their teeth set
the size.

### 5.2 Shape

| Section | Properties | Limits and notes |
|---|---|---|
| Corner (rectangle) | Radius, Slot mode | Radius 0 or more, limited to half the smaller side. Slot mode uses exactly half the smaller side |
| Corner (path) | Radius | Rounds the path's corners |
| Text | Content, Font, Bold, Italic, Size (pt) | Content not blank; size above 0; 1 pt = 25.4 / 72 mm |
| Polygon | Sides | 3 to 256 |
| Path | Closed | Opening a path turns it into a stroke |
| Gear | Module, Teeth, Pressure angle, Bore radius | At least 3 teeth. Modules: 0.5, 0.6, 0.7, 0.8, 1, 1.25, 1.5, 2, 2.5, 3, 4, 5, 6. Angles: 14.5, 20, 25 |
| Sprocket | Chain standard, Pitch, Teeth, Roller diameter, Bore radius | At least 3 teeth. The 12 chain standards of gcodekit6. A typed pitch also sets the roller diameter |
| Timing pulley | Belt profile, Pitch, Teeth, Belt width, Bore radius | At least 6 teeth. The 9 belt profiles of gcodekit6. **Belt width is the body's height**: the two fields are one value |

The bore must be smaller than the root of the teeth. Teeth are limited to 500.

When a typed sprocket pitch matches a chain standard, the roller diameter comes from the
first matching row of the chain list; otherwise it is 0.625 x pitch. gcodekit6 keeps a second
table for this that disagrees with its own list (6.35 mm pitch gives 4.0 mm there, but
ANSI 25 is listed as 3.30 mm). The Design tab uses the one list.

### 5.3 Geometry operations and line width

| gcodekit6 property | Design tab | Notes |
|---|---|---|
| Offset | Offset | Same: positive grows, negative shrinks. An open path moves sideways, positive to the left |
| Keep original | Keep original | Closed: the solid is the band between the two outlines, a wall as thick as the offset. Open: both strokes. Has no effect at offset 0 |
| Chamfer | Corner chamfer | Cuts the outline's corners, so the solid's vertical edges. 0 or more; clears the fillet, as in gcodekit6 |
| Fillet (path corner radius) | Corner fillet | Available on every outline with corners, not only paths |
| Tool diameter / laser width | Line width | Strokes only, above 0. A warning shows when it is narrower than the nozzle |

These treat corners seen from above. Rounding a solid's top and bottom edges stays in
milestone M3 and needs the B-rep kernel. A corner that turns less than 15 degrees counts as
part of a curve and is left alone. A fillet or chamfer uses at most half of each
neighbouring edge.

### 5.4 Cutting settings to print settings

The Print settings section follows gcodekit6's "Use global values" pattern: a switch
**Use plate settings** (on at first), and fields that can be edited when it is off.

| gcodekit6 setting | Design tab | Why |
|---|---|---|
| Use global values | Use plate settings | Same idea |
| Operation: Profile / Pocket | Operation: Solid / Pocket | Section 2 |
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
  are not used, and the card says so.

## 6. Tool and command map

### 6.1 Toolbox

| gcodekit6 | Design tab |
|---|---|
| Select | Select, plus Move, Scale, Rotate and Face |
| Pan | Pan tool; right-drag also pans |
| Rectangle, Circle, Line, Ellipse, Triangle, Polygon, Polyline, Text, Gear, Sprocket | The same ten tools |
| Shape Gallery | Shape Gallery (6.5) |
| Laser 2D / CNC 3D | None (section 2) |
| Tool settings, Stock settings | Tool options for new shapes (FR-17.7); the printer sets the plate |
| Generate G-Code | Send to Prepare, and Slice (already specified) |
| Frame | None: it traces the job with a laser |
| Show Grid, Grid spacing, Snap to grid, Snap threshold | The same (FR-20.2) |
| Show Toolpaths | The Preview tab after slicing |

Drawn defaults match gcodekit6: a polygon has 6 sides, a gear module 2 and 20 teeth, and a
sprocket 12.7 mm pitch and 15 teeth. The sprocket's roller is 7.95 mm (ANSI 40). gcodekit6 uses
0.6 x pitch = 7.62 mm, which is no listed chain.

### 6.2 Operations bar

| gcodekit6 | Design tab |
|---|---|
| Union, Diff, Inter | Union, Difference, Intersection. gcodekit6 replaces the originals at once; here they stay editable inside the group |
| Mirror Horizontal, Vertical | Mirror left-right, front-back |
| Align Left, Right, Top, Bottom | Align left, right, back, front |
| Align Center X, Y | The same, plus bottom, centre and top in Z |
| Image Mask | Mask (7.2) |

### 6.3 Context menu

Cut, Copy, Paste, Duplicate, Delete, Group, Ungroup, Rotate, Array, Convert to Path, Convert to
Rectangle, Divide, Join and Shade (named Hatch). All are kept.

- **Convert to Path** replaces the selected profile bodies by one path holding all their
  outlines. They must have the same operation, height and Z; otherwise it is refused.
- **Convert to Rectangle** replaces the selection by the rectangle of its bounds.
- **Join** needs two open paths with the same operation, height, Z, line width, corner,
  offset and print settings.

### 6.4 Keys

| Action | gcodekit6 | Design tab |
|---|---|---|
| Cut, copy, paste, duplicate | Ctrl+X, C, V, D | Same |
| Delete | Del, Backspace | Same |
| Bundle / ungroup | Ctrl+G / Ctrl+Shift+G | Same |
| Align left, right, back, front | Alt+L, R, T, O | Same |
| Align centre X, centre Y | Alt+C, Alt+V | Same |
| Zoom | + and - | Same |
| Fit to content, viewport, work area | F, R, D | Buttons only: F and R already pick the Face and Rotate tools |

Drawing tools have no keys in gcodekit6 and get none here; they are reachable by button and,
from M7, by command search.

### 6.5 Shape Gallery presets

| Preset | Outline (from gcodekit6) | Height |
|---|---|---|
| Spur gear | module 2, 20 teeth, 20 degrees | 8 mm |
| Sprocket | ANSI 40: pitch 12.7, 15 teeth, roller 7.95 | 7 mm |
| Timing pulley | XL: pitch 5.08, 20 teeth, belt 9.4, bore radius 5 | 9.4 mm |
| Slot | 50 x 20, slot mode | 5 mm, as a pocket |
| L-bracket | 80 x 60, thickness 5, holes 2.5, hole spacing 15 | 20 mm |
| U-bracket | 100 x 40, thickness 5, holes 2.5, hole spacing 15 | 20 mm |

The heights are new choices, since gcodekit6 has none. The pulley and sprocket outlines are
gcodekit6's approximations: every pulley tooth is 1.27 mm deep whatever the belt. They suit
mock-ups; belt-accurate pulleys stay in task M5.5.

### 6.6 Import and export

| gcodekit6 | Design tab |
|---|---|
| SVG, DXF | FR-20.5 |
| STL (its shadow, as an outline) | The mesh itself (FR-11.1). **Outline**, in the context menu of a mesh body, makes a path from its shadow on the plate |
| Raster image | FR-21.1 |
| PDF, EPS | Not planned. They need gcodekit6's git-only `craft-libs` importers; decide after SVG and DXF work |
| Export SVG | FR-11.3 in M6 |
| Export G-code | Slice, then Export in Prepare |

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
- The image file's bytes are stored once in the design. Transparent pixels count as white.

### 7.2 Mask

**Mask** needs one relief and one closed boundary (rectangle, circle, ellipse, triangle, polygon or
closed path), both ungrouped. It makes a boolean group that intersects the relief with the
boundary's outline over the relief's full height, whatever the boundary's own height. Moving
either object updates the result, and Ungroup gives both back unchanged. A masked relief cannot be
grouped again, as in gcodekit6.

### 7.3 Hatch

A hatch fills a closed path with parallel lines. As in gcodekit6, it is a new object, and the
path is kept.

| gcodekit6 shade property | Hatch property | Notes |
|---|---|---|
| Power (%) | Height (mm) | 0.6 at first |
| Resolution (PPI, lines per inch) | Lines per inch, with the spacing shown in mm | Spacing is 25.4 / value. At first, twice the line width |
| Scan direction | Direction: horizontal or vertical | Same |
| Feed rate, travel rate | None | Section 5.4 |
| - | Line width | 0.8 mm at first; must be less than the spacing |
| - | Operation: Solid (raised lines) or Pocket (grooves) | Same as any profile body |

More than 2000 lines is refused with a message.

## 8. Architecture

### 8.1 Modules

| File | Responsibility | Uses `egui` |
|---|---|---|
| `src/design/flat.rs` | `Outline`, `Contour`: area, bounds, nesting, curve division, corner treatment, open-path offset | no |
| `src/design/shapes.rs` | `ProfileShape`, `ProfileBody`: outlines of basic shapes, sizes, limits | no |
| `src/design/mechanical.rs` | Gear, sprocket, pulley and bracket outlines; the standards lists | no |
| `src/design/text.rs` | Font lookup and glyph outlines | no |
| `src/design/relief.rs` | Image sampling, dithering and height-map mesh | no |
| `src/design/ops.rs` | Mirror, align, array, clipboard, convert, divide, join | no |
| `src/design/draw.rs` | Drag-to-shape maths and polyline state for the drawing tools | yes (tool input) |
| `src/design/import2d.rs` | SVG and DXF to outlines | no |
| `src/design/kernel.rs` | Gains the 2D operations and extrusion | no |
| `src/app/design_props.rs` | Properties card sections | yes |

`draw.rs` joins `tools.rs`, `view.rs` and `snap.rs` as a module that may use `egui`.

### 8.2 Data model

`BodyKind` gains `Profile(ProfileBody)`, `Relief(Relief)` and `Hatch(Hatch)`.
`Group.op` can be union, difference, intersection or mask. `Body` gains
`print: Overrides`, using the type from `src/overrides.rs`. An outline is stored around its own
bounding-box centre; the body's transform places it.

### 8.3 Project file

The parity work adds values to the `design` block of version 3 and changes nothing outside it:

```json
{ "id": "b7", "name": "Gear", "kind": "profile", "shape": "gear",
  "params": { "module": 2.0, "teeth": 20, "pressure_angle": 20.0, "bore_radius": 2.5 },
  "height": 8.0, "line_width": 2.0, "fillet": 0.0, "chamfer": 0.0, "offset": 0.0,
  "keep_original": false, "lock_aspect": false, "mirrored": false,
  "print": { "infill_percent": 40.0 } }
```

A body with an unknown `shape` or `kind` is skipped with a warning that names it, and FR-12.4's rule
applies: the original block is kept until the user agrees to lose it. Text stores the font
family name, not the font. If a font is missing on another computer, a built-in font is used
and the body shows a warning.

### 8.4 New dependencies

| Crate | Licence | Used for |
|---|---|---|
| `ttf-parser` 0.25 | MIT OR Apache-2.0 | Glyph outlines |
| `fontdb` 0.23 | MIT | Finding installed fonts |
| `usvg` 0.45 | Apache-2.0 OR MIT | Reading SVG, with its text feature off |
| `clipper2-rust` 2.0.4 | BSL-1.0 | Even-odd filling of outlines; already in the tree under `manifold-rust` |

No font file is added: the fallback is a font egui already carries. DXF is read by a small parser
in `import2d.rs`.

## 9. Changes to the existing specification

| Item | Change |
|---|---|
| FR-2.3 | Body kinds gain profile, relief and hatch |
| FR-3.4 | Text and brackets come from this work. The rest of the library stays in M5 |
| FR-5.7 | The snap step can be set, and is no longer fixed at 1 mm |
| FR-6.4, FR-6.7 | Bundles and arrays arrive here (P8, P9) instead of M2. Arrays make independent copies, as in gcodekit6; the editable pattern feature stays in M2.7 |
| FR-8.3 | Extrusion arrives here. M4 sketches should produce an `Outline` and reuse it |
| FR-8.7 | SVG and DXF import arrives here |
| FR-9.4 | Simple spur gears and pulleys arrive here. Worm gears, thrust rings, bearing seats and accurate belt teeth stay in M5 |
| Section 3.5 | The tool strip gains the drawing tools; the G key keeps its meaning and Ctrl+G is new |

FR-7.x (3D edge treatments) is not changed.

## 10. Acceptance

| ID | Scenario | Pass condition |
|---|---|---|
| PA1 | Draw a 60 x 40 rectangle 5 mm high, set corner radius 4, draw a 10 mm circle pocket on it, set its depth to 2, send and slice. | One part; its volume matches the calculated value within 0.5 %; the pocket has a floor in Preview |
| PA2 | Place a gear from the gallery, choose module 1.5, 24 teeth and bore radius 2.5, save and reopen. | Outside diameter 39 mm within 0.05 mm; all values are kept |
| PA3 | Type raised text on a plate, change the font and size, union the two, slice. | One closed solid; letters with holes ("A", "8") keep them |
| PA4 | Draw an open polyline, set the line width to 1.2, set offset 3 with Keep original. | Two parallel strokes |
| PA5 | Import an SVG with a hole, extrude it, copy it in a 3 x 2 grid, align the copies to the plate. | Six bodies at the right spacing; one undo removes the copies |
| PA6 | Import a photo, mask it with a circle, slice. | A round relief; closed mesh |
| PA7 | Set infill 40 % on one of two objects, send, change its walls in Prepare, send again. | Infill 40 % and the Prepare walls are both kept |

## 11. Risks

| Risk | Mitigation |
|---|---|
| The Design tab has no document model yet; most of this work waits for M0.3 to M0.5 | P1 to P4 are pure geometry and need only the existing kernel module, so they can start now |
| Two specifications drift apart | Section 9 lists every change; the plan updates the parent documents in the task that delivers each one |
| Text differs between computers | Fallback font with a warning; tests use only the built-in font |
| Large reliefs are slow | Sample limit, background evaluation, and the warning in 7.1 |
| Too many tools in one strip | Shape tools share one group in two columns, under the Select tools |

## 12. Confirmed choices

The maintainer confirmed these choices on 2026-12-24.

- PQ1: Keep original makes a wall between the two outlines (5.3). gcodekit6 cuts along both.
- PQ2: A pocket drawn over a solid is grouped with it automatically (FR-17.8).
- PQ3: Images and shades become reliefs and hatches (section 7) and are not left out.
- PQ4: PDF and EPS import are left out for now (6.6).

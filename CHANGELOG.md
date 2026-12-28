# Changelog

All notable changes to GcodeCraft are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.0.1-alpha.10] - 2026-12-28

### Fixed

- A design changed after it was sliced, such as an inverted relief, is no longer printed as it
  was before without a word. "Slice plate" on the Design page now waits for shapes that are
  still being worked out, and the older slice can't be printed meanwhile. Prepare, Preview and
  the Device page warn when the design has changed since it was sent.

## [0.0.1-alpha.9] - 2026-12-27

### Added

- Extrude and Retract buttons on the Printer page, with 10, 25 and 50 mm lengths, to purge or
  change filament. They work once the nozzle is at 180 °C and nothing is printing, and say
  why when they don't.
- A warning before printing over USB when the plate was sliced for a Klipper printer and the
  connected one doesn't run Klipper.
- Save changes and Undo changes buttons for a process preset of your own that was edited.

### Changed

- A process preset stays selected while its settings are edited, shown as "(edited)".
  "Custom" now only means that no preset is in use. Projects remember the preset's name.
- Z+ and Z- are in one column on the Printer page, and the Activity text is larger.
- Gap fill follows the middle of the whole space, with its width changing along the way.
  Before, one line of one width went across it.

### Fixed

- Walls, brims, concentric infill and the infill's edge no longer cross themselves or each
  other, or stick out of the part, on reliefs, close letters and other fine shapes.
- Nozzle and plate temperatures update while printing over USB on firmware that has no
  automatic temperature reports.
- The model fan's speed follows the print over USB, on MakerBot-protocol printers too, and
  says "not reported" where the printer doesn't tell.

### Security

- The file dialogs no longer use the `zbus` crate, which has a known flaw (RUSTSEC-2026-0724).
  On Linux they now need the `libdbus` system library, which the .deb and .rpm packages ask for.

## [0.0.1-alpha.8] - 2026-12-27

### Added

- An Image button on the Shapes card of the Design tab, in place of "Relief from a picture".
  It shows the picture in a window that asks for its width and heights, or puts it under a
  sketch to trace. A relief then follows the mouse until the plate or the workplane is
  clicked; Enter puts it in the middle and Esc leaves it out.

### Changed

- Open model in the Design tab also takes PNG and JPEG pictures. A picture that is opened or
  dropped there is asked about in the same window; only while the Sketch tool is in use does
  it go straight under the sketch.
- The design manual's PDF is rebuilt with the picture placement steps, and four older
  screenshots now show the Image button. Pictures in the PDF stay in their own section.

### Fixed

- Deleting a model on the Prepare tab, or clearing the plate, no longer crashes the program.

## [0.0.1-alpha.7] - 2026-12-26

### Added

- Flat shapes on the Parts card of the Design tab: rectangle or slot, circle, ellipse,
  line, triangle and polygon, each with a height, an offset and Keep original to leave
  only a wall; rectangles, triangles and polygons can have round or chamfered corners.
  Sizing one in the view changes its own numbers.
- A Draw tool (D) in the Design tab that drags those flat shapes out on the plate or the
  workplane, as a solid or as a pocket cut out of the solid under it.
- Sprockets for the usual roller chains, timing pulleys with simple teeth, L- and
  U-brackets, and a list of standard modules for gears in the Design tab.
- Cut, copy and paste in the Design tab (Ctrl+X, C, V), also between plates and projects.
  The right-click menu has them too, and pastes where it was opened; it now selects the
  shape it opens on.
- Outline to sketch in the Design tab, which makes a sketch of what the selected shapes cover
  seen from above, with round parts as circles and arcs, and To rectangle, which puts one
  flat rectangle in their place. Both are in the right-click menu and the command search.
- Hatch in the Design tab, beside Extrude: fills the closed outlines of a sketch with
  parallel raised lines, or grooves when it is a hole. Height, line width, lines per inch
  and direction can be changed afterwards, and it follows its sketch.
- Reliefs in the Design tab: "Relief from a picture" on the Shapes card makes a height map
  of a PNG or JPEG file, thick where it is dark, with a lowest and highest place, a
  resolution, and four ways to dither it into two heights. Intersect clips one to a shape.
- Numbers in the window have at most three decimals. Files keep their full precision.
- The Design view zooms with + and -, "Fit to shapes" in the command search (Ctrl+K) shows
  all of the selection or of all shapes, and the pointer's place is written at the lower left.
- Quick turns by 45, 90 and 180 degrees in the right-click menu, keys to align shapes
  (Alt+L, R, T, O, C, V) and Ctrl+G to bundle them.
- A shape in the Design tab can have print settings of its own, such as its walls and
  infill, on the Properties card. They go with it to Prepare and win over a value set there
  for the same setting; other settings made in Prepare stay when the design is sent again.
- With several shapes selected in the Design tab, the Properties card moves, turns and
  colours all of them, makes them holes, and changes the measurements they have in common;
  `---` stands for a value that differs. "Lock X to Y" keeps a shape's proportions while a
  size is typed.
- Text and name tags in the Design tab can use any installed font, bold and italic, and
  have several lines (Shift+Enter). A font that is missing on another computer is named
  in a warning, and the text is shown in a built-in font.
- Added the MIT `LICENSE` file to the project root.
- Chose the geometry kernel for the planned Design tab (`manifold-rust`) and added its
  test suite. Release downloads now carry its licence in a `licenses` folder.
- Added OpenCASCADE, the geometry library for rounding, bevelling and hollowing shapes in
  the Design tab, after comparing three. It is under the LGPL-2.1, whose text and a notice
  come with the downloads.
- A Design tab before Prepare, for building models from basic shapes:
  nine shapes can be added with one click, and moved, sized, turned and copied with the
  mouse or by typing exact numbers in the Properties card, which also has the name,
  colour, hole, hide and lock settings. Dragged shapes and sides snap to the grid and to
  other shapes, with a guide line; Alt leaves that out. A workplane can be put on the
  face of a shape, for adding and moving shapes there, and shapes can be set down on
  each other's faces, brought in line, or put face to face. Reference points and guide
  lines can be added to line shapes up with, and distances and angles measured. Several
  shapes can be moved, turned and sized together, a shape can be repeated in a line,
  grid or circle that stays adjustable, and the point a shape turns about can be set.
  With the Edges tool, edges can be rounded or bevelled and shapes hollowed, open at the
  faces picked; the sizes stay adjustable. A shape can be split at a plane, stretched,
  and grown or shrunk, and its triangles reduced. Holes, pockets and bosses can be
  deleted by their faces. One shape can be punched through another, and an adapter can
  join two. Sketches can be drawn on the plate or the workplane with lines, arcs, circles,
  rectangles, polygons and smooth curves, with typed sizes, and trimmed; lengths,
  angles and radii can be fixed, and lines or circles kept equal. A
  photo can be put under a sketch to draw over, or its dark parts traced into lines. SVG and
  DXF drawings open as sketches, with DXF ellipses, splines and blocks and SVG `use`. Files named after `--design` open in the design. A sketch
  can be pulled up into a solid, turned about a line, led along a path or stretched on
  through other sketches, and the solid follows later changes to it. The Parts card
  adds threads, screws and nuts, holes for inserts and magnets, a box with a lid that
  snaps, latches or takes a gasket, a hinge, a cable chain, gears, worms and pulleys, all
  with adjustable measurements. It also has Gridfinity bins and baseplates, rows and rings
  of holes, pattern plates, fan grilles and ducts, text in a line or around a circle, name
  tags, springs, vases and cookie cutters. A mold in two halves can be made around a
  shape. A design can have several plates, shown one at a time by the tabs above the view;
  shapes can be moved between them and arranged, on more plates when one is full, and all
  plates sent to Prepare together. With the Paint tool faces and whole shapes are given
  colours, which 3MF files carry with filament numbers for multi-colour printing, and OBJ
  files too; when joining shapes for export, different colours stay apart. A print check goes through the design layer by layer for
  thin walls, overhangs and parts that start in the air, and shows each place; gaps between
  shapes can be measured, a rib put under a face that hangs over, and volume, mass and
  filament length read off. The view can be turned to look from below. Shapes can be wrapped in a hull, grouped, with holes cut out, intersected,
  merged and mirrored, or kept together as a bundle without being joined. The Objects
  card shows them as a tree, with buttons to hide and lock, and its rows can be dragged.
  Every step can be undone, and the Edit menu says what it was. The design is saved in
  the project, and New, Open and closing ask about unsaved changes to it. A project with
  a design has format version 3; other projects are written as before. "Send to Prepare"
  puts the solids on the plate, and sending again replaces them but keeps their print
  settings; "Slice plate" also slices. STL, OBJ, 3MF and STEP files opened or dropped on
  the Design page become shapes, and the design can be exported in the same formats. Its
  outline from above can be saved as SVG or DXF with true arcs and circles, and the view as
  an SVG line drawing or a PNG picture. A drawing at true size, with
  three views, hidden edges, sizes and a hole table, can be saved as PDF or SVG. A mesh with
  few faces can be made exact, so that it can be rounded and hollowed. Notes can be pinned
  to shapes and places. Lengths can be shown and typed in inches, with decimals or
  fractions, and a turned shape can be moved and turned along its own axes.
  Ctrl+K finds any command by name; there its keys can be changed, and a star puts it
  beside the menus. Shapes can be saved under My shapes and added to any design. Earlier
  states can be looked at, exported and gone on from. Aids in the view can be hidden step
  by step, and the panels too, for more room (F11) or to show the design (F5).
  `--design` opens the program on it, and `--design-fixture box` or `bracket` with a
  demo in it, also for `--screenshot`; adding `--preview` slices the demo. The program still starts on Prepare.
- A manual for designing, slicing and printing parts, `docs/howtos/DESIGN_MANUAL.md`, with eight
  worked examples and screenshots, also as a PDF, `docs/howtos/pdf/DESIGN_MANUAL.pdf`.
- Dependency policy checks in CI: `deny.toml` and a `cargo deny check` job covering
  advisories, licences, bans and sources, and a `cargo-machete` step that fails on an
  unused dependency.

### Changed

- The design manual and its screenshots now live under `docs/howtos/`, its PDF in
  `docs/howtos/pdf/`, and the PDF is rebuilt from the manual with pandoc.
- The Design tab's Properties card is about a third shorter: X, Y and Z of the position,
  the size, the rotation, the pivot and an array's steps share a row, each with its letter
  in the colour of its axis. In a narrow panel they go on below each other.
- Large models answer how big they are and where they stand at once: every mesh keeps the
  box around it instead of going through all its triangles again.

### Fixed

- Grouping, ungrouping and merging shapes in the Design tab keep what Prepare had set on
  them: settings, nozzle, height ranges and modifiers. An ungrouped shape takes over what
  was set on its group, without the ranges and modifiers that don't touch it. Where two shapes differ, the first one's are used and the
  status bar says so.
- DXF outlines that were smoothed in the drawing program are read without the frame of
  points they were made from, and shapes in SVG files can be sized in percent. Drawings
  whose blocks or `use` copies would take minutes to go through are refused with a reason.
- Nothing can be added beside a design that could not be read until a new one is started;
  it was left out of the saved project.
- Keys no longer change the project behind the "Save changes?" question.
- Small solid areas are printed wherever they are on a layer, such as the floor of a pocket
  in the middle of a plate. When the nozzle was farther from such an area than the area is
  wide, its lines were left out, and the pocket had no floor.
- Closing the window with unsaved changes can be done without saving. The button for it
  closed nothing and the question came back; it now reads "Quit without saving".
- Closing a minimised or covered window asks about unsaved changes instead of losing them.
- Separate parts on a plate are finished one by one on each layer. The nozzle went round
  all of them once for each kind of line, and each crossing could leave a string.
- Tree supports hold up sloping undersides, such as the bottom of a ball, where there were
  none, also steep ones inside a support enforcer, and every overhang where several are
  above each other. Branches stand on slopes of the model instead of ending in the air, and
  joined branches stay slim, so they take less plastic. Large flat overhangs slice much
  faster with them.
- Picking a tool on the Design tab no longer counts as an unsaved change.
- The Edges tool now picks visible edges anywhere in the view, not only near its middle.
- The README licence link now opens the project's `LICENSE` file.

## [0.0.1-alpha.6] - 2026-12-24

### Fixed

- The Close and Maximise/Restore buttons on the enlarged camera window now respond to
  clicks; the title bar's own double-click area no longer sits over them.
- Release builds can produce the Windows MSI package: the repository now has the WiX
  installer source that packaging needs. Installing a newer alpha replaces the older one.

## [0.0.1-alpha.5] - 2026-12-18

### Added

- GitHub release builds now include Debian, RPM, and Windows MSI packages alongside
  the platform archives.

## [0.0.1-alpha.4] - 2026-12-18

### Added

- Added GitHub Actions for cross-platform checks, dependency auditing, and tagged
  Linux, macOS arm64, and Windows release archives.

## [0.0.1-alpha.3] - 2026-12-18

### Security

- Updated `serde_json` to 1.0.157 and `url` to 2.5.9, resolving the reported RustSec vulnerabilities.

## [0.0.1-alpha.2] - 2026-12-18

### Fixed

- Native window closing now confirms unsaved project changes before exiting.
- Printer device changes now participate in the project's unsaved-change fingerprint.

### Performance

- Cached projected and shaded model faces between unchanged frames.
- Reused transformed plate triangles for Face-tool hover picking.

## [0.0.1-alpha.1] - 2026-12-15

First public version, published as GcodeCraft. Version numbering restarts here; the
entries below it record earlier pre-release development (internal numbers 0.0.1 to 0.0.12).

### Changed

- Renamed the application from PrintCraft to GcodeCraft: the binary is `gcodecraft`,
  projects use the `.gcodecraft` extension (format `gcodecraft-project`), preset exports
  use the `gcodecraft_presets` key, and settings live in a `gcodecraft` folder
  (Linux `~/.config/gcodecraft/`). Files and settings saved under the old name are not
  read.
- CI uses `actions/checkout@v7` and `actions/upload-artifact@v7` (Node 24), clearing
  GitHub's Node 20 warnings.

### Fixed

- On narrow windows (below about 1140 points of 3D view) nothing overlaps any more: the
  model toolbar spans the top of the view and wraps onto a second row, the plate tabs
  sit under it and wrap, the printer box goes below them, the Move / Scale / Rotate
  strip moves under the view buttons, and the mouse hint wraps to stop short of the
  Slice plate / Send print buttons. Wide windows look as before.
- The command line's help and its unknown-filament message list ASA too.

## [0.0.12] - 2026-11-19

### Added

- Multiple plates (gap plan task M7.2). Tabs under the model toolbar switch between
  plates; "+" adds one and "×" removes an empty one. Each plate has its own objects and
  is sliced, exported and sent on its own, keeping its slice while another is shown.
  Projects save every plate: plate 1 where older versions read it, the others in a new
  `more_plates` list (such files say format version 2, so an older GcodeCraft warns
  before dropping them); a one-plate project file is unchanged. Undo and redo cover the
  plate being worked on; switching plates starts the history again.

- Sequential printing (gap plan task M7.1). With Advanced on, "Sequential printing"
  under Special mode (off by default) prints one object at a time, each from bottom to
  top, shortest first. Between objects the nozzle lifts 2 mm above everything printed,
  moves across, and comes down on the next one, whose first layer prints as a first
  layer. Slicing is refused, with a message naming the objects, when they are closer
  than the printer's new "Head clearance radius" or more than one is taller than its
  "Gantry clearance height" (both in the printer editor, 20 mm by default, saved in
  projects). One-nozzle printers only. The command line has `--sequential`.

## [0.0.11] - 2026-11-19

### Fixed

- The app builds on macOS again: the macOS-only setting that keeps a check picture from
  taking focus used a path eframe no longer offers; it now uses winit directly.

### Changed

- Continuous integration on Linux, Windows and macOS (gap plan task M6.7): clippy,
  tests, a release build, and a check that the command line slices the XYZ cube on
  each. All three give the same G-code, byte for byte (1,512,732 bytes for the cube).
  The window opens and draws on all three (on Windows through Mesa's software OpenGL,
  as GitHub's Windows machines have no OpenGL 2). The pretend USB printer test doesn't
  run on macOS, whose pseudo terminals refuse the serial speed call.

- The project builds with the stable Rust toolchain (`rust-toolchain.toml`); seven
  remainder checks use `is_multiple_of`, as stable clippy asks. G-code is unchanged.

### Added

- Filament library and your own presets (gap plan task M6.6). ASA joins the built-in
  filaments (PLA, PETG, ABS, TPU). "Save as preset…" under the filament or process list
  keeps the current filament or process settings under a name; they show in the same
  lists, "Delete preset" removes one, and "Import…" / "Export…" move them as a JSON
  file. They are kept in `presets.json` in the settings folder.

- Duet / RepRapFirmware (gap plan task M6.5). The printer page connects to a Duet board,
  standalone (its `rr_` requests) or run by a Raspberry Pi (the `/machine` API), with the
  board's password in "Password or API key" ("reprap" when empty; never saved): upload
  and print, live status (temperatures, progress, times, layers, fan, speed), controls,
  pause, resume and stop, the file list and printing from it, and cancelling one object
  of a labelled print (M486). "Find printers on Wi-Fi" and typed addresses recognise
  Duet boards. Tested against a pretend Duet in both set-ups, not yet a real board.

- OctoPrint (gap plan task M6.4). The printer page connects to an OctoPrint server with
  its API key, typed in the box now called "Password or API key" (never saved): upload
  and print, live status (temperatures, progress, times, file), temperatures, fan,
  speed, jog and home, pause, resume and stop, the file list (every folder) and printing
  from it, and the OctoPi camera stream. "Find printers on Wi-Fi" and typed addresses
  recognise OctoPrint servers on port 80. A wrong key is reported. Tested against a
  pretend OctoPrint server, not yet a real one.

- Binary G-code (gap plan task M6.3). "Binary G-code (.bgcode)" in the printer editor
  (off by default, so files are unchanged) makes Export save Prusa's binary format,
  and printing through PrusaLink upload it as `.bgcode`; other connections still get
  plain G-code, and X3G printers never use it. The G-code is packed with MeatPack
  (keeping comments) and compressed with heatshrink 12/4, in CRC32-checked blocks, with
  the thumbnails and the job's details (printer, time, filament, settings) in blocks of
  their own. Written from the published specification. The ORBIT model's file goes from
  23.4 MB to 8.9 MB (5.4 MB with arc fitting). The command line writes it for an output
  name ending in `.bgcode`. Checked with a decoder written from the same
  specification; not yet tried on a Prusa printer.

- Arc fitting (gap plan task M6.2). With Advanced on, "Arc fitting" under Special mode
  (off by default, so files are unchanged) writes runs of short lines that lie on a
  circle as G2/G3 arcs: every point within 0.01 mm of the arc, every segment's middle
  within 0.05 mm. Round parts print smoother and files get smaller (ORBIT: 23.2 MB to
  13.0 MB) with the same time and filament estimate. Not used for X3G printers, the
  spiral vase wall or fuzzy top. Klipper needs `[gcode_arcs]` in its config. The
  command line has `--arc-fitting`.

- Object labels (gap plan task M6.1). With Advanced on, "Label objects" under Special
  mode (off by default, so files are unchanged) names each object in the G-code: Klipper
  gets `EXCLUDE_OBJECT_DEFINE` lines with each object's centre and outline, and
  `EXCLUDE_OBJECT_START`/`END` around the object on every layer; Marlin and Prusa
  firmware get M486. Each layer prints object by object, and a tool change is never
  inside an object's block. X3G files get no labels. The command line has
  `--label-objects`, and names objects by their file name.
- Cancel object on Klipper printers (Moonraker). The printer page lists the objects of
  a labelled print, with "Cancel object" for each (it asks first); cancelled ones are
  struck through. PrusaLink offers no cancel-object call, so Prusa printers use their
  own Cancel object menu, which reads the M486 labels.

## [0.0.10] - 2026-11-18

### Changed

- Variable-width walls (gap plan task M5.7) are finished, still experimental and off
  by default until tested on prints. A space between walls too thin for a centre
  line is now filled by widening the walls beside it, and where walls stop because a
  part gets too thin, their ends now run on into the centre line that takes over, so
  no notch is left. Wall depth is measured exactly across each part. Measured on test
  shapes, the walls now cover 99 % of a tapering wedge, 97 % of a 1 mm strip and 95 %
  of a tooth shape (normal walls with gap fill: 85 %, 96 % and 82 %). On the ORBIT
  model some gear tooth tips still keep a small gap. Slicing ORBIT with it on takes
  7.4 s (1.5 s without).

### Added

- Variable-width walls, experimental (gap plan task M5.7, partly done). With Advanced
  on, "Variable-width walls" under Walls and surfaces (off by default): walls follow
  the shape where they fit, and where a part is too thin for them one line runs down
  its middle, as wide as the space (half to one and a half line widths), in place of
  gap fill. A tapering fin prints as walls that merge into a narrowing centre line
  instead of overlapping walls. Not yet as good as Arachne: spaces under half a line
  width between walls are left empty (Arachne widens the walls beside them), and
  where walls hand over to a centre line there can be a small notch; on gear teeth
  this leaves small gaps. On the command line, `--variable-walls`. Slicing takes
  longer with it on (about 4x on the ORBIT model).
- Tree supports (gap plan task M5.6). Support > Style now offers Tree: from each
  overhang a thin branch grows down, leaning (at most 40 degrees) towards its
  neighbours and joining them, keeping the XY gap clear of the model, thickening from
  the tip diameter (0.8 mm) to the branch diameter (2 mm, both Advanced) and standing
  on the plate or the model. Each branch is printed as filled circles. They use less
  plastic than grid supports (2.71 m against 2.87 m on the bridge and overhang test)
  but take longer to print (1 h 32 min against 1 h 6 min there), for the many small
  rings. On the command line, `--tree-supports`.
- Support settings (gap plan task M5.5). With supports on and Advanced on, the
  Support section has Top Z gap (Auto: one layer, as before), Bottom Z gap (0 mm),
  XY gap (1 mm), Line spacing (2 mm) and Interface layers (0). Interface layers are
  laid one line width apart, across the normal support lines, at the top of each
  support, for a cleaner underside. The XY gap and line spacing go in 1 mm steps.
  The defaults keep supports exactly as they were.
- Top and solid patterns (gap plan task M5.4). With Advanced on, "Top surface
  pattern" and "Solid infill pattern" under Walls and surfaces choose how the visible
  top and the other solid layers (bottoms, skins) are filled: Lines (as before, the
  default), Monotonic (the same lines always laid in order across, for an even
  sheen) or Concentric (loops following the edge, working inwards; rings round holes
  stop where they meet, and the middle is finished with short lines). On the command
  line, `--top-pattern` and `--solid-pattern`.
- Lightning infill (gap plan task M5.3). Infill pattern now offers Lightning: thin
  branches only under top surfaces, reaching out to the walls, and hollow elsewhere.
  It uses much less plastic (43 % less than Grid on the XYZ test cube) for parts that
  only need to look right. The branches run straight to the nearest wall rather than
  merging into large trees. On the command line, `--infill-pattern lightning`.
- Honeycomb, cubic and adaptive cubic infill (gap plan task M5.2). Honeycomb lays
  zigzag lines that form hexagons, lined up from layer to layer into upright tubes.
  Cubic lays three sets of lines 60 degrees apart that slide with height, building a
  lattice of cubes standing on a corner. Adaptive cubic is cubic at half the density
  deep inside a part (more than 4 mm from its walls, top and bottom). On the command
  line: `--infill-pattern honeycomb`, `cubic` or `adaptive-cubic`.
- Gyroid infill (gap plan task M5.1). Infill pattern now offers Gyroid: waving lines
  that follow a gyroid surface, turning from layer to layer, about equally strong in
  every direction with no crossings within a layer. Its lines are as long, for the
  same density, as Grid's. On the command line, `--infill-pattern gyroid`.

## [0.0.9] - 2026-11-18

### Added

- Variable layer height (gap plan task M4.6). With Advanced on, "Variable layer
  height" under Layer height gives thinner layers where surfaces slope gently (domes,
  chamfers) and thicker ones where walls are steep, from half to one and a half times
  the layer height. "Variable layer quality" sets how thin they get, and "Variable
  layer smoothing" how far (mm) thin layers spread so heights change gradually. One
  profile is worked out from every part on the plate, so all parts share their layers
  (two-nozzle tool changes and the prime tower are unchanged); the top layer still
  ends exactly at the top of the print. Preview > Colour by > Layer height shows it.
- Support blockers and enforcers (gap plan task M4.5). "Add modifier..." now also
  offers a support blocker (drawn red: no supports for overhangs inside it) and a
  support enforcer (drawn green: every surface facing down inside it is supported,
  even with supports off). They are placed like other modifiers and saved in the
  project. Faces that reach down to the plate are still never supported, enforcer or
  not.
- Modifier volumes (gap plan task M4.4). "Add modifier..." under Modifiers in
  "Settings for this object" adds a box, cylinder or sphere round the middle of the
  part, half its size; its shape, size and place can be changed (Move X and Y from the
  middle of the part, Bottom at above the plate). Inside it the part's infill density
  and pattern can differ; 100 % there is laid as solid infill. Modifiers show as
  see-through blue volumes over their parts. Projects save them; split parts keep them
  and so does the lower part of a cut. The object list badge counts them. Walls and
  other settings don't change inside a modifier yet, a modifier doesn't turn with its
  part, and imported meshes can't be used as modifiers yet.
- Height ranges (gap plan task M4.3). Under "Height ranges" in "Settings for this
  object", "Add height range" gives a part different settings between two heights
  (measured from the part's bottom, above a raft if there is one), for example denser
  infill near the top. A range starts over the top quarter of the part; its heights
  and settings can be changed, and each setting starts at the part's own value. Where
  ranges overlap, the lower one in the list wins. Layers whose middle lies in a range
  use its settings. Projects save the ranges; a split part keeps them, and after a cut
  the lower part keeps them (the upper part is turned over, so it doesn't). The object
  list badge counts ranges too.
- Per-object settings panel (gap plan task M4.2). On the Objects tab, "Settings for
  this object" lists the settings the selected part has of its own, by section, each
  with an x button that puts it back on the plate's value. "Add a setting..." gives the
  part one more, starting at the plate's value. Parts with settings of their own show
  a "2 settings" style badge in the object list.
- Per-object settings, the model underneath (gap plan task M4.1). A part can override
  some of the plate's print settings: walls, top and bottom layers, infill density,
  pattern and overlap, ironing, fuzzy skin, and elephant-foot and hole compensation.
  Parts with overrides are sliced with their own settings; the skirt, brim, raft and
  supports still come from the whole plate. Projects save a part's overrides (parts
  without any are written as before). A cut or split part keeps its overrides.

### Fixed

- The window no longer stops responding while a file dialog is open (opening a
  model or project, saving a project, exporting G-code), so the desktop no longer
  offers to force-quit GcodeCraft. "Save" in the "Save changes?" prompt on a project
  that was never saved now carries on with the New or Open once it is saved.

## [0.0.8] - 2026-11-18

### Added

- Split to objects (gap plan task M3.6): a Split button in the Selected object card
  makes each separate piece of a part an object of its own, left where it stood (a
  print-in-place model's gears, for example). The inside wall of a hollow stays with
  the piece around it. Undo puts the part back together.
- Planar cut (gap plan task M3.5). The Selected object card on the Objects tab has a
  "Cut at" row: a height, which parts to keep (both, lower or upper) and a Cut button.
  While the mouse is over the row, an orange plane shows where the cut goes. The part
  is cut across at that height and each cut is closed with a flat face (holes in it
  included), so both parts stay solid. The upper part is turned over so its cut face
  sits on the plate. The parts take the part's turn and scale with them and can be
  undone in one step.
- Mesh repair on import (gap plan task M3.4). Models opened in the app or sliced from
  the command line are checked: points less than 0.0001 mm apart are merged, faces
  collapsed to a line or point are removed, faces turned the wrong way round are
  turned back (so neighbours agree, and closed parts face outwards), and simple holes
  are closed with a fan of faces. The status bar says what was fixed, for example
  "Repaired part: flipped 2 faces, closed 1 hole". A clean model is left exactly as it
  was, so its G-code doesn't change.
- Lay flat on a picked face (gap plan task M3.3): a Face tool (F) in the tool strip.
  Hovering a part highlights the flat face under the mouse in orange; a click turns the
  part so that face sits on the plate. "Lay flat" (the biggest face) now also allows
  for a part's X/Y/Z scale.
- Separate X, Y and Z scale (gap plan task M3.2). On the Objects tab, unticking Lock
  beside Scale shows a field per axis; with Lock ticked (the default) the slider scales
  all three together, keeping their proportions. The axes are the model's own, before
  it is turned, so turning a stretched part keeps its shape. Projects save the three
  figures; older projects load their one figure on every axis, and new files still write
  it for older versions.
- Undo and redo (gap plan task M3.1): an Edit menu beside File, Ctrl+Z, and Ctrl+Y or
  Ctrl+Shift+Z. Every change to the plate (adding, deleting, moving, turning, scaling,
  arranging parts) and to the settings, printer, filament, two-nozzle choices and
  colour changes or pauses can be undone, up to 100 steps. A whole drag, or a value
  typed into a field, is one step. New and Open start a new history. Parts' shapes are
  shared between steps, so the history stays small.

## [0.0.7] - 2026-11-18

### Added

- Progress for the printer's screen (gap plan task M2.6): on Marlin and Prusa firmware
  printers every layer gets `M73 P<percent> R<minutes left>`, by time, ending with
  `M73 P100 R0`. Klipper printers (which work out their own) and X3G files are
  unchanged; the X3G translator now skips `M73` lines instead of refusing them.
  (c70b493)
- Preview colouring and times (gap plan task M2.5). "Colour by" in the preview's Show
  box replaces "Colour by nozzle": line type, nozzle, speed, line width, layer height,
  fan or temperature, the value modes on a blue-to-red scale with a scale bar. Each line
  type shows its print time, with Travel and "Heating, purge, changes" rows; together
  they add up to the print time. The values are the ones the G-code is written with.
  (dc20ae3)
- Colour change and pause at a layer (gap plan task M2.4). In the preview, "+ Colour
  change here" and "+ Pause here" add an `M600`, or a pause (`PAUSE` on Klipper,
  `M601` otherwise), before the layer the slider shows. They are marked on the slider,
  listed with remove buttons, saved in the project by height, and need no new slice.
  Not offered on MakerBot / Sailfish printers. (22a14f8)
- Placeholders in custom G-code (gap plan task M2.3): `{bed_temp}`, `{nozzle_temp}`,
  `{layer_num}`, `{layer_z}`, the print's bounds, `{tool}`/`{next_tool}` and more (26 in
  all; hover the note in the editor for the list), `{name-1}`-style offsets, and
  `{if ...}`/`{else}`/`{endif}`. A mistake (an unknown name, an unclosed `{if}`) stops
  the slice with a message naming the box and the tag. "Insert default" for Start now
  writes the temperatures as placeholders, so the text follows the filament. (9dc9ab2)
- Custom G-code per printer (gap plan task M2.2), in the printer editor under
  "Custom G-code": a start block that replaces GcodeCraft's heating, homing and purge;
  an end block that replaces its end sequence; and blocks added before every layer
  change and at every tool change. All are empty by default, which leaves the G-code
  unchanged, and are saved with the printer in projects. An "Insert default"
  button beside each box adds GcodeCraft's own G-code for that place to edit: the
  built-in start, an end that turns the heaters off before lifting, and comments
  describing what GcodeCraft writes at layer and tool changes. (e74a5a0, 463f38f)

### Changed

- Print settings are described once, in `src/settings_registry.rs` (gap plan task
  M2.1): key, label, hint, group, simple or Advanced, range and step, and when a row
  shows. The settings panel (`src/app/settings_ui.rs`) and the project file's settings
  are generated from it. The panel, project files and G-code are unchanged, except
  that the Fuzzy top and Avoid crossing walls checkboxes now line up with the others,
  and a row's hint now also shows when hovering its field, not only its label.
  (390c9cb, 0daf7e8, 9f33fe4, bffec56, 929f0ea, 0ed3e1b, c12b8f0)

## [0.0.6] - 2026-11-18

### Added

- Speeds per kind of line (gap plan task M1.1). With Advanced on, the Speed section has
  outer wall, inner wall, sparse infill, solid infill, top surface and support speeds.
  Each is "Auto" until set: Auto follows the print speed (outer walls at half of it), as
  before, so existing settings print exactly as they did. A speed you set is saved in
  the project and kept when you pick a quality preset. (dd572bd)
- Accelerations (gap plan task M1.2). The printer editor has the printer's own
  acceleration (presets filled in, estimated). With Advanced on, the Speed section has
  outer wall, infill, travel and first layer accelerations, each "Auto" until set. Set
  ones are written as `M204 P`/`M204 T` (Marlin, Prusa) or `SET_VELOCITY_LIMIT ACCEL=`
  (Klipper), only when the value changes; nothing is written while all are on Auto, and
  never for X3G printers. (3368c7e)
- Bridge detection (gap plan task M1.3). An area of a layer with nothing under it, but
  with solid model on both sides, is filled with solid "Bridge" lines across the
  shortest anchored span, reaching 2 mm onto the supported area. One-sided overhangs are
  left as before. Bridges have their own colour in the preview. Models without such
  areas slice exactly as before; the XYZ calibration cube changes on the layer above its
  engraved letters. (d4509bf)
- Bridge speed, flow and fan (gap plan task M1.4). Bridges print at their own speed
  (a new "Bridge" row in the Advanced speeds; Auto is half the print speed), with
  "Bridge flow" (95 %) and "Bridge fan" (100 %) in Cooling and travel. The fan switches
  for bridges and back only when the bridge fan differs from the filament's fan.
  (83a9371)
- Gap fill (gap plan task M1.5). Where a shape is too narrow for its next wall or for
  infill, one line runs down the middle of the space left, as wide as the space, so
  thin walls and slots are no longer left hollow. Walls too thin for even one wall loop
  get a gap-fill line too. Models without such spaces slice exactly as before.
  (57e1f7b)
- Avoid crossing walls (gap plan task M1.6), in Advanced, off by default. A travel that
  would leave the part and come back (across a slot, a bay or a hole) goes round along
  the inside of the outer wall instead, and isn't retracted. Travels that must leave
  the part, or whose detour is over twice as long, are made as before. On the ORBIT
  fixture this cuts retractions by 63 %. With it off, the G-code is unchanged. (a4c19c5)
- Calibration settings (gap plan task M1.7): a flow ratio per filament (in
  "Temperatures and cooling"), and in Advanced, infill/wall overlap, elephant-foot
  compensation (first layer drawn in, not with a raft) and hole compensation (holes made
  larger). They are saved in projects, and at their defaults the G-code is unchanged.
  (f30b66f)
- A bridge and overhang test part, `assets/models/bridge-overhang-test.stl` (made for
  GcodeCraft, described in the .txt beside it): bridges of 10-40 mm over pillars, and
  overhang wedges at 30-70 degrees with a flat shelf on top. For checking M1 on a printer.
  `bridge-overhang-test.gcodecraft` beside it is a ready-to-run project with the test's
  settings (supports off, avoid crossing walls on, Ender-3 V3 KE preset, retraction
  raised to 1.2 mm after the first test print strung between the pieces).
  (5c26315, 59bab3e, 8f1b7e5, c4af139)
- `docs/PCGAP.md`, a gap analysis against PrusaSlicer and Simplify3D, and
  `docs/PCGAPPLAN.md`, a plan of milestones M1-M7 to close the gaps; M1 (print quality)
  is done. (f0d277f, 8b5a28c)

### Changed

- The time estimate now times every line with the printer's acceleration and corner
  speeds (new `motion.rs`) instead of adding a flat 15 %. With default settings the
  G-code is unchanged except the "; estimated time" comment (for example a 20 mm cube:
  19.9 min before, 19.7 min now; a 12 mm cylinder: 17.3 min before, 16.3 min now).
  (3368c7e)

### Fixed

- Shrunk loops (walls and infill areas of thin features) could get small spikes near
  corners, from outline points in the middle of a straight edge. Those points are now
  dropped before offsetting: the same shapes with fewer points per loop. Seams can move
  slightly. (c321fa2)
- Clippy's field_reassign_with_default warnings in the device page tests. (bbf5215)

## [0.0.5] - 2026-11-18

### Added

- Printing to MakerBot / Sailfish printers over USB. The plate is translated to X3G and
  recorded onto the SD card where the firmware allows, otherwise streamed. Stock
  Sailfish can't record, so it streams. Also:
  * pause, resume and stop (the queue is emptied and the heaters switched off);
  * nozzle and bed temperatures, the part fan, jog and home;
  * the SD card's file list, and printing a file from it.

  Not yet confirmed on a real printer. (fe2826b)
- Two-nozzle printing, for two nozzles on one carriage (Creator Pro, Replicator Dual).
  A printer's "Nozzles" setting (the Creator Pro preset has 2) shows:
  * a nozzle choice for each part;
  * the support nozzle;
  * a second filament;
  * Ditto printing.

  Each layer prints one nozzle's paths, then the other's, with a retract-switch-prime
  tool change. The second nozzle is heated, purged and switched off with the first. X3G
  files carry the tool changes. One-nozzle printers get the same G-code as before. (fe2826b)

- Retraction settings in the printer profile:
  * "Retract on travels over" (the travel length that retracts; 2 mm as before);
  * "Retract on layer change";
  * "Wipe" (retract while moving back along the line just printed).

  The defaults keep the G-code exactly as before. (fe2826b)
- Anti-ooze for two nozzles. The nozzle being set aside is pulled back by a
  "Tool-change retraction" (8 mm), dropped to a standby temperature ("Standby drop",
  15 °C below printing), then heated back and primed by the same amount before it prints
  again. The second nozzle is also set aside after its start-up purge. (fe2826b)
- A prime tower for two-nozzle prints ("Prime tower" under Two nozzles, on by
  default): a 12 mm square near the back-right corner. The incoming nozzle primes on it
  after each tool change, up to the last layer with a change. Its position can be set
  ("Tower position", mm from the front-left corner). It must stand on the plate and clear
  of parts. (fe2826b)
- An ooze shield for two-nozzle prints ("Ooze shield" under Two nozzles, off by
  default). It is a one-line wall a set distance (3 mm) outside everything the print lays
  down, skirt, brim and raft included, for the idle nozzle to wipe on.
  * It is the same on every layer, so it never overhangs, and is built up to the last
    layer with a tool change.
  * Each layer prints it first, with the nozzle already selected, so it adds no tool
    changes.
  * A shield that would run off the plate, or a prime tower inside it, is refused after
    slicing. (fe2826b)

- Two-nozzle prints show filament, weight and cost for each nozzle, worked out with
  each nozzle's own filament. The preview can colour paths by nozzle, and shows the Ditto
  copy dimmed beside the part. (fe2826b)
- The printer editor scrolls within the space above the Move / Scale / Rotate buttons,
  instead of running under them now that it has more rows. (fe2826b)
- On X3G printers the export button and File menu item say "Export X3G". On two-nozzle
  printers the filament chips say which nozzle each filament is in. (fe2826b)
- Ditto checks:
  * The job as sliced, skirt, brim and raft included, must be narrower than the nozzle
    spacing less 3 mm, so the two copies can't print into each other. A job that isn't
    shows why, and can't be sent or exported.
  * A copy that would print off the plate is refused.
  * The spacing is a printer setting ("Nozzle spacing", 33 mm by default for the Creator
    Pro family). (fe2826b)

- AGENTS.md and AGENTS-LANGUAGE.md in the app folder, copied from the ragent project.
  (159e565)

### Changed

- The README lists the new two-nozzle and retraction features and links makerbot.md,
  BUILDSTATS.md and the AGENTS files. (76c848e)
- Two-nozzle printers have a primary nozzle: a "Primary nozzle" setting in the printer
  editor, right (T0) by default, the firmware's tool 0. New parts, supports, the skirt and one-nozzle prints use
  it, and it has the main filament ("01"). The other nozzle is heated only when something
  uses it. Changing the primary moves the parts and supports that were on the old one. (fe2826b)
- The G-code header now says the plate size (`; plate: 227.0 x 148.0 mm`), which the X3G
  translator reads. (fe2826b)

## [0.0.4] - 2026-11-18

### Fixed
- X3G files, after a command-by-command comparison with GPX 2.6.8:
  * The part fan (`M106`/`M107`) now switches the board's "extra" output. Before, it
    switched the nozzle's heatsink fan, and turned it off at the start of every print.
  * Heat waits no longer give up after 10 minutes and print cold.
  * Homing X and Y runs at the same speed as GPX.
  * A move far shorter than one step can no longer ask for a step rate above the axis's
    limit. (0f27131)

### Added
- X3G export for MakerBot / Sailfish printers. The new "FlashForge Creator Pro
  (Sailfish)" preset, or the "MakerBot / Sailfish" printer setting, makes Export save an
  `.x3g` file for the printer's SD card. The command line does the same with
  `--output OUT.x3g --printer 11`.
  * The G-code is translated to MakerBot S3G commands: moves in motor steps from the
    bed's centre, heating and waits, homing, and progress on the printer's screen.
  * Steps per mm start from the Replicator 1 Dual family's values. Once the printer has
    been connected over USB, its own saved settings are used instead.
  * Single nozzle for now. Not yet printed on a real printer. (6c6f163)
- MakerBot-protocol (Sailfish) printers over USB, read-only. Under USB, choose the
  protocol "MakerBot / Sailfish" to connect to a FlashForge Creator Pro, early Creator
  Pro 2, Replicator or a clone. The app shows:
  * the firmware, with a "MakerBot protocol · Sailfish x.y" badge;
  * temperatures for both nozzles and the bed;
  * a print running from the printer's SD card.

  It reads the machine's settings from its EEPROM (steps per mm, axis lengths, nozzle
  count, Ditto printing) and saves a copy as `sailfish-eeprom.bin`. Every packet goes
  into `usb-serial.log` in hex, with its meaning. Nothing that moves, heats or writes is
  sent yet. Not yet confirmed on a real printer. (91f4d92)
- makerbot.md: the plan for X3G export, MakerBot/Sailfish printing, FlashForge printers
  and configurable dual extruders, with the protocol facts checked against the published
  sources. Dual-extruder printing itself is planned there, not yet built. (91f4d92)
- BUILDSTATS.md: build times, disk use, line coverage per module and test totals from a
  measured run. (2081fb6)
- The ORBIT print-in-place planetary gear model (by albioli on Thingiverse, CC BY-NC-ND)
  as a heavy test model in `assets/models`. (a9fc78f)

## [0.0.3] - 2026-11-18

### Added
- Repetier-Firmware printers over USB, recognised from their M115 name. The printer's
  screen shows print mode, the job name and progress (`M530`/`M531`/`M532`),
  temperatures are asked for while printing, and calibration uses `G32`. Not yet
  confirmed on a real printer. (b6c250b)
- A USB printer's page shows which protocol drives it: a "Repetier-Firmware v1" or
  "Repetier-Firmware v2" badge, or "Marlin-style protocol", and the activity log says so
  when the printer names its firmware. (b6c250b)
- USB connections record every line sent and received, with timings, in `usb-serial.log`
  in the settings folder's `logs` folder (the log before is kept as
  `usb-serial.previous.log`), so a misbehaving printer can be diagnosed. (b6c250b)
- A known network printer that has moved to a new address is found again: the saved
  address is tried first, then the local network is searched for a printer of the same
  kind and name, and the known list is updated. (b6c250b)
- `--connect` also takes a serial port (`/dev/ttyUSB0`, `COM3`) and connects over USB.
  (b6c250b)

### Changed
- Every USB printer is asked for its firmware (`M115`) after connecting, and more
  replies are understood: `ok 12`, `Resend: N12`, `rs:12`, `wait` (a lost `ok`),
  `busy:`, `start` (the board restarted, which ends a print) and `fatal:` (ends a
  print). (b6c250b)
- The repository tracks the reference pictures, investigation notes and project JSON
  files, and ignores lock files (except `Cargo.lock`) and agent session transcripts.
  (59038ce, 6536e3e, 03f769b, aeb17af)

## [0.0.2] - 2026-11-17

### Added
- Recent projects: the File menu lists the 5 projects opened or saved most recently,
  greys out ones that were moved or deleted, and has "Clear recent projects".
  (b80d8f9)
- Raft adhesion: 3 raft layers under the whole print, reaching 3 mm past it. Support
  columns that reach the bed stand on their own small raft ("Raft under support" in
  the Support section, on by default). (b80d8f9)
- Drawn icons for the Move, Scale and Rotate tools. (b80d8f9)
- More tests (146 in all), covering geometry, presets, saved printers, the slicing
  pipeline, Klipper status, USB parsing, camera frames, the 3D view, base64, recent
  projects and rafts. (5cb7ab4, b80d8f9)
- Tests run with cargo-nextest (`cargo nextest run`), configured in
  `.config/nextest.toml`, with a `ci` profile that retries once and writes JUnit.
  (5cb7ab4)
- Opening a project saved by a newer GcodeCraft warns that it may use features this
  version doesn't support, and that saving it here drops them.
- 3MF files in inches, centimetres, metres, feet or microns now load at the right size
  (the `unit` of the model was ignored before).
- Setting ranges are defined once and shared by the settings panel and the project
  loader.
- A project's "Save As" adds `.gcodecraft` to the name instead of replacing what follows
  a dot.

### Changed
- Version numbers start at 0.0.1; this is the first numbered release after it.
  (2421197, 73a26c8)
- The repository's root README shows how to build and run GcodeCraft. (3348e50)
- Every printer connection (Creality, Klipper, PrusaLink, USB) reports contact the same
  way: "Connected.", "Lost contact: …" or "Not connected: …", each problem once instead
  of on every retry.
- Dialogs have 10 px more room between their edges and the text.
- No printing move is slower than 15 mm/s, including speeds set in the settings; the
  speed fields now start at 15 mm/s.
- The window and the command-line slicer share one slicing pipeline, so the plate-fit
  check and line width can no longer differ between them.
- The X and Y rotate rings now turn a model about the world axes they are drawn around,
  also after the model has been turned about Z.
- Pressing the middle of the move handles moves the model freely instead of along X.
- Lay flat treats only faces in the same plane as one face, and settles ties the same
  way every time.
- Bed levelling before a print is placed after both the nozzle and the plate have
  heated, whichever comes last.
- Loading a project holds out-of-range values (for example a speed of 0 or a 1000 °C
  nozzle) to the allowed range.
- Saved files are flushed to disk before they replace the old file, and a failed save
  leaves no temporary file behind.
- The USB connection updates the window a few times a second instead of after every
  line from the printer.
- Slicing is faster: a 79,600-triangle model went from 0.39 s to 0.24 s.
- The printer page no longer copies the whole printer state, or the latest camera
  picture, on every frame.
- Long functions in the slicer, G-code writer, 3D view and screens are split into named
  steps; shared code (atomic saves, base64, bounding boxes, printer details in files,
  HTTP clients, object actions, layout widgets) lives in one place each.

### Fixed
- Crashes on a damaged project file, a 3MF file with non-English characters in an
  attribute, an empty polygon, and deleting or replacing a model during a drag.
- Models with NaN or infinite coordinates are rejected instead of making the slicer
  loop forever.
- An OBJ face with a bad corner is skipped instead of becoming a different triangle; a
  bad corner in a text STL drops only its own facet instead of shifting every later
  triangle.
- Filament position (E) is kept at full precision, so long prints no longer drift.
- A slice that was refused no longer triggers a "Start printing?" prompt later; New,
  Open and Clear plate stop a slice in progress.
- A model under the mouse is no longer picked from anywhere on screen because of one
  zero-area triangle.
- The rotate rings no longer draw a stray line when part of them is behind the camera.
- A Creality print start is no longer lost after a long upload, and the upload no longer
  causes a false "Connection lost".
- A PrusaLink upload no longer reuses a sign-in counter.
- Stopping a USB print can no longer replay old moves.
- Printers reachable only on a later address of their name (such as IPv4 behind an
  IPv6-first `localhost`) now connect.
- The printer search spinner stops if the search fails, and the Records tab shows a
  print once even when the printer also lists it.
- A comment mentioning `BED_MESH_CALIBRATE` no longer counts as already levelling;
  absurd temperatures or layer numbers in a file no longer overflow.
- Command line: the help lists the `aligned` seam; an option is no longer taken as the
  value of the one before it; the Digest sign-in scheme is matched in any case.

### Security
- The zip library used to read 3MF files is upgraded from 2.6 to 9.6, clearing six
  RustSec advisories (RUSTSEC-2026-0367, -0368, -0369, -0429, -0545 and -0548).
  GcodeCraft only reads entries by name and was not known to be affected. (73a26c8)
- A long PrusaLink password is no longer sent in plain text as an API key on the first
  request. The key is only tried when the printer offers no Digest sign-in.

## [0.0.1] - 2026-11-17

### Added
- First version of the GcodeCraft desktop slicer: STL, OBJ and 3MF import; move, scale,
  rotate, arrange and lay flat; quality presets, walls, infill patterns, supports,
  skirt and brim, ironing, fuzzy skin and vase mode; layer preview with estimates;
  G-code export with thumbnails.
- Printer connections: Creality network service, Klipper (Moonraker), PrusaLink and
  USB, with network search, known printers, live status, controls and camera view.
- Projects (`.gcodecraft`) that save the plate, settings and printer.
- Command-line slicing (`gcodecraft --slice`).

[Unreleased]: https://github.com/thawkins/GcodeCraft/compare/v0.0.10...HEAD
[0.0.10]: https://github.com/thawkins/GcodeCraft/compare/v0.0.9...v0.0.10
[0.0.9]: https://github.com/thawkins/GcodeCraft/compare/v0.0.8...v0.0.9
[0.0.8]: https://github.com/thawkins/GcodeCraft/compare/v0.0.7...v0.0.8
[0.0.7]: https://github.com/thawkins/GcodeCraft/compare/v0.0.6...v0.0.7
[0.0.6]: https://github.com/thawkins/GcodeCraft/compare/v0.0.5...v0.0.6
[0.0.5]: https://github.com/thawkins/GcodeCraft/compare/v0.0.4...v0.0.5
[0.0.4]: https://github.com/thawkins/GcodeCraft/compare/v0.0.3...v0.0.4
[0.0.3]: https://github.com/thawkins/GcodeCraft/compare/v0.0.2...v0.0.3
[0.0.2]: https://github.com/thawkins/GcodeCraft/compare/4a62057...v0.0.2
[0.0.1]: https://github.com/thawkins/GcodeCraft/commit/4a62057

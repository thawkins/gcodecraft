# GcodeCraft compared with PrusaSlicer's feature set

The person asked to match PrusaSlicer's features, as listed on prusa3d.com/p/prusaslicer.
That page answered the automated browser with a bot check ("Just a moment…", HTTP 403),
so it couldn't be read. Getting around such checks isn't appropriate. The list below is
PrusaSlicer's widely documented feature set from general public knowledge, not from that
page. If the page lists something not here, save it (or a screenshot) into `reference/`.

Status:
* **Yes**: GcodeCraft does it.
* **Simpler**: a smaller version of the same idea.
* **Not yet**: left out this round.

## Designing models (src/design/, src/app/design_ui.rs)

The Design tab is GcodeCraft's own. How it was built is in
[docs/DESIGN_TAB_PLAN.md](docs/DESIGN_TAB_PLAN.md).

| Feature | GcodeCraft |
|---|---|
| Basic shapes | **Yes (new)**: box, cylinder, cone, sphere, tube, torus, wedge, prism and pyramid, added with one click |
| Flat shapes | **Yes (new)**: rectangle or slot, circle, ellipse, line, triangle and polygon, each with a height; round or chamfered corners, an offset, and Keep original to make a wall along the edge |
| Move, size and turn | **Yes (new)**: handles in the view (M, S, R), or exact numbers on the Properties card, with X, Y and Z in a row, where X and Y can be locked together; also name, colour, hide, lock, duplicate and mirror |
| Holes and groups | **Yes (new)**: a shape marked as a hole (H) is cut out of the solids it is grouped with (G). Intersect keeps only what the shapes share; Merge makes one fixed shape; Ungroup (Ctrl+Shift+G) gives the parts back |
| Inches | **Yes (new)**: the Design tab's sizes, places, grid and typed numbers in mm, decimal inches or fractions such as 1 3/8; "20 mm" or "1/2 in" can be typed at any time |
| A shape's own axes | **Yes (new)**: hold J while dragging, or switch it on in the View card, to move and turn a turned shape along its own directions |
| Undo / redo | **Yes (new)**: the Design tab has its own steps, and the Edit menu names each one. "Look back" (Ctrl+H) goes through earlier states without changing anything, to export one or go on from it |
| Command search | **Yes (new)**: Ctrl+K finds every tool, shape and command by name. Its keys can be changed there, and a star puts it beside the menus |
| My shapes | **Yes (new)**: what is selected can be saved and added again to any design |
| A clearer view | **Yes (new)**: a Detail slider (`[` and `]`) hides notes, numbers, sizes, guides, axis arrows and the grid one after the other, and holding Q shows them all. F11 hides the panel, F5 everything but the shapes; Esc goes back |
| Import and export | **Yes (new)**: STL, OBJ, 3MF and STEP, the whole design or the selection. The outline from above can be saved as SVG or DXF with true arcs, and the view as SVG lines or a PNG picture. A 1:1 drawing (PDF or SVG on A4, A3, Letter or Tabloid) has front, top and right views, hidden edges, sizes and a hole table. Exported 3MF files carry names and colours; colours are not read back in |
| Send to Prepare, Slice plate | **Yes (new)**: puts each solid on the plate as an object. Sending again replaces it and keeps its own print settings |
| Snapping | **Yes (new)**: while moving or pulling a side, to the grid, the plate's middle, and other shapes' sides, inner walls and middles, with a dashed guide line; hold Alt to leave it out |
| Workplane | **Yes (new)**: work on the face of a shape (W), or on an upright plane, with an offset; new shapes stand on it and dragged ones slide along it |
| Set down on a face | **Yes (new)**: with the Face tool (F), click another shape's face to rest the selection on it, sloping or not; Shift sinks it in until its top is level. Clicking its own face lays that on the plate |
| Align | **Yes (new)**: bring selected shapes in line by their sides or middles; or, with the Align faces tool (A), put a face of one shape against a face of another, with an optional gap |
| Reference points and guide lines | **Yes (new)**: right-click a shape to mark a corner, an edge's or face's middle, or any place, or to add a line beside an edge; drag them or type their numbers; shapes snap to them |
| Measure | **Yes (new)**: the Measure tool (T) shows the distance, the width, depth and height, or the angle between points; it picks corners and edges |
| Moving several shapes, arrays, pivot | **Yes (new)**: selected shapes move, turn and size together, and the Properties card changes the place, turn, colour and common measurements of all of them; a shape can be repeated in a line, grid or circle whose count and spacing stay adjustable; the point a shape turns about can be dragged or typed |
| Cut, copy, paste and quick turns | **Yes (new)**: Ctrl+X, C and V, also between plates and projects; right-click to paste at a place or to turn by 45, 90 or 180 degrees |
| Bundles and the object list | **Yes (new)**: a bundle keeps shapes together without joining them; the Objects card shows bundles, groups and their parts, hides or locks each row, and rows can be dragged into another order |
| Rounded, bevelled edges and hollow shapes | **Yes (new)**: with the Edges tool (E), click edges and faces of a shape, then Fillet, Chamfer or Hollow; each keeps an adjustable size and can be removed. Not for imported models |
| Deleting faces | **Yes (new)**: pick the faces of a hole, pocket or boss with the Edges tool and press Delete to take it away |
| Splitting, stretching, offsetting, hull | **Yes (new)**: cut a shape at a plane and keep one or both sides, pull one end out, grow or shrink it, or wrap several shapes in one. Ungroup brings the original back. Offset is not for imported models |
| Punch, adapter, simplify | **Yes (new)**: cut one shape right through another, join two shapes one above the other by a piece from face to face (hollow between two pipes), or reduce the number of triangles within a tolerance |
| Drawing flat shapes | **Yes (new)**: with the Draw tool (D), drag out a rectangle, circle, ellipse, line, triangle or polygon on the plate or the workplane, as a solid or as a pocket. A pocket is cut out of the solid under it, down from its top. Shift makes sides equal, or steps a line by 45 degrees |
| Outline to sketch, to rectangle | **Yes (new)**: right-click shapes to make a sketch of their outline from above, or to put one flat rectangle as large as their box in their place |
| Fit, zoom keys and pointer place | **Yes (new)**: + and - zoom, "Fit to shapes" in the command search shows the whole selection or all shapes, and the lower left of the Design view has the pointer's X and Y on the plate or the workplane |
| Sketching | **Yes (new)**: with the Sketch tool (K), draw lines, arcs, circles, rectangles, polygons and smooth curves on the plate or the workplane; type exact sizes while drawing, drag points and trim lines; fix lengths, angles and radii, or keep lines and circles equal, and the rest follows. A photo (PNG, JPEG) can lie under the sketch, to draw over or to trace its dark parts into lines. SVG and DXF drawings open as sketches, with round parts kept as arcs; DXF ellipses, splines and blocks and SVG `use` are read too, and what is left out, such as writing, is named. Closed outlines and holes are found by themselves |
| Solids from sketches | **Yes (new)**: Extrude, Revolve, Sweep along a line in another sketch, Loft through several, or Hatch, which fills the outline with parallel lines. The height, angle and the sketch itself can be changed afterwards, and edges rounded |
| Reliefs from pictures | **Yes (new)**: a PNG or JPEG file, chosen with Image, opened or dropped, becomes a height map that is placed with a click, with smooth heights, or dithered with only two; width, heights, resolution and which side is high can be changed afterwards, and Intersect clips it to any shape |
| Screws, nuts and threads | **Yes (new)**: threaded rods, threaded holes, hex, socket and countersunk screws and nuts, in metric, UNC, UNF, G and NPT sizes, with an adjustable gap |
| Inserts and magnets | **Yes (new)**: holes for heat-set inserts and round magnets in the usual sizes |
| Lids, hinges, cable chain | **Yes (new)**: a box and a lid that snaps, latches or takes a gasket; a hinge and a cable chain that are printed in one go |
| Gears and pulleys | **Yes (new)**: gears in the standard modules, worms with their hollowed wheel, sprockets for 12 roller chains, and pulleys for GT2 belts, V-belts and rope, with an optional bearing seat; pulleys with simple teeth for 8 other belts, for mock-ups |
| Print check | **Yes (new)**: finds thin walls, overhangs, parts that start in the air, tall parts with a small foot, parts off the plate and shapes that don't close; a click opens the view at that height with the place in red. Overhangs can be hatched, seen from below too |
| Clearance and support rib | **Yes (new)**: the smallest gap between selected shapes, or where they collide; right-click a face that hangs over to put a rib under it |
| Volume, mass and filament | **Yes (new)**: for the selection and the whole design, as solid plastic |
| Several design plates | **Yes (new)**: tabs above the Design view, arranging over as many plates as needed, and "Send all plates" |
| Colour painting | **Yes (new)**: the Design tab's Paint tool colours faces and shapes; 3MF files carry the colours with filament numbers for other slicers. GcodeCraft's own slicer does not print painted faces yet |
| Text | **Yes (new)**: solid text in lines or around a circle, and name tags, in two fonts of its own or any installed font, with bold and italic. Letters that join or stack, as in Arabic or Thai, are not put together yet |
| Ready-made helpers | **Yes (new)**: Gridfinity bins and baseplates, hole patterns, pattern plates, fan grilles and ducts, springs, vases, cookie cutters, L- and U-brackets, and a mold around a shape |

## Preparing models

| Feature | GcodeCraft |
|---|---|
| STL import | Yes |
| OBJ import | **Yes (new)** |
| 3MF import (meshes, components, build transforms) | **Yes**. This includes Bambu Studio / Orca / PrusaSlicer project files that keep each object in its own part (`3D/Objects/object_1.model`, linked with the 3MF Production extension's `p:path`). Items marked not printable are skipped. Colours, settings and paint data inside 3MF are ignored. |
| STEP import | **Yes (new)**, in the Design tab |
| AMF import | Not yet |
| Selection marks and handles in the 3D view | **Yes (new)**. A selected model gets white corner brackets and its size above it. A tool strip on the left (Move M, Scale S, Rotate R) chooses the handles: red and green arrows move along X or Y; orange corner squares scale evenly (there is no separate X/Y/Z stretch); red, green and blue rings turn the model about X, Y or Z. There is no up/down arrow because models always rest on the plate. |
| Move, rotate, scale, arrange, duplicate | Yes |
| Scale X, Y and Z separately | **Yes (new)**: untick Lock beside Scale on the Objects tab; along the model's own axes. The corner handle still scales evenly |
| Undo / redo | **Yes (new)**: Edit menu, Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z; 100 steps of plate and settings changes; a drag or a typed value is one step |
| Lay on face | **Yes (new)**: the Face tool (F) highlights the flat face under the mouse in orange and lays the part on it with a click; "Lay flat" still puts the biggest flat face down |
| Mesh repair | **Yes (new)**: on import, merges points less than 0.0001 mm apart, removes collapsed faces, turns faces the right way out and closes simple holes; the status bar says what was fixed |
| Cut tool | **Yes (new)**: horizontal cut at a chosen height ("Cut at" on the Objects tab), keeping both parts, the lower or the upper; cut faces are closed and the upper part is turned onto its cut face |
| Split to objects | **Yes (new)**: Split in the Selected object card makes each separate piece its own object, where it stood |
| Per-object settings | **Yes (new)**: "Settings for this object" on the Objects tab, or "Print" on the Design tab's Properties card; a part can override walls, top and bottom layers, infill, ironing, fuzzy skin and size compensation; saved in the project; the object list marks parts that have any |
| Height range settings | **Yes (new)**: "Height ranges" in "Settings for this object": different per-object settings between two heights |
| Support blockers and enforcers | **Yes (new)**: from "Add modifier..." on a part; a blocker stops supports inside it, an enforcer supports every surface facing down inside it (even with supports off) |
| Modifier volumes | **Yes (new)**: box, cylinder or sphere per part ("Modifiers" in "Settings for this object") with its own infill density and pattern; 100 % is solid infill. Not yet: imported meshes, walls or other settings inside a modifier |
| Variable layer height | **Yes (new)**: one profile for the whole plate from surface slopes, with quality and smoothing settings (Advanced, Layer height); not per object |
| Sequential (one-at-a-time) printing | **Yes (new)**, off by default: "Sequential printing" under Special mode (Advanced). Each object prints from bottom to top before the next, shortest first. Between objects the nozzle lifts 2 mm above everything printed, moves across and comes down on the next one, whose first layer prints as a first layer (speed, fan off). Slicing is refused with a clear message when objects are closer than the printer's head clearance radius, or more than one is taller than its gantry clearance height (both in the printer editor, 20 mm by default). One-nozzle printers only. |
| Multiple plates | **Yes (new)**. Tabs under the model toolbar: "Plate 1", "Plate 2 (3)" (with its number of objects), "+" to add a plate and "×" to remove an empty one. Each plate has its own objects and is sliced, previewed, exported and sent on its own; switching keeps each plate's slice. Projects save every plate. Undo and redo cover the plate being worked on (switching plates starts the history again). |

## Projects (src/project.rs, src/app/project_ui.rs)

The **File** menu at the top left has New project, Open project…, Save project (Ctrl+S)
and Save project as… (Ctrl+Shift+S), plus Add model and Export G-code. A project file
(`.gcodecraft`, JSON) holds:
* every object on the plate: name, shape (stored in the file, so the original STL/3MF
  may move), position, rotation and scale
* the design on the Design tab, if there is one
* all process settings, the quality preset and the filament with its temperatures
* the printer profile with all its edited values (plate size, nozzle, retraction, purge,
  Klipper)
* the printer device in use (address or USB port, name, connection kind; never a
  password)

When a project opens, the plate and settings are restored straight away. The saved
printer is then looked for in the background: its USB port, or its network port. If it
answers it is connected and selected. If not, **no printer is selected and a "Printer not
found" alert** says which printer couldn't be located. A project without a printer leaves
none selected. New and Open ask "Save changes?" first when the plate has unsaved changes.
Projects can also be opened by dropping them on the window or naming them on the
command line, and the window title shows the project's name.
**Recent projects** (person's request, `src/recent.rs`): the File menu lists the 5
projects opened or saved most recently, newest first and numbered, so one click opens
them. Hovering shows the full path. A project that was moved or deleted is greyed out,
and is dropped from the list if opening it fails. "Clear recent projects" empties the
list. The list is kept in `recent_projects.json` in the settings folder, beside the saved
printers. Missing or unknown values in
a project file fall back to defaults, so older and newer files still open.

## Slicing

| Feature | GcodeCraft |
|---|---|
| Layer height, walls, top/bottom layers, infill density, speeds | Yes |
| Speeds per feature (outer/inner wall, sparse/solid infill, top surface, support) | **Yes (new)**, in Advanced; each "Auto" until set |
| Accelerations (outer wall, infill, travel, first layer) | **Yes (new)**, in Advanced; M204 or Klipper SET_VELOCITY_LIMIT, only when set. The time estimate models acceleration and corners |
| Quality presets | Yes (Fine / Standard / Draft). They now change only quality values, so your other choices stay |
| Infill patterns | **Simpler**: Lines, Grid, Triangles, and new Gyroid, Honeycomb, Cubic, Adaptive cubic and Lightning. Not offered: support cubic |
| Top and solid patterns | **Yes (new)**: Lines, Monotonic or Concentric, set apart for the visible top and for other solid layers (Advanced, Walls and surfaces) |
| Variable-width walls (Arachne) | **Yes (new, experimental, off by default)**: thin parts get a centre line as wide as the space, walls widen over spaces too thin for one and run on into centre lines; some gear tooth tips still keep a small gap |
| Seam position (nearest / aligned-rear / random) | **Yes (new)** |
| Seam and support painting | Not yet |
| Ironing of top surfaces | **Yes (new)**: 15 % flow, 15 mm/s, 0.2 mm spacing, topmost surface layers only |
| Fuzzy skin | **Yes (new)**: 0.3 mm wobble every 0.8 mm, outer walls, first layer excluded |
| Spiral vase mode | **Yes (new)**: one wall, solid bottom, continuous rising Z |
| Supports (grid) with overhang angle | Yes |
| Supports "on build plate only" | **Yes (new)** |
| Tree supports | **Yes (new)**: Support > Style: Tree; branches lean together and join, keep clear of the model; tip and branch diameter (Advanced) |
| Support gaps, spacing and interface | **Yes (new)**: top and bottom Z gap, XY gap and line spacing (1 mm steps), interface layers (Advanced, Support) |
| Skirt and brim | Yes |
| Raft | **Yes (new)**. Adhesion "Raft" puts 3 raft layers under the whole print, reaching 3 mm past it, with a 0.15 mm gap to the model. With supports on, support columns that reach the bed stand on their own small raft, even without the Raft option. A "Raft under support" switch in the Support section (on by default) turns this off. |
| Separate parts on one layer | **Yes (new)**: each part is finished before the nozzle goes to the next, nearest first, so there are fewer crossings to leave strings |
| Retraction | Yes: before travels over a set length (2 mm by default). Optional: on every layer change, and a wipe back along the last line while retracting. These are set in the printer editor. |
| Flow ratio, infill/wall overlap, elephant-foot and hole compensation | **Yes (new)**: flow ratio per filament; the others in Advanced. All default to today's values |
| Colour change and pause at a chosen layer | **Yes (new)**: buttons in the preview, marks on the layer slider; M600, and PAUSE (Klipper) or M601. Not on MakerBot / Sailfish printers |
| Custom start, end, layer-change and tool-change G-code | **Yes (new)**: per printer, in the printer editor; empty by default (built-in start and end). Placeholders such as `{bed_temp}`, `{layer_z}` and `{if}`/`{else}`, checked before slicing |
| Avoid crossing walls on travel | **Yes (new)**, in Advanced (off by default): travels go round inside the part instead of over air, and those aren't retracted |
| Z-hop (lift on retraction) | **Yes (new)** |
| Cooling: slow down short layers (minimum layer time) | **Yes (new)**: default 15 s, never below 15 mm/s |
| Fan control | Yes (filament fan %, off on the first layer) |
| Gap fill (thin walls and spaces too narrow for another wall) | **Yes (new)**: a line down the middle of the space, as wide as the space at each place |
| Bridge detection and settings | **Simpler (new)**: unsupported areas anchored at both ends are filled with solid lines across the shortest anchored span (own colour in the preview). Bridge speed (Auto: half the print speed), flow (95 %) and fan (100 %) are their own settings in Advanced |
| Multi-material / multi-tool (MMU, XL tool changer, wipe tower) | Not yet |
| SLA (resin) printing | Not yet |

## Output and preview

| Feature | GcodeCraft |
|---|---|
| Progress on the printer's screen (M73) | **Yes (new)**: percent and minutes left at every layer, Marlin and Prusa firmware |
| Preview colours by speed, line width, layer height, fan and temperature, and print time per line type | **Yes (new)**: "Colour by" in the Show box, blue-to-red scale; times add up to the estimate |
| 3D layer preview with a slider, colour by feature type | Yes (ironing is now its own colour) |
| Time, filament, weight and cost estimates | Yes |
| Filament library and your own presets | **Yes (new)**. Built-in generic filaments: PLA, PETG, ABS, TPU and ASA. "Save as preset…" under the filament or process list keeps the current filament or settings under a name of your own; they appear in the same lists (process ones under "Your presets"), and "Delete preset" removes the selected one. "Import…" and "Export…" move them as a JSON file. Kept in `presets.json` in the settings folder. |
| Plain G-code export | Yes |
| Arc moves (G2/G3) | **Yes (new)**, off by default: "Arc fitting" under Special mode (Advanced). Round walls become arcs within 0.01 mm of the sliced points; the ORBIT file shrinks from 23.2 MB to 13.0 MB with the same time and filament. Klipper needs `[gcode_arcs]`. Not used for X3G. |
| Object labels in the G-code | **Yes (new)**, off by default: "Label objects" under Special mode (Advanced). Klipper gets `EXCLUDE_OBJECT_DEFINE` with each object's outline and `EXCLUDE_OBJECT_START`/`END` around it on every layer; Marlin and Prusa firmware get M486. Not written into X3G files. |
| Binary G-code (.bgcode) | **Yes (new)**, off by default: "Binary G-code (.bgcode)" in the printer editor. Export saves `.bgcode`, and printing through PrusaLink uploads it; other connections still get plain G-code. G-code is packed with MeatPack (comments kept) and compressed with heatshrink 12/4; thumbnails and the job's details go in their own blocks. ORBIT: 23.4 MB plain, 8.9 MB binary, 5.4 MB with arc fitting too. Checked with a decoder written from the specification; not yet tried on a Prusa printer. |
| Printer profiles | **More (new)**: Prusa MK4S, Core One, MK3S+, MINI+, XL (one tool) and Creality Ender-3 V3 KE, plus four generic sizes |

## Printers and connections

| Feature | GcodeCraft |
|---|---|
| Send to printer over the network | Yes: Creality network service and Moonraker/Klipper, plus **PrusaLink (new)** |
| Find printers on the network | Yes (address scan; now also finds PrusaLink printers) |
| Known printer with a new address | **Yes (new)**. Connecting to a known printer, or opening a project with one, checks the saved address first. If the printer isn't there, or a different printer is, the local network is searched for the printer by its kind and name. The app connects at the new address and updates the known list. |
| Monitor progress, layers, time and temperatures; pause/resume/stop | Yes (Creality, Moonraker, PrusaLink, USB) |
| Cancel one object | **Yes (new)** for Klipper (Moonraker) and Duet: the printer page lists the objects of a labelled print, each with "Cancel object" (asks first). PrusaLink has no cancel-object call; on Prusa printers use the printer's own Cancel object menu, which reads the M486 labels. |
| Camera view | Yes for Creality/Klipper MJPEG cameras; Prusa cameras use the Prusa Connect cloud (not supported) |
| USB printing (stream G-code over a cable) | **Yes (new)**: Marlin/Prusa firmware, line numbers, checksums, resend. Every line sent and received is recorded in `usb-serial.log` in the settings folder's `logs` folder, for diagnosing a printer. |
| MakerBot protocol / Sailfish printers (FlashForge Creator Pro, early Creator Pro 2, Replicator) | **Yes (new)**, over USB: choose "MakerBot / Sailfish (X3G)" under USB. Prints are translated to X3G. They are recorded onto the SD card where the firmware allows; stock Sailfish doesn't, so they are streamed over USB. Pause, resume, stop (heaters off), temperatures, part fan, jog and home are supported, as are the SD card's file list and printing from it. The page shows the firmware, both nozzles' temperatures and the machine's settings (read from its EEPROM, saved as `sailfish-eeprom.bin`). X3G export saves files for the SD card. Not yet confirmed on a real printer. |
| Two nozzles | **Yes (new)**, for two nozzles on one carriage. Set "Nozzles" to 2 in the printer editor (the Creator Pro preset has 2). A "Primary nozzle" setting (right, T0, by default) picks the default nozzle. Each part gets a nozzle, supports get their own, and the other nozzle gets its own filament. There is one tool change per layer: the idle nozzle is pulled back and kept at a standby temperature, then reheated and primed. Ditto printing is available. One-nozzle printers are unchanged. A prime tower (on by default) and an optional ooze shield around the print take the ooze from tool changes and the idle nozzle. Filament and cost are shown per nozzle, and the preview can colour by nozzle and shows the Ditto copy. Not yet confirmed on a real printer. |
| Repetier-Firmware printers | **Yes (new)**, over USB. Found by its M115 name. The printer's screen gets print mode, the job name and progress (M530/M531/M532). Temperatures are polled while printing. Calibration uses G32. Its replies (`rs:`, `wait`, `fatal:`) are understood. The printer page shows a "Repetier-Firmware v1" or "v2" badge (from the M115 version). Repetier-Server (network) is not supported. |
| OctoPrint | **Yes (new)**: API key (never saved), upload and print, status, temperatures, fan, speed, jog and home, pause/resume/stop, the file list, and the OctoPi camera. Found by the address scan. Tested against a pretend OctoPrint server, not yet a real one. |
| Duet / RepRapFirmware | **Yes (new)**, standalone boards (`rr_` requests) and boards run by a Raspberry Pi (`/machine`): password (never saved), upload and print, status with layers, temperatures, fan, speed, jog and home, pause/resume/stop, the file list, and cancel object (M486). Found by the address scan. Tested against a pretend Duet in both set-ups, not yet a real board. |
| Prusa Connect (cloud), other hosts | Not yet |

All new slicing values are listed in MECHANICS.md and mechanics.json. The connection
details are in PRINTER_LINK.md.

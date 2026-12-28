# GcodeCraft specification

Current release: `0.0.1-alpha.10`.

GcodeCraft is a Rust desktop slicer for FDM printing. Its core workflow is:

1. Import STL, OBJ, or 3MF models.
2. Arrange and transform models on one or more build plates.
3. Configure printer, filament, and process settings.
4. Slice asynchronously and inspect the layer preview.
5. Export G-code, BGCode, or X3G, or send the job to a connected printer.

Projects use the `.gcodecraft` JSON format. A project stores model meshes, plates,
printer and filament settings, process settings, layer events, and the selected
printer device without passwords. It also stores the name of the process preset in use: a
preset stays selected while its settings are edited, and the saved one changes only when
the person saves the changes.

A top-level Design tab, placed before Prepare, adds native model creation with the
functional scope of the Layerling CAD package (implemented in Rust, no Layerling code);
finished designs are saved in the project and sent to Prepare as plate objects. Its
specification is [docs/DESIGN_TAB_SPEC.md](docs/DESIGN_TAB_SPEC.md) and its plan is
[docs/DESIGN_TAB_PLAN.md](docs/DESIGN_TAB_PLAN.md). The user's manual for it is
[docs/howtos/DESIGN_MANUAL.md](docs/howtos/DESIGN_MANUAL.md). All of the
plan's milestones (M0 to M7) are built; the specification's appendix says what the tab
does not have. It also has the shapes, properties and tools of the gcodekit6 Designer, as
printable solids: see [docs/DESIGN_PARITY_SPEC.md](docs/DESIGN_PARITY_SPEC.md). A PNG or
JPEG picture, from the Image button, Open model or a drop, is made into a relief that is
placed with a click, or put under a sketch to trace.

Slicing from the Design tab waits until all shapes are worked out; until then the older slice
can't be printed or exported. Prepare, Preview and the Printer page warn when the design has
changed since it was sent to the plate, and so does the question before a print starts.

The Printer page feeds filament in and out by hand, on every connection with movement
controls. It does so only when the nozzle is reported at 180 °C or more and no job is
printing or paused. Values the printer doesn't report are shown as not reported.
Before a print starts over USB, the page warns when the plate was sliced for a Klipper
printer and the connected one doesn't report Klipper; the person can still go on.

A layer's walls, gap fill and infill edge come from its whole area moved inwards as one,
so they never cross each other or leave the part.

Pushing a `v<version>` tag matching `Cargo.toml` builds Linux x86_64 packages and
archive, a macOS arm64 archive, and Windows x86_64 packages and archive, then
publishes them as a GitHub Release.

The UI must preserve work: New, Open, and native window close request confirmation
when a project has unsaved changes. Model rendering and picking should reuse cached
transformed geometry so large meshes remain interactive.

Detailed slicing behavior is documented in [MECHANICS.md](MECHANICS.md), supported
features in [FEATURES.md](FEATURES.md), and printer connections in
[PRINTER_LINK.md](PRINTER_LINK.md).

Dependency policy is enforced in CI: `cargo-machete` fails on an unused dependency, and
`cargo deny check` with [deny.toml](deny.toml) checks advisories, licences, bans and
sources alongside `cargo audit`.

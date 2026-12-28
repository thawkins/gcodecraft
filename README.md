# GcodeCraft

Current release: `0.0.1-alpha.10`.

GcodeCraft is a simpler desktop slicer for FDM 3D printers, written in Rust with
[egui/eframe](https://github.com/emilk/egui). It turns STL, OBJ and 3MF models into
G-code, shows a layer-by-layer preview, and sends the job to a printer over the network
or a USB cable, then lets you watch and control the print.

It is a clean-room project: it is built from written requirements and public protocol
documentation only, not from any other slicer's code. It has no affiliation with any
printer or slicer maker.

## Features

**Designing models**
- The Design tab builds models from nine basic shapes, moved, sized and turned with
  on-screen handles or exact numbers. Flat shapes are dragged out with the Draw tool, as
  solids or as pockets.
- Group shapes, with holes cut out of solids; intersect, merge and mirror them. Round,
  bevel and hollow them, split them, or draw sketches and pull them up into solids.
- Ready-made parts with adjustable sizes: threads, screws, gears, sprockets, timing pulleys,
  brackets, hinges, boxes with lids, Gridfinity bins, text in any installed font and more.
- The Image button turns a PNG or JPEG picture into a relief, placed with a click, or puts it
  under a sketch to trace. Sketches can be filled with hatch lines.
- Print settings such as walls and infill can be set on a shape while designing it.
- A print check for thin walls and overhangs, face colours, several plates, and lengths in
  mm or inches. Ctrl+K finds any command by name.
- Import STL, OBJ, 3MF and STEP files as shapes and SVG and DXF drawings as sketches, and export the design in the same formats,
  its outline as SVG or DXF, the view as SVG or PNG, and a 1:1 drawing as PDF or SVG.
- One click sends the design to Prepare or slices it. The design is saved in the project. A
  warning shows when the plate is older than the design.

**Preparing models**
- Import STL (binary and text), OBJ and 3MF. 3MF files from other slicers that keep each
  object in its own part are supported.
- Move, scale and rotate with on-screen handles; arrange, duplicate, lay flat, turn 90°.
- Several plates in one project, each sliced and printed on its own.
- Projects (`.gcodecraft`) save the plates, every setting and the printer in use. Passwords
  are never saved. Unsaved changes are confirmed before replacing or closing a project.
  The File menu lists the 5 most recent projects.

**Slicing**
- Fine / Standard / Draft quality presets, plus layer height, walls, top and bottom
  layers, infill density and speeds.
- Infill patterns: lines, grid, triangles, gyroid, honeycomb, cubic, adaptive cubic and
  lightning. Seam position: aligned, nearest, rear, random.
- Built-in generic filaments (PLA, PETG, ABS, TPU, ASA), and filament and process
  presets of your own, which can be exported and imported as JSON.
- Supports (optionally only on the plate), skirt, brim or raft, z-hop, and retraction
  with a settable travel threshold, an optional retraction on layer changes, and wipe.
- Ironing, fuzzy skin, a textured top surface and spiral vase mode.
- Cooling slowdown for short layers and fan control.
- Time, filament, weight and cost estimates, and a thumbnail picture in the G-code.
- Optional sequential printing (one object at a time), with a clearance check against
  the print head and gantry.
- Optional: object labels, so one object can be cancelled mid-print (Klipper
  `EXCLUDE_OBJECT`, M486 elsewhere); arc fitting (G2/G3); and Prusa's binary G-code
  (`.bgcode`) for export and PrusaLink.

**Printers**
- Printer presets: Prusa MK4S, Core One, MK3S+, MINI+, XL (one tool), Creality
  Ender-3 V3 KE, FlashForge Creator Pro (Sailfish, two nozzles), and four generic plate
  sizes.
- Network printing to Creality's network service, Klipper (Moonraker), PrusaLink,
  OctoPrint (API key) and Duet / RepRapFirmware (standalone or with a Raspberry Pi).
  Cancel one object on Klipper and Duet.
- USB printing to Marlin, Prusa and Repetier firmware, with line numbers, checksums and
  resend. The printer page shows which protocol is in use ("Repetier-Firmware v1" or
  "v2", or "Marlin-style protocol"), and every line sent and received is recorded in
  `usb-serial.log` in the settings folder's `logs` folder, for diagnosing a printer.
- Filament can be fed in and out from the Device page once the nozzle is hot.
- MakerBot-protocol printers over USB (Sailfish: FlashForge Creator Pro, early Creator
  Pro 2, Replicator): printing as X3G, with pause, stop, the controls and the SD card's
  files. X3G export saves files for the card (preset "FlashForge Creator Pro
  (Sailfish)").
- Two-nozzle printers (two nozzles on one carriage):
  * a nozzle for each part, a support nozzle and a second filament;
  * a settable primary nozzle (right, T0, by default) and nozzle spacing;
  * one tool change per layer, with the idle nozzle pulled back and kept at a standby
    temperature;
  * a prime tower (its position can be set) and an optional ooze shield;
  * per-nozzle filament and cost, and a preview coloured by nozzle;
  * Ditto printing, with a check that the job leaves room for the copy.

  The plan and the protocol notes are in [makerbot.md](makerbot.md).
- Finds printers on the local network and remembers known ones, and finds a known
  printer again when it has moved to a new address.
- Live status, temperatures, pause / resume / stop, camera view (Creality and Klipper
  MJPEG cameras), and optional bed levelling before a print.

[FEATURES.md](FEATURES.md) lists what is
supported and what is not yet.

## Building and running

This folder holds the Rust project. It builds with the stable Rust toolchain, pinned in
`rust-toolchain.toml` (rustup installs it on first use); run these from here.

It also needs a C++ compiler. The first build downloads OpenCASCADE (22 MB), the library
that rounds and hollows shapes; set `OCCT_ROOT` to use a copy you have already.

```bash
cargo run --release
```

Open models straight away by naming them:

```bash
cargo run --release -- model.stl other.3mf
```

Connect straight away to a network printer or a USB port:

```bash
cargo run --release -- --connect 192.168.1.50
```

```bash
cargo run --release -- --connect /dev/ttyUSB0
```

Slice without opening a window:

```bash
cargo run --release -- --slice model.stl --output model.gcode --quality fine --filament petg
```

For a MakerBot / Sailfish printer (FlashForge Creator Pro, early Creator Pro 2), write an
X3G file instead:

```bash
cargo run --release -- --slice model.stl --output model.x3g --printer 11
```

`gcodecraft --help` lists every option (printer preset, supports, brim, infill pattern,
seam, ironing, vase mode, fuzzy skin and more).

## Development

Tests run with [cargo-nextest](https://nexte.st), which runs each test in its own
process. Install it once with `cargo install cargo-nextest --locked`, then:

```bash
cargo nextest run
```

Settings are in `.config/nextest.toml`; `cargo nextest run --profile ci` also retries a
failure once and writes a JUnit report to `target/nextest/ci/junit.xml`. For line
coverage, `cargo llvm-cov nextest` works with the same tests.

```bash
cargo fmt --check
```

```bash
cargo clippy --all-targets
```

```bash
cargo-machete
```

```bash
cargo deny check
```

GitHub Actions (`.github/workflows/ci.yml` at the repository root) runs formatting,
clippy with warnings as errors, `cargo-machete`, the tests and a release build on every
push to `main` and every pull request, with checks and tests running on Linux, Windows
and macOS. `.github/workflows/security-audit.yml` runs `cargo audit` and `cargo deny
check`; the policy for the latter is in `deny.toml`.

Releases are built automatically when a tag matching the Cargo version is pushed, for
example `git tag v0.0.1-alpha.10 && git push origin v0.0.1-alpha.10`. The release workflow
publishes Linux x86_64 (`.tar.gz`, `.deb`, and `.rpm`), macOS arm64 (`.tar.gz`), and
Windows x86_64 (`.zip` and `.msi`) assets to GitHub Releases.

Further documentation:
- [docs/howtos/DESIGN_MANUAL.md](docs/howtos/DESIGN_MANUAL.md): how to design, slice and print parts, with
  eight worked examples and screenshots. Also as a [PDF](docs/howtos/pdf/DESIGN_MANUAL.pdf).
- [MECHANICS.md](MECHANICS.md): how slicing
  works and every number it uses.
- [PRINTER_LINK.md](PRINTER_LINK.md): how
  each printer connection works.
- [docs/REFACTOR_AUDIT.md](docs/REFACTOR_AUDIT.md):
  the latest code audit and its open items.
- [makerbot.md](makerbot.md): the MakerBot / Sailfish and two-nozzle plan, its sources
  and what is done.
- [BUILDSTATS.md](BUILDSTATS.md): measured build times, disk use, line coverage and
  test totals.
- [AGENTS.md](AGENTS.md) and [AGENTS-LANGUAGE.md](AGENTS-LANGUAGE.md): instructions for
  coding agents working in this folder (copied from the ragent project).
- [CHANGELOG.md](CHANGELOG.md): notable changes.

## License

MIT. See [LICENSE](LICENSE).

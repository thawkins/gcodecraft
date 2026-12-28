# Quickstart

Current release: `0.0.1-alpha.10`.

## Run the application

```bash
cargo run --release
```

Open models directly:

```bash
cargo run --release -- model.stl other.3mf
```

## Design a model

1. Open the **Design** tab and click a shape, such as Box, on the Shapes card.
2. Drag the handles, or type its size and position on the Properties card.
3. To make a hole, add a Cylinder, place it through the box and press `H`.
4. Select both (Shift-click) and press `G`. The group has the hole cut out.
5. Press `Ctrl+K` to find any other tool, shape or command by its name.
6. Click **Slice plate**, or **Send to Prepare** to change print settings first. Do so again
   after every change to the design: the plate keeps the shapes as they were sent.

To draw a plate with a pocket instead:

1. Press `D`, pick **Rectangle** and drag it out on the plate.
2. Type its height and **Corner radius** on the Properties card.
3. Press `D` again, pick **Circle**, choose **Pocket**, set its depth as **Height**, and
   drag it out on the rectangle.
4. To print one shape in another way, untick **Use plate settings** on its Properties card
   and add a setting, such as walls or infill.

To make a relief from a picture:

1. Click **Image** on the Shapes card and choose a PNG or JPEG file.
2. Keep **Make a relief**, set its width and heights, and click **Place it**.
3. Click on the plate where it should go. `Enter` puts it in the middle, `Esc` leaves it out.

The [design, slice and print manual](docs/howtos/DESIGN_MANUAL.md) has eight worked examples with
screenshots.

To see a finished example, a bracket with three screw holes:

```bash
cargo run --release -- --design-fixture bracket
```

Add `--preview` to send it to Prepare and slice it straight away.

## Print over USB

Slice with the profile of the printer that is connected. If **Start printing?** warns that
the plate was sliced for a Klipper printer, cancel, choose the right printer on the Prepare
tab and slice again.

## Change or purge filament

1. Open the Printer page and connect to the printer.
2. Set the nozzle to the filament's temperature and wait until it is at least 180 °C.
3. On the XYZ Control tab choose a length, then press **Extrude**, or **Retract** to pull the
   filament out.

The buttons are off while the printer prints or is paused.

## Change a saved process preset

Pick the preset and edit its settings. Its name stays, marked "(edited)". **Save changes**
writes them to the preset; **Undo changes** goes back to the saved settings.

## Slice from the command line

```bash
cargo run --release -- --slice model.stl --output model.gcode
```

Use `gcodecraft --help` for printer, quality, filament, support, and preview options.

## Development checks

```bash
cargo fmt --check
cargo nextest run
cargo clippy --all-targets
cargo-machete
cargo deny check
```

The supported test runner is `cargo nextest`; it isolates tests in separate processes.

## GitHub Releases

Push a tag matching the version in `Cargo.toml` to build and publish release archives:

```bash
git tag v0.0.1-alpha.10
git push origin v0.0.1-alpha.10
```

GitHub Actions publishes Linux x86_64 `.tar.gz`, `.deb`, and `.rpm` assets, a macOS
arm64 `.tar.gz`, and Windows x86_64 `.zip` and `.msi` assets.

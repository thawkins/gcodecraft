# Quickstart

Current release: `0.0.1-alpha.6`.

## Run the application

```bash
cargo run --release
```

Open models directly:

```bash
cargo run --release -- model.stl other.3mf
```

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
```

The supported test runner is `cargo nextest`; it isolates tests in separate processes.

## GitHub Releases

Push a tag matching the version in `Cargo.toml` to build and publish release archives:

```bash
git tag v0.0.1-alpha.6
git push origin v0.0.1-alpha.6
```

GitHub Actions publishes Linux x86_64 `.tar.gz`, `.deb`, and `.rpm` assets, a macOS
arm64 `.tar.gz`, and Windows x86_64 `.zip` and `.msi` assets.

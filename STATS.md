# Project statistics

Current release: `0.0.1-alpha.6`.

On 2026-12-25, with the Design tab's gcodekit6 tools, the full suite ran 997 tests: all
passed, with 0 skips, and Clippy gave no warnings. The source is about 88,000 lines of Rust
in 166 files, tests included.

After the settings handoff fixes for grouping, ungrouping and merging, and the Edges tool
picking fix, `cargo nextest list` finds 998 tests. `cargo check` is clean and `cargo audit`
reports no vulnerabilities; its nine warnings are unmaintained crates with no fixed upgrade
and the yanked `serde`, `serde_core` and `serde_derive` 1.0.229 and `pin-project-lite` 0.2.17.

The user's manual, [docs/howtos/DESIGN_MANUAL.md](docs/howtos/DESIGN_MANUAL.md), has eight worked
examples and 55 screenshots in `docs/howtos/images/`.

The latest recorded coverage baseline is documented in [BUILDSTATS.md](BUILDSTATS.md):

- 198 tests passed, with 0 failures and 0 skips.
- Overall line coverage was 62.3% in the recorded coverage run.
- The project is a single Rust binary crate using egui/eframe.

The release workflow changes were verified with formatting, YAML, workflow-lint,
Clippy, release-build, CLI, and nextest checks. The local sandbox prevented 11
loopback printer tests from binding sockets; the remaining 409 tests passed.

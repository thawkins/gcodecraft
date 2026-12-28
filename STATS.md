# Project statistics

Current release: `0.0.1-alpha.10`.

On 2026-12-25, with the Design tab's gcodekit6 tools, the full suite ran 997 tests: all
passed, with 0 skips, and Clippy gave no warnings. The source is about 88,000 lines of Rust
in 166 files, tests included.

After the settings handoff fixes for grouping, ungrouping and merging, and the Edges tool
picking fix, `cargo nextest list` finds 998 tests. `cargo check` is clean and `cargo audit`
reports no vulnerabilities; its nine warnings are unmaintained crates with no fixed upgrade
and the yanked `serde`, `serde_core` and `serde_derive` 1.0.229 and `pin-project-lite` 0.2.17.
On 2026-12-26, with the design manual moved to `docs/howtos`, the source is 87,755 lines in
166 files and `cargo nextest list` still finds 998 tests.

On 2026-12-27, with the Design tab's Image button and picture placement, the full suite ran
1005 tests: all passed, and Clippy gave no warnings. The source is 88,320 lines in 167 files.
With the fix for the crash on deleting a model in Prepare, it runs 1008 tests: all passed, and
Clippy gave no warnings. The source is 88,392 lines in 167 files.
With the Device page, preset and wall fixes, it runs 1026 tests: all passed, and Clippy gave no
warnings. The source is 89,367 lines in 168 files.
With `rfd` 0.18 in place of 0.15, which removes `zbus` and its vulnerability
RUSTSEC-2026-0724, `cargo audit` and `cargo deny check` pass again.
On 2026-12-28, with the fix for printing an older slice of a changed design, it runs 1029
tests: all passed, and Clippy gave no warnings. The source is 89,577 lines in 168 files.

The user's manual, [docs/howtos/DESIGN_MANUAL.md](docs/howtos/DESIGN_MANUAL.md), has eight worked
examples and 57 screenshots in `docs/howtos/images/`. Its PDF,
[docs/howtos/pdf/DESIGN_MANUAL.pdf](docs/howtos/pdf/DESIGN_MANUAL.pdf), is built from it with
pandoc and has 46 pages. It was last rebuilt on 2026-12-27, with pandoc 3.15 and tectonic 0.17.0.

Two more dependency gates run in CI, both passing locally:

- `cargo deny check`, in the `deny` job of `.github/workflows/security-audit.yml`, using
  `deny.toml`. It reports `advisories ok, bans ok, licenses ok, sources ok`; the only
  output is warnings for 4 yanked crates and 29 duplicate transitive versions.
- `cargo-machete`, in the `format-and-lint` job of `.github/workflows/ci.yml`, which reports
  no unused dependencies. `md-5` is listed as ignored in `Cargo.toml` because the crate is
  imported as `md5`.

The latest recorded coverage baseline is documented in [BUILDSTATS.md](BUILDSTATS.md):

- 198 tests passed, with 0 failures and 0 skips.
- Overall line coverage was 62.3% in the recorded coverage run.
- The project is a single Rust binary crate using egui/eframe.

The release workflow changes were verified with formatting, YAML, workflow-lint,
Clippy, release-build, CLI, and nextest checks. The local sandbox prevented 11
loopback printer tests from binding sockets; the remaining 409 tests passed.

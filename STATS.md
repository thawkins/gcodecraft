# Project statistics

Current release: `0.0.1-alpha.6`.

On 2026-12-25, with the Design tab's gcodekit6 tools, the full suite ran 997 tests: all
passed, with 0 skips, and Clippy gave no warnings. The source is about 87,000 lines of Rust,
tests included.

The latest recorded coverage baseline is documented in [BUILDSTATS.md](BUILDSTATS.md):

- 198 tests passed, with 0 failures and 0 skips.
- Overall line coverage was 62.3% in the recorded coverage run.
- The project is a single Rust binary crate using egui/eframe.

With the Edges tool fix added the same day, the full suite passed all 989 tests, with no
Clippy or formatting warnings.

The release workflow changes were verified with formatting, YAML, workflow-lint,
Clippy, release-build, CLI, and nextest checks. The local sandbox prevented 11
loopback printer tests from binding sockets; the remaining 409 tests passed.

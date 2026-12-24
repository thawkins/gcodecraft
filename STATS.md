# Project statistics

Current release: `0.0.1-alpha.6`.

The latest recorded full-suite baseline is documented in [BUILDSTATS.md](BUILDSTATS.md):

- 198 tests passed, with 0 failures and 0 skips.
- Overall line coverage was 62.3% in the recorded coverage run.
- The project is a single Rust binary crate using egui/eframe.

The latest full run, on 2026-12-24 after the Edges tool fix, passed all 747 tests, with no
Clippy or formatting warnings. Line coverage was not measured again.

The release workflow changes were verified with formatting, YAML, workflow-lint,
Clippy, release-build, CLI, and nextest checks. The local sandbox prevented 11
loopback printer tests from binding sockets; the remaining 409 tests passed.

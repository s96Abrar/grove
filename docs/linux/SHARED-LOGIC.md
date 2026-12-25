# Shared logic: fixtures, not a shared library (Phase 3 decision)

PLAN-v2 left one Phase 3 question open: promote the logic both apps share into a real shared library "only if the fixture count or Phase-2 cost justifies it". This records the decision after Phase 2.

## Where things stand

- 13 fixture files in `Checks/fixtures` pin the shared behaviour (status, prompts and the scan window, attention, branch names, clone URLs, the saved workspace, tmux, splits, scripts, diff, file status, pull requests, palette). Each is read by Swift (`SharedFixtureCheck.swift`, plus `SharedFixtureTests.swift` for the `Workspace` cases) and by Rust (`stirro-core/tests/fixtures.rs`).
- The shared logic is small: about 800 lines of Swift in nine Foundation-only files, and the matching Rust modules. Phase 2 added seven fixture files, each written with its Swift and Rust code in the same change.
- CI runs both sides on every pull request (`swift-shared-checks` and `linux-preview`), so a drift fails a check rather than reaching users.

## Options considered

1. **Rust core linked into the Mac app** (a static library through a C ABI or UniFFI). It removes the duplication, but the Mac build would need a Rust toolchain for both architectures, a universal static library inside the ad-hoc-signed, hardened-runtime bundle, and the release pipeline (`scripts/release.py`, `verify_app.py`) would have to verify it. Swift types would cross an FFI boundary on every status sample. The Mac app's tested code paths would change for no user-visible gain.
2. **Swift core built for Linux** (SwiftPM on Linux with a C/GTK bridge). It would put a Swift toolchain (not in Ubuntu's archive) into every Linux build and package, and the GTK side would still be Rust or C.
3. **Keep two implementations pinned by fixtures** (current). Each app keeps its native toolchain; the fixtures make divergence a test failure on both sides.

## Decision

Keep option 3. Revisit when one of these holds:

- the shared logic grows past roughly 3,000 lines a side, or a feature needs shared stateful code (not just pure functions), such as a sync engine or a remote session protocol;
- two or more fixture-caught drifts reach `main` within a release;
- the Mac release pipeline gains a Rust toolchain for another reason.

Until then a new shared behaviour follows the extraction gate from PLAN-v2: put the Swift logic in a Foundation-only file, add a fixture, and port it with the fixture test in the same pull request.

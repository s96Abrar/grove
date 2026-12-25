# Validation

Local host: Apple Silicon, macOS 27, Swift 6.4 / Xcode 27.1. This records bounded observations, not a claim that every supported system or Supacode feature has been verified.

## Linux Phase 2 and 3 — 2026-12-03

Host: Ubuntu 24.04.5 LTS (container, x86_64), GTK 4.14.5, VTE 0.76.0, tmux 3.4, Xvfb, Weston (headless backend), xdotool, Rust 1.97.0, git 2.43.0, Python 3.13, dpkg-deb, desktop-file-utils and appstream. No macOS, and no Swift: `download.swift.org` is blocked by this environment's network policy. Only the commands below were run; their results are as printed.

| Command | Result |
|---|---|
| `bash scripts/check-linux.sh` | `PASS: Linux checks` in about 95 s: policy checks, fmt, clippy `-D warnings`, 91 Rust tests (40 stirro-core unit, 16 shared-fixture, 1 notices, 9 Phase-2 integration, 19 workspace integration, 6 stirro-gtk), `stirro_cli_check`, 33 of 33 Xvfb app steps, 4 of 4 Wayland steps |
| `python3 Checks/linux_app_check.py` (under `xvfb-run`, run on its own four times while the new steps were written) | The last two runs: 33 of 33. Earlier failures were in the check itself (an unescaped `?` in an xdotool window-name regex, a pane read before its shell started, a prompt left waiting from an earlier step), each fixed in the check |
| `python3 Checks/linux_wayland_check.py linux/target/debug/stirro` | 4 of 4, with no `DISPLAY` and `GDK_BACKEND=wayland` |
| `python3 scripts/package-linux.py` | `PASS`; tarball 1.9 MB, `.deb` 1.4 MB; `desktop-file-validate` and `appstreamcli validate --pedantic` passed |
| `sudo apt-get install ./dist/linux/0.3.0-local/stirro_0.3.0_amd64.deb`, `/usr/bin/stirro --version`, `apt-get remove stirro` | Installed with its dependencies; `Stirro 0.3.0 for Linux`; desktop file and icons installed; removed cleanly |
| `package-linux.py --skip-build` twice into separate folders | Identical `SHA256SUMS-linux-x86_64` (reproducible) |
| `python3 Checks/workflow_policy_check.py`, `python3 Checks/release_policy_check.py`, `bash scripts/lint-workflows.sh` | Pass, pass, exit 0 |
| Screenshots of the running app under Xvfb (splits, Changes view with a diff, file browser, Settings, palette) | Looked at; the palette's filter did not run on the first look (its state was dropped) and the diff's added/removed lines were hard to tell apart; both fixed and looked at again |

**Not run here:** anything on macOS (`swift test`, `make check`, the Mac build with the Swift extractions and the new scan window), `scripts/linux-precheck.sh` and the Swift side of the new fixtures (no Swift), arm64, the hosted CI jobs, a desktop Wayland or X11 session, a real notification server, HiDPI, Orca, a real coding-agent prompt, `gh` badges against GitHub, clone over the network, and the tagged-release jobs. These are pending CI or manual checks and are not claimed as passed.

## Linux preview — 2026-11-29

Host: Ubuntu 24.04.5 LTS (kernel 6.18.44, container), GTK 4.14.5, VTE 0.76.0, tmux 3.4, Xvfb 21.1.12, xdotool 3.20160805, Rust 1.97.0, Swift 6.2 (swift-6.2-RELEASE), git 2.43.0, Python 3.13. No macOS. Only the commands below were run; their results are as printed.

| Command | Result |
|---|---|
| `cd linux && cargo fmt --all --check` | Pass (after one `cargo fmt --all` that reflowed stirro-core) |
| `cd linux && cargo clippy --locked --all-targets -- -D warnings` | Pass |
| `cd linux && cargo test --locked` | Pass: 12 unit tests, 9 shared-fixture tests, 14 real-Git workspace tests, 1 notices test, 3 CLI tests |
| `env -u DISPLAY ./target/debug/stirro --help` / `--version` / `--bogus` | Exit 0, exit 0, exit 2 |
| `STIRRO_VERIFY_PATH=<repo> timeout 8 xvfb-run -a ./target/debug/stirro` | Runs under Xvfb, writes `stirro-runtime.json` (one shell pane, title `Stirro`) |
| `bash scripts/check-linux.sh` (run three times: once during development, then twice more) | `PASS: Linux preview checks` each time; 16 of 16 app steps `ok` in each run; about 37 s per run |
| `bash scripts/linux-precheck.sh` | Exit 0; all lines `ok`, including `shared-fixture-check` and `workflow_policy_check` |
| `swiftc` build of `Checks/SharedFixtureCheck.swift` with the Foundation-only sources, then run | `PASS` (109 expectations). The tmux part was also run once against a scratch copy of `PersistentTerminal.swift` built with Glibc, outside the repository: `PASS` (113 expectations). The repository copy skips the tmux part on Linux, as designed. |
| The same check with two fixture expectations made wrong (scratch copy) | Two `FAIL` lines and exit 1 |
| `swiftc -parse Tests/StirroTests/SharedFixtureTests.swift` | Parses. It is not compiled: it imports the SwiftUI app module. |
| `bash scripts/lint-workflows.sh` | Exit 0 on Linux (actionlint 1.7.12 linux_amd64, checksum verified). With a `uname` shim reporting Darwin/arm64 it fetched `actionlint_1.7.12_darwin_arm64.tar.gz` and verified the existing pinned checksum (run up to the checksum, not the tool). |
| `python3 Checks/workflow_policy_check.py`, `python3 Checks/release_policy_check.py` | Pass |
| `bash scripts/build-app.sh`, `bash scripts/install.sh`, `python3 scripts/release.py`, `python3 scripts/stirro list` on Linux | Each exits 1 and points to docs/LINUX.md. `python3 scripts/stirro --help` exits 0. `python3 scripts/release.py --preflight-only` passes. |
| `git diff --check` | Pass |

Headless app check (`Checks/linux_app_check.py`, under `xvfb-run`): all 16 steps passed in each of the three `check-linux.sh` runs, covering CLI behaviour, `--add` with é and an apostrophe, tmux attach, idle CPU (1.4% and 0.0% of one core in the two reruns; limit 15%), relaunch with the same shell PID, marker not rewritten, one tmux session, `(y/n)` and `[Y/n]` prompts detected and cleared, Ctrl+Shift+A, zoom persistence, tab close, worktree create and remove, quit with status 0, state-file modes 0600 and 0700, and `STIRRO_TMUX=none` with a leaked `TMUX`.

**macOS CI: not yet run.** `Tests/StirroTests/SharedFixtureTests.swift`, the `shared-fixture-check` line in `scripts/check.sh`, and `swift test` on macOS are pending. The Mac app sources, `Package.swift` and `Package.resolved` are unchanged, and `check-linux.sh` verifies that against `main`.

Not run: a Wayland session, HiDPI, a screen reader, a real coding-agent permission prompt, the GitHub-hosted `linux.yml` jobs, `swift test` and `make check` on macOS, Fedora, and an Intel Mac.

## Linux preview fix round 1 — 2026-11-29

Fixes for the findings in `docs/linux/TEST-REPORT.md`. Only the commands below were run, with the results shown.

| Command | Result |
|---|---|
| `cd linux && cargo fmt --all` then `cargo fmt --all --check` | Pass |
| `cargo clippy --locked --all-targets -- -D warnings` | Pass (run after each change; the last run is clean) |
| `cargo test --locked` | Pass: 20 stirro-core unit tests, 9 fixture tests, 1 notices test, 19 workspace tests (stirro-core), 5 stirro-gtk unit tests. 54 in total, up from 39. |
| `timeout 600 xvfb-run -a -s "-screen 0 1280x800x24" python3 Checks/linux_app_check.py linux/target/debug/stirro` | Pass, 21 of 21 steps. One earlier run failed at step 16 because the step-13 instance was still running and held the new session lock; the check now quits it first, and the next run passed. |
| `bash scripts/check-linux.sh` (three runs) | Each run: `PASS: Linux preview checks`, 21 of 21 app steps `ok`, about 45 s |
| `bash scripts/linux-precheck.sh` | Exit 0 |
| `bash scripts/lint-workflows.sh` | Exit 0 |
| `cmp` of `linux/crates/stirro-gtk/src/terminal.rs` against the plan's Appendix A | Identical |
| `tmux -L stirro kill-server` after the GUI runs | Run |

Still not run: macOS CI and any macOS check (no Mac), a Wayland session, HiDPI and screen readers, and a real agent prompt. The Mac row rule (bottom 12 screen rows) is unchanged and is recorded as a difference in `docs/LINUX.md`.

## Repository add picker — 2026-11-04

The user reported both the repository plus button and Command-O failing. The running process (PID 10903) was launched November 2 and remained alive after subsequent bundle replacements. Its November 4 log recorded `OpenSavePanels: Unable to display open panel`, with an interrupted Open/Save panel service XPC connection. Normal termination requested through `NSRunningApplication` did not complete within ten seconds; no forced termination was attempted. The user then manually quit and reopened the rebuilt bundle and confirmed the folder dialog opens. That establishes restart recovery for this instance; the precise OS service failure mechanism remains unproven.

Separately, an isolated UI check confirmed the old plus button missed a click just left of its glyph. Giving the control a 28-point rectangular hit target and an explicit accessible label changed that test from failing to passing. The final opt-in GUI/native run passed **12 XCTest cases, zero failures**, including observing and cancelling the actual folder panel. The host arm64 app rebuilt and passed bundle/signature verification. Folder selection/import was not automated; recovery in the user's app was confirmed by the user after reopening.

## UI/UX branch corrective review — 2026-11-04

Reviewed both commits on `uiux-refactor` against `main`, including the project documentation. The initial actual-module regression run reproduced 10 assertion failures across five of six cases. After the corrections, the expanded suite passed all 11 cases. These cover real Git cleanup/removal, locked checkouts and hook-created commits, session identity and removal races, diff paths/metadata/numbering, triage and accessibility policy. A separate check passed actual profile transition callbacks and SDK thermal notification delivery. See [the claims, corrections and evidence](UIUX-BRANCH-REVIEW.md).

The final `STIRRO_RUN_GUI_CHECKS=1 bash scripts/check.sh` passed all checks, rebuilt the host arm64 app, verified bundle integrity and hardened ad-hoc signing, and exercised installer replacement/rollback and actual packaged-app relaunch. The app retained shell PID 10384, stable layout IDs and one tmux session, without startup replay or GNU screen context. Workflow lint and whitespace checks passed. This run does not establish a fresh universal release, hosted CI execution, or manual palette/IME, visual rendering and profile-transition UI acceptance. Those boundaries remain in [Testing](TESTING.md). The accepted non-notarized distribution policy is unchanged.

## Executed local checks

- Original vector app icon rendered to a committed 1024px PNG and visually inspected. Packaging generates all standard icon sizes and embeds AppIcon.icns with the correct Info.plist reference.
- Both arm64 and x86_64 release slices compiled, were merged into a universal Mach-O, and passed lipo/manifest verification.
- The universal local delivery ZIP was extracted into a fresh directory and passed bundle/version/icon/notices, hardened-runtime signature and architecture checks again.
- Git fixtures passed discovery, paths with spaces, isolated branch/worktree creation, staged diff, base-ref selection, branch rename, invalid/duplicate branch rejection, main/dirty/ignored-file removal rejection and clean removal. Ignored .env data was retained.
- Workspace-state fixtures passed JSON round-trip, legacy schema migration, active-tab metadata restoration, invalid pane/layout/schema rejection, last-good backup recovery, unreadable-data preservation and exclusion of one-time startup commands from restored panes.
- Real PTY/screen checks passed interactive input and shell PID continuity across detach/reattach.
- The packaged application harness passed termination/relaunch with stable layout IDs, the same live shell PID, no rerun startup command and exactly one matching screen session. It cleans up its own app processes/screen session.
- Release-policy fixtures cover matching immutable tags, invalid/mismatched tag and dirty-source rejection, and successful tagged preflight without Apple credentials. Earlier rejection tests for missing signing credentials are superseded by the accepted ad-hoc policy.
- Actionlint 1.7.12 passed the prepared workflows. Its downloaded macOS binary was verified against the pinned upstream release SHA-256. YAML parsing, immutable action-pin checks, shell syntax and documentation-link checks also passed. No release schedule trigger is present.

Commands: `make check`, `make lint`, and `STIRRO_ARCHS="arm64 x86_64" python3 scripts/release.py --mode local`. The consolidated checks can reuse an already built universal bundle with `STIRRO_SKIP_BUILD=1 STIRRO_RUN_GUI_CHECKS=1 bash scripts/check.sh`.

## Real build failures corrected

The default Swift 6.4 swiftbuild engine compiled a dependency build-time helper for the destination Intel CPU, which could not run on the host without Rosetta. Explicit minimum-OS triples and SwiftPM's native engine keep build helpers host-native. Per-architecture scratch paths prevent cross-architecture cache collisions, and compiler parallelism defaults to two jobs after a resource-exhaustion error. No Rosetta install or sandbox disable was used. A source edit invalidated one in-flight build; all final application source was built together afterward. See RELEASING.md for the native-engine deprecation/toolchain upgrade caveat.

## Release limits

- Apple signing, notarization, stapling and Apple trust assessment are intentionally excluded by explicit user policy. Their absence is not an unresolved issue or release blocker. Current and future artifacts are described truthfully as ad-hoc-signed and non-notarized; integrity checks remain required.
- Hosted CI runs on GitHub (Apple Silicon runner). Tagged GitHub Release publication runs from `release.yml`.
- The Intel slice is built and inspected locally; native Intel execution was delegated to the CI matrix at the time; the Intel runner was later removed (2026-11-26), so Intel runtime behavior is currently untested. Minimum macOS 14 runtime compatibility still requires testing on that OS. The configured hosted toolchain is Xcode 26.6; the current local run used Xcode 27.1.
- The app harness uses SIGTERM, not the normal menu-Q action. It does not assert visual scrollback, authenticated coding-agent TUIs, every tab-close error path, SSH, forge mutations or full feature parity.
- REA's earlier exact-window observation was denied Screen Recording permission. No screenshot/AX result or broader capture fallback was obtained. The retained diagnostic and REA packaged-app findings remain in the original local workspace under ignored docs/evidence; they are separate from ordinary harness evidence.
- A bounded source inspection found no app-owned analytics/telemetry/activation client. It does not establish the network behavior of commands, agents or OS services launched by the user.

Git history tracks the baseline and release-hardening source. Generated app bundles, archives, private investigation output and signing material are excluded. The repository has since been pushed to GitHub.

## Named scripts — 2026-11-02

Inspected the pinned Supacode source and documented [its categories, project-specific commands, execution path and hooks](SUPACODE-SCRIPTS.md). Implemented Stirro-owned categories/examples, editable metadata and scope, repository config review/import, primary shortcuts, tab reuse, explicit stop/restart and printed exit codes. `STIRRO_RUN_GUI_CHECKS=1 bash scripts/check.sh` passed Git/state/script/release-policy/screen fixtures, a host arm64 release build, bundle/signature validation and actual packaged-app relaunch. The relaunch retained shell PID 15160, stable layout IDs, no startup-command replay and one matching screen session. The script check executes real zsh with quoted/multiline commands, worktree cwd/environment and exit 7. Final config symlink/bounded-read and duplicate-name palette corrections were checked and rebuilt afterward. This task does not claim a fresh universal release, hosted CI execution, or automated interaction coverage for the new Settings/Stop/Restart/shortcut controls. Those manual scenarios are in [Testing](TESTING.md); automatic lifecycle hooks and structured script state remain outside this implementation.

## External Open menu — 2026-11-02

Added the requested VS Code/Xcode/Terminal/Finder launcher beside Scripts, with remembered global selection, installed-app detection and launch error handling. The host arm64 packaged app rebuilt and passed bundle/signature validation. `OpenTargetCheck` passed real temporary-directory checks for quoted/spaced paths, workspace/project/Package.swift precedence, exclusion of internal project workspaces and hidden/dependency/deep/symlink targets, and missing-path rejection. The fixture compares canonical paths to account for macOS's `/var`/`/private/var` alias. The packaged-app relaunch check passed again with shell PID 42129, stable layout IDs, no command replay and one screen session. External app window contents and menu click interactions remain manual validation; their checklist is in [Testing](TESTING.md).

## Close a terminal split — 2026-11-02

The terminal pane header lacked an individual close action. Added an accessible **×** control for split panes, confirmation, exact-pane session cleanup and recursive layout collapse. The operation captures its originating worktree/tab, serializes pane closes within that tab, re-reads state after asynchronous cleanup and preserves metadata on cleanup failure. The final pane is retained; whole-tab closure remains available. `StateCheck` first failed on the missing pane-removal operation, then passed removal of every position in a nested mixed-axis layout, sibling promotion/orientation, surviving tab/pane identities, persistence round trips, legacy layouts and last/unknown-pane guards. The host arm64 release build and ad-hoc bundle validation passed. Packaged-app termination/relaunch also passed with shell PID 48732, stable layout IDs, no command replay and one matching screen session. Pane-button/confirmation interaction and live sibling-counter continuity remain manual scenarios in [Testing](TESTING.md), not automated UI claims.

## Repository expand/collapse — 2026-11-02

Added native disclosure controls to repository and plain-folder headings. Collapsed paths persist in workspace metadata; older metadata defaults to expanded headings. Search uses temporary expansion state so matches in collapsed repositories can be shown without overwriting saved choices. Only sidebar rows are hidden: selection and terminal session ownership remain unchanged. `StateCheck` passed collapsed-state round-trip and absent-field migration alongside existing state/layout checks. The host arm64 build and ad-hoc bundle validation passed. The isolated packaged-app relaunch check passed with shell PID 60718, stable layout IDs, no startup replay and one matching screen session. Disclosure clicks, search interactions and live counters while collapsing are manual scenarios in [Testing](TESTING.md); no automated UI interaction result is claimed.

## Footer cleanup and shortcut help — 2026-11-02

The user confirmed removal of both bottom footer strips: the sidebar tagline and the terminal's isolated-worktree/shortcut strip. Their dividers were removed with them. Settings now includes a scrollable Help tab listing supported shortcuts, modifier symbols and terminal/script context notes. Shortcut entries were compared with the registered actions; the user guide was updated. The host arm64 release build, bundle metadata and hardened ad-hoc signature verification passed. This small presentation change adds no new test suite; visual Settings interaction remains manual validation.

## Tmux persistence and Gemini warning — 2026-11-02

The installed Gemini CLI 0.66.0's GNU screen detector checks STY. The user chose tmux persistence; Homebrew tmux 3.8 was installed locally. New panes now use a separate Stirro tmux server and bundled configuration, while live screen sessions are retained for reattachment. tmux is an external runtime dependency; no tmux executable is bundled. Package verification requires the configuration file. The CI quality matrix installs tmux; hosted execution remains unverified without a remote.

The final host arm64 build passed. `STIRRO_SKIP_BUILD=1 STIRRO_RUN_GUI_CHECKS=1 bash scripts/check.sh` passed Git, saved-state, script, external-open, release-policy, legacy screen and new tmux fixtures, bundle validation and actual packaged-app termination/relaunch. The tmux fixture retained shell PID 99237, observed no STY and TERM=tmux-256color, passed Ctrl-B, retained per-pane context across a shared server, preserved a sibling through cleanup and reattached a legacy screen shell without replacement. The app harness retained shell PID 99343, stable layout IDs and exactly one tmux session, with no GNU screen context and no startup command replay. Actionlint and Python syntax checks passed.

The first combined backend fixture timed out while waiting for its legacy screen client before draining the PTY; the corrected fixture drains output and then passed in isolation and in the full run. No authenticated Gemini session or complete visual/key-protocol coverage is claimed. Existing screen-backed panes still have screen's limitations; users should start Gemini in a fresh tab after reopening the rebuilt app. See [compatibility evidence and migration](TERMINAL-COMPATIBILITY.md).

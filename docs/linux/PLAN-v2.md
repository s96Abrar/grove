# PLAN-v2: Stirro Linux preview in Rust (gtk4-rs + vte4-rs)

> **Status, 2026-12-03:** Phases 1, 2 and 3 are implemented. Phase 2 items 1–13 are in `linux/` (see [Stirro for Linux](../LINUX.md)); item 13 (publishing Linux artifacts) was approved by the user's request to complete every phase, and is described in [Releasing](../RELEASING.md). Phase 3: arm64 and Wayland run in `linux.yml`; the shared-library question is decided in [Shared logic](SHARED-LOGIC.md). Phase-1 acceptance items that pinned the Mac sources or `terminal.rs` to Appendix A no longer apply: the Swift extractions for the shared fixtures change `Sources/`, and `terminal.rs` gained splits, focus and search. The plan below is kept as written.

**Status: the plan is built and tested.** A complete prototype was built and passes every check in this container (Ubuntu 24.04, GTK 4.14.5, VTE 0.76.0, Rust 1.97.0, Swift 6.2). The prototype was then applied to a fresh clone of the repository:
- `scripts/check-linux.sh` passed: fmt, clippy `-D warnings`, 39 Rust tests at the first build (54 after fix round 1), and a 16-step (21-step after fix round 1) Xvfb + xdotool run of the real binary. It took 1 min 56 s including a clean build.
- `scripts/linux-precheck.sh` passed, including the new shared-fixture check.
- `scripts/lint-workflows.sh` and `Checks/release_policy_check.py` passed.
- The Xvfb run passed three times in a row.

`/home/user/stirro` was not modified.

**Source of truth for the implementer:** `/tmp/claude-0/-home-user-stirro/ed3002f0-1009-5879-8c49-3fb85519b8b3/scratchpad/stirro-linux-v2-prototype.tar.gz`
- sha256 `1c4342c4a94f5f6030def08d2b1b19e93c059c8d7484e61c3cd3a0c3e654346d`, 73 KB, 50 paths.
- It extracts over the repository root and contains every new and modified file listed in §3.
- **Coordinator: copy this tarball somewhere durable before handing off** (the scratchpad can be cleared). The appendices reproduce the fragile files verbatim as a fallback.

---

## 0. Decisions

| Topic | Decision |
|---|---|
| Stack | A Rust Cargo workspace in `linux/`: `stirro-core` has no GTK; `stirro-gtk` builds the binary `stirro`. It uses gtk4-rs and vte4-rs. **No libadwaita**: GTK 4.14 already has `FileDialog`, `AlertDialog` and the `navigation-sidebar`/`suggested-action` styles, so libadwaita would add a dependency without simplifying anything. |
| macOS | `Sources/Stirro`, `Package.swift` and `Package.resolved` are **untouched**. Swift-side changes are test- and script-only (§5). |
| Anti-drift | Six JSON fixtures in `Checks/fixtures/`, consumed by: (a) the new Swift `Checks/SharedFixtureCheck.swift`, run by `check.sh` (macOS) and `linux-precheck.sh` (Linux Swift); (b) the new macOS XCTest `Tests/StirroTests/SharedFixtureTests.swift`, which drives the real `Workspace`; (c) Rust `linux/crates/stirro-core/tests/fixtures.rs`. The fixture expectations were generated from the Swift code, and the Rust code passes them. |
| State | `$XDG_STATE_HOME/stirro/workspace.json` uses the **same JSON shape as Swift's `SavedWorkspace` Codable** (proven by the fixtures), with backup and unreadable copies like `WorkspacePersistence`. Directories are 0700 and files 0600, written atomically. Settings (zoom only) live in `$XDG_CONFIG_HOME/stirro/settings.json`. The Mac plist is not read. |
| Startup commands | As on the Mac, `PaneRecord.command` is **never persisted**. After a pane's terminal starts, the in-memory copy is cleared too (`Workspace::clear_command`), so in-memory state equals saved state and a respawn can never replay a command. The wrapper only creates a tmux session if it is absent (has-session ∥ new-session, i.e. `-A` semantics). This deliberately keeps the Mac's security rule ("never an automatic restore action") instead of persisting commands. |
| Terminal state | Typed `TerminalState` enum. `as_mac_state()` yields exactly the Mac `Session.state` strings, and the fixtures check this both ways. |
| Screen rows | In persistent mode, `tmux -L stirro capture-pane -p -t '=stirro-<ID>:'` is run on a worker thread, which gives real rows with no joined wraps. (`-t '=name'` without the trailing colon fails for pane targets: verified.) In `STIRRO_TMUX=none` mode, VTE `text_format` is re-wrapped by column width with wide characters counted as two cells. Like the Mac, only the bottom 12 rows are scanned. |
| Environment | VTE is spawned with `VTE_SPAWN_NO_PARENT_ENVV` (`glib::SpawnFlags::from_bits_retain(vte::ffi::VTE_SPAWN_NO_PARENT_ENVV as u32)`) and an explicit envv with `STY`/`TMUX`/`TMUX_PANE`/`TMUX_TMPDIR` stripped. The Xvfb check verifies that a parent `TMUX` does not leak. |
| Main loop | glib only: `glib::timeout_add_local` for the tick, `glib::spawn_future_local` + `gio::spawn_blocking` for Git and tmux work, and `glib_unix::unix_signal_add_local` for SIGTERM/INT/HUP. Weak references everywhere (`Rc::downgrade`, `glib::clone!(#[weak] …)`). Measured idle CPU: 0.3–1.0% of one core (asserted < 15% in the check). |
| App id | `io.github.s96abrar.Stirro`. Unique by default: a second launch focuses the first and forwards `--add` through `HANDLES_COMMAND_LINE`. `NON_UNIQUE` in verification mode. Without a session bus GLib runs non-unique. The model is built in `::startup`, the window in `::activate`. |
| tmux.conf | Embedded with `include_str!("../../../../Resources/tmux.conf")` (single source) and written to `$XDG_RUNTIME_DIR/stirro/tmux.conf`, so a moved binary still works. |
| Shell | `$SHELL`, then the passwd `pw_shell`, then `/bin/sh`. The wrapper and command shapes run under `/bin/sh -c`, so fish users are fine. |
| CI | New `.github/workflows/linux.yml` with jobs `linux-preview` (Rust + Xvfb on `ubuntu-24.04`) and `swift-shared-checks` (`swift:6.2.4-noble@sha256:5766…c0f` container). It is not in the release gate (release.yml only reuses ci.yml), but should be made a required PR check (admin setting, documented). |

## 1. Critique coverage (every "(carries over)" item)

| Critique item | Where it is addressed |
|---|---|
| OSC 7501 gap; state strings must match | `TerminalState` + `as_mac_state()`; `status.json` `parse` cases; `docs/LINUX.md` "Not yet" names OSC 7501. Linux never produces `ProgramActive` or a program-reported `AwaitingInput`. |
| Share algorithms through fixtures (rollup, two-sample rule, triage sort, jump) | `status.json` (`parse`, `sortRank`, `rollup`, `triage`, `jump`), run by Rust tests and by the Mac XCTest against the real `Workspace` (with `session.state` strings, no production change). `agent-prompt.json`, `branch-names.json`, `attention-alerts.json`, `workspace-state.json` and `tmux.json` are run by Swift on both OSes and by Rust. |
| A guard on the Mac side; Linux CI a required PR check | Fixtures live in one place (`Checks/fixtures`). `check.sh` (the macOS release gate) runs `SharedFixtureCheck` with `PersistentTerminal.swift`. Admin step: make `linux-preview` and `swift-shared-checks` required PR checks (docs/LINUX.md "CI"). |
| Phase-3 extraction needs a trigger | §6 gate: no Phase-2 feature whose logic cannot be covered by a shared fixture lands on Linux before its Swift logic is extracted into a Foundation-only file in a macOS-CI-green PR. |
| `WindowState` without GTK | `stirro-core/src/window_state.rs`: `WindowState::from(&Workspace)`, `plan_pages`, `same_rows`, `SidebarRow::{markup,tooltip,accessible_label,key}`. Unit-tested. GTK only applies it (`window.rs::apply`). |
| Typed state; cite code by function name | `TerminalState`, `WorktreeStatus` enums; the plan cites functions, not lines. |
| `VTE_SPAWN_NO_PARENT_ENVV` | `terminal.rs` (Appendix A); Xvfb step 16 checks it. |
| Soft-wrap joins | `tmux::capture_rows` (persistent) and `rows::rewrap` (plain); `rewrap_splits_soft_wrapped_lines_by_width` test; Xvfb steps 5 and 16. |
| Lifetime cycles | `Rc::downgrade` in every signal closure; the window holds callbacks in `RefCell<Option<Box<dyn Fn>>>` with weak App references; `glib::clone!(#[weak(rename_to = app)] self …)`. |
| Model in `::startup`; non-unique without a bus | `main.rs`. |
| Shell fallback | `paths::login_shell`; `paths_and_shell` test. |
| XDG state vs config | `paths::state_dir` / `config_dir` / `runtime_dir`; Xvfb step 14 checks the file location and modes. |
| Reverse-DNS app id | `APP_ID = "io.github.s96abrar.Stirro"`. The `.desktop`/`Icon`/`StartupWMClass` must match it in Phase 2. Flatpak is rejected because it needs host tmux. |
| Notifications need `.desktop`; UriLauncher/FileLauncher; `GTK_A11Y=none`, `LANG=C.UTF-8`; update rows in place | Notifications are Phase 2 (GNotification + installed `.desktop`). Phase-2 "open" uses `gtk::FileLauncher`/`UriLauncher` (both available in gtk 0.11.5). The CI env sets both variables. `window.rs::apply_sidebar` updates labels in place unless the row keys change. |
| `/bin/zsh` launch strings and screen prefix: macOS-only assertions | No Swift production edit is needed: Linux CI installs zsh for `linux-precheck`. `SharedFixtureCheck` asserts the exact macOS legacy-screen prefix and the wrapper body under `#if os(macOS)`. |
| `lint-workflows.sh` Darwin path verbatim | Darwin `case` block and `TOOLS` path unchanged, inside `else`. The URL uses `${OS}`, with `OS=darwin` by default (§5). |
| Apostrophe in the tmux install hint | The Rust hint has no apostrophe: "…Install it with your package manager, for example: sudo apt install tmux". |
| `linux-preview` job; not a release gate; pins; logged versions; pinned Rust; `cargo --locked` | `linux.yml` (Appendix G) pins actions to the same SHAs as ci.yml and the container by digest, logs `dpkg-query`/pkg-config/cargo/git versions, uses `rust-toolchain.toml` 1.97.0 plus `rustup toolchain install 1.97.0`, and every cargo call is `--locked`. `Checks/workflow_policy_check.py` enforces the pins. |
| Darwin guards with a pointer to docs | `build-app.sh`, `install.sh`, `release.py` (after preflight, so `release_policy_check` still passes on Linux) and `scripts/stirro` (after `parse_args`, so `--help` still works). |
| Truthful docs: Swift not in apt; PRIVACY 0700 / recently-used.xbel; rustup/cargo; crate Notices | `docs/LINUX.md`, `Notices/LINUX-RUST-CRATES.md` (generated, and a test fails if it is stale), `Notices/LINUX-SYSTEM-LIBRARIES.md`, PRIVACY lines (§9). |
| Every step buildable, one commit per step | §7. |
| Verbatim compiled code for the fragile parts | Appendices A–F (all compiled and exercised). |
| Restored state equals saved; no replay | `clear_command`; Xvfb step 3 checks same shell PID, unchanged marker mtime, unchanged saved tabs and exactly one tmux session. |
| Attention for unselected worktrees | `App::refresh` creates a terminal for **every** saved pane; Xvfb step 6. |
| Dead ends: remove repository; corrupt-config message; silent save failure | "Remove Repository from Stirro…" (menu; Xvfb step 12). The corrupt-file message names the actual file path and says "move it aside" (no Settings window is mentioned). `Workspace::save` reports failures in `error`; `save_failure_is_reported` test. |
| GUI check scope | 16 steps (§8): add by path with unicode and quotes, close tab, remove worktree, Ctrl+Shift+Q with the session surviving, config on disk, `STIRRO_TMUX=none`, and more. |
| Fixtures use `git init -b main` and `-c user.name/-c user.email` | Rust tests and `linux_app_check.py`. |
| Black-box tester stumbling points | `stirro --help`/`--version` work without a display and exit 0; unknown arguments exit 2 with usage; error messages say what to do next; the empty state explains the app and lists shortcuts; the menu shows accelerators (GMenu + `set_accels_for_action`); Ctrl+? opens a shortcut list; tmux.conf is embedded. |
| Persistent no-tmux notice, "Session ended" hint, Wayland manual test, file manifest, font zoom, "(N waiting)" | All implemented except the urgency hint: GTK 4 removed `gtk_window_set_urgency_hint`, so only the title is used; documented. Wayland is a manual checklist item. |
| Acceptance checklist | §10. |

## 2. Versions that compiled and ran (pinned with `=` in `linux/Cargo.toml`; `Cargo.lock` committed)

- **Toolchain:** `rust-toolchain.toml` sets channel `1.97.0` (profile minimal, plus clippy and rustfmt). The crates' MSRV is `rust-version = "1.92"` (gtk4 0.11's).
- **Main crates:**
  - `gtk4 =0.11.5` (feature `v4_14`), `vte4 =0.10.0` (feature `v0_76`).
  - Transitively: glib/gio `0.22.11`, gdk4/gsk4 `0.11.5`, pango `0.22.9`, cairo-rs `0.22.11`.
  - `glib-unix =0.22.8`. Unix signals moved out of glib 0.22.
- **Other dependencies:** `regex =1.13.2`, `serde =1.0.229`, `serde_json =1.0.154`, `uuid =1.29.3` (features v4 and serde), `libc =0.2.191`.
- **Build time:** clean `cargo build` of the gtk crates takes about 45 s on 4 cores.

## 3. File manifest (A = new, M = modified). Everything is in the tarball.

```
A .github/workflows/linux.yml
M .gitignore                                  (+ /linux/target/)
A Checks/SharedFixtureCheck.swift
A Checks/fixtures/{agent-prompt,attention-alerts,branch-names,status,tmux,workspace-state}.json
A Checks/linux_app_check.py
A Checks/workflow_policy_check.py
A Notices/LINUX-RUST-CRATES.md                (generated by linux/scripts/notices.py)
A Notices/LINUX-SYSTEM-LIBRARIES.md
A Tests/StirroTests/SharedFixtureTests.swift   (macOS XCTest; runs only in macOS CI)
A docs/LINUX.md
A linux/{Cargo.toml,Cargo.lock,rust-toolchain.toml,rustfmt.toml,scripts/notices.py}
A linux/crates/stirro-core/{Cargo.toml,src/{lib,agent_prompt,attention,git,paths,rows,settings,state,status,tmux,window_state,workspace}.rs,tests/{fixtures,notices,workspace}.rs}
A linux/crates/stirro-gtk/{Cargo.toml,src/{main,app,window,terminal,dialogs}.rs}
M scripts/build-app.sh  scripts/install.sh  scripts/release.py  scripts/stirro   (Darwin guards)
M scripts/check.sh            (+2 lines: shared fixture check)
M scripts/linux-precheck.sh   (comment, +shared-fixture-check, +workflow_policy_check)
M scripts/lint-workflows.sh   (Linux branch; Darwin block verbatim)
A scripts/check-linux.sh
```
Not in the tarball, written in step 8 from §9: `Makefile`, `README.md`, `AGENTS.md`, `CONTRIBUTING.md`, `CHANGELOG.md`, `docs/README.md`, `docs/FEATURE-PARITY.md`, `docs/TESTING.md`, `docs/VALIDATION.md`, `docs/PRIVACY.md`, `docs/RELEASING.md`, `docs/ARCHITECTURE.md`.

## 4. Architecture

**stirro-core** (no GTK, all unit-tested):
- **Ports of the Swift files:**
  - `agent_prompt` ← `AgentPrompt.awaitsInput`. Swift `.whitespaces` is mapped exactly to tab plus Unicode Zs.
  - `attention` ← `AttentionAlerts`.
  - `git` ← `Git.list/validateRemoval/remove/deleteMergedBranch/branchNameProblem/create`, plus `toplevel` and `parse_porcelain`. It runs `git` from PATH and returns the combined stdout+stderr on failure, like Swift.
  - `state` ← `WorkspaceState.swift` (same serde shape, `validate()` with the Swift messages, and a `Store` that mirrors `WorkspacePersistence`).
  - `tmux` ← `PersistentTerminal` (`environment`, `wrapper` without the screen prefix, `end`, `capture_rows`, `backend()` honoring `STIRRO_TMUX`, `materialize_config`).
  - `status` ← `WorktreeStatus.parse/sortRank` + `Workspace.status(for:)` (`rollup`), `recordStatusSnapshot` (`StatusTracker`), `visibleTrees` (`sort_trees`, `standard_compare` ≈ `localizedStandardCompare`), `jumpToNextAttention` (`next_attention`).
- **Linux-only modules:**
  - `paths` (XDG locations and shell).
  - `rows` (rewrap and bottom).
  - `settings` (zoom 0.5–3.0, steps of 0.1).
  - `window_state`.
  - `workspace`: the orchestration from `Workspace.swift`, split into **jobs**. `prepare_*` runs on the main thread, `RemoveJob::run` / `EndJob::run` run on a worker thread, and `finish_*` runs back on the main thread. The Mac order is kept: validate, end sessions, `git worktree remove`, forget metadata. On a refusal nothing is stopped; on a failure after teardown the metadata is kept.

**stirro-gtk** (Appendices A–F):
- `terminal.rs`: one `Pane` per saved pane id. It handles the VTE spawn, the `child-exited` "Session ended" hint, `vte_rows`, and `end()`. `end()` sends SIGTERM to the foreground pgrp through `tcgetpgrp(pty fd)`, then SIGHUP to the child.
- `window.rs`: widgets plus `apply(&WindowState)`. A `syncing` flag stops widget signals from being taken as user input.
- `app.rs`: actions, the `tick`, jobs, and the verification-only `stirro-runtime.json` writer and `stirro-control` reader.
- `dialogs.rs`: FileDialog, AlertDialog, and the modal "New worktree" window. It validates live and handles Esc through `ShortcutController` + `NamedAction("window.close")`.
- `main.rs`: CLI, accelerators, startup/activate/command-line/shutdown, signals.

## 5. macOS safety: every Swift-side or Mac-gate edit

- `Sources/Stirro/**`, `Package.swift`, `Package.resolved`, `Tests/StirroTests/RegressionTests.swift`: **unchanged**. `check-linux.sh` fails if they differ from HEAD.
- `scripts/check.sh` (release gate): adds two lines before `open-target-check`:
  ```sh
  swiftc Sources/Stirro/AgentPrompt.swift Sources/Stirro/AttentionAlerts.swift Sources/Stirro/Git.swift Sources/Stirro/WorkspaceState.swift Sources/Stirro/PersistentTerminal.swift Checks/SharedFixtureCheck.swift -o build/checks/shared-fixture-check
  build/checks/shared-fixture-check
  ```
  The same check (without the `#if os(macOS)` tmux part) passes here. The tmux part passed here with `PersistentTerminal.swift` built against Glibc, and its expected strings were generated by the Swift code itself. **Risk:** it is only compiled on macOS with `Darwin`; if it fails there, revert this commit.
- `Tests/StirroTests/SharedFixtureTests.swift`: test-only. It uses only APIs that `RegressionTests` already uses (`Workspace(verificationPath:)`, `session(_:).state`, `recordStatusSnapshot`, `visibleTrees`, `status(for:)`, `jumpToNextAttention`, and saving/restoring `triageSort` in `UserDefaults`). **It cannot be compiled here** (it imports the SwiftUI module), so it gets its own commit and the macOS CI result must be reported as pending until it is green.
- `scripts/lint-workflows.sh`: the Darwin `case` block and `TOOLS="$PWD/build/tools/actionlint-1.7.12-$ARCH"` sit verbatim inside `else`. The URL changes from `darwin_${ARCH}` to `${OS}_${ARCH}` with `OS=darwin` by default, so the macOS bytes fetched and the checksums are identical. Linux SHAs (from upstream `actionlint_1.7.12_checksums.txt`, whose Darwin lines match the existing pins): amd64 `8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8`, arm64 `325e971b6ba9bfa504672e29be93c24981eeb1c07576d730e9f7c8805afff0c6`.
- Darwin guards (Appendix I). They only trigger when `uname -s` is not `Darwin` or `sys.platform` is not `darwin`. `release.py`'s guard sits after the `--preflight-only` return, so `release_policy_check.py` behaves the same everywhere.
- `release.yml` and `ci.yml` are unchanged. `workflow_policy_check.py` asserts that release still `needs: quality` from `./.github/workflows/ci.yml` and never mentions `linux.yml`.

## 6. Scope

**Phase 1 (this session):** all of the following are implemented in the prototype:
- Add a repository or folder (dialog or `--add PATH`).
- Sidebar with status marks.
- New worktree (from HEAD).
- Remove worktree (guarded; branch kept).
- Remove repository from Stirro.
- Tabs: new, close (with confirmation), next and previous.
- tmux persistence with reattach and no replay.
- Plain mode with `STIRRO_TMUX=none` or no tmux, with a persistent notice.
- "Session ended" hint.
- Copy and paste.
- Font zoom, persisted.
- Attention detection for **every** worktree, `Stirro (N waiting)` in the title, and Ctrl+Shift+A.
- Shortcut list.
- `--help`/`--version` without a display.
- Error dialogs with a next step (`workspace::explain`).
- Notices, the CI workflow and documentation.

**Phase 2** (in order):
1. Splits and close pane (`SplitNode` already round-trips).
2. Scripts (run/stop/restart, Setup on create, `stirro.json` import review). Phase 2's first job is to port `ScriptLaunch`/`ScriptConfiguration` with fixtures.
3. Settings window.
4. A `.desktop` file (`io.github.s96abrar.Stirro.desktop`, `StartupWMClass=io.github.s96abrar.Stirro`) plus an icon, then GNotification notifications (id `awaiting-input:<path>`, action `app.reveal`).
5. Pin, archive and rename.
6. Delete a merged branch on removal.
7. Changes view and file browser: first move `GitDiffParser` and `FileBrowser.parseStatus` into Foundation-only Swift files in a macOS-CI-green PR, then add fixtures.
8. Open in editor (`gtk::FileLauncher`/`UriLauncher`).
9. Palette and terminal search.
10. PR badges.
11. Clone and fetch.
12. Packaging: tarball, then .deb. Not Flatpak (host tmux).
13. Publishing Linux artifacts. This needs the user's explicit approval because it is a release-policy change.

**Phase 3:** promote the shared logic into a real shared library only if the fixture count or Phase-2 cost justifies it; arm64 CI; Wayland CI (`weston --backend=headless`).

**Extraction gate:** a Phase-2 feature lands on Linux only if its pure logic is covered by a shared fixture. If the Swift logic is not reachable from a fixture test, first extract it (Mac-only PR, macOS CI green), then port it.

## 7. Steps for the implementer (one commit per step; every step builds and passes)

Setup:
```sh
export PATH=/root/.cargo/bin:/opt/swift/usr/bin:$PATH
sudo apt-get install -y libgtk-4-dev libvte-2.91-gtk4-dev tmux xvfb xauth xdotool zsh
mkdir -p /tmp/bundle && tar -xzf <tarball> -C /tmp/bundle     # extract to the side, then copy per step
```
1. **Shared fixtures and Swift check.**
   - Copy in `Checks/fixtures/*.json` and `Checks/SharedFixtureCheck.swift`.
   - Edit `scripts/check.sh` as in §5.
   - In `scripts/linux-precheck.sh`, change only the comment and add the `shared-fixture-check …` line to the CHECKS heredoc (Appendix I). The `workflow_policy_check` line comes in step 5.
   - Verify `bash scripts/linux-precheck.sh`. All checks must print ok, including `shared-fixture-check`.
   - Commit `test: shared JSON fixtures pinning macOS behaviour for the Linux preview`.
2. **macOS fixture XCTest.**
   - Copy in `Tests/StirroTests/SharedFixtureTests.swift`.
   - Verify `swiftc -parse Tests/StirroTests/SharedFixtureTests.swift`; precheck parses it too.
   - Commit `test(macos): run shared status/triage fixtures against Workspace`. Record that it is "pending macOS CI".
3. **Rust workspace and stirro-core.**
   - Copy in `linux/` (everything except `linux/crates/stirro-gtk/src/`), `Notices/LINUX-RUST-CRATES.md`, and the `.gitignore` lines.
   - Create `linux/crates/stirro-gtk/src/main.rs` containing just `fn main() {}`.
   - Verify `cd linux && cargo fmt --all --check && cargo clippy --locked --all-targets -- -D warnings && cargo test --locked`. Expect 9 fixture tests, 14 workspace tests and 1 notices test passing.
   - Commit `feat(linux): stirro-core, the platform-neutral Rust core`.
4. **GTK app.**
   - Copy in `linux/crates/stirro-gtk/src/{main,app,window,terminal,dialogs}.rs`.
   - Verify fmt, clippy and test as in step 3 (main.rs adds 3 tests).
   - Check `env -u DISPLAY ./target/debug/stirro --help` (exit 0) and `./target/debug/stirro --bogus` (exit 2).
   - Smoke-test: `d=$(mktemp -d); git -C $d init -q -b main; git -C $d -c user.name=c -c user.email=c@e commit -q --allow-empty -m i; STIRRO_VERIFY_PATH=$d timeout 8 xvfb-run -a ./target/debug/stirro; cat $d/stirro-runtime.json`. The file must exist.
   - Clean up with `tmux -L stirro kill-server`.
   - Commit `feat(linux): GTK 4 + VTE window for the Linux preview`.
5. **Headless app check.**
   - Copy in `Checks/linux_app_check.py`, `Checks/workflow_policy_check.py` and `scripts/check-linux.sh`.
   - Add the workflow-policy line to `linux-precheck.sh`.
   - Verify `bash scripts/check-linux.sh`. It must end `PASS: Linux preview checks`, after 16 `ok` lines.
   - Commit `test(linux): drive the real app under Xvfb`.
6. **CI.**
   - Copy in `.github/workflows/linux.yml` and the new `scripts/lint-workflows.sh`.
   - Verify `bash scripts/lint-workflows.sh`, `python3 Checks/workflow_policy_check.py`, `python3 Checks/release_policy_check.py` and `bash scripts/linux-precheck.sh`.
   - Commit `ci: Linux preview workflow (not part of the release gate)`.
7. **Darwin guards.**
   - Copy in the four scripts.
   - On Linux, verify that `bash scripts/build-app.sh`, `bash scripts/install.sh`, `python3 scripts/release.py` and `python3 scripts/stirro list` each exit 1 and point to docs/LINUX.md. `python3 scripts/stirro --help` must exit 0, and `release_policy_check` must still pass.
   - Commit `build: macOS-only scripts explain themselves on Linux`.
8. **Docs, Notices and Makefile** (§9; copy `docs/LINUX.md` and `Notices/LINUX-SYSTEM-LIBRARIES.md`).
   - Verify `bash scripts/check-linux.sh` and `bash scripts/linux-precheck.sh`. The precheck runs `git diff --check`.
   - Commit `docs: Linux preview`.
9. **Validation record.**
   - Add a dated `docs/VALIDATION.md` section listing only the commands actually run and their output summary, including "macOS CI not yet run".
   - Commit.

## 8. Testing

**`cargo test --locked` (54 tests after fix round 1; 39 at the first build: 27 fixture, workspace, notices and CLI tests plus 12 unit tests):**
- `fixtures.rs` (9 tests): agent prompt (20 cases); branch names (15); attention; workspace state (16 cases, with round trip); tmux environment and wrapper; status parse, rank and typed states; rollup (8, including prompt-on-screen cases); triage (two-sample rule, most urgent pane, numeric and case-insensitive branch order); jump (wrap, none).
- `workspace.rs` (14 tests, real Git):
  - Add and select; a missing folder and a plain folder.
  - Create then remove, keeping the branch; no new tabs while removing.
  - Dirty, main and locked removals refused, with nothing ended.
  - Close tab leaves one default tab; double close is blocked.
  - Remove repository keeps files.
  - Round trip with commands and env never persisted; a corrupt file restores the backup and keeps the unreadable copy; blocked storage is never overwritten.
  - A save failure is reported.
  - WindowState title, rows and notice; page plan; rewrap; zoom clamp and persistence; paths and shell; embedded tmux.conf written 0600.
- `notices.rs` (1): every registry crate in `Cargo.lock` is listed in `Notices/LINUX-RUST-CRATES.md`.
- `main.rs` (3): CLI parsing; version equals `release.json`, so a release bump must bump `linux/Cargo.toml`; help lists the shortcuts.

**Other checks:**
- `cargo clippy --locked --all-targets -- -D warnings` and `cargo fmt --all --check`, with `rustfmt.toml` max_width 160.
- **`Checks/linux_app_check.py`**, run as `xvfb-run -a -s "-screen 0 1280x800x24" python3 Checks/linux_app_check.py linux/target/debug/stirro`, takes about 38 s. It uses temporary XDG directories, cleans up its own tmux sessions, sets `LANG=C.UTF-8` and `GTK_A11Y=none`, and uses a fixture repository path with `é` and `'`. Its steps:
  1. `--help`, `--version` and a bad argument work with no DISPLAY.
  2. The window opens and the pane runs inside tmux.
  3. Idle CPU is below 15% (measured 0.3–1.0%).
  4. After SIGTERM and relaunch: same shell PID, marker not rewritten, saved tabs equal, one tmux session.
  5. `--add` with a unicode/quoted folder adds it and selects it.
  6. Ctrl+Shift+T opens a tab; a `(y/n)` prompt pushed to the bottom gives `awaitingInput` and the title `(1 waiting)`.
  7. The worktree stays waiting while another one is selected; Ctrl+Shift+A jumps back to it.
  8. Answering the prompt clears the waiting state.
  9. Ctrl+= gives 1.1 and writes `settings.json`; Ctrl+0 resets.
  10. Ctrl+Shift+W, then Tab and Return, closes the tab and ends its tmux session.
  11. Ctrl+Shift+N and typing `linux-check` creates and selects the worktree.
  12. Ctrl+Shift+Delete with confirmation deletes the checkout and keeps the branch.
  13. Remove Repository from Stirro forgets the folder and keeps its files.
  14. Ctrl+Shift+Q exits with status 0 and the shell survives.
  15. Without verification mode, `workspace.json` is in `$XDG_STATE_HOME/stirro` with mode 0600 in a 0700 directory.
  16. `STIRRO_TMUX=none` with `TMUX=/tmp/leaked` in the parent: the pane's `TMUX` is empty, the notice is shown, a `[Y/n]` prompt is detected from VTE text, and the shell ends when Stirro quits (zombies count as ended because the container's PID 1 may not reap).

  Pointer-only actions (select a sidebar row, a menu item) use the verification-only control file `<STIRRO_VERIFY_PATH>/stirro-control`, with lines `select <path>` or `action win.<name>`. Keyboard flows use xdotool. No window manager is needed under Xvfb.
- **Swift shared checks:** `scripts/linux-precheck.sh` on Linux (container job) and `scripts/check.sh` plus `swift test` on macOS (existing ci.yml).
- **CI:** `linux.yml` (Appendix G). It must pass `scripts/lint-workflows.sh` (verified with actionlint 1.7.12 linux_amd64) and `Checks/workflow_policy_check.py`.

## 9. Docs (step 8)

- **`docs/LINUX.md`** (in the tarball): what works, known gaps (OSC 7501 first), install from source on Ubuntu 24.04 and Fedora 40+, rustup, run, shortcuts, file locations and modes, recently-used.xbel, develop/test, CI (not a release gate; admins should require `linux-preview` and `swift-shared-checks`), and the manual checks (Wayland GNOME/KDE, HiDPI, screen reader, a real agent TUI prompt).
- **README.md:**
  - Keep the macOS 14+ badge.
  - Add `[![Linux preview](https://github.com/s96Abrar/stirro/actions/workflows/linux.yml/badge.svg?branch=main)](https://github.com/s96Abrar/stirro/actions/workflows/linux.yml)`.
  - Add a "Linux (preview)" section:
    > A separate GTK 4 + VTE front end in Rust lives in `linux/` (source only, no packages): worktrees, tmux-backed tabs that survive quitting, and waiting-for-input detection. Splits, scripts, notifications, diff and file views are macOS-only for now. See [docs/LINUX.md](docs/LINUX.md).
  - Qualify "Native and small: an 8.6 MB SwiftUI/AppKit app" and "An independent native macOS coding workspace" as describing **the macOS app**.
- **docs/FEATURE-PARITY.md:**
  - Add a column `Linux preview` after `Stirro 0.3 status` in all seven tables (header and `|---|` row).
  - Values by behavior:
    - **Implemented:** Local repository picker…; Existing Git worktree discovery…; New branch and worktree from HEAD; Plain folders…; Concurrent per-worktree command sessions; Embedded interactive PTY…; Session daemon reattach….
    - **Partial:** Live branch/file/PR sidebar state ("5 s roster, status marks"); Pin/unpin and prioritized… ("attention order only"); Worktree removal… ("guarded removal, branch kept"); Keyboard worktree jumps… ("Ctrl+Shift+A, tab cycling"); Terminal tabs… ("create/focus/close"); Persist selected worktree… ("no splits"); Explicit quit-and-terminate… ("close-tab confirmation only"); Terminal theme sync, fonts… ("zoom only"); Per-surface agent identity… ("screen prompts; no OSC 7501"); CLI repository/worktree… ("`stirro --add` only"); Context IDs exported… ("STIRRO_PANE_ID/WORKTREE_PATH/TAB_ID/ROOT_PATH/BRANCH"); Global/repository settings… ("validated workspace file with backup; zoom").
    - **None (same as macOS):** Analytics/crash reporting….
    - **Missing:** every other row.
- **Notices:** `Notices/LINUX-RUST-CRATES.md` (generated; source-only distribution note) and `Notices/LINUX-SYSTEM-LIBRARIES.md` (GTK 4 LGPL-2.1+, VTE LGPL-3.0+, GLib/Pango/GDK-Pixbuf LGPL-2.1+, Cairo LGPL-2.1/MPL-1.1, Graphene MIT; dynamically linked, not bundled; tmux ISC and Git GPL-2.0 run as separate processes).
- **AGENTS.md:** add a section:
  > `## Linux preview`
  > The Rust GTK 4 + VTE front end in `linux/` is a source-only preview, outside the release gate. Do not change `Sources/Stirro`, `Package.swift` or `Package.resolved` for Linux work. Shared behaviour is pinned by `Checks/fixtures`; change the Swift code, the Rust code and the fixture together. Run `bash scripts/check-linux.sh` on Linux and `make check` on macOS. See [docs/LINUX.md](docs/LINUX.md).
- **Makefile:** add `linux-build:` (`cd linux && cargo build --release --locked`) and `linux-check:` (`bash scripts/check-linux.sh`), and add both to `.PHONY`. Existing targets stay byte-identical.
- **CONTRIBUTING.md:** in "Without a Mac", mention `scripts/check-linux.sh` and that linux-precheck needs Swift (not in Ubuntu apt) and zsh. Shared behaviour changes need a fixture update.
- **CHANGELOG.md**, under Unreleased:
  > Linux preview: a GTK 4 + VTE front end in Rust (`linux/`, build from source)…
  > Development: shared JSON fixtures checked by both the Swift and the Rust code; Linux preview CI.
- **docs/README.md:** add a Linux row to the table; intro: "native macOS coding workspace, with a source-only Linux preview".
- **docs/TESTING.md:** add a "Linux preview" subsection with the commands from §8.
- **docs/PRIVACY.md:** Linux storage paths (state/config/runtime), modes 0700/0600, and the GTK folder picker possibly adding entries to `~/.local/share/recently-used.xbel`. No telemetry.
- **docs/RELEASING.md:** tagged releases remain macOS-only; `linux.yml` is not in the gate; bump `linux/Cargo.toml` `version` with `release.json` (a test enforces this).
- **docs/ARCHITECTURE.md:** a short "Linux preview" section (core and gtk split, WindowState, fixtures).
- **docs/VALIDATION.md:** step 9 entry with truthful results only.

## 10. Acceptance checklist (all must hold before merge)

- [ ] `git diff main -- Sources Package.swift Package.resolved Tests/StirroTests/RegressionTests.swift` is empty.
- [ ] `bash scripts/check-linux.sh` prints `PASS: Linux preview checks` (fmt, clippy, 54 tests, 21 Xvfb steps).
- [ ] `bash scripts/linux-precheck.sh` passes on Linux with Swift 6.2 and zsh, including `shared-fixture-check` and `workflow_policy_check`.
- [ ] `bash scripts/lint-workflows.sh` passes on Linux. The Darwin block is byte-identical (`git diff` shows it only moved inside `else`).
- [ ] `python3 Checks/release_policy_check.py` passes on Linux.
- [ ] macOS CI (`ci.yml`) is green on the PR: `check.sh` with `shared-fixture-check` and `swift test` with `SharedFixtureTests`. Until it is, report it as **pending**, never as passed.
- [ ] `linux.yml` jobs `linux-preview` and `swift-shared-checks` are green. Required-check status is requested from the repository admins.
- [ ] `stirro --help` and `--version` work with no display; unknown arguments exit 2.
- [ ] A fresh user following docs/LINUX.md on Ubuntu 24.04 can build, add a repository, create and remove a worktree, see `?` for a `(y/n)` prompt, quit and reopen to the same shell.
- [ ] Manual (recorded in VALIDATION only if actually done): Wayland session (GNOME), HiDPI, Orca labels on the sidebar and buttons, a real agent permission prompt.
- [ ] Notices cover every locked crate (test) and the system libraries. README, FEATURE-PARITY, PRIVACY and AGENTS are updated and truthful.

## 11. Risks

1. **The Mac XCTest and the Mac branch of SharedFixtureCheck are uncompiled here.** They use only existing internal APIs, and the Swift fixture logic passed on Linux. Mitigation: separate commits, revertible without touching Linux code.
2. **`standard_compare` approximates `localizedStandardCompare`** (case-insensitive, numeric runs). Locale-specific orderings (accents) may differ. The fixtures cover ASCII, numeric and mixed case. Add cases if bugs appear.
3. **Grapheme vs char counts** in `looks_like_shell_prompt` (≤200 and last mark). These differ from Swift only for combining sequences; harmless.
4. **`rewrap` wide-character table** is approximate (no unicode-width crate). It only matters in `STIRRO_TMUX=none` mode.
5. **Sidebar selection by keyboard and mouse** is verified through `stirro-control`, not a real click. Manual check.
6. **AlertDialog keyboard order** (the check presses Tab then Return): if a GTK update changes the focus order, step 10/12/13 fails loudly rather than silently.
7. **No urgency hint in GTK 4**, so only the title shows "(N waiting)". Notifications are Phase 2.
8. **Hidden notebooks hold unmapped VTE widgets** at 80×24 until shown; tmux resizes when they are mapped. Verified that detection still works (step 7).
9. **System GTK/VTE floor:** 4.14/0.76 is enforced by `check-linux.sh`. Debian 12 and Ubuntu 22.04 are unsupported (documented).
10. **The container digest and toolchain pins go stale.** Bump them deliberately; `workflow_policy_check` keeps them pinned.

## 12. Gotchas found while prototyping (tell the implementer)

- **RefCell:** `for x in self.workspace.borrow().all_panes() { self.workspace.borrow_mut()… }` panics, because the temporary `Ref` lives for the whole `for` statement. Collect into a local first (already done in `App::refresh`).
- **Callbacks:** `this.callback.borrow().as_ref()` inside `if let` caused E0597. Bind `let callback = this.on_x.borrow();` first.
- **Method name clashes:** `paste_clipboard` exists on both `vte::TerminalExt` and `TextBufferExt` (call `TerminalExt::paste_clipboard(&t)`). `activate_action` exists on both `WidgetExt` and `ActionGroupExt` (call `WidgetExt::activate_action`).
- **glib 0.22** has no `unix_signal_add_local`; use the `glib-unix` crate.
- **`text_format`** needs vte4 feature `v0_76`.
- **tmux pane targets** need a trailing colon: `-t '=stirro-ID:'`.
- **A prompt must be in the bottom 12 rows**, as on the Mac. The check prints 80 blank lines before the prompt.
- **`--add` of a plain folder:** after `apply_listing`, select `trees[root].first()`. The Git listing itself fails for folders.

---

## Appendix A: `linux/crates/stirro-gtk/src/terminal.rs` (verbatim, compiled)

```rust
//! One VTE terminal per saved pane. Created once per pane id for every saved
//! pane (also in worktrees that are not selected), so attention detection
//! works everywhere after a relaunch.
use stirro_core::rows;
use stirro_core::state::{Id, PaneRecord};
use stirro_core::status::TerminalState;
use stirro_core::tmux::{self, Backend};
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use vte::prelude::*;

/// What every pane is launched with.
#[derive(Clone)]
pub struct Launch {
    pub backend: Backend,
    pub config: PathBuf,
    pub shell: String,
}

pub struct Pane {
    pub id: Id,
    pub terminal: vte::Terminal,
    /// The notebook page: hint bar above the scrolling terminal.
    pub page: gtk::Box,
    hint: gtk::Label,
    state: RefCell<TerminalState>,
    pid: Cell<i32>,
    /// tmux session name when this pane is persistent.
    pub session: Option<String>,
}

impl Pane {
    /// Builds the terminal and starts its process. `on_change` runs (on the main
    /// thread) when the state changes; the pane holds no strong reference to itself.
    pub fn spawn(record: &PaneRecord, path: &str, launch: &Launch, font_scale: f64, on_change: Rc<dyn Fn()>) -> Rc<Pane> {
        let terminal = vte::Terminal::new();
        terminal.set_hexpand(true);
        terminal.set_vexpand(true);
        terminal.set_scrollback_lines(10_000);
        terminal.set_font_scale(font_scale);
        let background = gtk::gdk::RGBA::new(0.055, 0.065, 0.06, 1.0);
        let foreground = gtk::gdk::RGBA::new(0.85, 0.87, 0.85, 1.0);
        terminal.set_colors(Some(&foreground), Some(&background), &[]);
        let scroller = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).child(&terminal).build();
        let hint = gtk::Label::builder().visible(false).xalign(0.0).wrap(true).margin_start(8).margin_end(8).margin_top(4).margin_bottom(4).build();
        hint.add_css_class("dim-label");
        let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
        page.append(&hint);
        page.append(&scroller);

        let session = match &launch.backend {
            Backend::Tmux(_) => Some(tmux::session_name(&record.id.upper())),
            _ => None,
        };
        let pane = Rc::new(Pane { id: record.id, terminal, page, hint, state: RefCell::new(TerminalState::Starting), pid: Cell::new(0), session });

        let weak = Rc::downgrade(&pane);
        let changed = on_change.clone();
        pane.terminal.connect_child_exited(move |_, status| {
            let Some(pane) = weak.upgrade() else { return };
            let state = TerminalState::from_wait_status(status);
            let detail = match &state {
                TerminalState::Exited(Some(code)) => format!("exit status {code}"),
                _ => "stopped by a signal".to_string(),
            };
            pane.hint.set_label(&format!("Session ended ({detail}). Close this tab with Ctrl+Shift+W or open a new one with Ctrl+Shift+T."));
            pane.hint.set_visible(true);
            *pane.state.borrow_mut() = state;
            changed();
        });

        // Environment: Stirro's own, with multiplexer context stripped. NO_PARENT_ENVV
        // stops VTE from merging the parent environment back in (it would restore TMUX).
        let mut environment = tmux::environment(&stirro_core::paths::current_environment());
        environment.extend(record.environment.clone());
        environment.insert("STIRRO_PANE_ID".into(), record.id.upper());
        environment.insert("STIRRO_WORKTREE_PATH".into(), path.into());
        let envv: Vec<String> = environment.iter().map(|(k, v)| format!("{k}={v}")).collect();

        let mut argv = vec![launch.shell.clone(), "-l".to_string()];
        if let Some(command) = &record.command {
            // Same shape as ScriptLaunch.command, with this shell: run once, report the exit, stay interactive.
            let wrapped = format!(
                "{} -l -c {}; stirro_status=$?; printf '\\n[Stirro script exited: %s]\\n' \"$stirro_status\"; exec {} -l",
                launch.shell,
                tmux::quote(command),
                launch.shell
            );
            argv = vec!["/bin/sh".into(), "-c".into(), wrapped];
        }
        if let (Backend::Tmux(tmux_path), Some(name)) = (&launch.backend, &pane.session) {
            let wrapper = tmux::wrapper(name, path, &argv, Some(tmux_path), &launch.config.to_string_lossy());
            argv = vec!["/bin/sh".into(), "-c".into(), wrapper];
        }
        let argv_refs: Vec<&str> = argv.iter().map(String::as_str).collect();
        let envv_refs: Vec<&str> = envv.iter().map(String::as_str).collect();
        let flags = glib::SpawnFlags::from_bits_retain(vte::ffi::VTE_SPAWN_NO_PARENT_ENVV as u32);
        let weak = Rc::downgrade(&pane);
        pane.terminal.spawn_async(
            vte::PtyFlags::DEFAULT,
            Some(path),
            &argv_refs,
            &envv_refs,
            flags,
            || {},
            -1,
            gtk::gio::Cancellable::NONE,
            move |result| {
                let Some(pane) = weak.upgrade() else { return };
                match result {
                    Ok(pid) => {
                        pane.pid.set(pid.0);
                        if *pane.state.borrow() == TerminalState::Starting {
                            *pane.state.borrow_mut() = TerminalState::Shell;
                        }
                    }
                    Err(error) => *pane.state.borrow_mut() = TerminalState::LaunchFailed(error.message().to_string()),
                }
                on_change();
            },
        );
        pane
    }

    pub fn state(&self) -> TerminalState {
        self.state.borrow().clone()
    }

    /// Bottom screen rows without tmux: VTE's visible text re-wrapped to the column count.
    pub fn vte_rows(&self) -> Vec<String> {
        let text = self.terminal.text_format(vte::Format::Text).map(|t| t.to_string()).unwrap_or_default();
        rows::rewrap(&text, self.terminal.column_count().max(1) as usize, self.terminal.row_count().max(1) as usize)
    }

    /// Stops the pane's foreground program group, then hangs up its client/shell.
    pub fn end(&self) {
        if let Some(pty) = self.terminal.pty() {
            let fd = std::os::fd::AsRawFd::as_raw_fd(&pty.fd());
            unsafe {
                let group = libc::tcgetpgrp(fd);
                if group > 0 && group != libc::getpgrp() {
                    libc::kill(-group, libc::SIGTERM);
                }
            }
        }
        if self.pid.get() > 0 {
            unsafe { libc::kill(self.pid.get(), libc::SIGHUP) };
        }
        *self.state.borrow_mut() = TerminalState::Ended;
    }
}
```

## Appendix B: `linux/crates/stirro-gtk/src/window.rs` (verbatim, compiled)

```rust
//! Widgets, and `apply`, which makes them match a `WindowState`. All decisions
//! (what rows, which pages, which title) are made in stirro-core's `window_state`.
use stirro_core::state::Id;
use stirro_core::window_state::{plan_pages, same_rows, PageOp, SidebarRow, WindowState};
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

pub struct Notebook {
    pub widget: gtk::Notebook,
    pub pages: Vec<Id>,
}

/// Callbacks set by main.rs; kept in RefCells so the window holds no strong App reference.
pub type PathCallback = RefCell<Option<Box<dyn Fn(String)>>>;
pub type TabCallback = RefCell<Option<Box<dyn Fn(String, Id)>>>;

pub struct Window {
    pub window: gtk::ApplicationWindow,
    sidebar: gtk::ListBox,
    rows: RefCell<Vec<(SidebarRow, gtk::Label)>>,
    stack: gtk::Stack,
    branch: gtk::Label,
    path: gtk::Label,
    notice: gtk::Label,
    persistent_notice: gtk::Label,
    pub notebooks: RefCell<BTreeMap<String, Notebook>>,
    /// True while `apply` changes widgets, so their signals are not taken as user actions.
    syncing: Cell<bool>,
    pub on_select: PathCallback,
    pub on_switch_tab: TabCallback,
    pub on_close_tab: TabCallback,
}

fn menu() -> gio::Menu {
    let menu = gio::Menu::new();
    let workspace = gio::Menu::new();
    workspace.append(Some("Add Repository or Folder…"), Some("win.add-repository"));
    workspace.append(Some("New Worktree…"), Some("win.new-worktree"));
    workspace.append(Some("Remove Worktree…"), Some("win.remove-worktree"));
    workspace.append(Some("Remove Repository from Stirro…"), Some("win.remove-repository"));
    menu.append_section(None, &workspace);
    let tabs = gio::Menu::new();
    tabs.append(Some("New Tab"), Some("win.new-tab"));
    tabs.append(Some("Close Tab"), Some("win.close-tab"));
    tabs.append(Some("Next Worktree Needing Attention"), Some("win.next-attention"));
    menu.append_section(None, &tabs);
    let view = gio::Menu::new();
    view.append(Some("Zoom In"), Some("win.zoom-in"));
    view.append(Some("Zoom Out"), Some("win.zoom-out"));
    view.append(Some("Normal Size"), Some("win.zoom-reset"));
    menu.append_section(None, &view);
    let app = gio::Menu::new();
    app.append(Some("Keyboard Shortcuts"), Some("win.shortcuts"));
    app.append(Some("Quit (terminals keep running)"), Some("app.quit"));
    menu.append_section(None, &app);
    menu
}

impl Window {
    pub fn new(application: &gtk::Application) -> Rc<Window> {
        let window = gtk::ApplicationWindow::builder().application(application).title("Stirro").default_width(1100).default_height(700).build();
        let header = gtk::HeaderBar::new();
        let add = gtk::Button::from_icon_name("list-add-symbolic");
        add.set_action_name(Some("win.add-repository"));
        add.set_tooltip_text(Some("Add a repository or folder (Ctrl+Shift+O)"));
        add.update_property(&[gtk::accessible::Property::Label("Add repository or folder")]);
        let new_worktree = gtk::Button::with_label("New worktree");
        new_worktree.set_action_name(Some("win.new-worktree"));
        new_worktree.set_tooltip_text(Some("Create a branch with its own checkout (Ctrl+Shift+N)"));
        header.pack_start(&add);
        header.pack_start(&new_worktree);
        let menu_button = gtk::MenuButton::builder().icon_name("open-menu-symbolic").menu_model(&menu()).tooltip_text("Menu").build();
        menu_button.update_property(&[gtk::accessible::Property::Label("Main menu")]);
        let new_tab = gtk::Button::from_icon_name("tab-new-symbolic");
        new_tab.set_action_name(Some("win.new-tab"));
        new_tab.set_tooltip_text(Some("New terminal tab (Ctrl+Shift+T)"));
        new_tab.update_property(&[gtk::accessible::Property::Label("New terminal tab")]);
        header.pack_end(&menu_button);
        header.pack_end(&new_tab);
        window.set_titlebar(Some(&header));

        let sidebar = gtk::ListBox::new();
        sidebar.add_css_class("navigation-sidebar");
        sidebar.update_property(&[gtk::accessible::Property::Label("Repositories and worktrees")]);
        let sidebar_scroll = gtk::ScrolledWindow::builder().hscrollbar_policy(gtk::PolicyType::Never).vexpand(true).child(&sidebar).build();

        let branch = gtk::Label::builder().xalign(0.0).build();
        branch.add_css_class("heading");
        let path = gtk::Label::builder().xalign(0.0).ellipsize(gtk::pango::EllipsizeMode::Middle).selectable(true).build();
        path.add_css_class("dim-label");
        path.add_css_class("monospace");
        let heading =
            gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(2).margin_start(12).margin_end(12).margin_top(8).margin_bottom(8).build();
        heading.append(&branch);
        heading.append(&path);

        let stack = gtk::Stack::new();
        stack.set_vexpand(true);
        stack.add_named(&empty_state(), Some("empty"));

        let notice = gtk::Label::builder().visible(false).xalign(0.0).wrap(true).margin_start(12).margin_end(12).margin_top(4).margin_bottom(4).build();
        let persistent_notice =
            gtk::Label::builder().visible(false).xalign(0.0).wrap(true).margin_start(12).margin_end(12).margin_top(4).margin_bottom(4).build();
        persistent_notice.add_css_class("warning");
        let main = gtk::Box::new(gtk::Orientation::Vertical, 0);
        main.append(&heading);
        main.append(&stack);
        main.append(&notice);
        main.append(&persistent_notice);

        let paned = gtk::Paned::builder()
            .orientation(gtk::Orientation::Horizontal)
            .start_child(&sidebar_scroll)
            .end_child(&main)
            .position(260)
            .shrink_start_child(false)
            .build();
        window.set_child(Some(&paned));

        let this = Rc::new(Window {
            window,
            sidebar,
            rows: RefCell::new(Vec::new()),
            stack,
            branch,
            path,
            notice,
            persistent_notice,
            notebooks: RefCell::new(BTreeMap::new()),
            syncing: Cell::new(false),
            on_select: RefCell::new(None),
            on_switch_tab: RefCell::new(None),
            on_close_tab: RefCell::new(None),
        });
        let weak = Rc::downgrade(&this);
        this.sidebar.connect_row_selected(move |_, row| {
            let (Some(this), Some(row)) = (weak.upgrade(), row) else { return };
            if this.syncing.get() {
                return;
            }
            let path = match this.rows.borrow().get(row.index() as usize) {
                Some((SidebarRow::Worktree { path, .. }, _)) => path.clone(),
                _ => return,
            };
            let callback = this.on_select.borrow();
            if let Some(select) = callback.as_ref() {
                select(path);
            }
        });
        this
    }

    /// Makes the widgets match `state`. `page` returns the notebook page widget of a pane.
    pub fn apply(self: &Rc<Self>, state: &WindowState, page: &dyn Fn(Id) -> Option<gtk::Widget>) {
        self.syncing.set(true);
        self.window.set_title(Some(&state.title));
        self.apply_sidebar(&state.sidebar);
        for (path, tabs, active) in &state.notebooks {
            self.apply_notebook(path, tabs, *active, page);
        }
        let wanted: Vec<&String> = state.notebooks.iter().map(|(p, _, _)| p).collect();
        let gone: Vec<String> = self.notebooks.borrow().keys().filter(|p| !wanted.contains(p)).cloned().collect();
        for path in gone {
            if let Some(notebook) = self.notebooks.borrow_mut().remove(&path) {
                self.stack.remove(&notebook.widget);
            }
        }
        match (&state.selected, &state.header) {
            (Some(path), Some((branch, full))) if self.notebooks.borrow().contains_key(path) => {
                self.stack.set_visible_child_name(path);
                self.branch.set_label(branch);
                self.path.set_label(full);
            }
            _ => {
                self.stack.set_visible_child_name("empty");
                self.branch.set_label("");
                self.path.set_label("");
            }
        }
        self.notice.set_visible(state.notice.is_some());
        self.notice.set_label(state.notice.as_deref().unwrap_or(""));
        self.persistent_notice.set_visible(state.persistent_notice.is_some());
        self.persistent_notice.set_label(state.persistent_notice.as_deref().unwrap_or(""));
        self.syncing.set(false);
    }

    fn apply_sidebar(&self, desired: &[SidebarRow]) {
        let mut rows = self.rows.borrow_mut();
        let current: Vec<SidebarRow> = rows.iter().map(|(row, _)| row.clone()).collect();
        if !same_rows(&current, desired) {
            // Structure changed: rebuild. Otherwise labels are updated in place to keep focus.
            self.sidebar.remove_all();
            rows.clear();
            for row in desired {
                let label = gtk::Label::builder().xalign(0.0).margin_start(if matches!(row, SidebarRow::Worktree { .. }) { 12 } else { 0 }).build();
                let item = gtk::ListBoxRow::builder().child(&label).build();
                if let SidebarRow::Heading { .. } = row {
                    item.set_selectable(false);
                    item.set_activatable(false);
                }
                self.sidebar.append(&item);
                rows.push((SidebarRow::Heading { root: String::new(), name: String::new() }, label));
            }
        }
        for (index, row) in desired.iter().enumerate() {
            let (stored, label) = &mut rows[index];
            if stored != row {
                label.set_markup(&row.markup());
                label.set_tooltip_text(Some(&row.tooltip()));
                if let Some(item) = self.sidebar.row_at_index(index as i32) {
                    item.update_property(&[gtk::accessible::Property::Label(&row.accessible_label())]);
                }
                *stored = row.clone();
            }
            if let SidebarRow::Worktree { selected: true, .. } = row {
                let item = self.sidebar.row_at_index(index as i32);
                if self.sidebar.selected_row() != item {
                    self.sidebar.select_row(item.as_ref());
                }
            }
        }
        if !desired.iter().any(|r| matches!(r, SidebarRow::Worktree { selected: true, .. })) {
            self.sidebar.unselect_all();
        }
    }

    fn apply_notebook(
        self: &Rc<Self>,
        path: &str,
        tabs: &[stirro_core::window_state::TabView],
        active: Option<usize>,
        page: &dyn Fn(Id) -> Option<gtk::Widget>,
    ) {
        if !self.notebooks.borrow().contains_key(path) {
            let widget = gtk::Notebook::builder().scrollable(true).build();
            let weak = Rc::downgrade(self);
            let owner = path.to_string();
            widget.connect_switch_page(move |_, _, index| {
                let Some(this) = weak.upgrade() else { return };
                if this.syncing.get() {
                    return;
                }
                let id = this.notebooks.borrow().get(&owner).and_then(|n| n.pages.get(index as usize).copied());
                let callback = this.on_switch_tab.borrow();
                if let (Some(id), Some(switch)) = (id, callback.as_ref()) {
                    switch(owner.clone(), id);
                }
            });
            self.stack.add_named(&widget, Some(path));
            self.notebooks.borrow_mut().insert(path.to_string(), Notebook { widget, pages: Vec::new() });
        }
        let mut notebooks = self.notebooks.borrow_mut();
        let notebook = notebooks.get_mut(path).expect("notebook");
        let desired: Vec<Id> = tabs.iter().map(|t| t.id).collect();
        for op in plan_pages(&notebook.pages, &desired) {
            match op {
                PageOp::Remove(index) => {
                    notebook.widget.remove_page(Some(index as u32));
                    notebook.pages.remove(index);
                }
                PageOp::Append(id) => {
                    let tab = tabs.iter().find(|t| t.id == id).expect("tab");
                    let Some(child) = page(tab.pane) else { continue };
                    if let Some(parent) = child.parent().and_downcast::<gtk::Notebook>() {
                        parent.detach_tab(&child);
                    }
                    notebook.widget.append_page(&child, Some(&self.tab_label(path, tab)));
                    notebook.pages.push(id);
                }
            }
        }
        if let Some(index) = active {
            if notebook.widget.current_page() != Some(index as u32) {
                notebook.widget.set_current_page(Some(index as u32));
            }
        }
    }

    fn tab_label(self: &Rc<Self>, path: &str, tab: &stirro_core::window_state::TabView) -> gtk::Box {
        let label = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        label.append(&gtk::Label::new(Some(&tab.name)));
        let close = gtk::Button::from_icon_name("window-close-symbolic");
        close.set_has_frame(false);
        close.set_tooltip_text(Some("Close tab (Ctrl+Shift+W)"));
        close.update_property(&[gtk::accessible::Property::Label("Close tab")]);
        let (weak, path, id) = (Rc::downgrade(self), path.to_string(), tab.id);
        close.connect_clicked(move |_| {
            let Some(this) = weak.upgrade() else { return };
            let callback = this.on_close_tab.borrow();
            if let Some(close) = callback.as_ref() {
                close(path.clone(), id);
            }
        });
        label.append(&close);
        label
    }
}

fn empty_state() -> gtk::Box {
    let content = gtk::Box::builder().orientation(gtk::Orientation::Vertical).spacing(12).valign(gtk::Align::Center).halign(gtk::Align::Center).build();
    let title = gtk::Label::builder().label("Room to branch out.").build();
    title.add_css_class("title-1");
    let text = gtk::Label::builder()
        .label("Stirro gives each coding task its own Git worktree and terminal.\nAdd a repository to start. Terminals keep running in tmux after you quit.")
        .justify(gtk::Justification::Center)
        .wrap(true)
        .build();
    text.add_css_class("dim-label");
    let button = gtk::Button::with_label("Add a repository or folder…");
    button.set_action_name(Some("win.add-repository"));
    button.add_css_class("suggested-action");
    button.add_css_class("pill");
    let shortcuts = gtk::Label::builder()
        .label("Ctrl+Shift+O add repository · Ctrl+Shift+N new worktree · Ctrl+Shift+T new tab · Ctrl+Shift+A next waiting worktree")
        .wrap(true)
        .justify(gtk::Justification::Center)
        .build();
    shortcuts.add_css_class("dim-label");
    content.append(&title);
    content.append(&text);
    content.append(&button);
    content.append(&shortcuts);
    content
}

/// A modal list of every shortcut (menu "Keyboard Shortcuts", Ctrl+?).
pub fn show_shortcuts(parent: &gtk::Window) {
    let text = crate::SHORTCUTS.iter().map(|(keys, what)| format!("{keys:<22} {what}")).collect::<Vec<_>>().join("\n");
    let dialog = gtk::AlertDialog::builder().modal(true).message("Keyboard shortcuts").detail(text).buttons(["Close"]).build();
    glib::spawn_future_local(glib::clone!(
        #[weak]
        parent,
        async move {
            let _ = dialog.choose_future(Some(&parent)).await;
        }
    ));
}
```

## Appendix C: `linux/crates/stirro-gtk/src/app.rs`, the fragile parts (verbatim, compiled; the rest of the file is in the tarball)

The file opens with the `App` struct and `App::new`, which builds the backend, the `materialize_config` path, the `Storage` and the login shell. The action methods (`add_path`, `add_repository`, `select`, `new_tab`, `switch_tab`, `cycle_tab`, `close_active_tab`, `close_tab`, `new_worktree`, `create_worktree`, `remove_worktree`, `remove_repository`, `next_attention`, `zoom`, `copy`, `paste`) and the verification-only `run_verification_commands` and `write_runtime` are in the tarball. Each follows the same pattern as `close_tab` and `remove_worktree_confirmed` below.

```rust
    /// Coalesces many model changes into one `refresh` on the next main-loop turn.
    pub fn changed(self: &Rc<Self>) {
        if self.refresh_pending.replace(true) {
            return;
        }
        glib::idle_add_local_once(glib::clone!(
            #[weak(rename_to = app)]
            self,
            move || {
                app.refresh_pending.set(false);
                app.refresh();
            }
        ));
    }

    /// Creates terminals for every saved pane (all worktrees), then applies the WindowState.
    pub fn refresh(self: &Rc<Self>) {
        let Some(window) = self.window.borrow().clone() else { return };
        // Collect first: the loop body borrows the workspace mutably.
        let saved_panes = self.workspace.borrow().all_panes();
        for (path, record) in saved_panes {
            if !self.panes.borrow().contains_key(&record.id) {
                let weak = Rc::downgrade(self);
                let on_change: Rc<dyn Fn()> = Rc::new(move || {
                    if let Some(app) = weak.upgrade() {
                        app.changed();
                    }
                });
                let pane = Pane::spawn(&record, &path, &self.launch, self.settings.borrow().font_scale, on_change);
                self.panes.borrow_mut().insert(record.id, pane);
                self.workspace.borrow_mut().clear_command(record.id);
            }
        }
        let state = WindowState::from(&self.workspace.borrow());
        let panes = self.panes.borrow();
        window.apply(&state, &|id| panes.get(&id).map(|pane| pane.page.clone().upcast()));
        drop(panes);
        self.write_runtime(&state);
        self.show_error_if_needed();
    }

    fn show_error_if_needed(self: &Rc<Self>) {
        if self.showing_error.get() {
            return;
        }
        let Some(message) = self.workspace.borrow().error.clone() else { return };
        self.showing_error.set(true);
        let parent = self.gtk_window();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                dialogs::error(&parent, &stirro_core::workspace::explain(&message)).await;
                app.showing_error.set(false);
                // A newer error that arrived while this one was shown is shown next.
                let mut workspace = app.workspace.borrow_mut();
                if workspace.error.as_deref() == Some(message.as_str()) {
                    workspace.error = None;
                }
                drop(workspace);
                app.changed();
                app.focus_terminal();
            }
        ));
    }

    fn sample(&self) -> impl Fn(Id) -> PaneSample + '_ {
        move |id| {
            let panes = self.panes.borrow();
            let Some(pane) = panes.get(&id) else { return PaneSample { state: None, prompt_on_screen: false } };
            let state = pane.state();
            let prompt = state.samples_screen() && {
                let rows = match &pane.session {
                    Some(_) => self.captured.borrow().get(&id).cloned().unwrap_or_default(),
                    None => pane.vte_rows(),
                };
                let bottom = stirro_core::rows::bottom(rows, agent_prompt::ROWS_TO_SCAN);
                agent_prompt::awaits_input(&bottom)
            };
            PaneSample { state: Some(state), prompt_on_screen: prompt }
        }
    }

    /// Every poll interval: list worktrees (only while the window is active), capture
    /// tmux screens on a worker thread, then commit a status sample.
    pub fn tick(self: &Rc<Self>) {
        self.run_verification_commands();
        if self.ticking.replace(true) {
            return;
        }
        let active = self.window.borrow().as_ref().is_some_and(|w| w.window.is_active()) || self.verification.is_some();
        let roots = self.workspace.borrow().roots().to_vec();
        let sessions: Vec<(Id, String)> = self.panes.borrow().values().filter_map(|p| p.session.clone().map(|s| (p.id, s))).collect();
        let tmux_path = match &self.launch.backend {
            Backend::Tmux(path) => Some(path.clone()),
            _ => None,
        };
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let work = gio::spawn_blocking(move || {
                    let listing = if active { Some(Workspace::list_roots(&roots)) } else { None };
                    let captured: BTreeMap<Id, Vec<String>> = match &tmux_path {
                        Some(tmux) => sessions.iter().filter_map(|(id, name)| tmux::capture_rows(name, tmux).map(|rows| (*id, rows))).collect(),
                        None => BTreeMap::new(),
                    };
                    (listing, captured)
                });
                let Ok((listing, captured)) = work.await else {
                    app.ticking.set(false);
                    return;
                };
                *app.captured.borrow_mut() = captured;
                if let Some(listing) = listing {
                    app.workspace.borrow_mut().apply_listing(listing);
                }
                let sample = app.sample();
                app.workspace.borrow_mut().record_status_snapshot(&sample);
                drop(sample);
                app.ticking.set(false);
                app.changed();
            }
        ));
    }

    pub fn close_tab(self: &Rc<Self>, path: String, id: Id) {
        let parent = self.gtk_window();
        glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = app)]
            self,
            async move {
                let detail =
                    "Closing a tab ends its terminal session and any program running in it. Quitting Stirro (Ctrl+Shift+Q) keeps sessions running instead.";
                if !dialogs::confirm(&parent, "Close this tab?", detail, "Close Tab").await {
                    app.focus_terminal();
                    return;
                }
                let Some(job) = app.workspace.borrow_mut().prepare_close_tab(&path, id) else { return };
                let result = gio::spawn_blocking(move || job.run()).await.unwrap_or_else(|_| Err("The worker thread failed.".into()));
                let ended = app.workspace.borrow_mut().finish_close_tab(&path, id, result);
                app.drop_panes(&ended);
                app.changed();
                app.focus_terminal_soon();
            }
        ));
    }

    async fn remove_worktree_confirmed(self: &Rc<Self>, tree: Worktree) {
        let Some(job) = self.workspace.borrow_mut().prepare_remove(&tree) else {
            self.changed();
            return;
        };
        let (job, outcome) = gio::spawn_blocking(move || {
            let outcome = job.run();
            (job, outcome)
        })
        .await
        .expect("worker thread");
        let removed = matches!(outcome, stirro_core::workspace::RemoveOutcome::Removed);
        let ended = self.workspace.borrow_mut().finish_remove(&job, outcome);
        if removed {
            self.drop_panes(&ended);
        } else {
            self.end_panes(&ended);
        }
        let roots = self.workspace.borrow().roots().to_vec();
        let listing = gio::spawn_blocking(move || Workspace::list_roots(&roots)).await.unwrap_or_default();
        self.workspace.borrow_mut().apply_listing(listing);
        self.changed();
    }
```

## Appendix D: `linux/crates/stirro-gtk/src/main.rs`, the wiring (verbatim, compiled; constants, `usage()`, `parse()` and tests are in the tarball)

```rust
type Action = (&'static str, Box<dyn Fn(&Rc<App>)>);

fn install_actions(app: &Rc<App>, window: &gtk::ApplicationWindow) {
    let actions: Vec<Action> = vec![
        ("add-repository", Box::new(|a| a.add_repository())),
        ("new-worktree", Box::new(|a| a.new_worktree())),
        ("remove-worktree", Box::new(|a| a.remove_worktree())),
        ("remove-repository", Box::new(|a| a.remove_repository())),
        ("new-tab", Box::new(|a| a.new_tab())),
        ("close-tab", Box::new(|a| a.close_active_tab())),
        ("next-tab", Box::new(|a| a.cycle_tab(1))),
        ("previous-tab", Box::new(|a| a.cycle_tab(-1))),
        ("next-attention", Box::new(|a| a.next_attention())),
        ("copy", Box::new(|a| a.copy())),
        ("paste", Box::new(|a| a.paste())),
        ("zoom-in", Box::new(|a| a.zoom(1))),
        ("zoom-out", Box::new(|a| a.zoom(-1))),
        ("zoom-reset", Box::new(|a| a.zoom(0))),
        ("shortcuts", Box::new(|a| window::show_shortcuts(&a.window.borrow().as_ref().unwrap().window.clone().upcast()))),
    ];
    for (name, run) in actions {
        let action = gio::SimpleAction::new(name, None);
        let weak = Rc::downgrade(app);
        action.connect_activate(move |_, _| {
            if let Some(app) = weak.upgrade() {
                run(&app);
            }
        });
        window.add_action(&action);
    }
    for (action, accels) in ACCELS {
        app.application.set_accels_for_action(action, accels);
    }
}

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // --help, --version and argument errors never start GTK (no display needed).
    match parse(&args) {
        Ok(Cli::Help) => {
            print!("{}", usage());
            return glib::ExitCode::SUCCESS;
        }
        Ok(Cli::Version) => {
            println!("Stirro {VERSION} (Linux preview)");
            return glib::ExitCode::SUCCESS;
        }
        Ok(Cli::Run { .. }) => {}
        Err(message) => {
            eprintln!("stirro: {message}\n\n{}", usage());
            return glib::ExitCode::from(2);
        }
    }
    let verification = std::env::var_os("STIRRO_VERIFY_PATH").map(std::path::PathBuf::from);
    // Unique by default (a second launch focuses the first window and forwards --add);
    // verification runs are isolated. Without a session bus GLib runs non-unique.
    let mut flags = gio::ApplicationFlags::HANDLES_COMMAND_LINE;
    if verification.is_some() {
        flags |= gio::ApplicationFlags::NON_UNIQUE;
    }
    let application = gtk::Application::builder().application_id(APP_ID).flags(flags).build();
    let state: Rc<RefCell<Option<Rc<App>>>> = Rc::new(RefCell::new(None));

    application.connect_startup(glib::clone!(
        #[strong]
        state,
        #[strong]
        verification,
        move |application| {
            if let Some(settings) = gtk::Settings::default() {
                settings.set_gtk_application_prefer_dark_theme(true);
            }
            let app = App::new(application, verification.clone());
            let quit = gio::SimpleAction::new("quit", None);
            quit.connect_activate(glib::clone!(
                #[weak]
                application,
                move |_, _| application.quit()
            ));
            application.add_action(&quit);
            *state.borrow_mut() = Some(app);
        }
    ));

    // On quit, plain (non-tmux) shells are hung up; tmux sessions are left running.
    application.connect_shutdown(glib::clone!(
        #[strong]
        state,
        move |_| {
            if let Some(app) = state.borrow().as_ref() {
                app.panes.borrow().values().filter(|pane| pane.session.is_none()).for_each(|pane| pane.end());
            }
        }
    ));

    application.connect_activate(glib::clone!(
        #[strong]
        state,
        move |application| {
            let Some(app) = state.borrow().clone() else { return };
            if let Some(window) = app.window.borrow().as_ref() {
                window.window.present();
                return;
            }
            let window = window::Window::new(application);
            install_actions(&app, &window.window);
            let weak = Rc::downgrade(&app);
            *window.on_select.borrow_mut() = Some(Box::new(move |path| {
                if let Some(app) = weak.upgrade() {
                    app.select(&path);
                }
            }));
            let weak = Rc::downgrade(&app);
            *window.on_switch_tab.borrow_mut() = Some(Box::new(move |path, id| {
                if let Some(app) = weak.upgrade() {
                    app.switch_tab(&path, id);
                }
            }));
            let weak = Rc::downgrade(&app);
            *window.on_close_tab.borrow_mut() = Some(Box::new(move |path, id| {
                if let Some(app) = weak.upgrade() {
                    app.close_tab(path, id);
                }
            }));
            window.window.present();
            *app.window.borrow_mut() = Some(window);
            app.refresh();
            app.tick();
            let weak = Rc::downgrade(&app);
            glib::timeout_add_local(app.poll_interval(), move || match weak.upgrade() {
                Some(app) => {
                    app.tick();
                    glib::ControlFlow::Continue
                }
                None => glib::ControlFlow::Break,
            });
            app.focus_terminal_soon();
        }
    ));

    application.connect_command_line(glib::clone!(
        #[strong]
        state,
        move |application, command_line| {
            let args: Vec<String> = command_line.arguments().iter().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
            application.activate();
            let cwd = command_line.cwd().unwrap_or_else(|| std::path::PathBuf::from("/"));
            if let (Ok(Cli::Run { add }), Some(app)) = (parse(&args), state.borrow().clone()) {
                for path in add {
                    let absolute = if path.starts_with('/') { std::path::PathBuf::from(&path) } else { cwd.join(&path) };
                    app.add_path(absolute.to_string_lossy().into_owned());
                }
            }
            glib::ExitCode::SUCCESS
        }
    ));

    // SIGTERM/SIGINT/SIGHUP quit like Ctrl+Shift+Q: tmux sessions keep running.
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        glib_unix::unix_signal_add_local(
            signal,
            glib::clone!(
                #[weak]
                application,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    application.quit();
                    glib::ControlFlow::Break
                }
            ),
        );
    }
    application.run_with_args(&std::env::args().collect::<Vec<_>>())
}
```
`ACCELS` (also in the tarball):
- `win.add-repository` `<Control><Shift>o`; `win.new-worktree` `…n`; `win.new-tab` `…t`; `win.close-tab` `…w`; `win.remove-worktree` `<Control><Shift>Delete`; `win.next-attention` `…a`; `win.copy` `…c`; `win.paste` `…v`.
- `win.next-tab` `<Control>Page_Down`; `win.previous-tab` `<Control>Page_Up`.
- `win.zoom-in` `<Control>equal`, `<Control>plus`, `<Control>KP_Add`; `win.zoom-out` `<Control>minus`, `<Control>KP_Subtract`; `win.zoom-reset` `<Control>0`, `<Control>KP_0`.
- `win.shortcuts` `<Control>question`; `app.quit` `<Control><Shift>q`.

`APP_ID = "io.github.s96abrar.Stirro"`; `VERSION = env!("CARGO_PKG_VERSION")`.

## Appendix E: core pieces with fragile semantics (verbatim)

`stirro-core/src/rows.rs`:
```rust
pub fn rewrap(text: &str, columns: usize, rows: usize) -> Vec<String> {
    let columns = columns.max(1);
    let mut out: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let mut current = String::new();
        let mut width = 0;
        for c in line.chars() {
            let w = cell_width(c);
            if width + w > columns {
                out.push(std::mem::take(&mut current));
                width = 0;
            }
            current.push(c);
            width += w;
        }
        out.push(current);
    }
    while out.last().is_some_and(|row| row.is_empty()) && out.len() > rows {
        out.pop();
    }
    bottom(out, rows)
}
/// The last `rows` entries, padded with "" at the top to exactly `rows`.
pub fn bottom(mut all: Vec<String>, rows: usize) -> Vec<String> {
    if all.len() > rows {
        all.drain(..all.len() - rows);
    }
    let mut padded = vec![String::new(); rows - all.len()];
    padded.extend(all);
    padded
}
fn cell_width(c: char) -> usize {
    let v = c as u32;
    let wide = matches!(v, 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6 | 0x1F300..=0x1FAFF | 0x20000..=0x3FFFD);
    if wide { 2 } else { 1 }
}
```
`stirro-core/src/tmux.rs`, wrapper and capture:
```rust
pub fn wrapper(name: &str, path: &str, launch: &[String], tmux: Option<&str>, config: &str) -> String {
    let Some(tmux) = tmux else {
        return "printf '\\r\\nStirro persistent terminals require tmux. Install it with your package manager, for example: sudo apt install tmux\\r\\n'; exit 127".into();
    };
    let (session, target) = (quote(name), quote(&format!("={name}")));
    let client = format!("{} -L {} -f {}", quote(tmux), quote(SERVER), quote(config));
    let context: String = ["STIRRO_PANE_ID", "STIRRO_WORKTREE_PATH", "STIRRO_ROOT_PATH", "STIRRO_BRANCH", "STIRRO_TAB_ID", "STIRRO_SCRIPT_ID"]
        .iter()
        .map(|key| format!(" -e {}=\"${{{key}-}}\"", quote(key)))
        .collect();
    let command = launch.iter().map(|part| quote(part)).collect::<Vec<_>>().join(" ");
    format!(
        "if ! {client} has-session -t {target} 2>/dev/null; then {client} new-session -d -s {session} -c {}{context} -e COLORTERM=truecolor {} || exit $?; fi; exec {client} attach-session -d -t {target}",
        quote(path),
        quote(&command)
    )
}
pub fn capture_rows(name: &str, tmux: &str) -> Option<Vec<String>> {
    let (status, output) = run(tmux, &["-L", SERVER, "capture-pane", "-p", "-t", &format!("={name}:")]).ok()?;
    (status == 0).then(|| output.lines().map(str::to_string).collect())
}
```
Rules from `tmux.rs`:
- `run()` strips `STY`/`TMUX`/`TMUX_PANE`/`TMUX_TMPDIR`.
- `end()` mirrors `PersistentTerminal.end`: has-session, then kill-session. When absent, a list-sessions probe runs if `/tmp/tmux-UID/stirro` exists. With tmux `Missing` and a socket present, it returns an error.
- `backend()`: `STIRRO_TMUX=none` gives `Disabled`; an absolute path is used if executable (else `Missing`); otherwise PATH, then `/usr/bin` and `/usr/local/bin`.

The `state.rs` serde shape mirrors Swift's synthesized Codable:
- Required keys: `roots`, `tabs`, `pinned`, `archived`, `scripts`; pane `id` and `title`; tab `id`, `name`, `vertical`, `panes`.
- Optional keys: `schemaVersion`, `activeTabs`, `collapsedRoots`, `selected`, `mutedAlerts`, `layout`, `scriptID`.
- `SplitNode` is `{"pane":{"_0":"UUID"}}` / `{"split":{"vertical":…,"first":…,"second":…}}`.
- UUIDs are written in upper case and read case-insensitively.
- `command` and `environment` are `#[serde(skip)]`.

Verified against Swift with `workspace-state.json`.

## Appendix F: `linux/crates/stirro-gtk/src/dialogs.rs`

In the tarball. API:
- `choose_folder(&Window) -> Option<String>` (`FileDialog::select_folder_future`).
- `confirm(&Window, message, detail, confirm_label) -> bool` (`AlertDialog`, buttons `["Cancel", label]`, cancel and default 0, true only when index 1 is chosen).
- `error(&Window, detail)`.
- `branch_entry(&Window, Fn(String))`: modal window with live `branch_name_problem` validation; Enter submits; Esc closes via `ShortcutController` + `ShortcutTrigger::parse_string("Escape")` + `NamedAction::new("window.close")`.

## Appendix G: `.github/workflows/linux.yml` (passes actionlint 1.7.12 and `workflow_policy_check.py`)

```yaml
# Linux preview (docs/LINUX.md). Not part of the release gate: release.yml only
# reuses ci.yml. Make "linux-preview" a required pull-request check in branch
# protection so the shared fixtures cannot drift (docs/LINUX.md, "CI").
name: Linux preview
on:
  push:
    branches: [main]
  pull_request:
  workflow_dispatch:
permissions:
  contents: read
concurrency:
  group: linux-${{ github.workflow }}-${{ github.ref }}
  cancel-in-progress: true
jobs:
  linux-preview:
    runs-on: ubuntu-24.04
    timeout-minutes: 30
    env:
      LANG: C.UTF-8
      GTK_A11Y: none
      CARGO_TERM_COLOR: never
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: Install GTK 4, VTE, tmux and a headless X server
        run: |
          sudo apt-get update
          sudo DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends libgtk-4-dev libvte-2.91-gtk4-dev tmux xvfb xauth xdotool fonts-dejavu-core
      - name: Install the pinned Rust toolchain
        working-directory: linux
        run: rustup toolchain install 1.97.0 --profile minimal --component clippy,rustfmt
      - name: Record versions
        run: |
          dpkg-query -W -f '${Package} ${Version}\n' libgtk-4-dev libvte-2.91-gtk4-dev tmux xvfb xdotool
          pkg-config --modversion gtk4 vte-2.91-gtk4
          (cd linux && cargo --version && rustc --version)
          git --version
      - name: Restore Cargo cache
        uses: actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0
        with:
          path: |
            ~/.cargo/registry
            linux/target
          key: cargo-ubuntu-24.04-${{ hashFiles('linux/rust-toolchain.toml', 'linux/Cargo.lock') }}-${{ hashFiles('linux/crates/**') }}
          restore-keys: |
            cargo-ubuntu-24.04-${{ hashFiles('linux/rust-toolchain.toml', 'linux/Cargo.lock') }}-
      - name: Format, lint, test, build and drive the app under Xvfb
        run: bash scripts/check-linux.sh
  swift-shared-checks:
    # The Foundation-only Swift sources against the same fixtures (Swift is not in Ubuntu's apt).
    runs-on: ubuntu-24.04
    timeout-minutes: 15
    container:
      image: swift:6.2.4-noble@sha256:576698469fd3cf95b2abdeb91a7571d3afcd91806c87283dd01d564803554c0f
    env:
      LANG: C.UTF-8
      DEBIAN_FRONTEND: noninteractive
    steps:
      - name: Install Git, zsh and Python
        run: |
          apt-get update
          apt-get install -y --no-install-recommends git zsh python3
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: Trust the checkout inside the container
        run: git config --global --add safe.directory "$GITHUB_WORKSPACE"
      - name: Shared Swift checks and fixtures
        run: bash scripts/linux-precheck.sh
```
`scripts/check-linux.sh` (in the tarball):
- Refuses to run on non-Linux and names missing tools.
- Requires pkg-config GTK ≥ 4.14 and VTE ≥ 0.76.
- Runs `workflow_policy_check.py` and `release_policy_check.py`.
- In `linux/`, runs `cargo fmt --all --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` and `cargo build --locked`.
- Then runs `xvfb-run -a -s "-screen 0 1280x800x24" python3 Checks/linux_app_check.py linux/target/debug/stirro`, unless `STIRRO_SKIP_GUI_CHECK=1`.
- Finally `git diff --exit-code -- Package.swift Package.resolved Sources Tests/StirroTests/RegressionTests.swift`, then prints `PASS: Linux preview checks`.

## Appendix H: Swift test files

- `Checks/SharedFixtureCheck.swift`: a `@main` struct that loads `Checks/fixtures/*.json` from the current directory and checks:
  - `AgentPrompt.awaitsInput`
  - `Git.branchNameProblem`
  - `AttentionAlerts.newlyWaiting` / `badge`
  - `WorkspacePersistence.decode`, with `WorkspaceStateError.message` equal to the fixture `error`; a JSON-decode failure is expected when `error` is null.
  - Under `#if os(macOS)`: `PersistentTerminal.environment`, plus `PersistentTerminal.wrapper` with an exact assertion of the legacy-screen prefix `if /usr/bin/screen -list '<name>' 2>/dev/null | /usr/bin/grep -Fq '.<name>'; then exec /usr/bin/screen -U -D -r '<name>'; fi; `. The quoted tmux and config paths are replaced by `{TMUX}`/`{CONFIG}` before comparing.
- `Tests/StirroTests/SharedFixtureTests.swift` has three test groups:
  - `testStatusParseAndRank`
  - `testRollup`, which skips the `prompt:true` cases.
  - `testTwoSampleRuleAndTriageOrder` and `testJumpToNextAttention`. They build `Workspace(verificationPath: tmp)`, set `saved`/`trees`, set `session(record).state`, and save/restore `triageSort` in `UserDefaults` like `RegressionTests` does.

## Appendix I: exact script diffs (Mac-safe)

```diff
--- a/scripts/build-app.sh   (install.sh identical except "installs the macOS app")
 cd "$(dirname "$0")/.."
+if [ "$(uname -s)" != Darwin ]; then
+  echo "scripts/build-app.sh builds the macOS app and needs macOS. For the Linux preview see docs/LINUX.md." >&2
+  exit 1
+fi
--- a/scripts/release.py
+import sys
@@ def main():
     if args.preflight_only:
         print('Preflight passed: ' + args.mode)
         return
+    if sys.platform != 'darwin':
+        raise ValueError('Packaging builds the macOS app and needs macOS. The Linux preview is not packaged; see docs/LINUX.md.')
--- a/scripts/stirro
+import sys
 args = parser.parse_args()
+if sys.platform != 'darwin':
+    raise SystemExit('scripts/stirro controls the macOS app. On Linux, run the Linux preview: linux/target/debug/stirro --help (see docs/LINUX.md).')
--- a/scripts/linux-precheck.sh
-# Needs a Swift toolchain on PATH (https://www.swift.org/install/linux/) and
-# /bin/zsh for the script check.
+# Needs a Swift toolchain on PATH (https://www.swift.org/install/linux/; Swift is
+# not in Ubuntu's apt) and zsh for the script check (sudo apt install zsh).
+# The Linux preview app itself (Rust) is checked by scripts/check-linux.sh.
@@ CHECKS heredoc
 pr-summary-check Sources/Stirro/PullRequestSummary.swift Checks/PullRequestSummaryCheck.swift
+shared-fixture-check Sources/Stirro/AgentPrompt.swift Sources/Stirro/AttentionAlerts.swift Sources/Stirro/Git.swift Sources/Stirro/WorkspaceState.swift Checks/SharedFixtureCheck.swift
 CHECKS
+if python3 Checks/workflow_policy_check.py >/dev/null 2>&1; then echo "ok         workflow_policy_check"; else echo "FAIL       workflow_policy_check"; python3 Checks/workflow_policy_check.py; status=1; fi
 if python3 Checks/release_policy_check.py ...
--- a/scripts/lint-workflows.sh
+OS=darwin
+if [ "$(uname -s)" = Linux ]; then
+  # Linux preview development (docs/LINUX.md). The macOS branch below is unchanged.
+  OS=linux
+  case "$(uname -m)" in
+    x86_64) ARCH=amd64; SHA=8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8 ;;
+    aarch64) ARCH=arm64; SHA=325e971b6ba9bfa504672e29be93c24981eeb1c07576d730e9f7c8805afff0c6 ;;
+    *) echo "Workflow linting supports Linux x86_64/aarch64" >&2; exit 1 ;;
+  esac
+  TOOLS="$PWD/build/tools/actionlint-1.7.12-linux-$ARCH"
+else
 case "$(uname -m)" in            (existing Darwin block, unchanged)
 ...
 TOOLS="$PWD/build/tools/actionlint-1.7.12-$ARCH"
+fi
-  ...actionlint_1.7.12_darwin_${ARCH}.tar.gz...
+  ...actionlint_1.7.12_${OS}_${ARCH}.tar.gz...
--- a/.gitignore
+# Linux preview (Rust) build output
+/linux/target/
```

### Critical files for implementation
- /tmp/claude-0/-home-user-stirro/ed3002f0-1009-5879-8c49-3fb85519b8b3/scratchpad/stirro-linux-v2-prototype.tar.gz (complete, tested source; preserve it)
- /home/user/stirro/Sources/Stirro/Workspace.swift (reference semantics for `linux/crates/stirro-core/src/workspace.rs`)
- /home/user/stirro/Sources/Stirro/PersistentTerminal.swift (reference for `tmux.rs`; fixture-locked)
- /home/user/stirro/scripts/check.sh (macOS release gate; only +2 lines)
- /home/user/stirro/scripts/lint-workflows.sh (release-gate first step; Darwin block must stay verbatim)

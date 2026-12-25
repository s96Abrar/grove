# Stirro verification plan

[Validation](VALIDATION.md) records executed checks. This document defines repeatable checks and acceptance scenarios; unchecked scenarios are not proof of completion.

## Reproduce local checks

Run from the repository root on macOS with Xcode’s command-line tools and tmux installed (`brew install tmux`):

```sh
swift build
swiftc Sources/Stirro/Git.swift Checks/GitCheck.swift -o /tmp/stirro-git-check
/tmp/stirro-git-check
python3 Checks/screen_check.py
python3 scripts/stirro --help
bash scripts/build-app.sh
codesign --verify --deep --strict dist/Stirro.app
plutil -lint dist/Stirro.app/Contents/Info.plist
file dist/Stirro.app/Contents/MacOS/Stirro
open dist/Stirro.app
```

The Git check uses fresh temporary repositories and does not mutate the user’s working repositories. It covers worktree discovery, paths with spaces, branch creation, isolation, staged diffs, invalid/duplicate branch rejection, explicit base ref selection, branch rename, main/dirty removal rejection and clean worktree removal. Its printed fixture location can be inspected after the run. `Checks/screen_check.py` creates a dedicated PTY/screen fixture, sends interactive input, records the shell PID, detaches, reattaches and checks PID continuity. It cleans up its own screen session. This backend check passed; it is distinct from a complete packaged-app lifecycle test.

After launch, verify process liveness separately. An `open` exit code proves dispatch, not that the app remained alive. Record the actual packaged executable path and PID. Do not claim a visual/UI pass from a process check.

## Evidence to retain

For each release, record source revision or source-tree digest, toolchain/OS/architecture, package resolution, build command, executable path, build/signature verdict, test output, UI scenario outcome and remaining limitations. Retain screenshots only for observed screens. Retain REA’s complete Evidence JSON and its referenced artifacts rather than only a terminal preview.

## Behavior acceptance

| Area | Scenario | Required observation |
|---|---|---|
| Local Git | Create tasks in a repository with spaces and non-ASCII paths | Git lists the new worktree; branch and canonical path match UI identity; files remain isolated. |
| Worktree validation | Duplicate/invalid branch, unborn repository, missing checkout | Useful failure; no phantom sidebar item or claimed successful creation. |
| Lifecycle | Archive, restore, delete, delete with dirty files | Archive preserves files; unsafe deletion is rejected by shared operation; main checkout protected. |
| Refresh | Change branch and edit files externally while switching selection | Current row and diff converge; stale responses do not overwrite another worktree’s state. |
| Folder | Open a plain directory | Terminal and scripts work; Git-only actions are unavailable. |
| Interactive PTY | Enter shell input; use Ctrl-C; resize; run an installed full-screen TUI | Input, signal and geometry are correct; terminal text is not reduced to a noninteractive log. |
| Tabs and splits | Create nested splits, rename/move tabs, switch worktrees repeatedly | No duplicate shell launches; stable surfaces and focus; layout restores after relaunch. |
| Process persistence | Start a counter recording PID/timestamps; quit/relaunch | Same process continues, retained output reappears, no command replay. Metadata restoration alone fails this scenario. |
| Explicit termination | Quit with teardown | Only owned sessions terminate; later reattach reports absence honestly. |
| Scripts | Run repository/global and lifecycle scripts; exercise failure | Correct directory/context; correct trigger; exit status prevents inappropriate follow-up. |
| Settings | Change settings, restart; load older and malformed data | Choices survive; supported migrations work; original corrupt data is preserved for recovery. |
| CLI/deeplink | Valid/invalid IDs, unknown commands, no running app, timeout | Same validation as UI; clear errors; no arbitrary input under restrictive policy. |
| Agent hooks | Busy/idle/input events across two surfaces | Events route to correct identity; split/coalesced sequences parse; ordinary output remains intact. |
| Notifications | Muted/active/inactive surfaces, unread filters, retention | Delivery honors preferences and permission outcome; click focuses originating surface. |
| SSH | Owned test host, reuse connection, disconnect/reconnect | Authentication reuse, host-scoped paths and session continuity; no command replay. |
| Forge reads | Fixture PR/MR with pending/failing/passing checks | Real server state shown; absence, auth failure and unknown checks remain distinct. |
| Forge writes | Explicit disposable PR/MR fixture | Verify actual create/update/merge result; no production repository mutations during generic testing. |
| File explorer | Hidden, ignored, untracked, deleted and symlink paths | Defined enumeration policy, correct status and opening behavior. |
| Updates | Stirro-owned signed test feed and test key | Signature rejection/acceptance, channel choice and relaunch verified against the packaged app. |
| Accessibility | Keyboard-only workflows, VoiceOver labels, resizing | Core tasks reachable without pointer; controls labeled; content usable at supported window sizes. |

## REA verification boundary

Use the installed Supacode bundle as the explicitly selected reference artifact. Resource metadata can be inspected without a native analysis engine; that does not establish function behavior. Record installed version/build, resource provenance and any reported hashes. Never equate a directory identity with executable SHA-256.

Native decompilation needs an available configured provider. A missing provider is an unresolved capability, not a reason to fabricate code evidence. Source inspection can explain available source; it must not be labeled REA runtime observation. If the MCP server is registered but tools are absent in the running client, use a supported CLI operation or reconnect; do not repeatedly rewrite registration.

## Release gate

A release may claim only the feature rows whose implementation and acceptance evidence are linked. Failed or unavailable SSH, forge, daemon or update scenarios remain explicit limitations. Passing compilation cannot close those rows.

## 0.3 release gate

Run make check: actual Git fixtures now include ignored-file protection; StateCheck.swift exercises valid/legacy state, dangling layouts, malformed metadata and backup recovery in an isolated preference suite. release_policy_check.py uses a real temporary Git repository to reject mismatched tags and dirty checkouts, and prove tagged preflight passes without Apple credentials. The GUI harness remains confined to a temporary workspace and verifies same-PID reattachment. scripts/verify_app.py checks version, icon/notices, architecture manifest, hardened ad-hoc signature and tagged-release architecture/clean-source requirements. release.py additionally round-trips the final ZIP. CI runs on a native Apple Silicon runner. The Intel slice is compiled and inspected for tagged releases but not executed in CI.

## Named scripts

`scripts/check.sh` also compiles and runs `Checks/ScriptCheck.swift`. It checks empty category defaults, Stirro's project config, repository scoping, duplicate/future/oversized/malformed config rejection, legacy metadata defaults, script identity preservation without command/environment replay, and actual zsh execution with quoting, multiline commands, a relative working-directory marker, environment and nonzero exit reporting. The existing packaged-app relaunch check also exercises the script wrapper while checking persistent shell continuity.

Manual UI scenario: import this repo's `stirro.json` through Settings → Scripts and review its commands. Add a repository-scoped Run script with `printf '%s\n' "$STIRRO_ROOT_PATH"; sleep 30`. Run it twice and verify the same tab is selected. Stop it, then Restart and verify a fresh tab runs the current saved command. Edit icon/color/name, reorder, relaunch and check preservation. Switch repositories to verify scope. Command-R/Command-period should target the primary Run script. Remove a definition and confirm its existing tab stays intact and Restart explains that the definition is missing. These interaction scenarios are documented, not claimed as automated UI results.

## External Open menu

`Checks/OpenTargetCheck.swift` exercises literal paths containing spaces/quotes, Xcode workspace/project/package precedence, internal project-workspace exclusion, hidden/dependency/depth/symlink boundaries and missing-worktree rejection. It runs in `scripts/check.sh`. Manual interaction: choose each installed app from **Open** beside **Scripts**, verify it receives the selected worktree (Terminal cwd, Finder selection, editor folder/project), then relaunch Stirro and verify the primary Open button remembers your choice. Missing apps should be disabled. Real external-app window contents are not asserted by the resolver check.

## Closing a terminal split

`StateCheck` removes each pane from a nested mixed-axis split, validates that only the chosen ID disappears, confirms sibling promotion preserves orientation/tab identity, saves and reloads the resulting layout, and rejects removal of the last or an unknown pane. Legacy layouts without an explicit tree are covered too. Manual UI check: create nested splits, run a counter in each, click one pane header's **×**, cancel once, then confirm **Close Split**. Only that pane should disappear/end; other counters should continue. Switch worktrees while cleanup is pending and verify the originating tab is updated. Reopen Stirro and check the reduced layout. The last pane's close control should be absent; its tab still has a close button. Cleanup errors must retain pane metadata and show an error.

## Repository disclosure

`StateCheck` round-trips collapsed repository paths and verifies old workspace metadata without the field still loads with expanded defaults. Manual UI check: collapse one repository, leave another expanded, relaunch, and verify their states. The selected terminal should continue running when its heading is collapsed. Search for a branch in a collapsed repository: matches should appear; clearing the query should restore the saved collapsed state. Disclosure controls also apply to plain folders.

## Tmux and Gemini compatibility

`scripts/check.sh` compiles `TerminalBackendProbe` against the actual `PersistentTerminal` implementation. `Checks/tmux_check.py` runs that wrapper through a PTY and checks real input, no GNU screen context, tmux-256color, Ctrl-B passthrough, stable shell PID on reattach, scrolling back and returning to the prompt (also on a server that was started with an older configuration), unique sessions, per-pane context on the shared server, exact-session cleanup with a live sibling, and legacy screen reattachment without replacing its shell. Its early legacy detach fixture needed PTY output draining before waiting for process exit; the corrected complete fixture passed. The packaged-app relaunch check now verifies tmux ownership and absence of STY. No authenticated Gemini session, full visual rendering or all keyboard combinations are claimed; the warning's installed detector is documented in [terminal compatibility](TERMINAL-COMPATIBILITY.md).

## Repository folder picker

The opt-in native UI regression `STIRRO_RUN_FOLDER_PICKER_CHECK=1 swift test --build-system native --scratch-path .build/review-tests --jobs 2 --force-resolved-versions --filter FolderPickerTests` requires a logged-in graphical macOS session. It sends mouse events into a fixed-size, isolated `ContentView`, clicks the padded area beside the repository plus glyph, verifies a visible `NSOpenPanel`, then cancels it. The old narrow image button failed this click; the 28-point rectangular target passed. It does not select a folder, require external accessibility automation, or establish that another already-running app process has a working panel service.

## Local installer

`Checks/install_check.py` runs the actual installer script in a disposable project using the real built, ad-hoc-signed bundle. A fixture build step supplies that artifact and an `open` shim records launch dispatch without opening a GUI. It checks first installation, a destination with quotes/spaces, retention of the previous installation, rollback when the final move is deliberately failed, staging cleanup and absence of launch dispatch on failure. It never writes to `/Applications` or replaces a user installation. The check runs after bundle verification in `scripts/check.sh`; it establishes installer behavior, not launch liveness.

## UI/UX branch regression checks

`swift test --build-system native --scratch-path .build/review-tests --jobs 2 --force-resolved-versions` runs `Tests/StirroTests/RegressionTests.swift` against the actual executable module. Fixtures use temporary repositories and uniquely named owned tmux sessions. They cover rejected main/dirty removal, failure after teardown without session recreation, exact-session removal with a surviving sibling, post-checkout-hook failure with exact registration cleanup, preserved commits/locked checkouts and unrelated missing registrations, triage sampling/toggle/pins, real Git quoted/binary/empty/mode diffs, split line numbering, and accessibility theme policy. A controlled fsmonitor barrier holds final Git validation while pane-mutating actions are attempted during removal. Test-only startup state is written under the supplied temporary verification path.

`Checks/PerformanceProfileCheck.swift` compiles the real profile manager with isolated preferences, clock and power triggers. It verifies downgrade/recovery deadlines, actual scheduled callback delivery, interrupted dwell and manual cancellation. Both checks run in `scripts/check.sh`. No automatic retry is used to turn a failing assertion green. New UI interaction smoke still requires palette focus/IME/other-window checks, light/dark viewing and real Settings/menu interaction; passing model tests alone does not establish those results.

## Linux

On Ubuntu 24.04 (see [Stirro for Linux](LINUX.md)):

- `bash scripts/check-linux.sh` runs the workflow and release policy checks, `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` (unit, shared-fixture and real-Git integration tests), `cargo build --locked`, `Checks/stirro_cli_check.py`, the 39-step app check under Xvfb (`Checks/linux_app_check.py`), the check that Grove's data and terminals move over (`Checks/linux_rename_check.py`), the Wayland check under headless Weston (`Checks/linux_wayland_check.py`, when Weston is installed; required in CI with `STIRRO_REQUIRE_WAYLAND=1`), and the check that `Package.swift`, `Package.resolved` and `RegressionTests.swift` are unchanged.
- `python3 scripts/package-linux.py` builds the tarball and `.deb` and checks them (extract, run, byte-identical binaries, `desktop-file-validate` and `appstreamcli` when installed).
- `bash scripts/linux-precheck.sh` runs the Swift shared checks, including `shared-fixture-check`, and the workflow policy check. It needs Swift 6.2 and zsh.
- `bash scripts/lint-workflows.sh` runs actionlint on the workflow files on Linux or macOS.
- On macOS, `swift test` runs `SharedFixtureTests` against the real `Workspace`, and `scripts/check.sh` runs `shared-fixture-check`.

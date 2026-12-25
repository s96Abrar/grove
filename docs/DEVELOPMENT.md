# Development and operations

## Build requirements

The original implementation targeted macOS 14+ with Swift tools 5.9+ and system Git. The expanded package now declares Swift tools 6.2 and the MIT SwiftTerm dependency pinned to the exact release `1.99.2`; consult `Package.swift` for current inputs. The recorded local build used Swift 6.4 / Xcode 27.1 on Apple Silicon. Persistent terminals now require an installed tmux executable (`brew install tmux`); tested locally with tmux 3.8. It is not bundled. New dependency requirements must be recorded when introduced. `Package.swift` and any resolved package lockfile are the authoritative dependency inputs.

From the project root:

```sh
swift build
bash scripts/build-app.sh
open dist/Stirro.app
```

To build, verify, install to `/Applications`, and open Stirro, run `bash scripts/install.sh`. Set `STIRRO_INSTALL_DIR` to choose another folder. An existing installation is kept as a dated backup in the same folder. The installer verifies the staged bundle before replacement and restores the previous installation if replacement fails. It does not quit an already running Stirro instance; quit and reopen if the old process remains active.

The script performs a release build, resolves SwiftPM’s executable directory, creates `dist/Stirro.app`, writes Info.plist and applies a local ad-hoc signature. Build intermediates are under `.build/`. Generated bundles are under `dist/`. Both are ignored by the supplied `.gitignore`.

A package build is not a packaged-app launch check. Use [testing](TESTING.md) and retain actual outcomes in [validation](VALIDATION.md).

## Storage and effects

Current workspace state is JSON-encoded Codable data in the application’s UserDefaults `workspace.v2` key. It includes roots, selected worktree, tabs/panes, recursive split layout, pins, archives and scripts. Appearance/font/persistence/GitHub opt-in and base-ref/fetch-before-create preferences use AppStorage. WorkspaceState.swift validates saved data and retains a last-good backup plus unreadable metadata. Corruption without a valid backup blocks saves until confirmed recovery. The original repositories key is used only when there is no v2 state.

New Git checkouts live under a sibling `.stirro-worktrees/<repository>/` directory. New persistent terminal shells run on the isolated `tmux -L stirro` server in sessions named `stirro-<pane UUID>`. Daemon retention is separate from saved app metadata: confirmed tab closure ends its owned tmux/legacy screen sessions before removing metadata. Use `tmux -L stirro list-sessions` or legacy `screen -list` to inspect orphans; end only deliberately identified sessions. Stirro’s explicit end-sessions-and-quit action targets saved IDs and surfaces cleanup failures.

Git probes read local state; worktree creation changes refs/checkouts. Optional fetch-before-create runs git fetch --prune against configured remotes. Branch rename changes a ref. Confirmed clean worktree removal deletes its checkout, preserves the branch and clears its saved workspace metadata; main/locked/dirty eligibility checks precede session teardown and removal. Clone contacts the provided Git remote. Optional manual GitHub lookup invokes local authenticated `gh`. User commands/scripts and shell startup files run with the user’s permissions and may access files or network. See [privacy](PRIVACY.md).

Do not delete a managed checkout using a generic file-manager operation when Git should remove its metadata. Do not reset repositories, purge caches or terminate unrelated screen sessions as generic repair steps.

## Troubleshooting

| Symptom | Check/action |
|---|---|
| Both repository **+** and Command-O show no folder picker after rebuilding | Quit and reopen the replaced app bundle. Inspect Stirro's `OpenSavePanels` logs for XPC service failures if it persists. A running process can still use the earlier executable after its on-disk bundle has been replaced; do not reset workspace data or disable macOS protections. |
| Swift build cannot write compiler/SwiftPM cache | Inspect the actual sandbox/cache failure; grant required build access through the host approval flow. |
| New branch fails | Inspect the Git error; a Git repository needs a commit and a valid, unused branch name. Plain folders cannot create worktrees. |
| Created directory is not selected | Compare Git’s canonical path to app identity; macOS `/var` and `/private/var` aliases need consistent handling. |
| Embedded pane reports launch failure | Check the installed tmux executable, bundled tmux.conf, legacy `/usr/bin/screen`, shell configuration and reported process failure. Disable persistence for a new test pane to isolate daemon behavior. |
| Terminal appears detached or already attached | Inspect the exact `stirro-<pane UUID>` session; persistence uses tmux (or existing legacy screen) detach/reattach, not command replay. Avoid terminating other users’ sessions. |
| Closing a tab leaves a process | Confirmed close in 0.3 ends that tab’s sessions; older versions may have left detached sessions. Use exact-session cleanup deliberately. |
| Agent unavailable | Check installed executable and login-shell PATH. Stirro adds common Homebrew/local directories but does not install/authenticate agents. |
| Untracked file has no diff | Expected: untracked paths are status entries, not tracked diff contents. |
| PR query fails | Confirm GitHub opt-in, `gh` installation/authentication and a PR associated with selected branch. Lookup is manual, not live integration. |
| File not shown in browser | Hidden entries are skipped; use terminal/Finder for complete filesystem access. |
| Repository moved or removed | Inspect saved root and actual directory; preserve repository data while correcting workspace metadata. |
| REA tools absent | MCP registration and active client connection are distinct; supported CLI operations were used for retained findings. |
| REA native decompilation unavailable | No native provider was installed; resource/architecture evidence does not substitute for decompiled behavior. |

## Distribution and updates

The accepted release policy uses ad-hoc signatures for local and tagged releases. Apple signing/notarization are intentionally excluded and are not readiness blockers. Releases still require stable identity, intended architectures, integrity/archive checks and validation on supported machines. Automatic updates additionally require a Stirro-controlled signed feed, update keys and release process. These are real release dependencies, not buttons that can be completed by reusing Supacode’s production services.

Document and preserve license notices for dependencies. The selected direction is independent: do not adopt Supacode code or assets. Retain the MIT license and copyright notices for SwiftTerm and notices required by any resolved transitive dependencies. The independent baseline investigation did not copy Supacode’s implementation or artwork.

## Maintenance

When adding a feature, update its coverage row, user-facing instructions, storage/dependency effects and observed validation. Keep proposed design separate from shipped behavior. Record upstream source changes by commit rather than letting moving `main` links change the meaning of older evidence.

## Version 0.3 release tooling

Use make check for the complete local check path and make package for a local-only archive. Version metadata is in release.json. Universal builds use STIRRO_ARCHS="arm64 x86_64". The icon is drawn in Resources/AppIcon.svg; make icon renders it to Resources/AppIcon.png, the raster file that packaging uses. No image-generation service is used. A fresh staging bundle is signed and verified before replacing the generated app, avoiding in-place changes to old bundle files. Complete credentials, pipeline and no-remote status are documented in [Releasing](RELEASING.md).

## Reviewing UI/UX changes

The UI/UX plan and its review notes contain historical proposals; [UIUX-BRANCH-REVIEW.md](UIUX-BRANCH-REVIEW.md) records corrections and observed test results. Keep eligibility checks before session teardown, retain ended/error session objects on removal failure, and preserve hook-created branch commits during failed-creation cleanup. `Package.swift` now includes a native macOS XCTest target for actual model/lifecycle regressions; test artifacts stay under ignored `.build/`. The separate profile check uses its own preference suite and never changes system power settings.

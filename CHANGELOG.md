# Changelog

## Unreleased

- File browser (macOS): matches the rest of the redesign, with Grove's colors and type, a header that lines up with the tab bar and shows the path inside the worktree, larger Parent folder and Reload buttons, and centered empty and error messages. The whole row is now clickable, not only the name.
- File browser (Linux): the same header, colors, type and 24 px rows, with the path inside the worktree and centered empty and error messages. Keyboard focus now stays in the list when a folder opens, a long name or path no longer widens the panel, and the panel has a divider beside the terminals.

## 0.5.0 — 2026-12-16

- Performance: `scripts/perf.py` (and so every CI run summary) also opens the Changes view on a 100,000-line diff and reports the time until it has the diff, the time until the app is idle again, and peak memory, so a return of the large-diff stall in #36 shows up. In test mode only, the app reads `show-changes` and `hide-changes` from `<GROVE_VERIFY_PATH>/grove-control`.
- Changes view: clicking a file in the list now scrolls the diff to it (it only highlighted the file before). Files with more than 1,000 changed lines start collapsed and are marked **LARGE**, so jumping to files after them lands in the right place; click the header to show one. Linux uses the same default. On macOS a 100,000-line diff still opens in about 1 to 2 s.
- Linux: the Stitch redesign, ported from the macOS app. Grove's Dark and Light palette and type scale as GTK CSS, a 256 px sidebar with a repository count, and a main header with the repository › branch breadcrumb and worktree path, a Terminal | Changes switch with the change count, a Files toggle, an "N need attention" pill (Ctrl+Shift+A), the command-palette chip, an Efficient / High Perf pill and the Open menu; labels drop as the window narrows, so it fits at the 1000 px minimum width. Tabs have status dots (orange only for waiting for input, red for failures). The Changes view has a grouped file list with **Untracked**, a change count, and a diff built only for the rows on screen, so a 60,000-line diff opens in about half a second instead of being cut at 20,000 lines. Every dialog has one shared shape, a failed pane shows an inline error banner with **Restart script** (script tabs) and **New terminal tab**, the first-launch screen and the command palette follow the mockups, and Settings has sections (General, Appearance, Terminal, Scripts, Performance, Shortcuts). **Show archived worktrees** moved from the sidebar to Settings → General and is remembered. The performance profile comes to Linux: Auto follows the system's power saver mode, Efficient drops diff line counts, refreshes every 15 s instead of 5 s, keeps cursors steady and turns off animations. Shortcuts, accessible names and saved data are unchanged.
- Linux: a worktree just created (or selected, or removed) no longer loses its selection, and a new worktree no longer loses its first tabs, when a background worktree listing that started earlier finishes later. Listings now apply in the order they started.
- UI: the ⌘K chip and the Efficient / High Perf pill now sit in the main header before the Terminal | Changes switch, and **Show archived** moved from the sidebar footer to Settings → General as **Show archived worktrees** (remembered between launches). The Changes view lists untracked files under an **Untracked** heading and shows a change count instead of clipped raw status text, the New worktree sheet names the branch behind `Base: HEAD`, and large diffs open in about 1 to 3 s instead of about 30 s because diff lines are built lazily.
- UI: macOS redesign. A shared color and type palette that follows Dark and Light, a 256 pt sidebar with a repository count, a worktree path breadcrumb in the main header with a Terminal | Changes switch, Files toggle, Open menu and ⌘K chip, status dots on tabs, an "N need attention" pill (⌘⇧A), a redesigned command palette, a Changes view with a grouped file list, one shared dialog shape, and an inline error banner (with Restart script for script tabs) when a pane fails. Orange now means only "waiting for input"; red means errors and removal. Shortcuts, accessibility labels and saved data are unchanged.

## 0.4.0 — 2026-12-04

- Terminal: prompt-theme icons (Nerd Font, Powerline) and box-drawing lines in persistent terminals no longer show as `_` or ASCII when Grove is opened from Finder. Grove now starts tmux in UTF-8 mode (`-u`), because apps launched from Finder have no UTF-8 locale. Sessions that are already running pick this up the next time they reattach.
- Layout: the main area now fills the window, so the welcome screen is no longer centered in a narrow column (windowed and full screen), and the Changes view starts at the top instead of the middle. The "Diff layout" label no longer wraps; VoiceOver still reads it.
- Linux: a GTK 4 + VTE app in Rust (`linux/`) with the macOS workflows: worktrees, tmux-backed tabs that survive quitting, waiting-for-input detection, splits, scripts (Run/Stop/Restart, Setup scripts on new worktrees, reviewed `grove.json` import), a Settings window, desktop notifications with per-worktree mute, pin/archive/collapse and search in the sidebar, branch rename and merged-branch deletion, the Changes view, a file browser, Open in (VS Code, VSCodium, Zed, terminal, file manager), the command palette, find in the terminal, opt-in pull request badges, clone and fetch-before-create with Cancel, Ctrl+1–9, `grove://` links and `scripts/grove` on Linux. See docs/LINUX.md.
- Linux packages: tagged releases attach an unsigned, reproducible tarball and a `.deb` for x86_64 and arm64, with a desktop file (also the `grove://` handler), AppStream metadata, checksums and a manifest, after the macOS release and the Linux checks pass.
- Development: shared JSON fixtures in `Checks/fixtures` are checked by both the Swift and the Rust code. Linux CI runs on x86_64 and arm64 and also drives the app under a headless Wayland compositor.
- macOS: waiting-for-input detection reads the 12 rows ending at the last row with text, so a prompt at the top of a fresh tab is found (the Linux rule). `grove://` links from `scripts/grove` encode spaces as `%20`, so paths with spaces open correctly. Diff, Git status, palette, clone-URL and script-selection logic moved into Foundation-only files, unchanged, so the shared fixtures check them on both platforms.
- Efficient profile and Reduce Motion: terminal cursors no longer blink. Programs still choose the cursor shape (block, bar, underline); only the blinking is dropped, and their requested style is kept for when blinking is allowed again.
- Dependencies: SwiftTerm is pinned to its `1.99.2` release tag instead of a bare revision, so Dependabot can offer updates. 1.99.2 is the first tag after the old pin (17 upstream commits: terminal conformance and selection fixes); no Grove code changes.
- Development: `scripts/linux-precheck.sh` syntax-checks every Swift file and runs the Foundation-only checks on a machine without macOS, as a quick pre-check before CI.
- Pull request badges (opt-in): with GitHub integration and **Show pull request status in the sidebar** on, each worktree shows its PR number with checks failing/running/passing, merge conflicts, requested changes, draft or merged state, refreshed about every five minutes through `gh`. Right-click → **Open Pull Request**.
- Notifications (opt-in): turn on **Notify me when a worktree is waiting for input** in Settings → General to get a macOS notification when a worktree starts waiting, unless it is the one in front of you. The Dock icon counts waiting worktrees, clicking the notification opens the worktree, and a worktree can be muted from its sidebar menu. Notifications name the branch and repository only.
- Awaiting input: Grove now spots a terminal program waiting for you, such as an agent's "Do you want to proceed?" dialog, a `(y/n)` confirmation or "Press Enter to continue", or a program that reports OSC 7501 *blocked*. The pane and its worktree show an orange question mark, attention sorting puts it near the top, and ⌘⇧A jumps to it. The screen text is read locally and never stored. Turn it off in Settings → General.
- Command palette: the highlighted result now scrolls into view as you arrow past the visible rows, Home and End jump to the first and last result, and VoiceOver reports which row is selected.
- Fetch before creating a worktree (Settings → Worktrees) now shows a progress banner with **Cancel**; cancelling creates nothing. A stalled HTTP fetch gives up after a minute below 1 KB/s, as clone does. Cancel (for clone too) also stops Git's network helper, so it no longer waits for a stalled transfer to time out.
- File browser shows Git status: **M** modified, **A** added, **D** deleted, **R** renamed, **U** untracked and **!** conflicted, plus a dot on folders that contain changes. Hover or VoiceOver reads the full name. Refreshes with the browser's Reload button and when you change folder.
- Removing a worktree can also delete its branch: tick **Also delete the branch if it is merged** in the Remove dialog. Grove uses `git branch -d`, so a branch with unmerged commits is always kept and Grove says so.
- Setup scripts: a new **Setup** script type runs automatically, in its own script tab, each time Grove creates a worktree (for example `npm install`). Scope it to one repository or all; imported `grove.json` setup scripts are flagged in the import review, and the `grove://new-worktree` confirmation mentions them.

## 0.3.0 — 2026-11-27

- Launch: Settings no longer opens every installed font to find the monospaced ones each time its view is created. It asks macOS for fixed-pitch font names once, on first use. Measured on an M3 Pro (10 runs): launch to interactive terminal 820 → 616 ms, idle memory (RSS) 255 → 120 MB.
- Release plan: `docs/RELEASE-PLAN.md` covers the first tagged release, its criteria and checklist, versioning and next candidates.
- Performance measurement: `scripts/perf.py` (`make perf`) reports launch-to-terminal time, idle memory and CPU, and bundle size; CI shows the numbers in each run summary. README gains status and project badges.
- UI states: "no worktrees match" message with Clear search; branch names and clone URLs are validated as you type; common network, SSH, credential, GitHub CLI and macOS privacy errors are explained in plain language with the raw output kept as details; copying a path or branch name confirms with a notice; empty folders in the file browser say so.
- Clone shows a progress banner with Cancel, removes a partial checkout when cancelled, and gives up on an HTTP transfer that stalls below 1 KB/s for a minute.
- Security CI: Dependabot weekly updates for Actions and Swift packages, plus OSV-Scanner advisory checks of `Package.resolved` and a gitleaks secret scan on pushes, pull requests and weekly.
- Repositories and folders can be removed from Grove individually (right-click → Remove from Grove…); files, branches and worktrees on disk are kept.
- Privacy: Reset Workspace Metadata now deletes the workspace and its backup instead of keeping a full copy, and can also delete the recovery copy of earlier unreadable metadata.
- CI: SwiftPM build products are cached between runs, and a hung run now times out after 25 minutes instead of 45.
- Security: `grove://` links (and the `grove` CLI) now ask before adding a new folder or creating a worktree, and the file browser asks before opening scripts, launchers, installers or executables.
- CI: quality checks run on the Apple Silicon runner only; tagged releases still build and verify the universal (arm64 + x86_64) app.
- Community files: contributing guide, Contributor Covenant 2.1 code of conduct, security policy with private vulnerability reporting, support page, bug/feature issue forms and a pull request template.
- Terminal font guard: SwiftUI update passes no longer re-assign the terminal font on every state publish, avoiding SwiftTerm FontSet rebuilds, cell-metric recomputes, selection clears and full re-renders for every open terminal.
- Multi-window Changes tracking: each window's Changes pane registers its own visibility, so closing the pane in one window no longer stops diff updates in another.
- Triage status publication: worktree triage icons and sorting refresh as soon as stable agent/busy statuses change, instead of relying on unrelated poll publishes.
- Restored terminal font guard: `updateNSView` assigns the terminal font only when it actually changed, and ended panes get their font applied at creation so the guard cannot skip them via a stale marker.
- Split-pane leaves are keyed by pane id: closing a pane or creating a split no longer reuses the previous pane's terminal NSView for a different session (stale PTY display).
- Changes-pane visibility gating: background poll ticks skip the full `git diff` fetch unless the Changes pane is on screen; opening the pane refreshes it immediately.
- Changes view memoization: the diff text is parsed once per change instead of on every view-body evaluation, and per-file addition/deletion counts are computed at parse time.
- Sidebar owns its search state: sidebar search keystrokes no longer re-evaluate the whole content view and every terminal pane's NSViewRepresentable update pass.
- Poll invalidation guards: worktree lists, status, diff and diff-stats are published only when their values actually change, so idle poll ticks no longer re-render every observing view.
- Terminal font glyph fallback: Nerd Font/Powerline prompt icons render from an installed patched font when the selected terminal font lacks them.
- Original Grove app icon with full macOS icon sizes and source artwork.
- Versioned, staged app packaging with build provenance, license notices and hardened runtime.
- Workspace-state validation, legacy migration, last-good backup recovery and preservation of unreadable data.
- Tab startup commands are transient; restoration never automatically repeats an old script.
- Confirmed tab closure ends sessions; regular app quit preserves persistent shells.
- Active-tab selection is saved; cold-start deeplinks wait for workspace loading.
- Worktree removal protects ignored files as well as tracked/untracked changes.
- Local delivery ZIPs with checksums and round-trip validation.
- Tag-only ad-hoc release pipeline, prepared native-architecture CI and local Git history.

Apple signing/notarization are intentionally excluded by user policy: the build is ad-hoc signed and not notarized. See docs/RELEASING.md for prerequisites and remaining validation.

## 0.2.0

Independent SwiftUI workspace, embedded SwiftTerm PTYs, screen-backed persistent sessions, worktrees, nested splits, scripts, palette, files, Git review and basic CLI/deeplinks. No telemetry or activation.

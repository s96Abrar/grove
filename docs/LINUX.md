# Stirro for Linux

Stirro for Linux is a GTK 4 and VTE front end written in Rust, in `linux/`. It has the macOS app's workflows: worktrees, tmux-backed terminal tabs and splits that survive quitting, waiting-for-input detection with notifications, scripts, the Changes view, a file browser, the command palette and pull request badges. The macOS app is a separate SwiftUI program; the two share behaviour through the JSON fixtures in `Checks/fixtures` (see "Shared behaviour").

Packages (a tarball and a `.deb`, for x86_64 and arm64) are built by `scripts/package-linux.py` and attached to tagged GitHub releases. They are not signed; each release lists SHA-256 checksums and a manifest (see "Packages"). You can also build from source.

## Requirements

- GTK 4.14 or newer and VTE 0.76 or newer (Ubuntu 24.04, Debian 13, Fedora 40 and newer). Ubuntu 22.04 and Debian 12 are too old.
- Git. tmux for persistent terminals (without it, terminals are plain shells that end when Stirro quits).
- Optional: the GitHub CLI (`gh`) for pull request badges; a notification server for desktop notifications; VS Code, VSCodium, Zed or a terminal emulator for **Open in**.

## Install

Coming from Grove, the name up to 0.5.0? See [Upgrading from Grove](USER-GUIDE.md#upgrading-from-grove).

From a release (put its version for `VERSION`; x86_64 shown; use `aarch64` / `arm64` on ARM):

```sh
sha256sum -c SHA256SUMS-linux-x86_64 --ignore-missing
sudo apt install ./stirro_VERSION_amd64.deb
```

or, without root, into `~/.local`:

```sh
tar -xzf stirro-VERSION-linux-x86_64.tar.gz --strip-components=1 -C ~/.local
```

`~/.local/bin` must be on `PATH`; log out and in again (or run `update-desktop-database ~/.local/share/applications`) for the menu entry and `stirro://` links.

From source on Ubuntu 24.04:

```sh
sudo apt install libgtk-4-dev libvte-2.91-gtk4-dev tmux git
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # Rust; see rustup.rs
cd linux
cargo build --release --locked
```

The binary is `linux/target/release/stirro`; it embeds its tmux configuration. Fedora: `sudo dnf install gtk4-devel vte291-gtk4-devel tmux git` (not tested in this project).

## Run

```sh
stirro                              # opens the saved workspace
stirro --add ~/src/app              # adds a repository or folder, then selects it
stirro 'stirro://new-tab'            # a Stirro link (see "Links and the CLI")
STIRRO_TMUX=none stirro              # plain shells, not persistent
STIRRO_TMUX=/usr/local/bin/tmux stirro
```

Quit with Ctrl+Shift+Q, SIGTERM or SIGHUP: terminals in tmux keep running and reattach next time, and no saved command is replayed. **Quit and End Stirro Sessions…** in the menu ends every saved session first (it asks).

**One copy per session.** With a session bus, a second launch hands its arguments to the running window. Without one, Stirro takes a lock in `$XDG_RUNTIME_DIR/stirro/instance.lock`, and a second copy prints "Stirro is already running in this session..." and exits 1 before it touches tmux or the saved workspace.

**`STIRRO_TMUX` must be absolute.** A relative value is ignored, and the window says so. `STIRRO_TMUX=none` turns tmux off. Settings → General → **Keep terminal sessions alive with tmux** turns it off for new terminals.

## What it does

- **Repositories and worktrees.** Add a repository or folder (Ctrl+Shift+O, `--add`), or **Clone Repository…** (an HTTPS or SSH URL, then a destination; progress with Cancel). New worktree (Ctrl+Shift+N) from the base reference in Settings, optionally after `git fetch --prune` (cancellable). The checkout goes under `<parent>/.stirro-worktrees/<repository>/`, and Setup scripts start in their own tabs. A branch that already exists, here or on a remote, is opened instead, and ignored files named in `.worktreeinclude` are copied into the new worktree ([user guide](USER-GUIDE.md#create-and-organize-tasks)). Remove a worktree (Ctrl+Shift+Delete): dirty, locked, main and unregistered checkouts are refused before anything stops; files that Git ignores are named in the dialog and deleted with the checkout; **Also delete the branch if it is merged** runs `git branch -d`, which keeps unmerged work. Rename a branch, pin, archive (Settings → General → **Show archived worktrees**, remembered, brings them back), and remove a repository from Stirro (files stay). New worktree and the other dialogs share one shape: title, body, and the buttons in a footer.
- **Header.** The repository › branch breadcrumb (its tooltip is the worktree path), then icons with tooltips: a Terminal | Changes switch with the change count, a Files toggle, a warning mark with the number of worktrees that need attention (Ctrl+Shift+A), the command palette, the performance profile and the Open button with its menu. The window is at least 1000 × 640.
- **Sidebar.** 256 px wide. Repositories with a worktree count and their worktrees, a status mark per worktree (waiting, failed, finished, completed, running, idle), uncommitted line counts (`+3 −1`, new files included), commits since the base (`↑2`), a pinned mark and, with GitHub integration, a pull request badge. Search filters by branch; clicking a repository hides or shows its worktrees; right-click (or the Menu key) opens a row's menu. Drag a repository or a worktree to reorder it, or use **Move Up** and **Move Down** in its menu (**Move Worktree Up** / **Down** in the main menu move the selected one). Worktrees stay in their repository, and pinned and unpinned ones do not mix. Moving a worktree switches its repository to manual order: attention no longer moves its rows and new worktrees go last, until **Reset Order**. Dragging is off while searching. Compact mode in Settings. Ctrl+1 … Ctrl+9 select by sidebar order.
- **Terminals.** Tabs (new, close, rename, move left/right, next/previous) and splits (Ctrl+Shift+D left/right, Ctrl+Shift+E top/bottom; Ctrl+Shift+W closes the focused split, or the tab). Each tab has a status dot: orange while a pane waits for input, red when one failed, green when completed. A split pane shows its title, state, a Ctrl+C button and a close button. A failed pane shows an inline banner ("Session ended with exit code N", "Terminal failed to start") with **Restart script** for a script tab and **New terminal tab**. A launch reattaches the tmux sessions that are still running; other saved tabs start a shell when you select their worktree. A worktree whose last tab was closed stays without a terminal until you open one (Ctrl+Shift+T). The mouse wheel, Shift+Page Up and Shift+Page Down scroll the history; typing or Escape returns to the prompt. Find in the terminal (Ctrl+Shift+F, Enter / Shift+Enter for next / previous). Copy and paste, zoom, font family and size, dark, light or system appearance. Every pane gets `STIRRO_PANE_ID`, `STIRRO_WORKTREE_PATH`, `STIRRO_TAB_ID`, `STIRRO_ROOT_PATH`, `STIRRO_BRANCH` and, in a script tab, `STIRRO_SCRIPT_ID`.
- **When a terminal needs you.** A question in plain text above an agent's input box, a usage limit message, a password or host key prompt, or a prompt such as `(y/n)`, `[Y/n]`, "Do you want to proceed?" or "Press Enter to continue" in the last 12 rows with text marks the worktree with a question mark; the title shows `Stirro (N waiting)` and Ctrl+Shift+A jumps there. An agent that worked and has been quiet for two seconds is finished: a check mark and "done", until you look at it. With **Notify me when a worktree needs an answer, is finished or failed** on, a desktop notification says which, with the branch and repository (never terminal text), unless that worktree is in front of you; clicking it brings the worktree forward, and answering withdraws it. Mute a worktree from its sidebar menu.
- **Scripts.** Settings → Scripts saves named commands for all repositories or one, with type, icon and colour, from presets or a reviewed `stirro.json` import. Run them from the toolbar's Scripts menu, the palette or Ctrl+Shift+R (the first Run-type script); a script tab has Stop and Restart. Setup scripts run on their own when Stirro creates a worktree.
- **Changes and files.** The Changes view (Ctrl+Shift+G) lists the changed files grouped as Modified, Added, Deleted and Renamed, with the change count and the diff, unified or side by side. **Uncommitted** compares with the last commit and **Since base** with the point where the branch left its base. New files are included; those too large to show are listed under **Untracked**. Only the rows on screen are drawn, so large diffs open at once. Files with more than 1,000 changed lines start collapsed and are marked **LARGE**, as on macOS; click the file header to show them. The file browser (Ctrl+Shift+B) lists the worktree with Git status markers under a header with the path inside the worktree; arrows and Return open folders, and files that can run code ask before opening.
- **Open in.** VS Code, VSCodium, Zed, a terminal emulator or the file manager, chosen in the toolbar; the choice is remembered.
- **Command palette** (Ctrl+Shift+P): every command, worktree (with its path) and script, matched by the letters you type in order. A worktree waiting for input has a "?" chip.
- **Performance profile** (the gauge in the header, or Settings → Performance): Auto, High Performance or Efficient. Efficient reads change counts without line counts and every 15 s instead of 5 s (worktrees without activity less and less often, down to once a minute, in both), keeps terminal cursors steady and turns off GTK animations. Auto is Efficient while the system's power saver mode is on.
- **Settings** (Ctrl+,): General, Appearance, Terminal, Scripts, Performance and Shortcuts.
- **Pull request badges** (opt-in, Settings → General): `gh pr view` for up to three worktrees every five minutes while Stirro is active; results stay in memory.

## Links and the CLI

`stirro stirro://ACTION?…` (or opening a `stirro://` link, which the desktop file registers) does one of: `open?path=` (select a known worktree, or **ask** before adding a new folder), `select?path=`, `new-tab[?path=]`, `split?direction=vertical|horizontal[&path=]` and `new-worktree?branch=…[&path=]` (**asks** before creating). `scripts/stirro` builds these links on Linux and macOS:

```sh
scripts/stirro open ~/src/app
scripts/stirro new-worktree feature/login     # from a Stirro terminal, the current worktree
scripts/stirro list                           # the saved workspace as JSON
scripts/stirro sessions                       # Stirro's tmux sessions
```

On Linux it runs `STIRRO_BIN`, `stirro` on `PATH`, or a build in this checkout.

## Shortcuts

| Keys | Action |
|---|---|
| Ctrl+Shift+O | Add a repository or folder |
| Ctrl+Shift+N | New worktree |
| Ctrl+Shift+Delete | Remove the selected worktree (asks) |
| Ctrl+Shift+T | New terminal tab |
| Ctrl+Shift+W | Close the focused split, or the tab (asks) |
| Ctrl+PageDown / Ctrl+PageUp | Next / previous tab |
| Ctrl+Shift+D / Ctrl+Shift+E | Split left / right, top / bottom |
| Ctrl+1 … Ctrl+9 | Go to worktree 1–9 |
| Ctrl+Shift+A | Next worktree that needs attention |
| Ctrl+Shift+P | Command palette |
| Ctrl+Shift+F | Find in the terminal |
| Ctrl+Shift+G / Ctrl+Shift+B | Changes view / file browser |
| Ctrl+Shift+R / Ctrl+Shift+X | Run / stop the primary script |
| Ctrl+Alt+C / Ctrl+Alt+B | Copy the worktree path / branch name |
| Ctrl+Shift+C / Ctrl+Shift+V | Copy / paste |
| Ctrl+= / Ctrl+- / Ctrl+0 | Zoom in / out / reset |
| Ctrl+, | Settings |
| Ctrl+? | Keyboard shortcuts |
| Ctrl+Shift+Q | Quit (tmux terminals keep running) |

## Differences from the macOS app

- **OSC 7501 is not read.** VTE 0.76 has no hook for unknown OSC sequences, so a program that reports "blocked" through OSC 7501 is recognised only by the text on its screen.
- **No Dock badge**: GTK 4 has no urgency hint or badge, so the waiting count is in the window title (and in notifications).
- **Auto performance follows power saver only.** GTK reports the system's power saver mode (`GPowerProfileMonitor`) but not thermal pressure, and there are no window materials to turn off.
- **With `STIRRO_TMUX=none`, ending a tab does not look for tmux sessions left by an earlier run.** The Mac has no such setting.
- **Find** searches what the terminal holds. A tmux-backed pane holds its visible screen; older output is in tmux's own history (10,000 lines), which the mouse wheel and Shift+Page Up show, but Find and the scroll bar do not reach. The Mac app has the same limit.
- Clone and fetch use your Git configuration and credentials, as on the Mac; nothing is sent elsewhere.

## Files and permissions

| What | Where | Mode |
|---|---|---|
| Workspace (repositories, tabs, splits, scripts, pins, selection) | `$XDG_STATE_HOME/stirro/workspace.json` (default `~/.local/state/stirro`) | directory 0700, file 0600 |
| Previous good workspace | `workspace.json.backup`, used if the file is damaged | 0600 |
| Damaged file, kept for recovery | `workspace.json.unreadable` | 0600 |
| Settings | `$XDG_CONFIG_HOME/stirro/settings.json` (default `~/.config/stirro`) | 0600 |
| One-copy lock, tmux configuration | `$XDG_RUNTIME_DIR/stirro/` (or a temporary directory) | 0700 / 0600 |

Saves are atomic. The tmux socket is `/tmp/tmux-UID/stirro`, as tmux itself uses. Startup commands and environment variables are never saved. **Reset Workspace Metadata…** (Settings) deletes the workspace and its backup (and, if you choose, the recovery copy); files, branches, worktrees and tmux sessions are untouched. If `workspace.json` cannot be read and no backup is usable, Stirro shows the path, does not overwrite it, makes new terminals plain shells, and asks you to move it aside. The workspace format is the Mac's (the shared fixtures check it), but the two apps do not read each other's files.

The GTK file chooser may add folders you open to `~/.local/share/recently-used.xbel`; Stirro does not write that file itself.

## Packages

```sh
python3 scripts/package-linux.py      # dist/linux/<version>-local/ (make linux-package)
```

It builds `linux/target/release/stirro` with `--locked`, stages `bin/` and `share/` (desktop file, AppStream metadata, hicolor icons from `Resources/AppIcon.png`, licence, notices and this document), and writes:

- `stirro-<version>-linux-<arch>.tar.gz`: deterministic (sorted, root-owned, the commit's timestamp), so rebuilding the same commit gives the same bytes.
- `stirro_<version>_<deb-arch>.deb`: depends on libc6 ≥ 2.39, libgtk-4-1 ≥ 4.14, libvte-2.91-gtk4-0 ≥ 0.76 and git; recommends tmux; suggests gh.
- `SHA256SUMS-linux-<arch>` and `linux-manifest-<arch>.json` (version, commit, `"signed": false`, checksums, validators run).

After writing them it extracts the tarball and runs its binary, inspects and extracts the `.deb`, and checks both binaries are byte-identical to the build. `desktop-file-validate` and `appstreamcli validate` run when installed (CI installs them). `--mode tagged --tag vX.Y.Z` also requires a clean checkout with the tag on HEAD matching `release.json`. See [Releasing](RELEASING.md).

## Develop and test

```sh
bash scripts/check-linux.sh                         # everything below, then the app under Xvfb and Wayland
STIRRO_SKIP_GUI_CHECK=1 bash scripts/check-linux.sh  # without the app runs
cd linux && cargo test --locked                     # unit, fixture and integration tests
bash scripts/linux-precheck.sh                      # the Swift side of the shared fixtures (Swift 6.2 and zsh)
make linux-latency                                  # terminal input latency on this desktop (docs/performance/terminal-latency.md)
```

`check-linux.sh` runs the workflow and release policy checks, `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings` (and once more with the latency benchmark), `cargo test --locked`, `cargo build --locked`, `Checks/stirro_cli_check.py`, the 39-step app check under Xvfb (`Checks/linux_app_check.py`), the check that Grove's data and terminals move over (`Checks/linux_rename_check.py`) and, when Weston is installed, the Wayland check (`Checks/linux_wayland_check.py`, required in CI). It also fails if `Package.swift`, `Package.resolved` or `RegressionTests.swift` changed. The app check drives the real binary with temporary XDG directories: tmux persistence and relaunch, prompts, tabs, splits, worktree creation and removal with branch deletion, the palette, find, the Changes view (including jumps from its file list) and file browser, pins and archives, the sidebar order, links, the reviewed script import with Run, Restart and Setup scripts, notifications, Settings, the single-instance refusal, plain shells and Quit and End Stirro Sessions. It takes about two minutes.

### Shared behaviour

Logic that exists in both Swift and Rust is pinned by the JSON files in `Checks/fixtures`: prompt detection and its scan window, branch-name and clone-URL rules, attention alerts, the saved-workspace format, the tmux environment and wrapper, the status roll-up, triage and jump order, split layouts, scripts (launch command, which apply, Setup order, `stirro.json` import), the diff parser, file status markers, pull request badges, palette matching and the failed pane's banner title. `Checks/SharedFixtureCheck.swift` (run by `check.sh` on macOS and by `linux-precheck.sh`), `Tests/StirroTests/SharedFixtureTests.swift` and `linux/crates/stirro-core/tests/fixtures.rs` all read them. On the Swift side the logic lives in Foundation-only files (`AgentPrompt`, `AttentionAlerts`, `Git`, `WorkspaceState`, `ScriptPreset`, `GitDiffParser`, `GitStatus`, `PullRequestSummary`, `PaletteSearch`) so it compiles on Linux. Change the Swift code, the Rust code and the fixture together. Why there is no shared library: [Shared logic](linux/SHARED-LOGIC.md).

## CI

`.github/workflows/linux.yml`:

- `linux-preview` runs `scripts/check-linux.sh` (Wayland required) and builds the packages on Ubuntu 24.04, for x86_64 (`ubuntu-24.04`) and arm64 (`ubuntu-24.04-arm`), and uploads them as artifacts.
- `swift-shared-checks` runs `scripts/linux-precheck.sh` in a digest-pinned Swift container.

`release.yml` reuses it before attaching Linux packages to a tagged release. A repository administrator should make `linux-preview` and `swift-shared-checks` required pull-request checks (a repository setting, not visible in the code). `Checks/workflow_policy_check.py` keeps action pins equal to `ci.yml`, the container digest-pinned, every cargo command `--locked`, the toolchain consistent, and the release gating as described in [Releasing](RELEASING.md).

## Manual checks

Recorded in `docs/VALIDATION.md` only when done: a desktop Wayland session (GNOME, KDE) including the file chooser and input methods, HiDPI, Orca labels, a real coding-agent permission prompt, desktop notifications with a notification server, and installing the `.deb` on Debian 13 and Fedora (tarball).

## Notices

Rust crates: `Notices/LINUX-RUST-CRATES.md`, generated from `linux/Cargo.lock` by `linux/scripts/notices.py`; a test fails when a locked crate is missing. System libraries: `Notices/LINUX-SYSTEM-LIBRARIES.md`; packages link them from the system and bundle none.

# Linux preview

Grove's Linux preview is a GTK 4 and VTE front end written in Rust. It lives in `linux/` and is **source only**: there are no packages or release artifacts, and it is not part of the release gate. The macOS app is unchanged.

It is a preview, not a port. It provides worktrees, tmux-backed tabs that survive quitting, and detection of a terminal program waiting for input. Everything else in the [feature matrix](FEATURE-PARITY.md) is listed there as partial or missing for Linux.

## What works

- Add a repository or folder (Ctrl+Shift+O, the folder picker, or `grove --add PATH`). Folders with spaces, Unicode or quotes work.
- Sidebar with a status mark per worktree and the repository heading.
- New worktree from HEAD (Ctrl+Shift+N). The checkout is created under `<parent>/.grove-worktrees/<repository>/`.
- Remove worktree (Ctrl+Shift+Delete). Dirty, locked, main-checkout and unregistered checkouts are refused before anything is stopped. The branch is kept.
- Remove Repository from Grove (menu). Files, branches and worktrees on disk are not changed.
- Terminal tabs: new (Ctrl+Shift+T), close with confirmation (Ctrl+Shift+W), next and previous (Ctrl+PageDown and Ctrl+PageUp).
- tmux persistence: quitting Grove (Ctrl+Shift+Q) leaves each terminal's tmux session running. Reopening Grove reattaches to the same shell, and no saved command is replayed.
- Plain shells with `GROVE_TMUX=none`, or when tmux is not installed. The window then says the terminals are not persistent.
- A "Session ended" hint when a shell exits.
- Waiting-for-input detection for every worktree, not only the selected one. A prompt at the bottom of a terminal (for example `(y/n)`, `[Y/n]`, "Do you want to proceed?" or "Press Enter to continue") marks that worktree with a question mark. The window title shows `Grove (N waiting)`, and Ctrl+Shift+A jumps to the next worktree that needs attention.
- Copy and paste, and font zoom (Ctrl+= and Ctrl+-, Ctrl+0 to reset), saved in `settings.json`.
- Keyboard shortcut list (Ctrl+?, the menu, and `--help`).
- `grove --help` and `grove --version` work without a display. An unknown argument exits 2.
- One copy per session when no session bus forwards a second launch. A second copy prints a message to stderr and exits 1 before it touches tmux or the state file (see "Run").
- The window stays usable at its minimum size and when enlarged again; the terminal keeps its width.
- A tab that cannot be saved (a worktree already has 64 tabs) is refused before any terminal starts.
- Tabs of worktrees that no longer exist are dropped when Grove lists them, and their sessions are ended. A moved or deleted repository stays in the sidebar with a notice, and Remove Repository from Grove forgets it.
- Adding a linked worktree adds its main checkout, so the repository appears once.
- The error dialogs have a title that names the problem, and Escape closes them.

## Known gaps and differences

- **OSC 7501 is not implemented.** Linux waiting detection reads the screen text only, the same rule the Mac uses when a program does not report its state. A program that reports "blocked" through OSC 7501 is not recognised on Linux.
- No splits, scripts (run, stop, Setup on create), settings window, notifications, Changes or file views, PR badges, command palette, terminal search, clone or fetch, rename, pinning, or archive.
- GTK 4 has no urgency hint, so the waiting count is only in the window title.
- Wayland is covered by a manual checklist only (see "Manual checks"). The automated checks run under Xvfb (X11).
- **Waiting detection reads a window of rows, not the bottom of the screen.** Linux reads the last 12 rows that contain text, ignoring blank rows below the cursor, so a prompt at the top of a fresh tab is found. **The Mac still reads the bottom 12 screen rows**, so the same prompt at the top of a fresh tab is not flagged there. Changing the Mac rule is a one-line follow-up that needs your approval and a macOS build; it is not made in this preview.
- **With `GROVE_TMUX=none`, ending a tab or removing a worktree does not look for tmux sessions left by an earlier run.** The Mac has no such setting. If tmux is not installed at all, ending a pane fails when an old grove tmux socket exists, as on the Mac.
- A failed tmux configuration write or a blocked saved workspace makes new terminals plain shells, with a notice (see "Storage" below).
- Ubuntu 22.04 and Debian 12 are not supported: their GTK and VTE are older than the required GTK 4.14 and VTE 0.76.
- Flatpak is not provided. The app needs the host's tmux.

## Install from source

Ubuntu 24.04 (tested in this project):

```sh
sudo apt install libgtk-4-dev libvte-2.91-gtk4-dev tmux xvfb xauth xdotool
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # Rust; see rustup.rs
cd linux
cargo build --release --locked
```

The binary is `linux/target/release/grove`. Copy it wherever you like; it finds its tmux configuration itself.

Fedora 40 and later (not tested in this project; package names as of Fedora 40):

```sh
sudo dnf install gtk4-devel vte291-gtk4-devel tmux xorg-x11-server-Xvfb xauth xdotool
```

Swift is not in Ubuntu's apt archive. You only need it for `scripts/linux-precheck.sh` (see "Develop and test").

## Run

```sh
linux/target/release/grove                  # opens the saved workspace
linux/target/release/grove --add ~/src/app  # adds a repository or folder, then selects it
GROVE_TMUX=none linux/target/release/grove  # plain shells, not persistent
GROVE_TMUX=/usr/local/bin/tmux grove        # use this tmux binary
```

Quit with Ctrl+Shift+Q, or with SIGTERM or SIGHUP. Terminals in tmux keep running; plain shells end.

**One copy per session.** Grove takes a lock in `$XDG_RUNTIME_DIR/grove/instance.lock`. When no session bus forwards a second launch to the running window, a second copy prints "Grove is already running in this session..." to stderr and exits 1, before it touches tmux or the saved workspace. Use the running window to add folders.

**`GROVE_TMUX` must be absolute.** `GROVE_TMUX=/usr/local/bin/tmux` is used as given. A relative value such as `GROVE_TMUX=tmux` is ignored, and the window says so. `GROVE_TMUX=none` turns tmux off.

**Storage.** If `workspace.json` cannot be read and no backup is usable, Grove shows the file path and does not write the file. While that is the case, new terminals are plain shells that end when Grove quits, and the window says that changes are not saved.

**tmux configuration.** If the configuration file cannot be written at startup, terminals are plain shells, with a notice.

## Shortcuts

| Keys | Action |
|---|---|
| Ctrl+Shift+O | Add a repository or folder |
| Ctrl+Shift+N | New worktree from HEAD |
| Ctrl+Shift+Delete | Remove the selected worktree (branch kept) |
| Ctrl+Shift+T | New terminal tab |
| Ctrl+Shift+W | Close the active tab (asks first) |
| Ctrl+PageDown / Ctrl+PageUp | Next / previous tab |
| Ctrl+Shift+A | Next worktree that needs attention |
| Ctrl+Shift+C / Ctrl+Shift+V | Copy / paste |
| Ctrl+= / Ctrl+- / Ctrl+0 | Zoom in / out / reset |
| Ctrl+? | Keyboard shortcuts |
| Ctrl+Shift+Q | Quit (tmux terminals keep running) |

## Files and permissions

| What | Where | Mode |
|---|---|---|
| Workspace (repositories, tabs, pins, selection) | `$XDG_STATE_HOME/grove/workspace.json` (default `~/.local/state/grove`) | directory 0700, file 0600 |
| Previous good workspace | `workspace.json.backup`, used if the file is damaged | 0600 |
| Damaged file, kept for recovery | `workspace.json.unreadable` | 0600 |
| One-copy lock | `$XDG_RUNTIME_DIR/grove/instance.lock` (or a temporary directory) | 0600 |
| Settings (font zoom only) | `$XDG_CONFIG_HOME/grove/settings.json` (default `~/.config/grove`) | 0600 |
| tmux configuration written at start | `$XDG_RUNTIME_DIR/grove/tmux.conf` (or a temporary directory without `XDG_RUNTIME_DIR`) | 0600 |

Saves are atomic (a temporary file, then a rename). The tmux socket is always `/tmp/tmux-UID/grove`, as tmux itself uses, whatever `TMPDIR` says. Startup commands and environment variables are never saved. The Mac's preferences are not read. If `workspace.json` cannot be read and no backup is usable, Grove shows the file path, does not overwrite the file, and asks you to move it aside.

The GTK folder picker may add the folders you open to `~/.local/share/recently-used.xbel`. Grove does not write that file itself.

## Develop and test

```sh
bash scripts/check-linux.sh          # policy, fmt, clippy -D warnings, tests, build, and the app under Xvfb
GROVE_SKIP_GUI_CHECK=1 bash scripts/check-linux.sh   # the same without the Xvfb run
cd linux && cargo test --locked      # unit and integration tests only
bash scripts/linux-precheck.sh       # Swift shared checks: needs Swift 6.2 on PATH and zsh
```

`check-linux.sh` also fails if `Sources/`, `Package.swift`, `Package.resolved` or `RegressionTests.swift` differ from `main`. The Xvfb run (`Checks/linux_app_check.py`) drives the real binary in 21 steps with temporary XDG directories. They cover, among other things, the single-instance refusal, a prompt at the top of a fresh tab, the shrink-and-enlarge layout, the shortcut list and the error dialog. It takes about 40 to 60 seconds.

### Shared behaviour

Some logic exists in both Swift and Rust: agent prompt detection, branch-name rules, attention alerts, the saved-workspace format, the tmux environment and wrapper, the status roll-up, the two-sample triage rule and the jump order. The JSON files in `Checks/fixtures` are the single source for those expectations. The Swift checks (`Checks/SharedFixtureCheck.swift`, run by `check.sh` and `linux-precheck.sh`, and `Tests/GroveTests/SharedFixtureTests.swift`, run by `swift test`) and the Rust tests in `linux/crates/grove-core/tests/fixtures.rs` all read them. If you change one side, change the Swift code, the Rust code and the fixture together.

## CI

`.github/workflows/linux.yml` has two jobs:

- `linux-preview` runs `scripts/check-linux.sh` on Ubuntu 24.04 with GTK, VTE and Xvfb.
- `swift-shared-checks` runs `scripts/linux-precheck.sh` in a pinned Swift container.

The workflow is **not** part of the release gate: `release.yml` only reuses `ci.yml`. To stop the shared fixtures drifting, a repository administrator should make `linux-preview` and `swift-shared-checks` required pull-request checks in branch protection. This is a repository setting and is not visible from the code.

`Checks/workflow_policy_check.py` keeps the action pins equal to the ones in `ci.yml`, keeps the container digest-pinned, and requires `--locked` on every cargo command. `scripts/lint-workflows.sh` runs actionlint on Linux as well as macOS.

## Manual checks

These are not automated and are recorded in `docs/VALIDATION.md` only when they are actually done:

- A Wayland session (for example GNOME) and KDE, including the window, the picker and text input.
- HiDPI scaling.
- Screen reader labels for the sidebar and the buttons (Orca).
- A real agent permission prompt, such as a coding agent asking to run a command.

## Notices

Rust crates: `Notices/LINUX-RUST-CRATES.md`, generated from `linux/Cargo.lock` by `linux/scripts/notices.py`. A test fails when a locked crate is missing from it.
System libraries: `Notices/LINUX-SYSTEM-LIBRARIES.md`. The preview is source only, so nothing is bundled; the libraries are linked from your system.

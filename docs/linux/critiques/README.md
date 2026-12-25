# Critiques of PLAN-v1 (Swift + raw GTK 4)

Four reviewers each read PLAN-v1 from a different angle. Their key findings are summarised below. PLAN-v2 moves to Rust, but the points marked **(carries over)** apply to any Linux frontend.

## Architecture (maintainability)
- [MAJOR] Duplicated workspace logic starts out different: the Mac samples prompts in "Shell" or "Program active" and gets program status from OSC 7501; VTE has no OSC 7501 hook. Document the gap and test that the state strings match. **(carries over)**
- [MAJOR] Share algorithms, duplicate only orchestration: rollup `status(for:)`, the two-sample commit, triage sort and jump-to-next-attention are pure logic. **(carries over: shared JSON fixtures between Swift and Rust)**
- [MAJOR] Phase-3 extraction has no trigger, and its cost grows with each Phase-2 feature. Set a gate.
- [MAJOR] Nothing on the Mac side guards the shared contract. Keep the shared list or fixtures in one place, and make Linux CI a required PR check (not a release gate). **(carries over)**
- [MAJOR] Raw GTK C from Swift will not scale (key controllers, list factories, signal shapes).
- [MAJOR] The view sync is an untestable hand-written reconciler. Compute a value-type `WindowState` without GTK, unit-test it, and have GTK only apply it. **(carries over)**
- [MINOR] Type the terminal state instead of passing strings; cite code by function name, not line number. **(carries over)**

## Linux desktop (GTK / VTE / freedesktop), with Xvfb probes
- [BLOCKER] The Swift libdispatch to GLib eventfd integration never resets the eventfd, so the main loop spins at 100% CPU and VTE starves. (Swift-specific; does not apply to gtk-rs.)
- [MAJOR] VTE merges `envp` over the parent environment, so the stripped `TMUX`, `TMUX_PANE`, `STY` and `TMUX_TMPDIR` come back. Spawn with `VTE_SPAWN_NO_PARENT_ENVV`. **(carries over)**
- [MAJOR] `vte_terminal_get_text_format` joins soft-wrapped rows, so prompt detection on the "bottom 12 rows" misses prompts. Re-wrap by column width, or in persistent mode use `tmux capture-pane -p -t =stirro-<id>`. **(carries over)**
- [MAJOR] Callback and widget lifetime cycles (pane → VTE → closure → pane). Use weak refs and disconnect handlers on dispose. **(carries over, much easier in gtk-rs with `glib::clone!(#[weak] …)`)**
- [MINOR] Build the model in `::startup`; without a session bus GLib runs non-unique. **(carries over)**
- [MINOR] Shell fallback: `$SHELL`, then the passwd `pw_shell`, then `/bin/sh`. **(carries over)**
- [MINOR] XDG: the repository list, tabs and pane ids are *state* (`$XDG_STATE_HOME/stirro`); settings go in `$XDG_CONFIG_HOME/stirro`. **(carries over)**
- [MINOR] Choose a reverse-DNS app id now (e.g. `io.github.s96abrar.Stirro`) and match `.desktop`, `Icon` and `StartupWMClass` to it. Flatpak is a poor fit because of host tmux. **(carries over)**
- [MINOR] Notifications need an installed `.desktop` file. Use `gtk::UriLauncher`/`FileLauncher` instead of xdg-open. In CI use `GTK_A11Y=none` and `LANG=C.UTF-8`. Update sidebar rows in place so focus is kept. **(carries over)**

## macOS regression, release, CI, security
- [MAJOR] A conditional Package.swift confuses Dependabot. (Moot with Rust: Package.swift stays untouched.)
- [MAJOR] "Byte-identical macOS behaviour" is only checked by review. Add macOS-only assertions for any shared Swift edit (`/bin/zsh` launch strings and the screen prefix). **(carries over for the `/bin/zsh` fix)**
- [MAJOR] `lint-workflows.sh` is the first step of the release gate, so any change to it must keep the Darwin path verbatim. **(carries over)**
- [MINOR] An apostrophe inside a single-quoted printf in the tmux install hint is a shell syntax error. **(carries over)**
- [MINOR] Name the Linux job `linux-preview` and state that it is not part of the release gate. Pin actions by SHA and containers by digest. Log package versions. **(carries over: also pin Rust toolchain and use `cargo --locked`)**
- [MINOR] Add `Checks/workflow_policy_check.py` (SHA pins, digests, permissions, release `needs`).
- [MINOR] Add Darwin guards with a pointer to `docs/LINUX.md` to `build-app.sh`, `install.sh`, `release.py` and `scripts/stirro`. **(carries over)**
- [MINOR] Truthful docs: Swift is not in Ubuntu apt; PRIVACY notes on 0700 dirs and recently-used.xbel; no macOS claims until CI is green. **(carries over; Rust: rustup/cargo, Notices for crates)**

## QA and implementability (lower-tier implementer, black-box tester)
- [BLOCKER] Ordering: every step must leave the tree buildable, one commit per step.
- [BLOCKER] The hardest code (window, sidebar and notebook sync, tick loop) was prose. Give verbatim, compiled code for the fragile parts. **(carries over)**
- [MAJOR] Restored state must equal saved state; tmux `new-session -A` prevents replay. Do not strip commands. **(carries over)**
- [MAJOR] Attention is blind for unselected worktrees after a relaunch. Attach terminals for all saved panes, including hidden ones. **(carries over)**
- [MAJOR] Dead ends: no way to remove a repository; the corrupt-config message names a missing Settings window; save failures are silent. **(carries over)**
- [MAJOR] The GUI check proves less than it seems. Add steps for add-folder by path (unicode/quotes), close tab, remove worktree, Ctrl+Shift+Q quit with session survival, the config file on disk, and no-tmux mode (`STIRRO_TMUX=none`). **(carries over)**
- [MAJOR] Fixtures: `git init -b main`, `-c user.name/-c user.email` in CI. **(carries over)**
- [MAJOR] Black-box tester stumbles: install steps, a missing tmux.conf when the binary is moved, `--help` opens the GUI, shortcuts not shown in menus. **(carries over)**
- [MINOR] Persistent no-tmux notice, "Session ended" hint, manual Wayland smoke test, explicit file manifest, font zoom, "(N waiting)" in the title plus an urgency hint. **(carries over)**
- Proposed acceptance checklist: carried into PLAN-v2.

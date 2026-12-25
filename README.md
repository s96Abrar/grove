# Stirro

[![Quality checks](https://github.com/s96Abrar/stirro/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/s96Abrar/stirro/actions/workflows/ci.yml)
[![Security checks](https://github.com/s96Abrar/stirro/actions/workflows/security.yml/badge.svg?branch=main)](https://github.com/s96Abrar/stirro/actions/workflows/security.yml)
![macOS 14+](https://img.shields.io/badge/macOS-14%2B-lightgrey?logo=apple)
![Swift 6.2](https://img.shields.io/badge/Swift-6.2-orange?logo=swift)
[![Linux](https://github.com/s96Abrar/stirro/actions/workflows/linux.yml/badge.svg?branch=main)](https://github.com/s96Abrar/stirro/actions/workflows/linux.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![No telemetry](https://img.shields.io/badge/telemetry-none-brightgreen)

**Six coding agents on one repo. Stirro gives each its own worktree, and ⌘⇧A jumps to the one waiting on you.**

[![Watch the 21-second launch video](brag-output/brag.jpg)](brag-output/brag.mp4)

<sub>▶ Click to watch the 21-second launch video. It shows the real Linux app; the repositories, branches and agents are made up.</sub>

Stirro was called Grove up to 0.5.0. [Your workspace and running terminals move over](docs/USER-GUIDE.md#upgrading-from-grove).

<img src="docs/images/workspace.png" alt="The Stirro window: a sidebar with two repositories and their worktrees. One is waiting for an answer, one is done and two are running. The selected worktree has an agent and a dev server in split terminals.">

| It needs an answer | Review the changes |
| --- | --- |
| <img src="docs/images/question.png" alt="A worktree whose agent asks: Do you want to proceed?"> | <img src="docs/images/changes.png" alt="The Changes view with the changed files and a unified diff"> |

### Why Stirro

- **Every task gets its own worktree:** a branch, a terminal and tabs per task, side by side in one window.
- **It spots the agent waiting on you:** a question, a permission prompt or a password prompt turns the worktree into an orange question mark, an agent that is finished into a green check mark, and ⌘⇧A jumps straight to it.
- **Sessions survive Quit:** tmux-backed shells keep running and reattach when you reopen Stirro.
- **Native and small:** the macOS app is an 8.6 MB SwiftUI/AppKit app with no web runtime, no telemetry, no account and no activation. MIT-licensed.

The macOS app is an independent native coding workspace: embedded interactive terminals, Git worktrees, tabs and nested splits. Stirro's own code is MIT-licensed. It has no telemetry, account requirement or license activation; no Supacode code, artwork or services are adopted. Terminal rendering uses MIT-licensed SwiftTerm with a pinned dependency lockfile.

<img src="Resources/AppIcon.png" width="128" height="128" alt="Stirro app icon">

Build and open locally:

```sh
brew install tmux
make build
open dist/Stirro.app
```

Development needs macOS, Xcode with Swift 6.2+, Python 3.9+, system Git and tmux for persistent sessions. System screen is used only to reconnect legacy sessions. The app targets macOS 14+; supported-version runtime testing remains part of the release checklist. Python is not needed by the main app, but is needed for build/release tooling and the optional CLI. Coding agents are installed and authenticated separately.

Use Command-O to add a repository/folder, Command-N to create a worktree, Shift-Command-T for a terminal tab, and Shift-Command-P for commands. Tabs support interactive shells/agents, nested splits, rename/reorder, terminal search and saved active-tab selection. Custom scripts, pin/archive controls, file browsing, tracked Git diffs and opt-in manual GitHub lookup are included. Branch rename and guarded removal are in the worktree context menu.

Tmux-backed sessions survive ordinary app termination and reattach to the same shell. Existing live screen sessions are preserved until explicitly closed; new persistent panes use tmux. Confirmed **tab closure ends that tab's sessions**. Ordinary Quit preserves persistent sessions; “Quit and End Stirro Sessions” stops saved sessions. Workspace metadata is validated and backed up before replacement, with corrupt data preserved for recovery. A Settings reset clears workspace metadata without deleting repositories/worktrees.

```sh
make check                           # checks plus isolated GUI app restart
make package                         # host-architecture local-only ZIP
STIRRO_ARCHS="arm64 x86_64" make package  # universal local-only ZIP
```

The accepted release policy intentionally uses ad-hoc signatures and skips Apple signing/notarization. Tagged-only releases still require clean source, universal binaries, bundle/archive validation and checksums. Apple credentials are not a release prerequisite or outstanding issue. Releases are built and published as GitHub Releases by the release workflow when a version tag is pushed. [Release policy](docs/RELEASING.md) · [Agent instructions](AGENTS.md).

## Linux

A separate GTK 4 + VTE front end in Rust lives in `linux/`, with the macOS workflows: worktrees, tmux-backed tabs and splits that survive quitting, waiting-for-input detection with notifications, scripts with Setup scripts, the Changes view, a file browser, the command palette and opt-in pull request badges. Tagged releases include an unsigned tarball and `.deb` for x86_64 and arm64 (GTK 4.14 and VTE 0.76 or newer, e.g. Ubuntu 24.04). See [docs/LINUX.md](docs/LINUX.md).

## Performance

Stirro is a native SwiftUI/AppKit app with no web runtime, background services or telemetry. Measure it on your own Mac:

```sh
make build
make perf            # or: python3 scripts/perf.py --runs 10 --json perf.json
```

`scripts/perf.py` launches the built app several times in an isolated test workspace (your real workspace, preferences and tmux sessions are not touched) and reports the median and range of:

| Metric | What it measures |
|---|---|
| Launch to interactive terminal | Process start until the first terminal pane has started its PTY, tmux session and login shell and run a command. Includes your shell's startup time. |
| Memory (RSS) at idle | Resident memory a few seconds after launch, one terminal open. |
| CPU at idle | Average CPU over a quiet sampling window. |
| App bundle / executable size | Size on disk. |
| Changes view on a large diff | In separate launches, the test workspace is a Git repository with a 100,000-line staged file (a 6.6 MB diff, `--diff-lines` changes it, `0` skips it). From opening the Changes view: until it has the diff text, until CPU stays under 5% for 3 s, and the highest memory (RSS) meanwhile. |

Every CI run on `main` and on pull requests measures the freshly built app on a GitHub-hosted Apple Silicon runner and shows the table in the run summary ([Quality checks](https://github.com/s96Abrar/stirro/actions/workflows/ci.yml)). Hosted runners are shared virtual machines, so treat those numbers as a regression signal rather than a benchmark of a real Mac.

Latest recorded run (Stirro 0.3.0, [CI run of 2026-11-26](https://github.com/s96Abrar/stirro/actions/runs/45858153144) on an Apple M1 virtual machine, 7 GB, macOS 26.7; median of 3 runs):

| Metric | Median | Range |
|---|---|---|
| Launch to interactive terminal | 1074 ms | 824–1238 ms |
| Memory (RSS) at idle | 125 MB | 124–125 MB |
| CPU at idle | 0.8 % | 0.2–1.0 % |
| App bundle size | 8.6 MB | |
| Executable size | 7.5 MB | |

This is not full Supacode parity. SSH workspaces, agent hooks, notification inbox, full forge controls, pane/divider-state restoration and automatic updates remain tracked in the [feature matrix](docs/FEATURE-PARITY.md).

[Documentation](docs/README.md) · [User guide](docs/USER-GUIDE.md) · [Release policy](docs/RELEASING.md) · [Validation](docs/VALIDATION.md) · [Privacy](docs/PRIVACY.md) · [Changelog](CHANGELOG.md) · [License](LICENSE)

[Contributing](CONTRIBUTING.md) · [Code of conduct](CODE_OF_CONDUCT.md) · [Security policy](SECURITY.md) · [Support](SUPPORT.md)

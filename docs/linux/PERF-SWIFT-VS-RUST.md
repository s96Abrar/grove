# Swift vs Rust for Stirro: performance check

Question: would moving Stirro's core (or its terminal engine) to Rust improve battery life and input latency on the Mac?

Short answer: **no**. Stirro's language-dependent work is already negligible, or Swift is already as fast. What drives battery use and input latency is how often Stirro wakes up and how it draws the screen. Neither depends on the language.

## What was measured

All numbers come from an Ubuntu 24.04 x86_64 container (4 shared cores): Swift 6.2 `-O` against Rust 1.97 `--release`, median of interleaved runs. **This is not a Mac.** Swift on Linux uses swift-corelibs-foundation, which is slower than Apple's Foundation, so the Linux numbers *overstate* Swift's costs. Re-run on your Mac with `docs/linux/bench/run.sh`.

### 1. Core logic run on every status poll (every 5 s, per terminal pane)

| Hot path | Swift (Stirro code as is) | Swift (rewritten for speed) | Rust |
|---|---|---|---|
| `AgentPrompt.awaitsInput`, 12 rows | 70–95 µs | 26–60 µs | 1–3 µs |
| Parse `git worktree list` for 20 worktrees | ~100 µs | ~11 µs | ~2 µs |
| `branchNameProblem` | ~4 µs | — | 0.05 µs |
| Spawn `git worktree list` | **~51 ms** (Foundation `Process`) | 1.5 ms (`posix_spawn`) | 1.6 ms |

- Rust is 10–40× faster at this string processing, but the absolute cost is tiny. With 20 panes, the Swift prompt check costs about 2 ms every 5 s, or 0.04% of one core. A Rust rewrite saves microseconds and would not show up in Energy Impact.
- The 51 ms git spawn is a **Linux Foundation quirk**: `Process.waitUntilExit()` waits in steps of about 50 ms. With `posix_spawn`/`waitpid`, Swift matches Rust. On macOS, check this with `run.sh`. A Linux Swift port would have to avoid `waitUntilExit`.

### 2. Terminal engine: parsing every byte agents stream (the real CPU cost)

20 MB of agent-like output (colours, box drawing, CJK/emoji, cursor moves), 120×40, 10k scrollback, headless:

| Engine | Throughput |
|---|---|
| SwiftTerm 1.99.2 (Swift, what Stirro uses) | **185–195 MB/s** |
| alacritty_terminal 0.25 (Rust) | 95–155 MB/s |

SwiftTerm is at least as fast as the Rust engine. A busy agent produces a few KB/s, so either engine sits below 0.01% of a core.

## What actually decides battery life and input latency on the Mac

None of these depend on the core language:
1. **Wake-ups.** The 5 s status poll (1 s in verify mode), PR polling and repeated timers wake the CPU. Fewer, coalesced wake-ups matter more than faster code: sample after output goes quiet instead of on a fixed timer, and use `Timer.tolerance` or `DispatchSource` leeway.
2. **Drawing.** SwiftTerm draws with CoreText/CoreGraphics on the main thread. GPU renderers (Metal) save power when output scrolls fast. That means changing the renderer, not the language.
3. **SwiftUI invalidation.** Workspace publishes re-run `updateNSView` across panes. Stirro already guards some of this (Session.swift, Workspace.swift comments).
4. **Subprocess spawns** (`git`, `gh`, `tmux`) at about 1–2 ms each, plus the time the child process runs.

Measure on the Mac with `make perf`, `sudo powermetrics --samplers tasks -i 1000` (wake-ups/s per process) or Xcode Instruments' Energy Log and Time Profiler. For input latency, measure keystroke-to-photon with a tool such as Typometer.

## Decision

- **Mac:** keep Swift/SwiftUI/SwiftTerm. A Rust core would add an FFI boundary and a second toolchain for no measurable gain. For battery work, start with items 1–3 above.
- **Linux:** use Rust with gtk4-rs + vte4-rs. The reason is not speed. Swift has no maintained GTK bindings: the Swift + raw-GTK prototype needed hand-written C glue, and its main-loop integration spun at 100% CPU (see `critiques/linux-desktop.md`), while gtk-rs is the official, safe binding.

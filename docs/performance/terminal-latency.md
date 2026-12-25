# Terminal input latency

`make latency` measures the time from a key event to the finished frame with its answer. It hosts the real `ContentView` with a tmux-backed pane, in release mode. A Stirro window appears for about a minute after the build; keep the Mac unlocked with the display on. The display's own refresh comes on top and is not measured.

It is a local tool, not a CI gate: it needs a visible window, and results depend on the Mac and its power mode. Compare runs from the same Mac in the same power mode. The benchmark is `scripts/bench/TerminalLatencyBench.swift`; `scripts/latency.sh` adds it to the test target while it runs.

The [Linux version](#linux) is `make linux-latency`. Its checks have the same names, but do not compare its numbers with the Mac's: the two time different renderers on different machines.

## Checks

| Check | What it catches |
|---|---|
| `typing` | the floor: key handling, PTY, tmux, parsing, one small draw |
| `redraw` | the whole screen repainted per key, as agent UIs do: drawing cost |
| `neighbor` | typing while the split beside it prints about 5 MB/s: main-thread contention |
| `flood` | 20 MB of output: throughput, frames per second, longest main-thread stall |

Each key check sends 100 keys at uneven 30–50 ms gaps, after 10 unrecorded ones. Three `typing` runs gave p95 between 10.1 and 11.5 ms, so treat changes under about 2 ms as noise.

Tried and dropped:

- A bare terminal view, the same with tmux, and the app with 20 worktrees: all within noise of `typing`. The sidebar, header and tmux add almost nothing.
- Typing while the same pane redraws a status line: frames cannot be matched to keys.

## Results: 2026-12-23, `main` at e4ad9d9

M3 Pro, on battery with Low Power Mode on. One run of 100 keys per row.

| Check | Renderer | p50 | p95 | p99 | Longest main-thread stall |
|---|---|---|---|---|---|
| `typing` | Core Graphics (what Stirro uses) | 6.5 ms | 10.1 ms | 11.1 ms | 3.0 ms |
| `redraw` | Core Graphics | 11.9 ms | 16.2 ms | 16.5 ms | 8.5 ms |
| `neighbor` | Core Graphics | 6.0 ms | 11.7 ms | 12.6 ms | 7.0 ms |
| `typing` | Metal | 5.7 ms | 9.1 ms | 9.7 ms | 0.5 ms |
| `redraw` | Metal | 7.9 ms | 11.3 ms | 11.7 ms | 0.5 ms |
| `neighbor` | Metal | 4.5 ms | 8.3 ms | 8.6 ms | 0.3 ms |

| Check | Renderer | Throughput | Frames per second | Longest main-thread stall |
|---|---|---|---|---|
| `flood` | Core Graphics | 18.3 MB/s | 45 | 17.2 ms |
| `flood` | Metal | 18.1 MB/s | 21 | 15.3 ms |

- Drawing is most of the delay. The answer is in the terminal's grid after about 0.4 ms (1.1 ms for `redraw`).
- SwiftTerm's Metal renderer is opt-in and Stirro does not turn it on. `STIRRO_BENCH_METAL=1 make latency` measures it. It lowers p95 by about 1 ms for `typing`, 5 ms for `redraw` and 3 ms for `neighbor`, and takes drawing off the main thread. Throughput is the same. The lower `flood` frame rate is from one run and is not explained yet.
- Not measured: plugged in, Low Power Mode off, external displays, memory and battery use.

## Linux

`make linux-latency` runs the same four checks in the real GTK app, with a tmux-backed pane running the same program (taken from the macOS benchmark), the same 100 keys and the same gaps. It is also a local tool, not a CI gate. A Stirro window opens for each check, about a minute in all after the build: leave it in front, because the keys go to the focused window. The benchmark stops if Stirro loses the focus.

- **Key:** an outside tool presses each key, so it arrives through the display server. Timing starts when Stirro's window gets it. The tool is `xdotool` on X11 and `wtype` on Wayland. GNOME and KDE refuse `wtype`. There, start `ydotoold` (it needs access to `/dev/uinput`) and set `STIRRO_BENCH_PRESS` to `ydotool key 30:1 30:0`, or `ydotool key a` for the 0.1.8 that Ubuntu 24.04 ships. This has not been tried yet.
- **Echo:** the answer is in VTE's grid.
- **Draw:** GTK finished the next frame (`GdkFrameClock`'s paint). The GPU, the compositor and the display come on top and are not measured.
- **`frames_per_key`:** frames from the key up to the one with its answer. The program writes its counter last, so the timed frame always holds the whole answer.

`GDK_BACKEND`, `GSK_RENDERER`, `STIRRO_TMUX=none` and `STIRRO_BENCH_KEYS` work as usual; each result names the display server and the GSK renderer it used. The code is `linux/crates/stirro-gtk/src/bench.rs`, behind the `latency-bench` Cargo feature. Packages are built without it.

### Results: 2026-12-24, software drawing only

**These are not desktop numbers.** They come from a cloud machine without a GPU or a screen: 4 virtual cores of a 2.3 GHz Xeon, Ubuntu 24.04, GTK 4.14.5, VTE 0.76.0, Mesa drawing in software. X11 is Xvfb and Wayland is headless Sway 1.9 at 60 Hz. Use them to see that the checks work and where the time goes. Two runs of 100 keys per row; p95 and the stall show both, the rest is the first run.

| Check | Display | Renderer | p50 | p95 | p99 | Longest main-thread stall |
|---|---|---|---|---|---|---|
| `typing` | X11 | GskGLRenderer | 1.4 ms | 1.6 / 2.2 ms | 2.5 ms | 5.2 / 5.6 ms |
| `redraw` | X11 | GskGLRenderer | 26.4 ms | 28.8 / 31.8 ms | 29.4 ms | 53.5 / 81.5 ms |
| `neighbor` | X11 | GskGLRenderer | 11.0 ms | 22.3 / 23.3 ms | 23.4 ms | 14.4 / 14.3 ms |
| `typing` | Wayland | GskGLRenderer | 3.1 ms | 3.5 / 4.7 ms | 7.4 ms | 4.9 / 4.2 ms |
| `redraw` | Wayland | GskGLRenderer | 26.0 ms | 45.6 / 46.0 ms | 47.5 ms | 16.1 / 15.5 ms |
| `neighbor` | Wayland | GskGLRenderer | 13.8 ms | 24.1 / 24.2 ms | 26.1 ms | 16.3 / 13.8 ms |

| Check | Display | Renderer | Throughput | Frames per second | Longest main-thread stall |
|---|---|---|---|---|---|
| `flood` | X11 | GskGLRenderer | 9.9 / 8.6 MB/s | 46 / 48 | 20.9 / 13.5 ms |
| `flood` | Wayland | GskGLRenderer | 9.7 / 10.5 MB/s | 51 / 48 | 11.1 / 9.8 ms |

- `typing` takes one frame per key.
- `redraw` takes about 1.8 frames per key. Through tmux a full screen reaches VTE in pieces: the first frame shows part of it and the counter comes with the next one, about 17 ms later. With `STIRRO_TMUX=none` the median echo fell from 18.0 to 0.9 ms (60 keys, X11).
- `redraw` p95 moves in whole frames. Another pair of X11 runs gave 31.0 and 45.2 ms, so do not read a jump of one frame as a change. For the other checks, runs agreed within about 3.5 ms.
- `neighbor` does not hold up typing: every key was answered within 30 ms, and the longest stall is about one software-drawn frame. Most of the wait is for the next frame, because VTE takes in output once per frame while a split keeps drawing.
- Not measured: a real desktop on X11 or Wayland, a GPU, `GskNglRenderer` or Vulkan, high refresh rates, memory and battery use.

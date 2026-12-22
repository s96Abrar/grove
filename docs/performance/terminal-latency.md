# Terminal input latency

`make latency` measures the time from a key event to the finished frame with its answer. It hosts the real `ContentView` with a tmux-backed pane, in release mode. A Grove window appears for about a minute after the build; keep the Mac unlocked with the display on. The display's own refresh comes on top and is not measured.

It is a local tool, not a CI gate: it needs a visible window, and results depend on the Mac and its power mode. Compare runs from the same Mac in the same power mode. The benchmark is `scripts/bench/TerminalLatencyBench.swift`; `scripts/latency.sh` adds it to the test target while it runs.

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
| `typing` | Core Graphics (what Grove uses) | 6.5 ms | 10.1 ms | 11.1 ms | 3.0 ms |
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
- SwiftTerm's Metal renderer is opt-in and Grove does not turn it on. `GROVE_BENCH_METAL=1 make latency` measures it. It lowers p95 by about 1 ms for `typing`, 5 ms for `redraw` and 3 ms for `neighbor`, and takes drawing off the main thread. Throughput is the same. The lower `flood` frame rate is from one run and is not explained yet.
- Not measured: plugged in, Low Power Mode off, external displays, memory and battery use.

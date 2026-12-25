#!/bin/bash
# Terminal input latency and drawing on this Linux desktop; results so far: docs/performance/terminal-latency.md.
#   scripts/latency-linux.sh [typing redraw neighbor flood]
#   STIRRO_BENCH_KEYS=n   keys per check (100)
#   STIRRO_BENCH_PRESS=…  command that presses and releases one letter key. Default: xdotool on X11, wtype on
#                        Wayland. GNOME and KDE refuse wtype; see the doc for ydotool.
#   GDK_BACKEND=x11, GSK_RENDERER=cairo and other GTK variables pass through to Stirro.
# A Stirro window opens for each check: leave it in front, the keys go to the focused window.
set -euo pipefail
cd "$(dirname "$0")/.."
[ "$(uname -s)" = Linux ] || { echo "On macOS run make latency (scripts/latency.sh)." >&2; exit 1; }
[ -n "${WAYLAND_DISPLAY:-}${DISPLAY:-}" ] || { echo "No display: run this in a desktop session." >&2; exit 1; }
for tool in cargo cc git tmux; do
  command -v "$tool" >/dev/null || { echo "Missing tool: $tool" >&2; exit 1; }
done
# Its own target folder: a benchmark build must never be taken for the release binary.
(cd linux && cargo build --release --locked --features stirro-gtk/latency-bench --target-dir target/latency)

base=$(mktemp -d "${TMPDIR:-/tmp}/stirro-bench-XXXXXX")
end_sessions() {
  [ -f "$base/sessions" ] || return 0
  while read -r session; do tmux -L stirro kill-session -t "=$session" 2>/dev/null || true; done < "$base/sessions"
  rm -f "$base/sessions"
}
trap 'end_sessions; rm -rf "$base"' EXIT
mkdir -m 700 "$base/runtime"
mkdir "$base/home" "$base/repo"
# The same program as on macOS, taken from its benchmark.
sed -n '/helper = #"""/,/"""#/p' scripts/bench/TerminalLatencyBench.swift | sed '1d;$d' > "$base/pane.c"
cc -O2 -w -o "$base/pane" "$base/pane.c"
git -C "$base/repo" init -q -b main
git -C "$base/repo" -c user.name=Bench -c user.email=bench@example.test commit -q --allow-empty -m initial

# Stirro gets its own runtime folder, so the Wayland socket needs its full path.
if [ -n "${WAYLAND_DISPLAY:-}" ] && [ "${WAYLAND_DISPLAY#/}" = "$WAYLAND_DISPLAY" ]; then
  export WAYLAND_DISPLAY="${XDG_RUNTIME_DIR:?}/$WAYLAND_DISPLAY"
fi
export XDG_DATA_HOME="$base/data" XDG_STATE_HOME="$base/state" XDG_CONFIG_HOME="$base/config" XDG_CACHE_HOME="$base/cache"
status=0
for name in ${@:-typing redraw neighbor flood}; do
  rm -rf "$base/state"
  HOME="$base/home" XDG_RUNTIME_DIR="$base/runtime" STIRRO_VERIFY_PATH="$base" STIRRO_BENCH="$name" \
    timeout 180 linux/target/latency/release/stirro || status=1
  end_sessions
done
exit $status

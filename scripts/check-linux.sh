#!/bin/bash
# Checks Stirro for Linux (docs/LINUX.md): workflow policy, format,
# clippy, unit and integration tests, a build, and the real app driven under
# Xvfb. It also fails if the macOS sources or packaging changed.
# Set STIRRO_SKIP_GUI_CHECK=1 to skip the Xvfb and Wayland runs.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ "$(uname -s)" != Linux ]; then
  echo "scripts/check-linux.sh checks the Linux preview and needs Linux. On macOS run make check (scripts/check.sh)." >&2
  exit 1
fi
missing=()
for tool in cargo rustc pkg-config python3 git tmux xvfb-run xauth xdotool; do
  command -v "$tool" >/dev/null || missing+=("$tool")
done
if [ ${#missing[@]} -gt 0 ]; then
  echo "Missing tools: ${missing[*]}. On Ubuntu 24.04: sudo apt install libgtk-4-dev libvte-2.91-gtk4-dev tmux xvfb xauth xdotool, and install Rust with rustup (docs/LINUX.md)." >&2
  exit 1
fi
pkg-config --atleast-version=4.14 gtk4 || { echo "GTK 4.14 or newer is required (pkg-config gtk4). Ubuntu 22.04 and Debian 12 are not supported." >&2; exit 1; }
pkg-config --atleast-version=0.76 vte-2.91-gtk4 || { echo "VTE 0.76 or newer is required (pkg-config vte-2.91-gtk4)." >&2; exit 1; }

python3 Checks/workflow_policy_check.py
echo "ok         workflow_policy_check"
python3 Checks/release_policy_check.py
echo "ok         release_policy_check"

cd linux
cargo fmt --all --check
echo "ok         cargo fmt"
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --features stirro-gtk/latency-bench -- -D warnings
echo "ok         cargo clippy"
cargo test --locked
echo "ok         cargo test"
cargo build --locked
echo "ok         cargo build"
cd ..

python3 Checks/stirro_cli_check.py
echo "ok         stirro_cli_check"

if [ "${STIRRO_SKIP_GUI_CHECK:-0}" != 1 ]; then
  xvfb-run -a -s "-screen 0 1280x800x24" python3 Checks/linux_app_check.py linux/target/debug/stirro
  xvfb-run -a -s "-screen 0 1280x800x24" python3 Checks/linux_rename_check.py linux/target/debug/stirro
  # Wayland runs when Weston is installed (CI installs it); STIRRO_REQUIRE_WAYLAND=1 makes it mandatory.
  if command -v weston >/dev/null; then
    python3 Checks/linux_wayland_check.py linux/target/debug/stirro
  elif [ "${STIRRO_REQUIRE_WAYLAND:-0}" = 1 ]; then
    echo "weston is required for the Wayland check (sudo apt install weston)." >&2
    exit 1
  else
    echo "skip       Wayland check (weston is not installed)"
  fi
fi

# Linux work does not change the macOS app's dependencies or its regression tests. Swift sources may
# change when logic moves into Foundation-only files for the shared fixtures; macOS CI (ci.yml) builds
# and tests those, and linux.yml's swift-shared-checks job compiles them against the fixtures.
base=HEAD
if git rev-parse --verify -q main >/dev/null; then base=main; fi
git diff --exit-code "$base" -- Package.swift Package.resolved Tests/StirroTests/RegressionTests.swift
echo "ok         macOS dependencies and regression tests unchanged"
echo "PASS: Linux checks"

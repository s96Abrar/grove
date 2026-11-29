#!/bin/bash
# Checks the Linux preview on Linux (docs/LINUX.md): workflow policy, format,
# clippy, unit and integration tests, a build, and the real app driven under
# Xvfb. It also fails if the macOS sources or packaging changed.
# Set GROVE_SKIP_GUI_CHECK=1 to skip the Xvfb run.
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
echo "ok         cargo clippy"
cargo test --locked
echo "ok         cargo test"
cargo build --locked
echo "ok         cargo build"
cd ..

if [ "${GROVE_SKIP_GUI_CHECK:-0}" != 1 ]; then
  xvfb-run -a -s "-screen 0 1280x800x24" python3 Checks/linux_app_check.py linux/target/debug/grove
fi

# The macOS app and its package are not changed by Linux work. Compare with main when it exists.
base=HEAD
if git rev-parse --verify -q main >/dev/null; then base=main; fi
git diff --exit-code "$base" -- Package.swift Package.resolved Sources Tests/GroveTests/RegressionTests.swift
echo "PASS: Linux preview checks"

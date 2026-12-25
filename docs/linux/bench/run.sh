#!/bin/bash
# Swift vs Rust benchmark for Stirro's hot paths. Runs on macOS or Linux.
# Needs: swiftc/swift (6.x), cargo, git, python3. Scratch output goes to $OUT.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"; REPO="$(cd "$HERE/../../.." && pwd)"
OUT="${OUT:-${TMPDIR:-/tmp}/stirro-bench}"; mkdir -p "$OUT"
python3 "$HERE/make_workload.py" "$OUT/workload.bin"
echo "## 1. Core logic (prompt detection, porcelain parsing, git spawn)"
swiftc -O "$REPO/Sources/Stirro/AgentPrompt.swift" "$REPO/Sources/Stirro/Git.swift" "$HERE/core-swift/main.swift" -o "$OUT/core-swift"
swiftc -O "$HERE/core-swift-optimized/opt.swift" "$HERE/core-swift-optimized/main.swift" -o "$OUT/core-swift-opt"
cargo build --release -q --manifest-path "$HERE/core-rust/Cargo.toml" --target-dir "$OUT/rust-target"
for i in 1 2 3; do
  echo "-- Swift (Stirro code as is)"; "$OUT/core-swift" "$REPO"
  echo "-- Swift (optimized)"; "$OUT/core-swift-opt" "$REPO"
  echo "-- Rust"; "$OUT/rust-target/release/bench" "$REPO"
done
echo "## 2. Terminal engine parse throughput (20 MB agent-like output, 120x40, 10k scrollback)"
swift build -c release --package-path "$HERE/term-swiftterm" --scratch-path "$OUT/st-build" 2>&1 | tail -1
cargo build --release -q --manifest-path "$HERE/term-alacritty/Cargo.toml" --target-dir "$OUT/al-target"
"$OUT/st-build/release/st" "$OUT/workload.bin"
"$OUT/al-target/release/al" "$OUT/workload.bin"

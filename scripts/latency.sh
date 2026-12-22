#!/bin/bash
# Terminal input latency and drawing on this Mac; results so far: docs/performance/terminal-latency.md.
#   scripts/latency.sh [typing redraw neighbor flood]
#   GROVE_BENCH_METAL=1 for SwiftTerm's Metal renderer, GROVE_BENCH_KEYS=n for keys per scenario (100)
set -euo pipefail
cd "$(dirname "$0")/.."
# The benchmark needs @testable access to Grove, so it joins the test target only while this runs.
joined=Tests/GroveTests/TerminalLatencyBench.swift
trap 'rm -f "$joined"' EXIT
cp scripts/bench/TerminalLatencyBench.swift "$joined"
swift build --build-tests -c release -Xswiftc -enable-testing --build-system native --scratch-path .build/bench --force-resolved-versions
pmset -g batt | head -1; pmset -g | grep lowpowermode || true
status=0
for name in ${@:-typing redraw neighbor flood}; do
  GROVE_BENCH=$name caffeinate -d xcrun xctest -XCTest GroveTests.TerminalLatencyBench/testLatency .build/bench/release/GrovePackageTests.xctest 2>&1 \
    | grep -E '^BENCH|error:' || status=1
done
exit $status

#!/bin/bash
# Quick pre-check for machines without macOS (for example a Linux container
# or CI-less review). It cannot build Stirro: SwiftUI and AppKit do not exist
# on Linux. It does:
#   1. syntax-check every Swift file (swiftc -parse), and
#   2. build and run the Foundation-only checks from scripts/check.sh.
# The full check is still `make check` on a Mac or the macOS CI job.
#
# Needs a Swift toolchain on PATH (https://www.swift.org/install/linux/; Swift is
# not in Ubuntu's apt) and zsh for the script check (sudo apt install zsh).
# The Linux preview app itself (Rust) is checked by scripts/check-linux.sh.
set -uo pipefail
cd "$(dirname "$0")/.."
command -v swiftc >/dev/null || { echo "swiftc not found on PATH"; exit 2; }
export SWIFT_BACKTRACE=enable=no
mkdir -p build/checks
status=0
for file in Sources/Stirro/*.swift Tests/StirroTests/*.swift Checks/*.swift; do
  if ! swiftc -parse "$file" >/dev/null 2>build/checks/parse.err; then
    echo "PARSE FAIL $file"; cat build/checks/parse.err; status=1
  fi
done
echo "parse      all Swift files"
# name: sources (only checks whose sources need nothing beyond Foundation)
while read -r name sources; do
  [ -n "$name" ] || continue
  if ! swiftc $sources -o "build/checks/$name" 2>"build/checks/$name.err"; then
    echo "BUILD FAIL $name"; grep -A3 'error:' "build/checks/$name.err" | head -20; status=1
  elif output=$("build/checks/$name" 2>&1); then
    echo "ok         $name"
  else
    echo "FAIL       $name"; echo "$output" | grep -v '^0x' | head -8; status=1
  fi
done <<'CHECKS'
git-check Sources/Stirro/Git.swift Sources/Stirro/GitDiffParser.swift Checks/GitCheck.swift
state-check Sources/Stirro/WorkspaceState.swift Checks/StateCheck.swift
script-check Sources/Stirro/WorkspaceState.swift Sources/Stirro/ScriptPreset.swift Checks/ScriptCheck.swift
agent-prompt-check Sources/Stirro/AgentPrompt.swift Checks/AgentPromptCheck.swift
attention-alerts-check Sources/Stirro/AttentionAlerts.swift Checks/AttentionAlertsCheck.swift
pr-summary-check Sources/Stirro/PullRequestSummary.swift Checks/PullRequestSummaryCheck.swift
shared-fixture-check Sources/Stirro/AgentPrompt.swift Sources/Stirro/AttentionAlerts.swift Sources/Stirro/Git.swift Sources/Stirro/WorkspaceState.swift Sources/Stirro/ScriptPreset.swift Sources/Stirro/GitDiffParser.swift Sources/Stirro/GitStatus.swift Sources/Stirro/PullRequestSummary.swift Sources/Stirro/PaletteSearch.swift Sources/Stirro/PersistentTerminal.swift Sources/Stirro/PollBackoff.swift Checks/SharedFixtureCheck.swift
CHECKS
if python3 Checks/workflow_policy_check.py >/dev/null 2>&1; then echo "ok         workflow_policy_check"; else echo "FAIL       workflow_policy_check"; python3 Checks/workflow_policy_check.py; status=1; fi
if python3 Checks/release_policy_check.py >/dev/null 2>&1; then echo "ok         release_policy_check"; else echo "FAIL       release_policy_check"; status=1; fi
if git diff --check HEAD >/dev/null; then echo "ok         git diff --check"; else git diff --check HEAD; status=1; fi
exit $status

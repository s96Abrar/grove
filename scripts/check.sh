#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p build/checks
swiftc Sources/Grove/Git.swift Sources/Grove/GitDiffParser.swift Checks/GitCheck.swift -o build/checks/git-check
build/checks/git-check
swiftc Sources/Grove/WorkspaceState.swift Checks/StateCheck.swift -o build/checks/state-check
build/checks/state-check
swiftc Sources/Grove/WorkspaceState.swift Sources/Grove/ScriptPreset.swift Checks/ScriptCheck.swift -o build/checks/script-check
build/checks/script-check
swiftc Sources/Grove/AgentPrompt.swift Checks/AgentPromptCheck.swift -o build/checks/agent-prompt-check
swiftc Sources/Grove/AttentionAlerts.swift Checks/AttentionAlertsCheck.swift -o build/checks/attention-alerts-check
swiftc Sources/Grove/PullRequestSummary.swift Checks/PullRequestSummaryCheck.swift -o build/checks/pr-summary-check
build/checks/pr-summary-check
build/checks/attention-alerts-check
build/checks/agent-prompt-check
swiftc Sources/Grove/AgentPrompt.swift Sources/Grove/AttentionAlerts.swift Sources/Grove/Git.swift Sources/Grove/WorkspaceState.swift Sources/Grove/ScriptPreset.swift Sources/Grove/GitDiffParser.swift Sources/Grove/GitStatus.swift Sources/Grove/PullRequestSummary.swift Sources/Grove/PaletteSearch.swift Sources/Grove/PersistentTerminal.swift Sources/Grove/PollBackoff.swift Checks/SharedFixtureCheck.swift -o build/checks/shared-fixture-check
build/checks/shared-fixture-check
swiftc Sources/Grove/OpenTarget.swift Checks/OpenTargetCheck.swift -o build/checks/open-target-check
build/checks/open-target-check
swiftc Sources/Grove/PerformanceProfile.swift Checks/PerformanceProfileCheck.swift -o build/checks/profile-check
build/checks/profile-check
swift test --build-system native --scratch-path .build/review-tests --jobs "${GROVE_BUILD_JOBS:-2}" --force-resolved-versions
python3 Checks/release_policy_check.py
swiftc Sources/Grove/WorkspaceState.swift Sources/Grove/PersistentTerminal.swift Checks/TerminalBackendProbe.swift -o build/checks/terminal-backend-probe
python3 Checks/screen_check.py
python3 Checks/tmux_check.py
scripts/grove --help >/dev/null
python3 Checks/grove_cli_check.py
if [ "${GROVE_SKIP_BUILD:-0}" != "1" ]; then bash scripts/build-app.sh; fi
python3 scripts/verify_app.py
python3 Checks/install_check.py
if [ "${GROVE_RUN_GUI_CHECKS:-0}" = "1" ]; then python3 Checks/app_relaunch_check.py; fi

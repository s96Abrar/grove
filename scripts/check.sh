#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p build/checks
swiftc Sources/Stirro/Git.swift Sources/Stirro/GitDiffParser.swift Checks/GitCheck.swift -o build/checks/git-check
build/checks/git-check
swiftc Sources/Stirro/WorkspaceState.swift Checks/StateCheck.swift -o build/checks/state-check
build/checks/state-check
swiftc Sources/Stirro/WorkspaceState.swift Sources/Stirro/ScriptPreset.swift Checks/ScriptCheck.swift -o build/checks/script-check
build/checks/script-check
swiftc Sources/Stirro/AgentPrompt.swift Checks/AgentPromptCheck.swift -o build/checks/agent-prompt-check
swiftc Sources/Stirro/AttentionAlerts.swift Checks/AttentionAlertsCheck.swift -o build/checks/attention-alerts-check
swiftc Sources/Stirro/PullRequestSummary.swift Checks/PullRequestSummaryCheck.swift -o build/checks/pr-summary-check
build/checks/pr-summary-check
build/checks/attention-alerts-check
build/checks/agent-prompt-check
swiftc Sources/Stirro/AgentPrompt.swift Sources/Stirro/AttentionAlerts.swift Sources/Stirro/Git.swift Sources/Stirro/WorkspaceState.swift Sources/Stirro/ScriptPreset.swift Sources/Stirro/GitDiffParser.swift Sources/Stirro/GitStatus.swift Sources/Stirro/PullRequestSummary.swift Sources/Stirro/PaletteSearch.swift Sources/Stirro/PersistentTerminal.swift Sources/Stirro/PollBackoff.swift Checks/SharedFixtureCheck.swift -o build/checks/shared-fixture-check
build/checks/shared-fixture-check
swiftc Sources/Stirro/OpenTarget.swift Checks/OpenTargetCheck.swift -o build/checks/open-target-check
build/checks/open-target-check
swiftc Sources/Stirro/PerformanceProfile.swift Checks/PerformanceProfileCheck.swift -o build/checks/profile-check
build/checks/profile-check
swift test --build-system native --scratch-path .build/review-tests --jobs "${STIRRO_BUILD_JOBS:-2}" --force-resolved-versions
python3 Checks/release_policy_check.py
swiftc Sources/Stirro/WorkspaceState.swift Sources/Stirro/PersistentTerminal.swift Checks/TerminalBackendProbe.swift -o build/checks/terminal-backend-probe
python3 Checks/screen_check.py
python3 Checks/tmux_check.py
scripts/stirro --help >/dev/null
python3 Checks/stirro_cli_check.py
if [ "${STIRRO_SKIP_BUILD:-0}" != "1" ]; then bash scripts/build-app.sh; fi
python3 scripts/verify_app.py
python3 Checks/install_check.py
if [ "${STIRRO_RUN_GUI_CHECKS:-0}" = "1" ]; then python3 Checks/app_relaunch_check.py; fi

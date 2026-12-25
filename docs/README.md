# Stirro documentation

Stirro is a native macOS coding workspace, with a GTK 4 Linux app, being expanded toward Supacode-like workflows. The reference source is pinned to commit `1ffcc2e93c3f74fe3d52183176542fa8852ad2ba`; feature coverage and evidence must distinguish inspected source, packaged-app observations, implemented behavior and verified behavior.

Stirro was called Grove up to 0.5.0. Dated documents use the new name for the same app, except the [market report](market/README.md) and the released parts of the [changelog](../CHANGELOG.md).

| Document | Purpose |
|---|---|
| [Release policy](RELEASING.md) | Local builds, tag-only CI/CD, accepted ad-hoc policy and current validation boundaries. |
| [Market and requirements report](market/README.md) | Market analysis, flaws, improvements, feature ideas and the ordered action items (2026-12-25). |
| [Release plan](RELEASE-PLAN.md) | What ships next, release criteria, step-by-step tagging and the candidates after it. |
| [User guide](USER-GUIDE.md) | Use the current independent app and understand its limits. |
| [Feature coverage](FEATURE-PARITY.md) | Upstream behavior inventory, current Stirro implementation and acceptance targets. |
| [Architecture](ARCHITECTURE.md) | Existing implementation and target design responsibilities. |
| [Stirro for Linux](LINUX.md) | Install, build, run and check the GTK 4 + VTE app and its packages. |
| [Shared logic](linux/SHARED-LOGIC.md) | Why Swift and Rust share fixtures rather than a library. |
| [Testing](TESTING.md) | Reproducible checks and feature acceptance scenarios. |
| [Validation](VALIDATION.md) | Checks actually executed and their observed outcome. |
| [REA findings](REA-FINDINGS.md) | Retained packaged-app metadata/architecture Evidence and its limits. |
| [Supacode investigation](SUPACODE-EVIDENCE.md) | Pinned source evidence and the original investigation’s boundaries. |
| [Privacy](PRIVACY.md) | Local storage, no-telemetry policy, and user-initiated external calls. |
| [Lifecycle status](lifecycle/status.md) | Health-check gate: security, data protection, UI states and launch findings, with [decisions](lifecycle/decisions.md). |
| [Development and operations](DEVELOPMENT.md) | Build, local packaging, storage, troubleshooting and release requirements. |
| [REA setup output](rea-setup.txt) | Recorded result of the approved Codex registration setup. |

The feature matrix describes current source capabilities and explicitly retains missing parity. Planned architecture and acceptance scenarios are not completion claims. The user requested an independent implementation without telemetry; Supacode code/assets are not adopted.

Raw REA and runtime evidence under docs/evidence is generated locally and excluded from Git because it can include local paths and packaged third-party configuration. Links to those files apply to the inspected workspace. CI runs regenerate their own check results; evidence is not included in delivery app archives.

- [Supacode scripts: source evidence and default behavior](SUPACODE-SCRIPTS.md)

- [Terminal compatibility, tmux dependency and legacy migration](TERMINAL-COMPATIBILITY.md)

- [UI/UX branch review, corrected claims and regression evidence](UIUX-BRANCH-REVIEW.md)

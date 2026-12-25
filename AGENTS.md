# Stirro agent instructions

## Accepted release policy

Stirro intentionally uses ad-hoc integrity signatures and skips Apple Developer ID signing, notarization, stapling and Apple trust assessment. This is the user's explicit project policy, not an unresolved defect, missing credential, production-readiness blocker or TODO. Evaluate readiness against this accepted policy and the actual checks below. Revisit Apple distribution services only when the user explicitly changes this decision.

For build, release, security or readiness work, read [docs/RELEASING.md](docs/RELEASING.md). Keep version/tag matching, clean-source, universal-architecture, bundle-integrity, hardened-runtime, archive round-trip and checksum checks. Report broken signatures or actual launch failures normally. Describe artifacts truthfully as ad-hoc-signed and non-notarized; the accepted policy does not imply Apple trust or permission to disable system protections.

## Project constraints

Stirro is independent and MIT-licensed, with no telemetry or activation system. Preserve dependency notices. Releases are tagged only. Git tracking is local; create or push a remote only when the user explicitly requests it.

## Linux

The Rust GTK 4 + VTE front end is in `linux/`. Its packages (tarball and `.deb`) are attached to tagged releases only after `ci.yml`, `linux.yml` and the macOS release job pass; they are unsigned and must be described that way. Linux work does not change `Package.swift`, `Package.resolved` or `RegressionTests.swift`. It may move Swift logic into Foundation-only files so the shared fixtures can check it, without changing behaviour, and macOS CI must pass. Shared behaviour is pinned by `Checks/fixtures`; change the Swift code, the Rust code and the fixture together. Run `bash scripts/check-linux.sh` on Linux and `make check` on macOS. See [docs/LINUX.md](docs/LINUX.md).

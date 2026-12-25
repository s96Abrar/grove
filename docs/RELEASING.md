# Building and releasing Stirro

This is the release *process*. For what ships next and the step-by-step checklist, see the [release plan](RELEASE-PLAN.md).

## Accepted distribution policy

**User decision: skip Apple signing and notarization.** Stirro intentionally distributes ad-hoc-signed, non-notarized builds. Apple Developer ID certificates, Apple credentials, notary submission, stapling and Apple trust assessment are outside the current release scope. Their absence is accepted policy, not a bug, incomplete task, missing prerequisite or reason to repeatedly flag production readiness. See [AGENTS.md](../AGENTS.md) for agent guidance. Revisit this policy only on an explicit user request.

Ad-hoc signing remains for executable/bundle integrity and hardened runtime; it does not require an Apple account. Artifact descriptions and manifests must remain accurate. macOS can still apply its normal trust prompts or restrictions to downloaded builds. That known distribution property is accepted; it does not justify disabling system protection or suppressing actual launch/signature failures.

## Release policy

Releases are **tagged only**, with no scheduled release or automatic version bump. Normal CI checks run on main pushes, pull requests or an explicit manual run. The release workflow runs only on a pushed `vMAJOR.MINOR.PATCH` tag and rejects a version mismatch or dirty checkout.

The repository is hosted on GitHub (`s96Abrar/stirro`). CI runs there on pushes to `main` and on pull requests, and the release workflow publishes GitHub Releases from version tags. No Apple secrets or signing environment setup are required.

`release.json` is the single version/build/bundle-identifier/minimum-OS source. Increase the build number when preparing a release. Stirro's own source is MIT-licensed; dependency notices are embedded. Runtime telemetry and activation remain excluded.

## Local builds and checks

```sh
make build
make check
make lint
make package
```

Persistent terminals require a separately installed tmux executable (`brew install tmux`), tested with 3.8. tmux is not bundled; the package includes Stirro’s tmux.conf and validates its presence. CI installs tmux on each test runner. Legacy screen sessions remain reattachable. See [compatibility and migration](TERMINAL-COMPATIBILITY.md).

`make build` creates `dist/Stirro.app` for the host architecture with a hardened-runtime ad-hoc signature. The icon master is Resources/AppIcon.png; its editable vector source is Resources/AppIcon.svg, rendered by make icon. Packaging includes all standard macOS icon sizes.

`make check` exercises real temporary Git repositories, workspace backup/corruption recovery, release policy, PTY/screen input and continuity, bundle validation and the actual app termination/relaunch harness. The GUI harness uses a temporary workspace and cleans up its own instances/session. It needs a logged-in graphical macOS session.

`make lint` downloads checksum-pinned Actionlint 1.7.12 into the ignored build folder on first use. It validates workflow structure and expressions without running hosted CI.

`make package` creates a host-architecture local ZIP, SHA256SUMS and build manifest under `dist/releases/<version>-local/`. For both architectures:

```sh
STIRRO_ARCHS="arm64 x86_64" python3 scripts/release.py --mode local
```

Local files have a `-local` suffix and a `local-adhoc` manifest. Tagged releases use `tagged-adhoc` and explicitly record `notarized: false`. Both are valid outputs under the accepted policy. Existing release folders are never silently replaced; preserve or intentionally remove only the generated previous output before rebuilding the same version.

## Tagged release gates

The pipeline requires:

- An exact version tag pointing to HEAD and a clean Git checkout.
- Both arm64 and x86_64 slices for tagged releases.
- Correct bundle/version metadata, icon, notices and build provenance.
- A valid ad-hoc integrity signature with hardened runtime.
- Final ZIP extraction/validation, checksums and a truthful release manifest.

Apple credential, notarization and trust-assessment gates are intentionally absent. Scripts perform no Apple submission and import no certificate/private key.

Local tag checks and packaging, after creating the matching tag:

```sh
python3 scripts/release.py --mode tagged --tag v0.5.0 --preflight-only
python3 scripts/release.py --mode tagged --tag v0.5.0
```

## Prepared CI/CD

- `.github/workflows/ci.yml`: native Apple Silicon macOS 26 runner, Xcode 26.6, application checks, workflow lint and local developer artifacts. The Intel runner was removed by user decision (2026-11-26); the x86_64 slice is still compiled and verified for tagged releases but is not executed in CI. CI restores SwiftPM build products (`.build/review-tests`, `.build/release-arm64`) from an Actions cache keyed on the Xcode path and `Package.swift`/`Package.resolved`; the release job builds from a clean checkout without it.
- `.github/workflows/release.yml`: tag push → reusable quality matrix → universal ad-hoc build → bundle/archive validation → GitHub Release containing ZIP, checksums and manifest.

Official actions are pinned to immutable commits. Checkout credential persistence is disabled. Quality jobs have read-only content permission; only publication gets content-write permission. The release job uses the repository's built-in GitHub token, not Apple secrets. The `release` GitHub Environment may be configured with reviewers to control publication.

To publish, push a matching reviewed tag from an up-to-date `main`:

```sh
git tag -a v0.5.0 -m "Stirro 0.5.0"
git push origin v0.5.0
```

Published tags/releases should remain immutable; fix a mistake with a new patch release.

## Remaining validation boundaries

Validation results are in [VALIDATION.md](VALIDATION.md). Minimum macOS 14 runtime compatibility and native Intel runtime behavior still require their respective test hosts. The current local host proves Apple Silicon operation; a compiled Intel slice is not an Intel runtime test. Legacy screen terminal-protocol limitations, authenticated agent scenarios, full Supacode parity and automatic updates remain separate work. Apple signing/notarization are excluded scope, not entries in that work list.

### Cross-compilation toolchain note

The build uses SwiftPM's native engine, separate architecture caches and explicit minimum-OS target triples so build-time helpers remain host-native. Swift 6.4 marks that engine deprecated; CI is pinned to Xcode 26.6. Revalidate this path before upgrading toolchains or removing the fallback. No Rosetta installation or sandbox disable is performed.

## Linux packages

The same version tag also publishes Linux packages. `release.yml` reuses `linux.yml` as `linux-quality`; its `linux-release` job needs `quality`, `linux-quality` and the macOS `release` job, then builds on x86_64 and arm64 runners with `python3 scripts/package-linux.py --mode tagged` and attaches the files to the release the macOS job created (`gh release upload`). A failing Linux job therefore never blocks or changes the macOS artifacts, and Linux packages never appear without a passing macOS release. `Checks/workflow_policy_check.py` enforces this layout.

Each architecture adds `stirro-<version>-linux-<arch>.tar.gz`, `stirro_<version>_<deb-arch>.deb`, `SHA256SUMS-linux-<arch>` and `linux-manifest-<arch>.json`. Tagged mode requires the tag on HEAD, matching `release.json`, in a clean checkout (the same `validate_tag` rule as macOS). The packages are **not signed** (no GPG or repository signature); the manifest records `"signed": false`, and the checksums only detect corruption, not tampering at the source. Describe them that way in release notes. The tarball is reproducible from the same commit (fixed time, order and ownership).

When you release, set the `version` in `[workspace.package]` of `linux/Cargo.toml` to the same value as `release.json` (the `version_matches_the_release_file` test fails otherwise), and add a `<release>` entry for it to `linux/packaging/io.github.s96abrar.Stirro.metainfo.xml` (the package script fails otherwise). Locally: `make linux-package` writes `dist/linux/<version>-local/`.

## Releases from before the rename

`v0.3.0`, `v0.4.0` and `v0.5.0` were published as Grove and stay that way: do not move or rename their tags, rename their assets or rebuild them. Their checksums, manifests and the app inside use the old name, and people may have pinned them. GitHub redirects the old repository address, so their links still work. The first release named Stirro is the next version, and version numbers continue from 0.5.0.

# Release plan

This is the plan for what ships next and how. The release *process* (gates, scripts, workflows) is in [RELEASING.md](RELEASING.md). Readiness findings are in [lifecycle status](lifecycle/status.md).

Last updated: 2026-12-26.

## Where things stand

| Item | State |
|---|---|
| Version in `release.json` | `0.6.0`, build `7` (release prep; tagged once merged) |
| Tags / GitHub releases | **v0.5.0** published on 2026-12-17, **v0.4.0** on 2026-12-05 (the first with Linux packages) and **v0.3.0** on 2026-11-26, all as Grove ([releases](https://github.com/s96Abrar/stirro/releases)). |
| `CHANGELOG.md` | The former Unreleased section is `0.6.0 — 2026-12-26`. |
| CI on `main` | Quality checks (macOS build, tests, packaging, GUI relaunch, `perf.py` including the 100,000-line Changes case), Linux (x86_64 and arm64: tests, the app checks under Xvfb, Wayland, packages, shared Swift fixtures) plus security checks (OSV vulnerability scan, gitleaks, Dependabot). |
| Readiness | Two owner decisions remain (S-2, P-4); neither blocks a release. |
| Distribution | macOS: ad-hoc-signed and not notarized, by accepted policy ([AGENTS.md](../AGENTS.md)). Linux: unsigned tarball and `.deb` with checksums, attached to the same release. |

## Next release: v0.6.0, the first named Stirro

`release.json` is `0.6.0`, build `7`; `linux/Cargo.toml` is `0.6.0`; the AppStream metadata has a `0.6.0` release; the changelog has a `0.6.0 — 2026-12-26` section. It is a minor version because it has new features and a new name.

Scope:

1. The new name, with the move from Grove at the first launch, and the new icon, screenshots and video (#48, #49).
2. Terminals: scrolling back in persistent terminals, closed terminals stay closed, and a tab closes after its tmux server has exited (#45, #47).
3. Attention: agents are marked finished, more kinds of questions are recognised, alerts come within about a second, and notifications say what happened (#45, #47).
4. Changes view: new files in the diff, **Since base**, and top alignment (#45, #47).
5. Worktrees: removal with ignored files, opening existing branches, `.worktreeinclude`, and fewer Git checks for quiet worktrees (#47).
6. The redesigned file browser, icons in the header, and dragging repositories and worktrees into your own order (#41, #42, #45).

### v0.6.0 release criteria

The v0.3.0 criteria below, plus:

- [ ] Quality checks, Linux and Security checks green on the release-prep merge on `main`.
- [ ] Upgrade on a Mac that has Grove 0.5.0: quit Grove, open Stirro, and find the repositories, tabs, settings and running terminals there.
- [ ] Upgrade on Linux: the `stirro` `.deb` replaces the `grove` package, with the same result.
- [ ] Manual macOS smoke test on a real display: wheel and trackpad scrolling in a terminal, drag to reorder, a notification for a question, the header icons and their tooltips.

Open observation: on 2026-12-25 the macOS app stopped with a trap (status -5) about a second after one launch in CI, on `afddd8a`. The report was not kept, so the cause is unknown. 558 more launches of the same app code on four runners did not repeat it. The launch checks now print the crash report; read it if a check fails with status -5.

### v0.6.0 known limitations (for the release notes)

The v0.3.0 and v0.4.0 lists below, plus:

- Quit Grove before you open Stirro; both use the same terminals. macOS asks again for permission to send notifications.
- When a persistent terminal ends with an error, Stirro shows it as completed, not failed: tmux does not pass the exit code on. **Failed** still appears for terminals that cannot start and for terminals that are not persistent.
- The Linux app has been checked under Xvfb and headless Wayland, not yet with a screen reader or on a HiDPI display.
- On macOS, after you expand a large file yourself, a jump from the file list to a file after it can land short. Linux scrolls the header to the top.

### v0.6.0 steps

Steps 3–7 of v0.3.0 below, with `v0.6.0`:

```sh
git tag -a v0.6.0 -m "Stirro 0.6.0"
git push origin v0.6.0
```

`release.yml` then publishes the macOS ZIP, `SHA256SUMS` and `release-manifest.json`, and afterwards the `linux-release` job attaches `stirro-0.6.0-linux-x86_64.tar.gz`, `stirro-0.6.0-linux-aarch64.tar.gz`, `stirro_0.6.0_amd64.deb`, `stirro_0.6.0_arm64.deb`, `SHA256SUMS-linux-*` and `linux-manifest-*.json`. To verify them: `sha256sum -c SHA256SUMS-linux-x86_64`, check that the manifest says `"signed": false` and `"kind": "tagged"`, and install the `.deb` once. Add the distribution notes (ad-hoc-signed and not notarized on macOS, unsigned on Linux) and the known limitations to the generated release notes.

Tags and releases are immutable. A mistake is fixed with a new patch release (`v0.6.1`), never by moving a tag.

## v0.5.0 (tagged and published 2026-12-17, as Grove)

Scope: the redesign on macOS and Linux (#35, #37), the grouped file list and fast large diffs in the Changes view (#38, issue #36), and the 100,000-line diff in `scripts/perf.py` (#39). Its known limitations are in the v0.6.0 list above where they still apply.

## v0.4.0 (tagged 2026-12-04, published 2026-12-05)

Scope: Setup scripts on new worktrees, optional branch deletion on removal, Git status markers in the file browser, cancellable fetch-before-create, palette Home/End, waiting-for-input detection and notifications, an opt-in PR badge, and Stirro for Linux (GTK 4, tarball and `.deb` for x86_64 and arm64).

### v0.4.0 known limitations

The v0.3.0 list below, plus:

- Linux packages are not signed; verify them with `SHA256SUMS-linux-<arch>`. They need GTK 4.14 and VTE 0.76 or newer (Ubuntu 24.04, Debian 13, Fedora 40 and newer).
- On Linux, a program's OSC 7501 "blocked" report is not read (VTE 0.76 has no hook); only on-screen prompts are detected. There is no dock badge; the window title counts waiting worktrees.

## v0.3.0 (first public release, published 2026-11-26)

**Recommendation:** publish the first tagged release as **v0.3.0**. No 0.3.0 artifact exists anywhere, so there is nothing to conflict with. Fold the Unreleased notes into the 0.3.0 section rather than skipping to 0.4.0.

If you would rather keep "0.3.0" as the historical preparation milestone, use **v0.4.0** instead: set `"version": "0.4.0"` in `release.json` and keep 0.3.0's notes as they are. Everything below works the same with either number.

### Scope

Everything already on `main`:

- Embedded terminals with tmux persistence, worktrees, tabs and nested splits, scripts, command palette, file browser, Changes (diff) view, opt-in GitHub lookup, CLI and `stirro://` links.
- Performance work from the Unreleased list (fewer redraws, memoized diffs, gated polling).
- Security fixes: confirmation for `stirro://` actions and for opening executable files, Dependabot, OSV and secret scanning.
- Privacy fixes: Reset deletes saved data, and "Remove from Stirro" works per repository.
- UI states: clone progress and Cancel, validation as you type, plain-language errors, empty and no-results states.

Nothing new is added for this release. It is a release of what is merged.

### Release criteria

All must hold on the commit that gets tagged:

- [ ] Quality checks and Security checks are green on `main`.
- [ ] `docs/lifecycle/status.md` shows zero Blockers.
- [ ] Manual smoke test on an Apple Silicon Mac with the packaged app (`make package`), covering:
  - [ ] add a repository, create, rename and remove a worktree, and "Remove from Stirro" on a repository
  - [ ] terminal tabs, splits, Quit, then relaunch with sessions restored
  - [ ] clone with Cancel; clone with a bad URL (inline error)
  - [ ] a `stirro://open` link from a browser, which must show the confirmation
  - [ ] a `.command` file in the file browser, which must ask first
  - [ ] Settings → Reset Workspace Metadata
  - [ ] light and dark mode; VoiceOver on the sidebar, tab bar and new dialogs
  - [ ] palette focus and arrow keys, including with an input method active
- [ ] `scripts/perf.py` run on the release candidate, with numbers noted in the release notes (see the README's Performance section).
- [ ] Known limitations written into the release notes (below).

### Known limitations to state in the release notes

- Ad-hoc signed, not notarized: macOS will ask for confirmation on first open. This is by design.
- The Intel (x86_64) slice is built and verified but has not been run on an Intel Mac.
- The macOS 14 minimum is declared but has not been tested on macOS 14.
- Not at feature parity with Supacode. See [feature matrix](FEATURE-PARITY.md).

### Steps

1. **Freeze.** Merge nothing but release-prep changes until the tag is pushed.
2. **Release-prep PR:**
   - In `CHANGELOG.md`, rename the section to `## 0.3.0 — <date>`, merge the Unreleased entries into it, and drop "release preparation" and the "no remote / hosted CI has not run" sentence.
   - Bump `build` in `release.json` (to `4`), and `version` if you chose 0.4.0.
   - Correct the out-of-date statements in `README.md` and `docs/RELEASING.md` that say no remote exists and hosted CI has never run.
   - Merge once CI is green.
3. **Smoke test** the `Stirro-local-macos-26` artifact from that merge's CI run against the criteria above.
4. **Optional:** set required reviewers on the `release` environment (Settings → Environments → release), so publishing waits for your approval.
5. **Tag and push** from an up-to-date `main`:
   ```sh
   git tag -a v0.3.0 -m "Stirro 0.3.0"
   git push origin v0.3.0
   ```
   `release.yml` re-runs the quality checks, builds the universal app, validates the archive and publishes a GitHub Release with the ZIP, `SHA256SUMS` and `release-manifest.json`.
6. **Verify the published release:**
   - Download the ZIP and run `shasum -a 256 -c SHA256SUMS`.
   - Run `codesign --verify --deep --strict Stirro.app`.
   - Check that the manifest says `"notarized": false` and `"distribution": "tagged-adhoc"`.
   - Open the app once.
7. **After the release:**
   - Add a fresh `## Unreleased` heading.
   - Record the release in [VALIDATION.md](VALIDATION.md).
   - Update this plan for the next version.

Tags and releases are immutable. A mistake is fixed with a new patch release (`v0.3.1`), never by moving a tag.

## Versioning and cadence

- Releases are **tagged only**: no scheduled releases and no automatic version bumps ([AGENTS.md](../AGENTS.md)).
- Before 1.0: **minor** (`0.x.0`) for new features or behavior changes, **patch** (`0.x.y`) for fixes only. `build` increases by one for every release.
- Release when there is a meaningful set of merged changes. Security fixes get a patch release as soon as they merge.

## Candidates for the following release

Not committed; pick from these after v0.6.0 ships.

- **Owner decisions:**
  - S-2: whether background `git status` may run programs a repository configures.
  - P-4: whether workspace data stays in system backups.
- The exit code of a persistent terminal, so one that ends with an error shows as failed.
- A shared fixture for the large-file threshold (1,000 changed lines), and the macOS jump past an expanded large file.
- Stream `git worktree add` output into a tab (cancellable fetch and Setup scripts shipped in v0.4).
- Agent presence through hooks (OSC 3008), beyond today's on-screen prompt matching.
- Feature-parity gaps from the [feature matrix](FEATURE-PARITY.md): branch grouping in the sidebar, archived-worktree expiry, custom shortcuts, terminal theme sync.
- Testing on an Intel Mac and on macOS 14.

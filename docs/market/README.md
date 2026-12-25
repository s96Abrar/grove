# Market and requirements report

Grove was renamed to Stirro after this report, which keeps the old name.

2026-12-25, for Grove 0.5.0 plus the unreleased changes on `main` (701d97e). Details: [market analysis](MARKET-ANALYSIS.md) and [requirements](REQUIREMENTS.md).

## Findings

1. **The need is real, but the market is crowded.** Orca, cmux, Paradev and Emdash have between 6,000 and 210,000 GitHub stars, and Claude Code and Codex now ship their own desktop apps with worktrees. Tabs, splits and worktrees no longer set a product apart.
2. **Grove is close to unknown.** It has 1 star, no forks and 3 to 4 downloads per macOS release.
3. **The main promise is only half kept.** The README says Grove spots the agent waiting on you. It spots permission dialogs. It misses an agent that asks a question in plain text or has finished its task.
4. **Reviewing an agent's work breaks at the common cases.** New files show no content, and the Changes view goes empty once the agent commits.
5. **Grove's real strengths are a rare mix:** native on macOS and Linux, macOS 14 support, MIT license, no telemetry, no account, and sessions that survive Quit.
6. **The name does not set Grove apart.** GitHub alone has more than 100 worktree projects called Grove or similar, several with the same purpose.

## Recommended position

> The quiet, native workspace that tells you which agent needs you, on Mac and Linux.

Compete on attention and review, the two things people run short of when several agents work at once. Do not compete on the number of integrations, cloud or mobile, and stop measuring Grove by its parity with Supacode.

## Action items

**Update:** items 3 to 9 are done and unreleased, except opening a pull request by its number and optional agent hooks. Findings 3 and 4 describe Grove before that work. See the [requirements](REQUIREMENTS.md) for the state of each one.

Size: S is a contained change, M touches several parts on both platforms, L is a new subsystem.

### Now: before any promotion

| # | Action | Requirement | Size |
|---|---|---|---|
| 1 | Get one green macOS build of `main`. CI found no macOS runner, so the Swift from #41, #42, #43 and #45 has never been compiled in CI. | [R-01](REQUIREMENTS.md#must-fix) | S |
| 2 | Decide on the name. Every later step (package names, bundle ID, posts) gets harder to undo. | [Name check](NAME-AND-TRADEMARK.md) | S |
| 3 | Make the mouse wheel scroll the terminal history. Today it types old commands at the prompt. | [R-02](REQUIREMENTS.md#must-fix) | S |
| 4 | Show new files in the Changes view. | [R-03](REQUIREMENTS.md#must-fix) | S |
| 5 | Compare with the base branch, so committed work can be reviewed. | [R-04](REQUIREMENTS.md#must-fix) | M |
| 6 | Allow removing a worktree that only has ignored files such as `node_modules`. | [R-05](REQUIREMENTS.md#must-fix) | S |
| 7 | Detect "finished" and "asked a question", not only permission dialogs. | [R-06](REQUIREMENTS.md#must-fix) | M |

### Next: make it easy to adopt

| # | Action | Requirement | Size |
|---|---|---|---|
| 8 | Copy chosen ignored files (`.env`) into new worktrees. | [R-07](REQUIREMENTS.md#should-have) | S |
| 9 | Open an existing branch or a pull request as a worktree, and accept names such as `release/1.2`. | [R-08, R-09](REQUIREMENTS.md#should-have) | M |
| 10 | Send review comments on diff lines back to the agent. | [R-10](REQUIREMENTS.md#should-have) | M |
| 11 | Easier installation: own Homebrew tap, AUR, Flatpak or AppImage, and an update notice. | [R-12](REQUIREMENTS.md#should-have) | M |
| 12 | Rewrite the README around the position above, with a real recording and a comparison table. Remove "not full Supacode parity" from it. Add GitHub topics and a homepage. | – | S |
| 13 | Launch once items 1 to 9 are done. Speak first to Linux users and to people leaving Conductor Cloud and Vibe Kanban. | – | S |

### Later

SSH workspaces, a port per worktree, usage limits, conflict warnings between worktrees and an app control API. See [nice to have](REQUIREMENTS.md#nice-to-have).

## How to tell whether it works

Grove has no telemetry, so use public signals. The numbers are proposals for the first 90 days after launch, not forecasts.

| Signal | Today | Target | If missed |
|---|---|---|---|
| Issues opened by people outside the project | 0 | 20 | The position is wrong or nobody saw it. Interview five users before building more. |
| Downloads per release | 3 to 4 (macOS) | 500 | Fix installation and the README first. |
| GitHub stars | 1 | 300 | Weak signal; read it together with the other two. |

## Limits of this report

- No users were interviewed. Demand comes from public surveys and articles.
- Several product sites could not be opened from here. Those facts come from search extracts and are marked in the analysis.
- The flaws marked "reproduced" were run on Linux. The macOS app could not be run here; where it shares the behavior, that comes from reading the Swift code.

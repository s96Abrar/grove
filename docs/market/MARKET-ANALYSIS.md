# Market analysis

Checked 2026-12-25. Back to the [report](README.md). Marks: **[P]** read on the product's own GitHub page or through the GitHub API, **[S]** from a search extract that was not opened at the source.

## Demand

| Evidence | What it means for Grove |
|---|---|
| About two thirds of respondents to Stack Overflow's 2026 survey use coding assistants or agents, and 73% of those use them daily. [S] [1] | The base market is large. |
| In its April 2026 pulse survey (about 1,100 people), 69% use a single agent, 17% several specialized agents and 16% several coordinated ones. 68% prefer a single-agent setup. [S] [2] | Running agents in parallel is still a minority habit. Grove must also be good with one or two agents. |
| Stack Overflow writes about decision fatigue: code is cheap to produce, and human attention and review are the bottleneck. [S] [3] | This is the problem to own. |
| Repeated complaints about worktrees: missing `.env` and dependencies, port clashes, shared databases, disk use and stale checkouts. Mostly individual blog posts. [S] [4] | Setup and cleanup are part of the product. |

## Competitors

Stars are from the GitHub API on 2026-12-25. They show attention, not use.

| Product | Stars | Platforms | License, price | Strong at |
|---|---|---|---|---|
| Orca | 210,812 | macOS, Windows, Linux, iOS, Android | MIT, free | Widest reach: about 30 agents, SSH, cloud, notes on diffs. Collects anonymous usage data, with opt-out. [P] |
| cmux | 29,317 | macOS | GPL app, paid Pro tier | Ghostty terminal, agent notifications, browser pane, full control API. [P] |
| Vibe Kanban | 29,080 | cross-platform | Apache-2.0 | Task board. The company closed in April 2026; the community maintains it. [S] [5] |
| Paradev (was Superset) | 17,692 | macOS, Linux experimental, iOS, Android | MIT, paid Pro | Sessions survive updates, pull requests, automations. [P] |
| Claude Squad | 9,016 | terminal | AGPL-3.0 | Simple, based on tmux. [P] |
| Emdash | 6,405 | macOS, Windows, Linux | Apache-2.0 | SSH, tickets from ten trackers, DEB and RPM packages. Optional telemetry. [P] |
| Supacode | 2,405 | macOS 26+ | see its LICENSE | Closest in concept: native, agent hooks, SSH beta, pull requests. [P] |
| Parallel Code | 1,140 | desktop | MIT | Checking each agent's work before merging. [P] |
| Conductor | closed source | macOS | free; paid plans | Polished Mac app. Bought by Meta in November 2026; its cloud was due to close on November 20. [S] [6] |
| ForkTTY | not checked | Linux | not checked | GTK 4 with Ghostty, worktrees, hooks and a socket API. Closest rival on Linux. [S] [7] |
| **Grove** | **1** | **macOS 14+, Linux** | **MIT, free** | **Native on both, no telemetry or account, sessions survive Quit** |

**The agent vendors are the largest threat.** Claude Code's desktop app runs parallel sessions with optional worktrees, copies ignored files listed in `.worktreeinclude`, and has a Linux beta. [S] [8] The Codex app has worktrees on macOS and Windows; no Linux desktop app was found. [S] [9] Each vendor favors its own agent, so a neutral tool still has a place.

**General terminals** (Warp, Ghostty, iTerm2, kitty, WezTerm) are where people run agents by default. Grove has to be clearly better than "Ghostty plus tmux".

## Feature comparison

"–" means the page read did not state it, not that it is missing.

| | Grove | Supacode | cmux | Paradev | Emdash | Orca |
|---|---|---|---|---|---|---|
| Native app on macOS and Linux | Yes | macOS only | macOS only | – | – | No (Electron build files) |
| Sessions survive Quit | Yes, tmux | Yes | Opt-in | Yes | Resume by hook | Remote only |
| Knows the agent's state from hooks | **No**, reads the screen | Yes | Yes | Varies by agent | Yes | Yes |
| Comment on a diff and send it to the agent | **No** | – | – | Yes | – | Yes |
| Create or merge pull requests | **No**, status only | Merge | Status only | Yes | Yes | Drafts |
| SSH | **No** | Beta | Yes | Paid remote access | Yes | Yes |
| Automatic updates | **No** | Yes | Yes | – | – | – |
| Homebrew | **No** | – | Yes | Yes | Yes | Yes |
| Linux packages | tarball, DEB | No | No | AppImage | AppImage, DEB, RPM | AppImage, AUR |
| No telemetry, stated | **Yes** | – | – | – | Optional | Opt-out |

## SWOT

| Strengths | Weaknesses |
|---|---|
| Native on two platforms; the macOS app is 8.6 MB | Unknown, one maintainer, crowded name |
| macOS 14 support, where Supacode needs macOS 26 | Review and attention gaps ([requirements](REQUIREMENTS.md)) |
| MIT, no telemetry, no account | No Homebrew, auto-update, SSH or hooks |
| tmux sessions, shared tests for both apps, published latency measurements | Two code bases for every feature; no reliable macOS CI |

| Opportunities | Threats |
|---|---|
| Conductor Cloud and Vibe Kanban users need a new home | Vendors bundle the same features for free |
| Few native tools for Linux | Orca, cmux and Paradev move faster |
| Privacy-minded teams that cannot use telemetry or cloud | Agents change their screens and break text matching |
| Attention and review are named problems without a clear winner | A naming conflict after gaining users |

## Who to win first

1. **Linux developers who run two to five terminal agents.** Fewest good choices, and Grove already ships packages.
2. **Mac developers on macOS 14 or 15** who want a native, open tool without an account.
3. **Privacy-conscious teams**, once installation and updates are easier.

Not now: beginners who want a chat window, large companies that need admin controls, and Windows.

## How to stand out

| Message | Proof needed first |
|---|---|
| "Know which agent needs you" | Detect questions and finished work (R-06), then publish how many cases it catches. |
| "Review before you merge" | New files (R-03), base branch comparison (R-04), comments to the agent (R-10). |
| "Yours: native, MIT, no telemetry, no account" | True today. |
| "Close it, your agents keep working" | True today with tmux. |

**Price:** stay free. With 1 star, reach matters more than income. Do not plan paid features until people outside the project use it regularly.

**Channels, in order:** a rewritten README with a real recording; own Homebrew tap and AUR; a Show HN post about agent attention; Linux and agent communities; the many "parallel coding agents" comparison lists that searches return.

**Distribution cost of the accepted release policy.** Grove is ad-hoc signed and not notarized by choice. The cost is a first-open warning on macOS and, according to several reports, no place in Homebrew's main cask repository since September 2026. [S] [10] An own tap or a build from source remains possible; the tap was not tested.

## Sources

1. Stack Overflow, [2026 survey, AI](https://survey.stackoverflow.co/2026/ai) and [announcement](https://stackoverflow.blog/2026/10/06/the-results-of-the-2026-developer-survey-are-here/)
2. Stack Overflow, [Agents on a leash](https://stackoverflow.blog/2026/12/24/agents-on-a-leash-agentic-ai-remains-mostly-monitored-at-work)
3. Stack Overflow, [Coding agents are giving everyone decision fatigue](https://stackoverflow.blog/2026/05/21/coding-agents-are-giving-everyone-decision-fatigue/)
4. For example [7 worktree problems](https://www.agentastic.dev/blog/parallel-claude-code-worktree-problems) and [Seven sessions on one repo](https://readysolutions.ai/blog/2026-06-06-parallel-claude-code-sessions-one-repo/)
5. [Coding agent harness directory](https://aq.dev/guides/coding-agent-harness-directory/)
6. [Conductor's announcement](https://www.conductor.build/announcement) and [TechCrunch](https://techcrunch.com/2026/11/04/meta-acquires-ai-coding-startup-conductor/)
7. [ForkTTY](https://github.com/Lucenx9/forktty)
8. Claude Code docs: [desktop](https://code.claude.com/docs/en/desktop), [hooks](https://code.claude.com/docs/en/hooks-guide)
9. [Introducing the Codex app](https://openai.com/index/introducing-the-codex-app/), [Codex on Windows](https://developers.openai.com/codex/windows)
10. [Homebrew issue 20755](https://github.com/Homebrew/brew/issues/20755)

Product pages read: [Orca](https://github.com/stablyai/orca), [cmux](https://github.com/manaflow-ai/cmux), [Paradev](https://github.com/ParadevAI/Paradev), [Emdash](https://github.com/generalaction/emdash), [Supacode](https://github.com/supabitapp/supacode).

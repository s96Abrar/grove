# Requirements: flaws, improvements and ideas

Checked 2026-12-25 on `main` (701d97e). Back to the [report](README.md).

**Reproduced** means it was run on Linux for this report. **Code** means it was read in the source. Unless noted, the macOS app has the same logic but was not run.

## Must fix

| ID | Flaw | Evidence | Done when |
|---|---|---|---|
| R-01 | The current macOS code has never been compiled in CI. | `check (macos-26)` was cancelled on `main` and on #42, #43 and #45 because no runner was free. | `make check` passes on a Mac or in CI for the commit to be released. |
| R-02 | **Fixed** (Unreleased). **The mouse wheel does not scroll a persistent terminal.** It puts earlier shell commands at the prompt. Shift+Page Up types stray characters. | Reproduced: after `seq 1 300`, three wheel steps up put the previous command at the prompt and nothing scrolled. `Resources/tmux.conf` does not turn the mouse on. | The wheel shows earlier output. Selecting and copying text still works. |
| R-03 | **Fixed** (Unreleased). **New files have no diff.** Only their names are listed and they add 0 to the line count, although agents create files all the time. | Reproduced: a worktree with one new file gives an empty diff and +0 −0. | New text files appear as added, with size limits and binary detection. |
| R-04 | **Fixed** (Unreleased). **Committed work disappears from Changes.** The view compares with `HEAD` only, so it is empty after the agent commits. | Reproduced: status and diff are empty after a commit. | A choice of "Uncommitted" or "Since base branch", with commits ahead shown in the sidebar. |
| R-05 | **Fixed** (Unreleased). **A worktree with ignored files cannot be removed.** After `npm install`, Grove refuses, and says there are uncommitted files. | Reproduced with `node_modules/`; `Git.swift:61`, `git.rs:107`. | Ignored files are listed separately and can be removed after confirmation. Tracked and untracked changes still block. |
| R-06 | **Fixed** (Unreleased) by reading the screen; agent hooks are still open. **Grove misses agents that ask in plain text or have finished.** It recognizes permission dialogs and y/n prompts. | Reproduced: "Which database should I use?" above an empty input box is not detected, nor is a finished agent, an SSH passphrase, a `sudo` password or a usage limit message. | Separate states for "needs an answer", "finished" and "working", with a recorded test set per supported agent. |

**R-02:** `set -g mouse on` also changes how text is selected, so it stays off. Grove asks tmux to scroll instead.

**R-06:** use two sources. Optional agent hooks give exact states; Claude Code reports `agent_needs_input` and `agent_completed`. For every other agent, treat "output was changing and has now stopped" as "your turn". Keep text matching as the fallback.

## Should have

| ID | Improvement | Evidence or reason | Done when |
|---|---|---|---|
| R-07 | **Fixed** (Unreleased) with `.worktreeinclude`. Copy chosen ignored files into new worktrees. | Reproduced: `.env` is not copied. A Setup script can do it by hand. | A per-repository list, ideally reading `.worktreeinclude`, which Claude Code uses. |
| R-08 | **Branches fixed** (Unreleased); opening a pull request by number is still open. Open an existing branch or pull request as a worktree. | Reproduced: "a branch named 'existing' already exists". | Pick a local branch, remote branch or pull request number. |
| R-09 | **Fixed** (Unreleased). Accept every branch name Git accepts. | Reproduced: `release/1.2`, `fix#42` and `feat/ünï` are refused, though Git allows them. | `git check-ref-format` decides; the shared fixture is updated. |
| R-10 | Comment on diff lines and send the comments to the agent. | Orca and Paradev have it. | Selected lines and a note are pasted into the chosen terminal, and are sent only after the user confirms. |
| R-11 | Create a pull request, and offer cleanup after it merges. | Grove shows status only. | Uses the local `gh`; every change asks first. |
| R-12 | Easier installation and an update notice. | No Homebrew, Flatpak, AppImage, RPM or AUR package. | One command installs Grove. An opt-in check tells the user about a new version and sends no identifiers. |
| R-13 | Decide whether background Git calls may run programs that a repository configures. | Open decision S-2 in the [lifecycle status](../lifecycle/status.md). A cloned repository's own files cannot set this, but a copied `.git` folder can. | The decision is recorded and tested. |
| R-14 | **Fixed** (Unreleased). Notifications that explain themselves. | They name only the branch and repository. | Says "needs an answer", "finished" or "failed". Terminal text stays out by default. |
| R-15 | Custom shortcuts and terminal color themes. | Missing in the [feature matrix](../FEATURE-PARITY.md). | Both can be changed in Settings and survive a relaunch. |
| R-16 | **Fixed** (Unreleased). Current documentation. | The user guide still says "Grove 0.3" and says the active tab is and is not restored. | One pass over the guide for 0.6. |

## Performance

Measured for this report on a 4-core cloud machine without a GPU, Linux release build, X11 with software drawing. Memory is higher than on a desktop with a GPU may be. Compare the rows with each other, not with other apps.

| Repositories, one terminal each | Ready | Idle CPU (one core) | Memory |
|---|---|---|---|
| 1 | 4.5 s | 0.7% | 267 MB |
| 10 | 4.0 s | 1.4% | 272 MB |
| 30 | 4.5 s | 2.9% | 278 MB |

One run per row. "Ready" includes waiting for a state file that is written periodically, so it is not a launch time. **Scaling with terminals is good and needs no work.**

| ID | Improvement | Evidence | Done when |
|---|---|---|---|
| P-01 | **Fixed** (Unreleased) with longer intervals. Stop polling Git for every worktree every 5 s. | The two Git commands of one poll took 0.7 to 0.8 s for 10 worktrees of 30,000 small files each, with a warm cache. The poll does this again even when nothing changed. | File watching, or longer intervals for worktrees without activity. Idle Git use is near zero. |
| P-02 | Turn on SwiftTerm's Metal renderer on macOS after testing. | [Existing measurements](../performance/terminal-latency.md): full-screen redraw p95 falls from 16.2 to 11.3 ms and drawing leaves the main thread. The lower flood frame rate (45 to 21) is unexplained. | The flood result is explained, memory and battery are measured, and a fallback exists. |
| P-03 | Smooth full-screen redraws through tmux on Linux. | Same document: a redraw takes about 1.8 frames, because the screen arrives in pieces. | One frame per redraw in most cases. |
| P-04 | Measure on real computers. | The published macOS launch time (1,074 ms) and memory (125 MB) are from a virtual machine running 0.3.0; Linux has no desktop numbers. | Figures from one Mac and one Linux desktop with each release. |
| P-05 | Show disk use per worktree. | Each checkout repeats dependencies. | The sidebar or a cleanup view shows size and last activity. |

## Nice to have

In order of value to Grove's position.

| ID | Idea | Why |
|---|---|---|
| N-01 | **Attention inbox:** one list of what waits, for how long, with a reply box | Turns the main promise into a daily habit. |
| N-02 | **Conflict warning** when two worktrees edit the same file | Catches trouble before the merge; few tools show it. |
| N-03 | **Cleanup view:** merged, old and large worktrees | Stale checkouts are a common complaint. |
| N-04 | **A port range per worktree** in `GROVE_PORT` | Stops dev servers from clashing. |
| N-05 | **SSH workspaces** | Several rivals have it. Large, so only after the must-fix list. |
| N-06 | **Same task to two agents**, then compare the results | Useful for hard tasks, but costs double. |
| N-07 | **Usage limits** of each agent | An agent that hit its limit looks idle today. |
| N-08 | **Control API and MCP server** for the running app | Lets agents open worktrees and report their state. Needs a permission design first. |
| N-09 | **Session summary:** what changed while you were away | Shortens the return to a task. |
| N-10 | **GitLab** merge request status | Opens a second group of teams. |

## Leave out for now

A built-in chat, own AI models, cloud sandboxes, mobile apps, a code editor and Windows. Each is large, well served by others and weakens the position.

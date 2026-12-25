# Linux preview: test round 1 (white-box and black-box) and triage

The build under test is commit 61afd63, implemented from PLAN-v2 by a lower-tier model. Two independent testers ran it:
- **White-box:** used the project docs, PLAN-v2 §10 and the source. It ran under Xvfb with no window manager.
- **Black-box:** had only the stripped `stirro` binary, ran as a fresh Linux user, and had no docs or source. Its only knowledge was `--help` and the GUI.

Gates at 61afd63: `check-linux.sh` passed (16 of 16 Xvfb steps). `linux-precheck.sh`, `lint-workflows.sh` and `release_policy_check.py` passed. The macOS sources are unchanged. Neither tester found a Critical or High bug, a panic or data loss.

## Black-box tester's model of the product (from use alone)
> "A GTK4 desktop app: multi-repo git worktree manager with embedded terminals, aimed at running AI/CLI agents in parallel … terminals persist via tmux … jump to next worktree needing attention."

That matches the product, so `--help` and the UI explain Stirro without documentation.

## Findings and decisions

| ID | Sev | Finding | Decision |
|---|---|---|---|
| BB-1 | Med | A `[y/N]` prompt at the **top** of a fresh terminal is never flagged. Detection scans the bottom 12 *screen* rows, which are blank there. Confirmed by the coordinator: the same prompt at the bottom gives "Stirro (1 waiting)". **The macOS app has the same rule** (`Session.sampleAwaitingInput` → `visibleRowsText(rows-12..<rows)`). | Fix on Linux: scan the 12 rows ending at the last non-blank row. Add a shared fixture. The macOS fix is a one-line follow-up for the user to approve, because it cannot be compiled here. |
| WB-01 | Med | If `tmux.conf` cannot be written, tmux starts with `-f ''` and the pane is unusable. | Fall back to plain shells, with the persistent notice. |
| WB-02 | Med | Saved tabs of vanished worktrees spawn ghost tmux sessions on every launch. They could inflate "(N waiting)". | Only spawn panes for listed worktrees. Prune tabs of paths absent from a successful listing. |
| WB-03 | Med | A moved or deleted repository shows an empty heading, with no error and no way to remove it. | Show `background_error` in the notice bar. Allow "Remove Repository" from the heading. |
| WB-04 | Med | Without a D-Bus session bus, a second launch runs as a second instance and steals the first one's tmux attachments. | Use a `flock` on `$XDG_RUNTIME_DIR/stirro/instance.lock`. The second instance explains and exits 1. Document this. |
| WB-05 | Med | The 65th tab gets a live session but is never saved, and every later save errors. | Refuse in `add_tab` before creating a session. |
| WB-06 | Med | Shrinking the window to its minimum and enlarging it collapses the terminal to 0 px. | Set `Paned` `shrink_end_child(false)` and `resize_start_child(false)`. |
| WB-07 | Med | When storage is blocked, the app keeps running with no notice. New tmux sessions are orphaned on quit. | Show a persistent notice. New panes use plain shells while storage is blocked. |
| WB-10 | Low | `socket_path` honours `TMPDIR`, but tmux uses `/tmp/tmux-UID`. | Use `/tmp`. |
| WB-11 | Low | With tmux disabled or missing, ending a pane whose old tmux socket exists returns Ok. The Mac returns an error. | Match the Mac. |
| WB-14 | Low | Dark-red error text on a dark background. The shortcuts dialog has ragged columns. The empty state promises tmux when it is off. | Fix all three. |
| WB-15 | Low | A relative `STIRRO_TMUX` is silently ignored. | Show a notice, and document that the path must be absolute. |
| WB-09 | Low | Adding a linked worktree's path creates a duplicate root. | Resolve it to the main checkout. |
| BB-2 | Low | The `--add` error and the dialog title "Stirro could not finish that" are vague. Esc does not close the error dialog. | Use specific titles. Esc closes the dialog. |
| WB-16 | Low | PLAN-v2 says 27 tests; there are 39. | Correct the count. |
| WB-08, 12, 13 | Low | A deleted worktree still looks live. New tabs inherit the stale tmux server environment. Some messages are inherited from the Mac (ignored files reported as "uncommitted", the create-failure wording). | **Deferred.** These behave the same on the Mac. Changing them only on Linux would make the two platforms drift. They are tracked here for a cross-platform fix. |
| WB-17, 18 | — | Suspected: a stale listing races selection; blocking git or fsync runs on the GTK thread. | Deferred and unconfirmed. Worth a Phase-2 look. |

Verified working by the testers includes: copy/paste, tab cycling, persistence across SIGTERM, SIGHUP and SIGKILL, unique instance with a bus, odd paths, branch-name validation, guarded removal, corrupt or unreadable state never being overwritten, missing tmux, the session-ended hint, 63 worktrees at about 0.4% idle CPU, zoom, and the CLI.

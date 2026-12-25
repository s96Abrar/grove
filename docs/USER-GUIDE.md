# Grove user guide

Grove 0.3 is an independent native macOS app. It provides interactive shells inside the window, rather than the original noninteractive command console. Full Supacode parity is still tracked in [feature coverage](FEATURE-PARITY.md).

## Add a workspace

After rebuilding or replacing Grove, quit the running app normally and reopen the new bundle. Opening its app link while the old process is running can simply activate that old process. If both **+** and Command-O fail to show a picker, restart Grove first; do not reset workspace metadata or delete repositories. Persistent terminals remain available across normal Quit.

Open `dist/Grove.app`, then press Command-O or choose **Add Repository** to pick a local repository or plain folder. Git repositories show existing worktrees; a plain folder shows one folder workspace. Choose a sidebar row to select its working directory. Saved roots and the selected worktree survive relaunch. Use the disclosure arrow beside each repository or folder heading to expand or collapse its worktrees. Each heading remembers its state across launches; new repositories start expanded. Collapsing a heading keeps the selected worktree and its terminal sessions open. Searching temporarily expands the headings to reveal matching worktrees; you can collapse them during that search, and clearing the search restores your saved expansion states.

Press Shift-Command-P for the command palette. It matches characters in order, so abbreviated queries can find commands. Up/Down choose a result (Home and End jump to the first and last), the list scrolls to keep it visible, and Return executes it. The palette offers workspace navigation, add, clone, create worktree, new tab, refresh, scripts and manual GitHub lookup. Command-K also opens the palette. Escape exits a clone subform, clears a query, then closes the palette; modified arrows and input-method composition keep their normal behavior.

To clone, choose **Clone repository…** in the palette, enter an HTTPS or SSH Git URL, and select a parent folder. Grove creates a generated clone directory beneath it. Git credentials and host verification come from your existing tools.

## Create and organize tasks

Select a Git worktree, then press Command-N or select **New worktree**. Enter a new branch such as `feature/my-task`. Grove resolves the configured base reference to a commit (HEAD by default) and creates a checkout in a sibling `.grove-worktrees/<repository>/` directory. Existing files stay in their checkout. A plain folder cannot create Git worktrees. In Settings, change **New worktree base ref** to a branch, tag or commit. **Fetch before creating worktrees** optionally runs `git fetch --prune` first; it is off by default and uses your configured remotes/credentials. While it runs, a banner at the bottom of the window offers **Cancel**; cancelling creates nothing. A failed fetch or unresolved base prevents creation.

Control-1 through Control-9 jump to visible indexed worktrees. Right-click a sidebar row to pin/unpin or archive/unarchive it. Pinned rows sort first. Drag a repository heading or a worktree to reorder it, or use **Move Up** and **Move Down** in its right-click menu. Worktrees stay inside their repository, and pinned and unpinned ones do not mix. Moving a worktree switches that repository to manual order: attention no longer moves its rows, and new worktrees go last, until you choose **Reset Order** from a worktree's right-click menu. Dragging is off while you search. Archived rows are hidden until **Show archived worktrees** is enabled in Settings → General. Archive changes workspace visibility; it does not delete files or Git refs. The context menu also offers **Rename branch…** and **Remove worktree…**. Removal requires confirmation, rejects the main checkout and worktrees with tracked or untracked uncommitted files, and keeps the Git branch unless you tick **Also delete the branch if it is merged**. That option runs `git branch -d` after the checkout is removed, so Git keeps any branch with commits that are not merged into its upstream (or the main checkout, when it has none); Grove then tells you the branch was kept and how to delete it by hand. It removes the checkout and its saved tab/pin/archive metadata. Eligibility is checked before stopping sessions; successful worktree removal ends only its owned sessions and then deletes the checkout. A failure keeps terminal metadata and cached session identity, so startup scripts are not replayed by a redraw. Removal lifecycle hooks and automatic expiration remain unimplemented.

Right-click a repository or folder name for **Reveal in Finder** and **Remove from Grove…**. After confirmation, Grove ends the terminal sessions of that repository's worktrees and forgets its tabs, pins, archives and repository-only scripts. Files, branches and Git worktrees on disk are not touched; add the folder again to bring it back.

## Work in embedded terminals

Each tab contains one or more SwiftTerm-backed PTY panes. Type shell commands or start an installed coding agent such as `codex` or `claude` directly inside Grove. Commands have interactive stdin, terminal control sequences and resize support. They run with your user permissions; Grove does not install agents or authenticate them for you.

Press Shift-Command-T or use the tab bar's **+** to add a terminal. Use the split buttons for left/right or top/bottom panes. Splits form a persisted recursive layout; the focused pane is split when identifiable, otherwise the last pane is used. Right-click a tab to rename it or move it left/right within its worktree. Use Command-F to request the native terminal find UI; keyboard focus must be in the terminal. The pane’s **⌃C** button sends an interrupt through its terminal input. Each split pane also has an **×** button in its header. Confirm **Close Split** to end only that pane’s session and running commands; its sibling expands to fill the space, and the remaining layout is saved. Cancel keeps everything running. The last pane stays open; use the tab’s **×** to close the whole tab.

Workspace metadata saves tab/pane IDs and recursive split orientation/layout. The active tab/pane and divider geometry are not restored. Terminal font and size are configurable in Settings. App appearance supports dark/light/system choices, while full terminal theme synchronization and custom per-pane colors remain incomplete.

## Persistence and session cleanup

Settings enables **Keep terminal sessions alive with tmux** by default. Install the runtime dependency with `brew install tmux`. It is installed separately and is not bundled in Grove. New persistent panes use the private `tmux -L grove` server, a session named `grove-<pane UUID>`, and Grove's bundled configuration. The configuration disables tmux's status bar/prefix, selects `tmux-256color` and enables truecolor. Personal tmux sessions and `~/.tmux.conf` are kept separate. If tmux cannot be found, new persistent launches explain how to install it; disabling persistence starts direct PTY shells which do not survive quitting.

**Gemini CLI:** new tmux-backed tabs avoid the GNU screen compatibility warning. Reopen the rebuilt Grove app, create a fresh terminal tab, then run `gemini` there. Existing live screen sessions reattach with their original processes; they retain screen's compatibility limits and warning until deliberately closed. Save/finish that work before closing old tabs. Grove does not restart running agents or replay startup commands to migrate them. See [terminal compatibility evidence](TERMINAL-COMPATIBILITY.md).

Closing a tab prompts first and ends only its owned sessions, across tmux or legacy screen. A worktree whose last tab you close stays without a terminal, also after a relaunch, until you choose **New terminal** (⇧⌘T). Closing an individual split ends only that pane. Cleanup failure retains metadata and reports an error. Ordinary Quit preserves persistent shells. **Workspace → Quit and End Grove Sessions…** confirms and ends saved sessions. Inspect exact IDs before manual cleanup:

```sh
tmux -L grove list-sessions
tmux -L grove kill-session -t '=grove-EXACT-PANE-UUID'
# Legacy sessions only:
/usr/bin/screen -S grove-EXACT-PANE-UUID -X quit
```

The backend check proves interactive input and same-PID detach/reattach. The packaged-app harness separately verifies SIGTERM termination/relaunch without command replay. Menu-Q interaction, visual scrollback and every agent TUI still require their own acceptance scenarios.

## Shortcut help

Open **Grove → Settings…** (Command-comma), then **Help**, for the keyboard shortcut reference and terminal/script context notes. The sidebar tagline and terminal status/shortcut footer strips have been removed; terminal panes use the available space.

## Scripts and settings

Open macOS **Settings** for appearance, font, terminal persistence, worktree base/fetch preferences and GitHub opt-in. In **Scripts**, select **Add preset** for Run, Setup, Test, Deploy, Lint, Format or Custom. These categories start with an empty command, as they do in Supacode. Enter your project's actual command and save. The menu also includes clearly labeled Swift/npm/Grove examples; they require the corresponding tools and project targets and install nothing.

Scripts have a type, editable name, multiline command, icon, color and global or repository/folder scope. Click a saved row to edit it, use the up arrow to reorder it, or remove it with confirmation. Repository scripts appear before global scripts; the first available Run-type script is primary. **Command-R** selects/starts the primary script; **Command-period** stops that primary script's tab. All script types appear in the terminal **Scripts** menu and command palette.

**Setup** scripts also run on their own: each time Grove creates a worktree, every Setup script that applies to that repository (repository scripts first, then global ones) opens its own script tab in the new worktree, for example to run `npm install` or copy a local `.env`. Empty commands are skipped. Creating the worktree does not wait for them; watch the tab for `[Grove script exited: N]`. Stop and Restart work as for any script. Importing a `grove.json` marks Setup scripts with "Runs automatically on new worktrees", so review them before importing.

For this project, select Grove's repository and choose **Import grove.json…** in Settings → Scripts. Review the commands, then confirm. The checked-in file provides **Build Grove** (`make build`, the primary Run script), **Check Grove** (`make check`), **Lint workflows** (`make lint`) and **Generate app icon** (`make icon`). Import replaces only that repository's saved scripts, preserving other repositories and globals. Reimporting does not append duplicates. Opening a repository never imports or executes its file automatically. The file is read from the registered repository root, not a selected linked worktree. See [grove.json](../grove.json) for the version-1 format: each script requires a UUID `id`, `name` and `command`; `kind`, `icon` and `tint` are optional. File-supplied `root` values are ignored and scope is assigned to the selected repository. Unsupported versions, duplicate IDs, malformed JSON, symlinks/special files and files over 1 MB are rejected.

Running a script opens one interactive terminal tab per script/worktree pair; choosing it again selects that tab. Output includes `[Grove script exited: N]` before returning to a login shell, including when the command uses `exit`. **Stop** ends that tab's persistent sessions/foreground PTY groups, including its splits. **Restart** stops the old tab and starts the current saved command in a fresh tab. These actions affect the whole script tab, including commands you started there afterward. Interrupt with the pane's **⌃C** button when you want to keep the terminal. Commands which deliberately daemonize or ignore termination may need their own shutdown command.

Commands start in the selected worktree and inherit the login-shell environment, plus `GROVE_WORKTREE_PATH`, `GROVE_ROOT_PATH`, `GROVE_BRANCH`, `GROVE_PANE_ID`, `GROVE_TAB_ID` and `GROVE_SCRIPT_ID` on script launch. Definitions, ordering and tab/script identities persist locally. Startup commands and their launch environment are excluded from saved pane metadata: reopening reattaches a surviving session, or starts a shell without replaying the command if the daemon is gone. Use **Restart** to explicitly run it again. Existing scripts migrate with their names, commands and scopes intact.

Scripts have ordinary shell access to your files and services; review commands before running them. Grove's scripts remain persistent terminal tabs with a printed exit code, unlike Supacode's temporary locked transcripts and structured running/completed status. Automatic archive/delete/open-file hooks, script deeplinks and configurable script shortcuts are not implemented. See the [pinned Supacode source evidence](SUPACODE-SCRIPTS.md).

## Open the worktree in another app

The **Open** control sits at the right of the main header, next to **Reveal in Finder**. Click its arrow to choose **VS Code**, **Xcode**, **Terminal** or **Finder**. Clicking the main Open button repeats the last selected app; this preference survives relaunch. Unavailable apps appear disabled, and availability refreshes when Grove becomes active. VS Code's `code` shell command is not required.

VS Code receives the selected worktree folder. Terminal opens a separate system Terminal window/tab rooted there. Finder reveals that worktree. Xcode prefers a `.xcworkspace`, then an `.xcodeproj`, then the root `Package.swift`, otherwise the folder. Project discovery stays within three levels of the selected worktree, ignores hidden/generated/dependency directories and symlinks, and chooses deterministically when several projects match. The worktree is passed as a file URL, so spaces, quotes and shell characters in its path are preserved. Launch errors appear in Grove. This Open menu uses built-in app actions; custom open-file shell hooks remain a separate future feature.

## Review Git changes and PR metadata

The main header shows the repository and branch as a breadcrumb; point at it to see the worktree path. The controls beside it are icons, and each has a tooltip with its name. A **Terminal | Changes** switch (a terminal and a pencil) changes the view, with the number of changed files beside the pencil, and the **Files** button toggles the file browser. Just before the switch, the magnifying glass opens the command palette (⌘K), and the bolt (High Performance) or leaf (Efficient) changes the visual profile. When a worktree is waiting for input or has a failed pane, an orange warning mark appears with the number of worktrees; click it or press ⌘⇧A to jump to the next. Each tab in the tab bar has a status dot that turns red when one of its panes failed.

If a pane's process fails to start or exits with an error, an inline banner in that pane explains what happened and offers **New terminal tab**; script tabs also offer **Restart script**. The pane's output stays visible below the banner.

Select **Changes** to see short Git status and a combined tracked diff against HEAD, including staged and unstaged tracked changes. A list at the left groups the changed files as Modified, Added, Deleted and Renamed with their line counts; click a file to jump to it and expand it. Files with more than 1,000 changed lines start collapsed and are marked **LARGE**; click the file header to show them. Choose **Unified** or **Split** for the colored file/hunk view. File headers can collapse; binary and file-mode changes retain their names, and split columns use their respective old/new line numbers. Untracked files are listed by name under **Untracked** and are not part of the diff until you add them with Git. Use **Files** to browse nonhidden directory entries, navigate into folders and open files in their system-default application. In a Git checkout each changed entry shows a status letter — **M** modified, **A** added, **D** deleted, **R** renamed, **U** untracked, **!** merge conflict — and folders containing changes show a dot; hover for the full name. Markers refresh when you change folder or click Reload. Ignored-file policies and custom open-file scripts are not implemented. Local roster and selected-worktree status refresh while Grove is active (normally 5 seconds, 15 in Efficient mode); **Refresh** explicitly requests new state. Finder reveals the selected directory.

For GitHub, first install/authenticate `gh` yourself, enable the GitHub setting, then choose **Refresh GitHub pull request** in the palette. The result is raw PR JSON for the selected worktree, including state, mergeability and check rollup. Reopen the palette to inspect the returned result if it closed while the request ran. To see pull requests in the sidebar, also turn on **Show pull request status in the sidebar**. While Grove is active it runs `gh pr view` for each visible worktree's branch about every five minutes (a few worktrees per poll) and shows a badge such as **#42**: red ✕ when checks fail, orange ! for merge conflicts or requested changes, a clock while checks run, green ✓ when checks pass, purple when merged. Hover or VoiceOver reads the full status, and the worktree's context menu offers **Open Pull Request**. Results stay in memory; when `gh` is offline or signed out, the last known badge stays. There is no GitLab support or PR mutation/merge control.

## On Linux

Grove for Linux ([docs/LINUX.md](LINUX.md)) has the same layout: the breadcrumb header with the same icons (a gauge stands for the performance profile); status dots on tabs; the Changes view with its grouped file list and **Untracked**; the shared dialog shape; and the inline error banner in a failed pane. Shortcuts use Ctrl+Shift where the Mac uses Command: Ctrl+Shift+P opens the command palette, Ctrl+Shift+N creates a worktree, Ctrl+Shift+O adds a repository and Ctrl+Shift+A jumps to the next worktree needing attention. **Show archived worktrees** is in Settings → General and is remembered. Settings → Performance (or the header pill) chooses Auto, High Performance or Efficient; on Linux, Auto switches to Efficient while the system's power saver mode is on.

## CLI and deeplinks

Use the local Python CLI; the packaged bundle also includes a copy under `Contents/Resources/grove`:

```sh
python3 scripts/grove open /absolute/path/to/repository
python3 scripts/grove new-worktree feature/my-task
python3 scripts/grove new-tab
python3 scripts/grove split vertical
python3 scripts/grove list
python3 scripts/grove sessions
```

Supported actions are `open`, `select`, `new-worktree`, `new-tab`, `split`, `list` and `sessions`. Mutation commands use the `grove://` URL scheme. When invoked inside a Grove pane, the CLI supplies `GROVE_WORKTREE_PATH` context; otherwise actions use the app selection. Split actions use the selected worktree’s saved active tab, falling back to its last tab when no active ID is available. `list` reads saved workspace metadata, not authoritative live state. `sessions` lists the Grove tmux server and then the legacy screen list (which may include non-Grove screen sessions). App IPC queries, complete pane/tab commands and full repo/tab/surface contextual defaults are not implemented. Deeplinks do not accept arbitrary shell commands. Because any web page or app can open a `grove://` link, `open` for a folder not already in Grove and `new-worktree` ask for confirmation first.

See [privacy](PRIVACY.md), [development](DEVELOPMENT.md) and [testing](TESTING.md) for storage, external effects and verification boundaries.

## Workspace recovery and 0.3 lifecycle changes

The active tab is now remembered. Workspace saves retain the previous valid snapshot; malformed metadata is preserved and a valid backup is restored when possible. If neither snapshot can be read, saves are blocked instead of replacing your data. Settings → Reset Workspace Metadata is an explicit confirmed action: it deletes saved metadata and its backup, but never source folders or Git worktrees. A recovery copy of earlier unreadable metadata is kept unless you choose **Reset and Delete Recovery Copy**.

Confirmed tab closure now ends that tab’s sessions and running commands. Regular Quit keeps persistent sessions alive; Quit and End Grove Sessions stops saved sessions and reports failures. Worktree removal also refuses ignored files such as .env. App packaging and tagged release instructions are in [Releasing](RELEASING.md).

Startup commands for a script tab run once when you choose the script. They are not persisted as automatic restore commands. A surviving persistent session keeps its original process; if that session is gone, restoration opens a shell instead of silently repeating a build/deployment command. Saved script definitions remain in the Scripts menu for explicit reruns.

## Visual profile and triage

Settings → General exposes **Visual profile**, **Sort worktrees by attention**, **Show archived worktrees** and **Compact sidebar**. Manual visual profiles apply immediately. Auto waits for sustained power/thermal triggers before downgrading, and schedules recovery after they clear. Accessibility preferences suppress chrome materials/animations; in the Efficient profile, and with Reduce Motion, terminal cursors stay steady (programs still choose block, bar or underline). Pinned worktrees stay first. Attention sorting uses states seen in two consecutive checks of the terminals.

**Waiting for input.** With **Show when a terminal program is waiting for input** on (the default), Grove reads the last lines of every live terminal every second (every 3 s in the Efficient profile) and looks for prompts: agent permission dialogs ("Do you want to proceed?", "Allow command?", a highlighted "❯ 1. Yes" choice), `(y/n)` / `[Y/n]` / `(yes/no)` confirmations and "Press Enter to continue". A program that reports its own state through OSC 7501 as *blocked* counts too. Such a pane and its worktree show an orange question mark, sort near the top with attention sorting, and **Next Worktree Needing Attention** (⌘⇧A) jumps to them. An interrupt hint such as "esc to interrupt" means the program is still working, and a shell prompt on the last line means it has finished, so neither counts. The text is read on this Mac only and is not stored. Detection is text matching, so an unusual prompt can be missed and an unusual screen can be mistaken for one; turn it off in Settings → General if it gets in the way.

**Notifications.** Turn on **Notify me when a worktree is waiting for input** (off by default; macOS asks for permission the first time). When a worktree's status becomes *waiting for input*, Grove posts one notification naming the branch and repository. It never includes terminal text. Nothing is posted for the worktree you are looking at while Grove is in front. Clicking the notification brings Grove forward on that worktree. The Dock icon shows how many worktrees are waiting, and a notification is withdrawn once its worktree stops waiting. Right-click a worktree and choose **Mute Notifications** to silence it; mutes are saved with the workspace. While Grove is in the background and notifications are on, only this screen check keeps running (no Git or network polling). Notifications need the packaged app (`make package`); a development build started with `swift run` cannot post them. Efficient status polling can show a dirty marker without line counts. A “Restored N saved terminal panes” notice describes saved pane metadata, not proof that the old process survived.

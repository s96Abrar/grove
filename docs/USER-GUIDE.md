# Stirro user guide

Stirro is an independent native app for macOS and Linux that runs coding agents and shells side by side, each in its own Git worktree. This guide describes the macOS app; [On Linux](#on-linux) lists what differs. Full Supacode parity is still tracked in [feature coverage](FEATURE-PARITY.md).

## Upgrading from Grove

Stirro is the new name of Grove (up to 0.5.0). To move over:

1. Quit Grove normally, so your terminals keep running. On Linux, Stirro does not start while Grove is open; on macOS it shows a message.
2. Install and open Stirro. The first launch copies Grove's repositories, tabs, scripts and settings, and reattaches the terminals that are still running. Grove's own files are not changed.
3. When everything is there, delete `Grove.app`. On Linux, installing the `stirro` package removes the `grove` package.

macOS sees a new app, so allow notifications again if you use them, and add Stirro to the Dock. What you change in one app after the first launch does not reach the other.

`grove://` links, a repository's `grove.json`, `GROVE_TMUX` and the `GROVE_…` variables in scripts still work. Use the new names in new files: if both `stirro.json` and `grove.json` exist, Stirro reads `stirro.json`. Existing worktrees stay in `.grove-worktrees`, and new ones go to `.stirro-worktrees`. Terminals that Grove started stay on the `tmux -L grove` server until you close them.

## Add a workspace

After rebuilding or replacing Stirro, quit the running app normally and reopen the new bundle. Opening its app link while the old process is running can simply activate that old process. If both **+** and Command-O fail to show a picker, restart Stirro first; do not reset workspace metadata or delete repositories. Persistent terminals remain available across normal Quit.

Open `dist/Stirro.app`, then press Command-O or choose **Add Repository** to pick a local repository or plain folder. Git repositories show existing worktrees; a plain folder shows one folder workspace. Choose a sidebar row to select its working directory. Saved roots and the selected worktree survive relaunch. Use the disclosure arrow beside each repository or folder heading to expand or collapse its worktrees. Each heading remembers its state across launches; new repositories start expanded. Collapsing a heading keeps the selected worktree and its terminal sessions open. Searching temporarily expands the headings to reveal matching worktrees; you can collapse them during that search, and clearing the search restores your saved expansion states.

Press Shift-Command-P for the command palette. It matches characters in order, so abbreviated queries can find commands. Up/Down choose a result (Home and End jump to the first and last), the list scrolls to keep it visible, and Return executes it. The palette offers workspace navigation, add, clone, create worktree, new tab, refresh, scripts and manual GitHub lookup. Command-K also opens the palette. Escape exits a clone subform, clears a query, then closes the palette; modified arrows and input-method composition keep their normal behavior.

To clone, choose **Clone repository…** in the palette, enter an HTTPS or SSH Git URL, and select a parent folder. Stirro creates a generated clone directory beneath it. Git credentials and host verification come from your existing tools.

## Create and organize tasks

Select a Git worktree, then press Command-N or select **New worktree**. Enter a branch name such as `feature/my-task` or `release/1.2`; Stirro accepts the names Git accepts, up to 100 characters. If the branch already exists, in this repository or on a remote you have fetched, Stirro opens it (a remote branch gets a local branch that tracks it). Otherwise it resolves the configured base reference to a commit (HEAD by default) and creates a checkout in a sibling `.stirro-worktrees/<repository>/` directory. Existing files stay in their checkout. A plain folder cannot create Git worktrees. In Settings, change **New worktree base ref** to a branch, tag or commit. **Fetch before creating worktrees** optionally runs `git fetch --prune` first; it is off by default and uses your configured remotes/credentials. While it runs, a banner at the bottom of the window offers **Cancel**; cancelling creates nothing. A failed fetch or unresolved base prevents creation.

To bring files that Git ignores, such as `.env`, into every new worktree, list them in a file named `.worktreeinclude` in the main checkout. It uses the syntax of `.gitignore`. Stirro copies matching files only when Git ignores them, never overwrites anything, and copies at most 2,000 files; use a Setup script for large folders such as `node_modules`.

Control-1 through Control-9 jump to visible indexed worktrees. Right-click a sidebar row to pin/unpin or archive/unarchive it. Pinned rows sort first. Drag a repository heading or a worktree to reorder it, or use **Move Up** and **Move Down** in its right-click menu. Worktrees stay inside their repository, and pinned and unpinned ones do not mix. Moving a worktree switches that repository to manual order: attention no longer moves its rows, and new worktrees go last, until you choose **Reset Order** from a worktree's right-click menu. Dragging is off while you search. Archived rows are hidden until **Show archived worktrees** is enabled in Settings → General. Archive changes workspace visibility; it does not delete files or Git refs. The context menu also offers **Rename branch…** and **Remove worktree…**. Removal requires confirmation, rejects the main checkout and worktrees with changed or new uncommitted files, and keeps the Git branch unless you tick **Also delete the branch if it is merged**. That option runs `git branch -d` after the checkout is removed, so Git keeps any branch with commits that are not merged into its upstream (or the main checkout, when it has none); Stirro then tells you the branch was kept and how to delete it by hand. It removes the checkout and its saved tab/pin/archive metadata. Files that Git ignores (such as `node_modules/` or `.env`) do not block removal: the dialog names them, and they are deleted with the checkout. If another ignored file appears after you opened the dialog, Stirro refuses and asks you to look again. Eligibility is checked before stopping sessions; successful worktree removal ends only its owned sessions and then deletes the checkout. A failure keeps terminal metadata and cached session identity, so startup scripts are not replayed by a redraw. Removal lifecycle hooks and automatic expiration remain unimplemented.

Right-click a repository or folder name for **Reveal in Finder** and **Remove from Stirro…**. After confirmation, Stirro ends the terminal sessions of that repository's worktrees and forgets its tabs, pins, archives and repository-only scripts. Files, branches and Git worktrees on disk are not touched; add the folder again to bring it back.

## Work in embedded terminals

Each tab contains one or more SwiftTerm-backed PTY panes. Type shell commands or start an installed coding agent such as `codex` or `claude` directly inside Stirro. Commands have interactive stdin, terminal control sequences and resize support. They run with your user permissions; Stirro does not install agents or authenticate them for you.

Press Shift-Command-T or use the tab bar's **+** to add a terminal. Use the split buttons for left/right or top/bottom panes. Splits form a persisted recursive layout; the focused pane is split when identifiable, otherwise the last pane is used. Right-click a tab to rename it or move it left/right within its worktree. Use Command-F to request the native terminal find UI; keyboard focus must be in the terminal. The pane’s **⌃C** button sends an interrupt through its terminal input. Each split pane also has an **×** button in its header. Confirm **Close Split** to end only that pane’s session and running commands; its sibling expands to fill the space, and the remaining layout is saved. Cancel keeps everything running. The last pane stays open; use the tab’s **×** to close the whole tab.

**Scrolling back.** The mouse wheel or trackpad scrolls a terminal's history, and so do Shift-Page Up and Shift-Page Down. Typing returns to the prompt, and Escape does so without typing anything. Programs that use the mouse themselves still get the wheel. Selecting and copying text works as before. Persistent terminals keep 10,000 lines.

Workspace metadata saves tab/pane IDs, the active tab and the recursive split orientation/layout. The focused pane and the divider positions are not restored. Terminal font and size are configurable in Settings. App appearance supports dark/light/system choices, while full terminal theme synchronization and custom per-pane colors remain incomplete.

## Persistence and session cleanup

Settings enables **Keep terminal sessions alive with tmux** by default. Install the runtime dependency with `brew install tmux`. It is installed separately and is not bundled in Stirro. New persistent panes use the private `tmux -L stirro` server, a session named `stirro-<pane UUID>`, and Stirro's bundled configuration. The configuration disables tmux's status bar/prefix, selects `tmux-256color`, enables truecolor and sets the keys for scrolling back. Stirro reads it again each time a terminal attaches, so sessions that were started by an older version follow it too. Personal tmux sessions and `~/.tmux.conf` are kept separate. If tmux cannot be found, new persistent launches explain how to install it; disabling persistence starts direct PTY shells which do not survive quitting.

**Gemini CLI:** new tmux-backed tabs avoid the GNU screen compatibility warning. Reopen the rebuilt Stirro app, create a fresh terminal tab, then run `gemini` there. Existing live screen sessions reattach with their original processes; they retain screen's compatibility limits and warning until deliberately closed. Save/finish that work before closing old tabs. Stirro does not restart running agents or replay startup commands to migrate them. See [terminal compatibility evidence](TERMINAL-COMPATIBILITY.md).

Closing a tab prompts first and ends only its owned sessions, across tmux or legacy screen. A worktree whose last tab you close stays without a terminal, also after a relaunch, until you choose **New terminal** (⇧⌘T). Closing an individual split ends only that pane. Cleanup failure retains metadata and reports an error. Ordinary Quit preserves persistent shells. **Workspace → Quit and End Stirro Sessions…** confirms and ends saved sessions. Inspect exact IDs before manual cleanup:

```sh
tmux -L stirro list-sessions
tmux -L stirro kill-session -t '=stirro-EXACT-PANE-UUID'
# Legacy sessions only:
/usr/bin/screen -S stirro-EXACT-PANE-UUID -X quit
```

The backend check proves interactive input and same-PID detach/reattach. The packaged-app harness separately verifies SIGTERM termination/relaunch without command replay. Menu-Q interaction, visual scrollback and every agent TUI still require their own acceptance scenarios.

## Shortcut help

Open **Stirro → Settings…** (Command-comma), then **Help**, for the keyboard shortcut reference and terminal/script context notes. The sidebar tagline and terminal status/shortcut footer strips have been removed; terminal panes use the available space.

## Scripts and settings

Open macOS **Settings** for appearance, font, terminal persistence, worktree base/fetch preferences and GitHub opt-in. In **Scripts**, select **Add preset** for Run, Setup, Test, Deploy, Lint, Format or Custom. These categories start with an empty command, as they do in Supacode. Enter your project's actual command and save. The menu also includes clearly labeled Swift/npm/Stirro examples; they require the corresponding tools and project targets and install nothing.

Scripts have a type, editable name, multiline command, icon, color and global or repository/folder scope. Click a saved row to edit it, use the up arrow to reorder it, or remove it with confirmation. Repository scripts appear before global scripts; the first available Run-type script is primary. **Command-R** selects/starts the primary script; **Command-period** stops that primary script's tab. All script types appear in the terminal **Scripts** menu and command palette.

**Setup** scripts also run on their own: each time Stirro creates a worktree, every Setup script that applies to that repository (repository scripts first, then global ones) opens its own script tab in the new worktree, for example to run `npm install` or copy a local `.env`. Empty commands are skipped. Creating the worktree does not wait for them; watch the tab for `[Stirro script exited: N]`. Stop and Restart work as for any script. Importing a `stirro.json` marks Setup scripts with "Runs automatically on new worktrees", so review them before importing.

For this project, select Stirro's repository and choose **Import stirro.json…** in Settings → Scripts. Review the commands, then confirm. The checked-in file provides **Build Stirro** (`make build`, the primary Run script), **Check Stirro** (`make check`), **Lint workflows** (`make lint`) and **Generate app icon** (`make icon`). Import replaces only that repository's saved scripts, preserving other repositories and globals. Reimporting does not append duplicates. Opening a repository never imports or executes its file automatically. The file is read from the registered repository root, not a selected linked worktree. See [stirro.json](../stirro.json) for the version-1 format: each script requires a UUID `id`, `name` and `command`; `kind`, `icon` and `tint` are optional. File-supplied `root` values are ignored and scope is assigned to the selected repository. Unsupported versions, duplicate IDs, malformed JSON, symlinks/special files and files over 1 MB are rejected.

Running a script opens one interactive terminal tab per script/worktree pair; choosing it again selects that tab. Output includes `[Stirro script exited: N]` before returning to a login shell, including when the command uses `exit`. **Stop** ends that tab's persistent sessions/foreground PTY groups, including its splits. **Restart** stops the old tab and starts the current saved command in a fresh tab. These actions affect the whole script tab, including commands you started there afterward. Interrupt with the pane's **⌃C** button when you want to keep the terminal. Commands which deliberately daemonize or ignore termination may need their own shutdown command.

Commands start in the selected worktree and inherit the login-shell environment, plus `STIRRO_WORKTREE_PATH`, `STIRRO_ROOT_PATH`, `STIRRO_BRANCH`, `STIRRO_PANE_ID`, `STIRRO_TAB_ID` and `STIRRO_SCRIPT_ID` on script launch. Definitions, ordering and tab/script identities persist locally. Startup commands and their launch environment are excluded from saved pane metadata: reopening reattaches a surviving session, or starts a shell without replaying the command if the daemon is gone. Use **Restart** to explicitly run it again. Existing scripts migrate with their names, commands and scopes intact.

Scripts have ordinary shell access to your files and services; review commands before running them. Stirro's scripts remain persistent terminal tabs with a printed exit code, unlike Supacode's temporary locked transcripts and structured running/completed status. Automatic archive/delete/open-file hooks, script deeplinks and configurable script shortcuts are not implemented. See the [pinned Supacode source evidence](SUPACODE-SCRIPTS.md).

## Open the worktree in another app

The **Open** control sits at the right of the main header, next to **Reveal in Finder**. Click its arrow to choose **VS Code**, **Xcode**, **Terminal** or **Finder**. Clicking the main Open button repeats the last selected app; this preference survives relaunch. Unavailable apps appear disabled, and availability refreshes when Stirro becomes active. VS Code's `code` shell command is not required.

VS Code receives the selected worktree folder. Terminal opens a separate system Terminal window/tab rooted there. Finder reveals that worktree. Xcode prefers a `.xcworkspace`, then an `.xcodeproj`, then the root `Package.swift`, otherwise the folder. Project discovery stays within three levels of the selected worktree, ignores hidden/generated/dependency directories and symlinks, and chooses deterministically when several projects match. The worktree is passed as a file URL, so spaces, quotes and shell characters in its path are preserved. Launch errors appear in Stirro. This Open menu uses built-in app actions; custom open-file shell hooks remain a separate future feature.

## Review Git changes and PR metadata

The main header shows the repository and branch as a breadcrumb; point at it to see the worktree path. The controls beside it are icons, and each has a tooltip with its name. A **Terminal | Changes** switch (a terminal and a pencil) changes the view, with the number of changed files beside the pencil, and the **Files** button toggles the file browser. Just before the switch, the magnifying glass opens the command palette (⌘K), and the bolt (High Performance) or leaf (Efficient) changes the visual profile. When a worktree is waiting for input, is finished or has a failed pane, an orange warning mark appears with the number of worktrees; click it or press ⌘⇧A to jump to the next. Each tab in the tab bar has a status dot that turns red when one of its panes failed.

If a pane's process fails to start or exits with an error, an inline banner in that pane explains what happened and offers **New terminal tab**; script tabs also offer **Restart script**. The pane's output stays visible below the banner.

Select **Changes** to review a worktree. **Uncommitted** shows everything since the last commit: staged, unstaged and new files. **Since base** shows everything on the branch since it left its base, commits included. The base is **New worktree base ref** in Settings; with the default `HEAD` it is the commit of the main checkout, and for the main checkout itself its upstream branch. A list at the left groups the changed files as Modified, Added, Deleted and Renamed with their line counts; click a file to jump to it and expand it. Files with more than 1,000 changed lines start collapsed and are marked **LARGE**; click the file header to show them. Choose **Unified** or **Split** for the colored file/hunk view. File headers can collapse; binary and file-mode changes retain their names, and split columns use their respective old/new line numbers. New files are shown as added, up to 500 files, 1 MB for one file and 5 MB together; the others are listed by name under **Untracked**. In the sidebar, `+12 −3` counts uncommitted lines, new files included, and `↑2` means two commits since the base. Use **Files** to browse nonhidden directory entries, navigate into folders and open files in their system-default application. In a Git checkout each changed entry shows a status letter — **M** modified, **A** added, **D** deleted, **R** renamed, **U** untracked, **!** merge conflict — and folders containing changes show a dot; hover for the full name. Markers refresh when you change folder or click Reload. Ignored-file policies and custom open-file scripts are not implemented. The list of worktrees and the selected worktree refresh while Stirro is active (every 5 seconds, 15 in Efficient mode). Other worktrees are checked as often while their terminals have output, and less and less often when nothing happens, down to once a minute; **Refresh** explicitly requests new state. Finder reveals the selected directory.

For GitHub, first install/authenticate `gh` yourself, enable the GitHub setting, then choose **Refresh GitHub pull request** in the palette. The result is raw PR JSON for the selected worktree, including state, mergeability and check rollup. Reopen the palette to inspect the returned result if it closed while the request ran. To see pull requests in the sidebar, also turn on **Show pull request status in the sidebar**. While Stirro is active it runs `gh pr view` for each visible worktree's branch about every five minutes (a few worktrees per poll) and shows a badge such as **#42**: red ✕ when checks fail, orange ! for merge conflicts or requested changes, a clock while checks run, green ✓ when checks pass, purple when merged. Hover or VoiceOver reads the full status, and the worktree's context menu offers **Open Pull Request**. Results stay in memory; when `gh` is offline or signed out, the last known badge stays. There is no GitLab support or PR mutation/merge control.

## On Linux

Stirro for Linux ([docs/LINUX.md](LINUX.md)) has the same layout: the breadcrumb header with the same icons (a gauge stands for the performance profile); status dots on tabs; the Changes view with its grouped file list and **Untracked**; the shared dialog shape; and the inline error banner in a failed pane. Shortcuts use Ctrl+Shift where the Mac uses Command: Ctrl+Shift+P opens the command palette, Ctrl+Shift+N creates a worktree, Ctrl+Shift+O adds a repository and Ctrl+Shift+A jumps to the next worktree needing attention. **Show archived worktrees** is in Settings → General and is remembered. Settings → Performance (or the header pill) chooses Auto, High Performance or Efficient; on Linux, Auto switches to Efficient while the system's power saver mode is on.

## CLI and deeplinks

Use the local Python CLI; the packaged bundle also includes a copy under `Contents/Resources/stirro`:

```sh
python3 scripts/stirro open /absolute/path/to/repository
python3 scripts/stirro new-worktree feature/my-task
python3 scripts/stirro new-tab
python3 scripts/stirro split vertical
python3 scripts/stirro list
python3 scripts/stirro sessions
```

Supported actions are `open`, `select`, `new-worktree`, `new-tab`, `split`, `list` and `sessions`. Mutation commands use the `stirro://` URL scheme. When invoked inside a Stirro pane, the CLI supplies `STIRRO_WORKTREE_PATH` context; otherwise actions use the app selection. Split actions use the selected worktree’s saved active tab, falling back to its last tab when no active ID is available. `list` reads saved workspace metadata, not authoritative live state. `sessions` lists the Stirro tmux server and then the legacy screen list (which may include non-Stirro screen sessions). App IPC queries, complete pane/tab commands and full repo/tab/surface contextual defaults are not implemented. Deeplinks do not accept arbitrary shell commands. Because any web page or app can open a `stirro://` link, `open` for a folder not already in Stirro and `new-worktree` ask for confirmation first.

See [privacy](PRIVACY.md), [development](DEVELOPMENT.md) and [testing](TESTING.md) for storage, external effects and verification boundaries.

## Workspace recovery

Workspace saves retain the previous valid snapshot; malformed metadata is preserved and a valid backup is restored when possible. If neither snapshot can be read, saves are blocked instead of replacing your data. Settings → Reset Workspace Metadata is an explicit confirmed action: it deletes saved metadata and its backup, but never source folders or Git worktrees. A recovery copy of earlier unreadable metadata is kept unless you choose **Reset and Delete Recovery Copy**.

App packaging and tagged release instructions are in [Releasing](RELEASING.md).

Startup commands for a script tab run once when you choose the script. They are not persisted as automatic restore commands. A surviving persistent session keeps its original process; if that session is gone, restoration opens a shell instead of silently repeating a build/deployment command. Saved script definitions remain in the Scripts menu for explicit reruns.

## Visual profile and triage

Settings → General exposes **Visual profile**, **Sort worktrees by attention**, **Show archived worktrees** and **Compact sidebar**. Manual visual profiles apply immediately. Auto waits for sustained power/thermal triggers before downgrading, and schedules recovery after they clear. Accessibility preferences suppress chrome materials/animations; in the Efficient profile, and with Reduce Motion, terminal cursors stay steady (programs still choose block, bar or underline). Pinned worktrees stay first. Attention sorting uses states seen in two consecutive checks of the terminals.

**When a terminal needs you.** With **Show when a terminal needs you: a question, or an agent that finished** on (the default), Stirro reads the last lines of every live terminal every second (every 3 s in the Efficient profile) and looks for prompts: agent permission dialogs ("Do you want to proceed?", "Allow command?", a highlighted "❯ 1. Yes" choice), `(y/n)` / `[Y/n]` / `(yes/no)` confirmations, "Press Enter to continue", a question in plain text above an agent's input box, a usage limit message, and password, passphrase and host key prompts of `sudo`, `ssh` and Git. A program that reports its own state through OSC 7501 as *blocked* counts too. Such a pane and its worktree show an orange question mark, sort near the top with attention sorting, and **Next Worktree Needing Attention** (⌘⇧A) jumps to them. An interrupt hint such as "esc to interrupt" means the program is still working, and a shell prompt on the last line means it has finished, so neither counts.

An agent that showed such a hint and has then been quiet for two seconds is **finished**: its worktree gets a green check mark and "done" until you look at it or the agent works again. This works for agents that show how to interrupt them while they work, as Claude Code, Codex, Gemini CLI, OpenCode and Cursor CLI do. The text is read on this Mac only and is not stored. Detection is text matching, so an unusual prompt can be missed and an unusual screen can be mistaken for one; turn it off in Settings → General if it gets in the way.

**Notifications.** Turn on **Notify me when a worktree needs an answer, is finished or failed** (off by default; macOS asks for permission the first time). Stirro posts one notification each time, for example "fix/login needs an answer", "fix/login is finished" or "fix/login failed", with the repository's name. It never includes terminal text. Nothing is posted for the worktree you are looking at while Stirro is in front. Clicking the notification brings Stirro forward on that worktree. The Dock icon shows how many worktrees need you, and a notification is withdrawn once its worktree no longer does. Right-click a worktree and choose **Mute Notifications** to silence it; mutes are saved with the workspace. While Stirro is in the background and notifications are on, only this screen check keeps running (no Git or network polling). Notifications need the packaged app (`make package`); a development build started with `swift run` cannot post them. Efficient status polling can show a dirty marker without line counts. A “Restored N saved terminal panes” notice describes saved pane metadata, not proof that the old process survived.

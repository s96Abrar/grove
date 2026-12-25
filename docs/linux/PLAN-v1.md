# Plan: Stirro on Linux (GTK 4 + VTE preview)

Status: implementation-ready plan. I prototyped every risky part in a throwaway copy of the repo under `/tmp/claude-0/-home-user-stirro/ed3002f0-1009-5879-8c49-3fb85519b8b3/scratchpad/trial` (it may be cleaned up; the plan below contains the validated code). `/home/user/stirro` was not modified. To run the prototype I installed `libgtk-4-dev libvte-2.91-gtk4-dev xdotool` with apt in the container. Section 9 lists what was actually run.

---

## 0. Decisions in one screen

| Question | Decision | Why |
|---|---|---|
| Linux UI | **Native GTK 4 + VTE**, called directly from Swift through a SwiftPM `systemLibrary` target (`CGtk`, pkg-config `vte-2.91-gtk4`). No libadwaita and no third-party Swift GTK bindings. | VTE is GNOME Terminal's engine and gives full terminal fidelity with no work from us. The C API maps directly to Swift (verified). The app is native on GNOME/KDE. It builds and runs under Xvfb, and xdotool can drive it there (verified). No new Swift dependency, so no new notices and no changes to Package.resolved. A TUI front end would lose the "native app" promise and nest tmux inside tmux. Rendering SwiftTerm into GTK means writing a renderer. Qt needs C++ interop. Electron breaks "no web runtime". |
| Code structure | **No new library target in Phase 1.** `Package.swift` becomes `#if os(Linux) … #else <current manifest line, verbatim> #endif`. On Linux, one executable target `StirroLinux` (`path: "Sources"`) compiles an explicit list of shared, Foundation-only files from `Sources/Stirro/` plus `Sources/StirroLinux/`. | The macOS manifest, target and product names (`Stirro`, `StirroTests`), `build-app.sh`, `release.py`, `verify_app.py`, the `swiftc` file lists in `check.sh` and the CI cache paths are all unchanged. No `public` changes to Mac files (a separate module would need them). The `shared` list in Package.swift is the "core" contract. Phase 3 promotes it to a real `StirroCore` target once both CIs can validate that refactor. |
| Linux model | A new `LinuxWorkspace` (@MainActor, no GTK import) that reuses the shared types and mirrors `Workspace.swift` logic for the Phase-1 subset. The view (`MainWindow`) talks to it through one coalesced `onChange` callback. Terminals sit behind a `TerminalHandle` protocol so model tests use fakes. | `Workspace.swift` depends on AppKit throughout (NSWindow first responder, NSPasteboard, NSOpenPanel, @AppStorage, SwiftTerm `Session`). Refactoring it without a Mac to test on is the biggest regression risk. Duplication is accepted for now and kept honest by porting the regression scenarios. |
| Concurrency under GTK | Before `g_application_run`, hook libdispatch's main-queue eventfd into GLib (`integrateMainDispatchQueue()`). With that, `DispatchQueue.main`, `@MainActor`, `Task {}`, `Task.detached` and `Task.sleep` work as they do on macOS. | Verified: without it, `DispatchQueue.main.async` never runs under the GTK loop. With it, a MainActor task after `Task.sleep` ran. |
| Persistence | `UserDefaults(suiteName: "$XDG_CONFIG_HOME/stirro/workspace")`, which writes `~/.config/stirro/workspace.plist`, used through the existing `WorkspacePersistence.load(from:)` / `save(_:to:)`, followed by `synchronize()`. The directory is created with mode 0700. | Verified: corelibs Foundation honors absolute-path suites and `XDG_CONFIG_HOME`. No shared-code change; the backup/recovery semantics stay the same. |
| Linux CI | A **separate** workflow, `.github/workflows/linux.yml` ("Linux checks"), in the official container `swift:6.2.4-noble@sha256:576698469fd3cf95b2abdeb91a7571d3afcd91806c87283dd01d564803554c0f`. It is not added to `ci.yml`. | `release.yml` reuses `ci.yml` as its quality gate. A Linux preview must not gate macOS releases or turn the main badge red. The draft passed actionlint 1.7.12 together with the existing workflows. |

---

## 1. UI strategy (GTK 4 + VTE)

- **Minimum versions:** GTK 4.12 or newer (`GtkFileDialog`, `GtkAlertDialog`, `gtk_list_box_remove_all`) and VTE 0.76 or newer for the GTK 4 variant (`vte_terminal_get_text_format`). Supported distributions: Ubuntu 24.04 (GTK 4.14.5 / VTE 0.76.0, as in this container), Fedora 40+, Debian 13+, Arch. Ubuntu 22.04 and Debian 12 are not supported. `check-linux.sh` enforces this with `pkg-config --atleast-version`.
- **Look:** a `GtkApplicationWindow` with a `GtkHeaderBar`, a `GtkPaned` with the sidebar `GtkListBox` (CSS class `navigation-sidebar`), and a `GtkStack` holding one `GtkNotebook` per worktree. Dark theme is preferred, to match the Mac default. Terminal colors are set to Stirro's background (0.055, 0.065, 0.06).
- **Fonts:** VTE uses the system monospace font through Pango and fontconfig. Fontconfig already falls back for glyphs the primary font lacks, so Nerd Font and Powerline icons render whenever any Nerd Font is installed. `NerdFontFallback` (CoreText) is not needed on Linux. A font picker is Phase 2.
- **X11 and Wayland:** GTK handles both. CI exercises X11 (Xvfb) only. Wayland needs a manual check (Phase 3: `weston --backend=headless`).

---

## 2. Code structure

```
Package.swift                      #if os(Linux) Linux manifest #else existing line verbatim #endif
Sources/Stirro/                     macOS app (unchanged) + shared Foundation-only files
  Git.swift WorkspaceState.swift ScriptPreset.swift AgentPrompt.swift AttentionAlerts.swift
  PullRequestSummary.swift PersistentTerminal.swift ErrorExplainer.swift WorktreeStatus.swift   <- "shared" list
  WorktreeStatusColor.swift        NEW (macOS-only SwiftUI colours split out of WorktreeStatus.swift)
Sources/CGtk/                      NEW systemLibrary: module.modulemap + shim.h
Sources/StirroLinux/                NEW Linux app
Tests/StirroLinuxTests/             NEW Linux XCTest target (@testable import StirroLinux)
```

Rules:
- **Shared files** may import only Foundation, plus Darwin or Glibc behind `#if canImport`. Platform differences go behind `#if os(macOS)`, and the macOS branch must stay byte-identical in behavior.
- `OpenTarget.swift` is **not** shared: `OpenTargetCheck` fails on Linux (URL equality), and its targets (Xcode, Finder, bundle IDs) are macOS concepts. Linux will get its own open targets in Phase 2.
- The Linux manifest **must declare the same `dependencies:` array** as the macOS one, even though no Linux target uses SwiftTerm. Verified: with the dependency removed, SwiftPM rewrote `Package.resolved` (new `originHash`, pins pruned). With it declared, the file stayed byte-identical (`fc4262f3…a5253`).

---

## 3. Platform abstraction

| Concern | macOS (unchanged) | Linux (Phase 1) | Where |
|---|---|---|---|
| Login shell for scripts | `/bin/zsh` | `$SHELL` if its basename is `zsh` or `bash` and it is executable; else `/bin/bash`; else `/bin/sh`. The wrapper uses POSIX `$?`, so fish is excluded. | `ScriptLaunch.shell` (shared, `#if`) |
| Interactive pane shell | `/bin/zsh -l` | `$SHELL` if absolute and executable (fish allowed), else `ScriptLaunch.shell`, with `-l` | `LinuxPlatform.interactiveShell()` |
| tmux wrapper interpreter | `/bin/zsh -c` | `/bin/sh -c` (the wrapper is POSIX) | `TerminalPane` |
| Legacy GNU screen | kept | **removed** behind `#if os(macOS)`: Stirro never created screen sessions on Linux, and `Process.run("/usr/bin/screen")` throws when screen is missing, which would break tab closing | `PersistentTerminal` |
| tmux discovery | existing (`/opt/homebrew/bin`, `/usr/local/bin`, PATH) | same code; `/usr/bin` comes from PATH. If tmux is missing, Linux falls back to non-persistent shells and shows a notice. | `PersistentTerminal.tmux`, `LinuxWorkspace` |
| tmux.conf | bundle resource or `#filePath` | `#filePath` (run from the checkout). Phase 2 adds an install-layout lookup. | unchanged |
| Config and data | `UserDefaults.standard` (`local.stirro.workspace`) | `$XDG_CONFIG_HOME/stirro/workspace.plist` (default `~/.config/stirro`), directory 0700 | `LinuxPlatform` |
| Open file/URL | NSWorkspace | `/usr/bin/env xdg-open <target>` through `Process` (Phase 2 UI) | `LinuxPlatform.open` |
| Notifications | UNUserNotificationCenter + Dock badge | Phase 1: none. Phase 2: `GNotification` (`g_application_send_notification`, id `awaiting-input:<path>`, default action `app.reveal` with the path as target, `g_application_withdraw_notification`). No badge. | — |
| Fonts | NSFont + NerdFontFallback | VTE/Pango defaults; fontconfig fallback | — |
| App identity | bundle id `local.stirro.workspace` | `GtkApplication` id `local.stirro.workspace`: unique by default, `G_APPLICATION_NON_UNIQUE` in verify mode. Uniqueness stops two instances `attach -d`-stealing the same tmux sessions. | `main.swift` |
| Git | `/usr/bin/git` | same (present on Ubuntu, Fedora and Arch). NixOS/Guix is Phase 2 (PATH lookup behind `#if`). | unchanged |

---

## 4. Phases

### Phase 1 (this session): "Linux preview"

**In scope:**
1. Build with `swift build` on Linux and add a `StirroLinux` test target. Mac manifest unchanged.
2. Window: header bar (Add repository, New worktree, New tab, primary menu), sidebar with repositories as headings and worktrees as rows with status glyph, branch and tooltip with the path, and accessible labels. Main area: branch and path header, then per-worktree tabs. Empty state: "Room to branch out." and an "Add your first repository…" button.
3. Repositories: add a folder or repository through `GtkFileDialog`. Git repositories list their worktrees; plain folders show as a single row (same `isFolder` rule as the Mac).
4. Worktrees: select, create (dialog with live `Git.branchNameProblem` validation, Enter to submit, Esc to cancel), and remove (confirmation; `Git.validateRemoval`, then end sessions, then `Git.remove`).
5. Terminals: one VTE pane per tab, tmux-backed persistent sessions through `PersistentTerminal.wrapper` (they survive quit and SIGTERM and reattach to the same shell), non-persistent fallback without tmux, close tab (confirmation, ends its sessions), copy and paste (Ctrl+Shift+C/V), next and previous tab.
6. Attention: status poll (5 s; 1 s in verify mode) with `AgentPrompt` on the bottom 12 visible rows, the Mac two-consecutive-samples rule, the `WorktreeStatus` roll-up, the sidebar glyph, and "Next worktree needing attention" (Ctrl+Shift+A).
7. Persistence as in section 0, plus a `STIRRO_VERIFY_PATH` verification mode that mirrors the Mac harness.
8. Shortcuts (GtkApplication accelerators, verified to fire while VTE has focus): Ctrl+Shift+O add repository, Ctrl+Shift+N new worktree, Ctrl+Shift+T new tab, Ctrl+Shift+W close tab, Ctrl+Shift+A next attention, Ctrl+PageDown/PageUp next/previous tab, Ctrl+Shift+C/V copy/paste, Ctrl+Shift+Q quit (detaches; sessions persist).
9. Checks: Linux unit tests, the shared checks, `tmux_check.py`, and a headless Xvfb app check. New CI workflow. Docs.

**Out of Phase 1** (Phase 2, in priority order): splits and close pane; scripts (run/stop/restart, Settings editor, `stirro.json` import review, setup scripts on create); Settings window (appearance, font, tmux toggle, base ref, fetch before create, detection and notification toggles, stored under the Mac key names); notifications (GNotification); worktree context menu (pin/archive/rename/delete merged branch, copy path, open in file manager, open PR); Changes view and file browser (first move `GitDiffParser` and `FileBrowser.parseStatus` into Foundation-only shared files on the Mac side); Open in editor/terminal; command palette; terminal search (`vte_terminal_search_set_regex`); clone and fetch-before-create with cancel (move `Shell`/`ProcessHandle` to a shared file); PR badges; "Quit and End Stirro Sessions"; remove root; Ctrl+1…9; `scripts/stirro` CLI plus a `stirro://` `x-scheme-handler` (keeping the Mac confirmation semantics); packaging (tarball with `share/stirro/tmux.conf`, a `.desktop` file, a hicolor icon and GTK/VTE LGPL notices, then .deb/Flatpak). Adding Linux artifacts to tagged releases is a release-policy change and needs the user's explicit go-ahead (AGENTS.md / RELEASING.md).

**Phase 3:** extract a platform-neutral `WorkspaceCore` used by both `Workspace` and `LinuxWorkspace`, landed in a PR that macOS CI validates; promote `shared` to a real library target; arm64 Linux CI; a Wayland headless smoke test; a Linux `perf.py`.

---

## 5. Phase 1, file by file

### 5.1 macOS-side changes (minimal, compile-time-conditional)

All of these must leave the macOS behavior identical. The macOS CI job on the PR is the proof; the implementer cannot verify it locally and must report it as pending.

**`Package.swift`** (validated on Linux; the `#else` branch is the current line, unchanged):
```swift
// swift-tools-version: 6.2
import PackageDescription

#if os(Linux)
// Linux preview: GTK 4 + VTE front end (Sources/StirroLinux). Foundation-only model
// files are compiled into it straight from Sources/Stirro; the macOS app is not built here.
import Foundation
let shared = ["Git", "WorkspaceState", "ScriptPreset", "AgentPrompt", "AttentionAlerts",
              "PullRequestSummary", "PersistentTerminal", "ErrorExplainer", "WorktreeStatus"].map { "Stirro/\($0).swift" }
// Everything else in Sources/Stirro is the macOS app; exclude it so SwiftPM does not warn.
let macOnly = ((try? FileManager.default.contentsOfDirectory(atPath: Context.packageDirectory + "/Sources/Stirro")) ?? [])
    .map { "Stirro/" + $0 }.filter { !shared.contains($0) }.sorted()
let package = Package(
    name: "Stirro",
    products: [.executable(name: "stirro-linux", targets: ["StirroLinux"])],
    // Same dependency list as macOS so Package.resolved stays byte-identical; unused on Linux.
    dependencies: [.package(url: "https://github.com/migueldeicaza/SwiftTerm.git", exact: "1.99.2")],
    targets: [
        .systemLibrary(name: "CGtk", path: "Sources/CGtk", pkgConfig: "vte-2.91-gtk4",
                       providers: [.apt(["libgtk-4-dev", "libvte-2.91-gtk4-dev"])]),
        .executableTarget(name: "StirroLinux", dependencies: ["CGtk"], path: "Sources",
                          exclude: ["CGtk"] + macOnly, sources: shared + ["StirroLinux"]),
        .testTarget(name: "StirroLinuxTests", dependencies: ["StirroLinux"], path: "Tests/StirroLinuxTests"),
    ],
    swiftLanguageModes: [.v5])
#else
let package = Package(name: "Stirro", platforms: [.macOS(.v14)], products: [.executable(name: "Stirro", targets: ["Stirro"])], dependencies: [.package(url: "https://github.com/migueldeicaza/SwiftTerm.git", exact: "1.99.2")], targets: [.executableTarget(name: "Stirro", dependencies: [.product(name: "SwiftTerm", package: "SwiftTerm")]), .testTarget(name: "StirroTests", dependencies: ["Stirro"])], swiftLanguageModes: [.v5])
#endif
```
SwiftPM prints `warning: prohibited flag(s): -pthread … -msse2`. This comes from pkg-config and is expected and harmless.

**`Sources/Stirro/PersistentTerminal.swift`** (validated):
- Replace `import Darwin` with `#if canImport(Darwin)\nimport Darwin\n#elseif canImport(Glibc)\nimport Glibc\n#endif`.
- In `wrapper`, wrap the `legacy` line in `#if os(macOS)`. On other systems, `let legacy = ""` with the comment "Stirro never created GNU screen sessions outside macOS". The install hint becomes `let install = "brew install tmux"` on macOS and `"sudo apt install tmux (or your distribution's package manager)"` elsewhere. Keep the message `"…Install it with: " + install + "\\r\\n'; exit 127"` so the macOS text stays exactly `Install it with: brew install tmux`.
- In `end(name:)`, wrap the three-line legacy `screen -list` / `quit` block in `#if os(macOS) … #endif`.

**`Sources/Stirro/ScriptPreset.swift`**: replace `ScriptLaunch` with the following (validated; macOS output is byte-identical):
```swift
enum ScriptLaunch {
    /// The login shell that runs script commands. macOS keeps /bin/zsh. Other systems use the
    /// user's zsh or bash ($SHELL), else bash, else sh: the wrapper below needs POSIX `$?`.
    static var shell: String {
        #if os(macOS)
        return "/bin/zsh"
        #else
        return linuxShell(environment: ProcessInfo.processInfo.environment)
        #endif
    }
    #if !os(macOS)
    static func linuxShell(environment: [String: String], isExecutable: (String) -> Bool = { FileManager.default.isExecutableFile(atPath: $0) }) -> String {
        if let user = environment["SHELL"], user.hasPrefix("/"),
           ["zsh", "bash"].contains(URL(fileURLWithPath: user).lastPathComponent), isExecutable(user) { return user }
        return ["/bin/bash", "/usr/bin/bash"].first(where: isExecutable) ?? "/bin/sh"
    }
    #endif
    static func command(_ command: String, shell: String = ScriptLaunch.shell) -> String {
        let quoted = "'" + command.replacingOccurrences(of: "'", with: "'\\''") + "'"
        return shell + " -l -c " + quoted + "; stirro_status=$?; printf '\\n[Stirro script exited: %s]\\n' \"$stirro_status\"; exec " + shell + " -l"
    }
}
```

**`Sources/Stirro/WorktreeStatus.swift`**: change `import SwiftUI` to `import Foundation` and cut `var color: Color { … }` out of the enum. **New `Sources/Stirro/WorktreeStatusColor.swift`**: `import SwiftUI`, a one-line doc comment, and `extension WorktreeStatus { var color: Color { <the exact switch moved from the enum> } }`. Same module, so the Mac call sites are unchanged (validated: parses, and the Linux build compiles the rest).

**`Checks/ScriptCheck.swift`**: `URL(fileURLWithPath: "/bin/zsh")` becomes `URL(fileURLWithPath: ScriptLaunch.shell)`.

**`Checks/TerminalBackendProbe.swift`**: add at the top
```swift
#if os(macOS)
let probeShell = ["/bin/zsh", "-f"]
#else
let probeShell = ["/bin/sh"]
#endif
```
and change `launch: ["/bin/zsh", "-f"]` to `launch: probeShell`.

**`Checks/tmux_check.py`** (validated: passes on Linux with tmux 3.4):
- `import sys`.
- `MACOS = sys.platform == 'darwin'` and `WRAPPER_SHELL = '/bin/zsh' if MACOS else '/bin/sh'`.
- `subprocess.Popen([WRAPPER_SHELL, '-c', script], …)`.
- Indent the whole legacy-screen block (from `subprocess.run(['/usr/bin/screen', '-U', '-dmS', legacy …` through the `disconnect()` before the final `print`) under `if MACOS:`.
- `legacy_screen_preserved=True if MACOS else 'not applicable'`.

**`scripts/lint-workflows.sh`**: support Linux while keeping the Darwin path and `TOOLS` directory unchanged:
```bash
case "$(uname -s)-$(uname -m)" in
  Darwin-arm64) OS=darwin; ARCH=arm64; SHA=aba9ced2dee8d27fecca3dc7feb1a7f9a52caefa1eb46f3271ea66b6e0e6953f; NAME=arm64 ;;
  Darwin-x86_64) OS=darwin; ARCH=amd64; SHA=5b44c3bc2255115c9b69e30efc0fecdf498fdb63c5d58e17084fd5f16324c644; NAME=amd64 ;;
  Linux-x86_64) OS=linux; ARCH=amd64; SHA=8aca8db96f1b94770f1b0d72b6dddcb1ebb8123cb3712530b08cc387b349a3d8; NAME=linux-amd64 ;;
  Linux-aarch64) OS=linux; ARCH=arm64; SHA=325e971b6ba9bfa504672e29be93c24981eeb1c07576d730e9f7c8805afff0c6; NAME=linux-arm64 ;;
  *) echo "Workflow linting supports macOS and Linux on arm64/x86_64" >&2; exit 1 ;;
esac
TOOLS="$PWD/build/tools/actionlint-1.7.12-$NAME"
# URL: .../actionlint_1.7.12_${OS}_${ARCH}.tar.gz
# checksum: if command -v shasum >/dev/null; then shasum -a 256 -c -; else sha256sum -c -; fi
```
The Linux SHAs come from the upstream `actionlint_1.7.12_checksums.txt`, whose Darwin entries match the ones already pinned.

**`scripts/linux-precheck.sh`**:
- Change the parse glob to `Sources/*/*.swift Tests/*/*.swift Checks/*.swift`.
- Update the header comment: it cannot build the macOS app; use `scripts/check-linux.sh` for the Linux app; zsh is no longer required.
- Add `worktree-status`: there is no check for it; the Linux build covers it.
- After the change, script-check passes without zsh (validated).

**`Makefile`**: add the following (keep the existing targets byte-identical) and extend `.PHONY`:
```make
linux-build:
	swift build --scratch-path .build/linux --force-resolved-versions
linux-check:
	STIRRO_RUN_GUI_CHECKS=1 bash scripts/check-linux.sh
linux-run: linux-build
	"$$(swift build --scratch-path .build/linux --show-bin-path)/stirro-linux"
```

### 5.2 `Sources/CGtk/` (validated)

`module.modulemap`:
```
module CGtk [system] {
    header "shim.h"
    link "vte-2.91-gtk4"
    link "gtk-4"
    export *
}
```
`shim.h`:
```c
#ifndef STIRRO_CGTK_SHIM_H
#define STIRRO_CGTK_SHIM_H
#include <gtk/gtk.h>
#include <vte/vte.h>
#include <glib-unix.h>
/* g_signal_connect is a macro; Swift needs a real function. */
static inline gulong stirro_signal_connect(gpointer instance, const char *signal, GCallback handler,
                                          gpointer data, GClosureNotify destroy) {
    return g_signal_connect_data(instance, signal, handler, data, destroy, (GConnectFlags)0);
}
/* gtk_alert_dialog_new is variadic (printf-style); Swift cannot call variadic C. */
static inline GtkAlertDialog *stirro_alert_dialog_new(const char *message) { return gtk_alert_dialog_new("%s", message); }
/* gtk_accessible_update_property is variadic. */
static inline void stirro_set_accessible_label(GtkWidget *widget, const char *label) {
    gtk_accessible_update_property(GTK_ACCESSIBLE(widget), GTK_ACCESSIBLE_PROPERTY_LABEL, label, -1);
}
/* g_object_set is variadic. Call after GTK is initialised (in ::activate). */
static inline void stirro_prefer_dark_theme(gboolean dark) {
    g_object_set(gtk_settings_get_default(), "gtk-application-prefer-dark-theme", dark, NULL);
}
#endif
```

### 5.3 `Sources/StirroLinux/GLibSupport.swift` (validated verbatim; copy as-is)

```swift
import CGtk
import Foundation

/// Reinterpret one GObject pointer as another GTK type (GTK_WINDOW(x) etc. are C macros).
@inline(__always) func cast<T>(_ pointer: UnsafeMutableRawPointer?) -> UnsafeMutablePointer<T> { pointer!.assumingMemoryBound(to: T.self) }
@inline(__always) func raw<T>(_ pointer: UnsafeMutablePointer<T>?) -> UnsafeMutableRawPointer { UnsafeMutableRawPointer(pointer!) }
/// GTK types declared with G_DECLARE_FINAL_TYPE (GtkListBox, GSimpleAction, ...) import as OpaquePointer.
@inline(__always) func raw(_ pointer: OpaquePointer?) -> UnsafeMutableRawPointer { UnsafeMutableRawPointer(pointer!) }

private final class Callback { let run: @MainActor (UnsafeMutableRawPointer?) -> Void; init(_ run: @escaping @MainActor (UnsafeMutableRawPointer?) -> Void) { self.run = run } }
private final class IntCallback { let run: @MainActor (Int32) -> Void; init(_ run: @escaping @MainActor (Int32) -> Void) { self.run = run } }
private final class PointerCallback { let run: @MainActor (UnsafeMutableRawPointer?) -> Void; init(_ run: @escaping @MainActor (UnsafeMutableRawPointer?) -> Void) { self.run = run } }
private let releaseBox: GClosureNotify = { data, _ in if let data { Unmanaged<AnyObject>.fromOpaque(data).release() } }

/// Signals whose C handler is `void (*)(GObject *instance, gpointer user_data)`.
@discardableResult func connect(_ object: UnsafeMutableRawPointer, _ signal: String, _ handler: @escaping @MainActor (UnsafeMutableRawPointer?) -> Void) -> UInt {
    let thunk: @convention(c) (UnsafeMutableRawPointer?, UnsafeMutableRawPointer?) -> Void = { instance, data in
        let callback = Unmanaged<Callback>.fromOpaque(data!).takeUnretainedValue()
        MainActor.assumeIsolated { callback.run(instance) }  // GTK emits signals on the main thread
    }
    return stirro_signal_connect(object, signal, unsafeBitCast(thunk, to: GCallback.self), Unmanaged.passRetained(Callback(handler)).toOpaque(), releaseBox)
}
/// Signals whose handler is `void (*)(GObject *, int, gpointer)`, e.g. VteTerminal::child-exited.
@discardableResult func connectInt(_ object: UnsafeMutableRawPointer, _ signal: String, _ handler: @escaping @MainActor (Int32) -> Void) -> UInt {
    let thunk: @convention(c) (UnsafeMutableRawPointer?, Int32, UnsafeMutableRawPointer?) -> Void = { _, value, data in
        let callback = Unmanaged<IntCallback>.fromOpaque(data!).takeUnretainedValue()
        MainActor.assumeIsolated { callback.run(value) }
    }
    return stirro_signal_connect(object, signal, unsafeBitCast(thunk, to: GCallback.self), Unmanaged.passRetained(IntCallback(handler)).toOpaque(), releaseBox)
}
/// Signals whose handler is `void (*)(GObject *, gpointer arg, gpointer user_data)`:
/// GSimpleAction::activate (GVariant *), notify::* (GParamSpec *), GtkListBox::row-selected (GtkListBoxRow *).
@discardableResult func connectPointer(_ object: UnsafeMutableRawPointer, _ signal: String, _ handler: @escaping @MainActor (UnsafeMutableRawPointer?) -> Void) -> UInt {
    let thunk: @convention(c) (UnsafeMutableRawPointer?, UnsafeMutableRawPointer?, UnsafeMutableRawPointer?) -> Void = { _, argument, data in
        let callback = Unmanaged<PointerCallback>.fromOpaque(data!).takeUnretainedValue()
        MainActor.assumeIsolated { callback.run(argument) }
    }
    return stirro_signal_connect(object, signal, unsafeBitCast(thunk, to: GCallback.self), Unmanaged.passRetained(PointerCallback(handler)).toOpaque(), releaseBox)
}

@_silgen_name("_dispatch_get_main_queue_handle_4CF") private func dispatchMainQueueHandle() -> Int32
@_silgen_name("_dispatch_main_queue_callback_4CF") private func dispatchMainQueueCallback(_ message: UnsafeMutableRawPointer?)
/// GTK owns the main thread's loop; without this, DispatchQueue.main and @MainActor tasks never run.
/// Call once, before g_application_run.
func integrateMainDispatchQueue() {
    g_unix_fd_add(dispatchMainQueueHandle(), G_IO_IN, { _, _, _ in dispatchMainQueueCallback(nil); return 1 }, nil)
}

/// Add a GAction named `name` to `map` (a GtkApplication or GtkApplicationWindow).
@MainActor func addAction(_ map: UnsafeMutableRawPointer, _ name: String, _ handler: @escaping @MainActor () -> Void) {
    let action = g_simple_action_new(name, nil)
    connectPointer(raw(action), "activate") { _ in handler() }   // activate has a GVariant* argument
    g_action_map_add_action(OpaquePointer(map), action)
    g_object_unref(raw(action))
}

private final class AsyncBox { let run: @MainActor (UnsafeMutableRawPointer?, OpaquePointer?) -> Void; init(_ run: @escaping @MainActor (UnsafeMutableRawPointer?, OpaquePointer?) -> Void) { self.run = run } }
/// GAsyncReadyCallback adapter for gtk_*_dialog_* async APIs. Pass both returned values.
func asyncReady(_ handler: @escaping @MainActor (UnsafeMutableRawPointer?, OpaquePointer?) -> Void) -> (GAsyncReadyCallback, gpointer) {
    let callback: GAsyncReadyCallback = { source, result, data in
        let box = Unmanaged<AsyncBox>.fromOpaque(data!).takeRetainedValue()
        MainActor.assumeIsolated { box.run(UnsafeMutableRawPointer(source), result) }
    }
    return (callback, Unmanaged.passRetained(AsyncBox(handler)).toOpaque())
}
/// gtk_application_set_accels_for_action copies the strings.
func setAccels(_ app: UnsafeMutablePointer<GtkApplication>, _ action: String, _ accels: [String]) {
    var pointers: [UnsafePointer<CChar>?] = accels.map { UnsafePointer(strdup($0)!) }
    pointers.append(nil)
    gtk_application_set_accels_for_action(app, action, &pointers)
    pointers.forEach { free(UnsafeMutableRawPointer(mutating: $0)) }
}
/// Pango markup-escaped copy of `text`.
func markupEscaped(_ text: String) -> String {
    guard let escaped = g_markup_escape_text(text, -1) else { return "" }
    defer { g_free(escaped) }
    return String(cString: escaped)
}
```

**Signal and type rules** (each learned from a real compile error or crash during prototyping):

| Signal | C signature | Helper |
|---|---|---|
| `GApplication::activate`, `GtkButton::clicked`, `GtkEditable::changed`, `GtkEntry::activate` | `(obj, user_data)` | `connect` |
| `GSimpleAction::activate` | `(action, GVariant*, user_data)` | `connectPointer`. Using `connect` crashed. |
| `GtkListBox::row-selected` | `(list, GtkListBoxRow* nullable, user_data)` | `connectPointer` |
| `notify::page` on GtkNotebook | `(obj, GParamSpec*, user_data)` | `connectPointer`, then read `gtk_notebook_get_current_page` |
| `VteTerminal::child-exited` | `(term, int status, user_data)` | `connectInt` |

Do not use `GtkNotebook::switch-page` (4 arguments) or any signal that returns a gboolean.

Types that import as `OpaquePointer`: GtkListBox, GtkLabel, GtkPaned, GtkNotebook, GtkStack, GtkHeaderBar, GtkMenuButton, GtkScrolledWindow, GtkEditable, GtkActionable, GMenu, GSimpleAction, GtkEventController and GtkShortcutController. Types that import as `UnsafeMutablePointer<T>`: GtkWidget, GtkWindow, GtkApplication, GtkBox, GtkEntry, GtkButton, GtkListBoxRow, GMenuModel, GApplication and VteTerminal.

Conversion recipe: when the parameter is opaque and you hold a typed pointer, use `OpaquePointer(x)`. When the parameter is typed and you hold an opaque or other pointer, use `cast(raw(x))`. When they already match, pass `x` directly. Parameters marked `_VTE_GNUC_NONNULL` or `G_GNUC_NONNULL` import as non-optional, so add `!`.

### 5.4 `Sources/StirroLinux/LinuxPlatform.swift`

```swift
import Foundation
enum LinuxPlatform {
    static let applicationID = "local.stirro.workspace"
    static func configDirectory(environment: [String: String] = ProcessInfo.processInfo.environment) -> String {
        let base = environment["XDG_CONFIG_HOME"].flatMap { $0.hasPrefix("/") ? $0 : nil } ?? (NSHomeDirectory() + "/.config")
        return base + "/stirro"
    }
    /// ~/.config/stirro/workspace.plist (directory 0700: repository paths and commands are private).
    static func defaults() -> UserDefaults {
        let directory = configDirectory()
        try? FileManager.default.createDirectory(atPath: directory, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        return UserDefaults(suiteName: directory + "/workspace") ?? .standard
    }
    static func interactiveShell(environment: [String: String] = ProcessInfo.processInfo.environment) -> String {
        if let shell = environment["SHELL"], shell.hasPrefix("/"), FileManager.default.isExecutableFile(atPath: shell) { return shell }
        return ScriptLaunch.shell
    }
    static func quote(_ value: String) -> String { "'" + value.replacingOccurrences(of: "'", with: "'\\''") + "'" }
}
```

### 5.5 `Sources/StirroLinux/LinuxWorkspace.swift` (model; must NOT import CGtk)

```swift
import Foundation

@MainActor protocol TerminalHandle: AnyObject {
    var state: String { get }          // "Starting" | "Shell" | "Exited N" | "Exited signal" | "Launch failed: …" | "Ended"
    func visibleRows() -> [String]     // exactly the visible screen rows, top to bottom (padded to row count)
    func end()                         // SIGTERM foreground group, SIGHUP child, state = "Ended"
    func dispose()                     // drop GTK references
}

@MainActor final class LinuxWorkspace {
    // Every stored property below that the view shows uses `didSet { scheduleChange() }`.
    var saved = SavedWorkspace(); var trees: [String: [Worktree]] = [:]; var selected: Worktree?
    var error: String?; var transientNotice: String?; var busy = false
    private(set) var lastStatuses: [String: WorktreeStatus] = [:]
    private(set) var terminals: [UUID: TerminalHandle] = [:]
    private(set) var workspaceStorageBlocked = false
    var detectAwaitingInput = true
    let persistent: Bool                       // PersistentTerminal.tmux != nil || verificationPath != nil
    let verificationPath: String?
    var onChange: (() -> Void)?
    var pollInterval: TimeInterval { verificationPath == nil ? 5 : 1 }
    init(defaults: UserDefaults? = nil,
         verificationPath: String? = ProcessInfo.processInfo.environment["STIRRO_VERIFY_PATH"],
         makeTerminal: @escaping @MainActor (PaneRecord, String) -> TerminalHandle)
    var roots: [String] { saved.roots }
    func save()                                   // verify: JSON to <path>/stirro-test-state.json; else WorkspacePersistence.save(saved, to: defaults); defaults.synchronize()
    func isFolder(_ root: String) -> Bool
    func root(for tree: Worktree) -> String?
    func add(_ path: String) async
    func reload() async
    func select(_ tree: Worktree)
    func activeTab(at path: String) -> TabRecord?
    func setActiveTab(_ id: UUID, at path: String)
    func addTab(command: String? = nil, name: String = "Terminal")
    func cycleTab(offset: Int)
    func closeTab(_ id: UUID, at path: String) async
    func create(_ branch: String) async
    func remove(_ tree: Worktree) async
    func terminal(for record: PaneRecord, at path: String) -> TerminalHandle   // lazy; never recreated for an id
    func endSession(_ id: UUID) async throws
    func status(for path: String) -> WorktreeStatus
    func recordStatusSnapshot()
    func stableStatus(for path: String) -> WorktreeStatus
    func visibleTrees(_ root: String) -> [Worktree]
    func jumpToNextAttention() -> Worktree?     // selects it and returns it, so the view can focus the terminal
    func tick(active: Bool) async               // if active: await reload(); always recordStatusSnapshot()
    func showNotice(_ text: String)             // clears after 4 s
}
```

Port these methods from `Sources/Stirro/Workspace.swift`, removing AppKit, focus and diff/PR code:
- `init` persistence: lines 64–88. Verify mode is the same, but the verification command omits `screen-env`: `printf 'interactive-terminal-ready' > M; printf '%s' $PPID > shell-pid; printf '%s' "${TMUX-}" > tmux-env`, quoted with `LinuxPlatform.quote`. Load from `defaults` instead of `.standard`.
- `save`: 99–108.
- `isFolder` / `root(for:)`: 109–110.
- `add`: 115–122.
- `select`: 123–128, without status/diff/PR.
- `addTab`: 394–402, without the script environment. Keep the 64-tab limit.
- `closeTab`: 431–444, using the `closingPaneTabs` guard. Call `terminals.removeValue(forKey:)?.dispose()` for each pane.
- `visibleTrees`: 447–456, without pin/archive. Keep the triage sort.
- `reload`: 457–479.
- `create`: 541–565, without fetch and setup scripts.
- `remove`: 566–595, without `deleteBranch`. Keep the order: validate, end sessions, `Git.remove`, then forget metadata.
- `status(for:)`: 248–258. A pane with no terminal is `.starting`. Awaiting input means `detectAwaitingInput`, a parsed status of `.idle` or `.running`, the state is `"Shell"`, and `AgentPrompt.awaitsInput(Array(rows.suffix(AgentPrompt.rowsToScan)))` is true.
- `recordStatusSnapshot`: 267–275, without notifications.
- `jumpToNextAttention`: 212–222.
- `endSession`: 724–731. `PersistentTerminal.end` runs in `Task.detached`, then `terminals[id]?.end()`.

`scheduleChange()` coalesces changes to one main-loop turn:
```swift
private var changePending = false
private func scheduleChange() {
    guard !changePending else { return }; changePending = true
    DispatchQueue.main.async { [weak self] in self?.changePending = false; self?.onChange?() }
}
```
If tmux is missing and verify mode is off, `init` sets `persistent = false` and calls `showNotice("tmux was not found: terminals will not survive quitting Stirro. Install tmux to keep them.")`.

### 5.6 `Sources/StirroLinux/TerminalPane.swift` (validated prototype)

`@MainActor final class TerminalPane: TerminalHandle`:
- `init(record:path:persistent:)`: `vte_terminal_new()`, then `g_object_ref_sink`, hexpand and vexpand, `vte_terminal_set_scrollback_lines(t, 10000)`, Stirro colors, and `connectInt(raw(widget), "child-exited")`, which maps the wait status to `(s & 0x7f) == 0 ? "Exited \((s >> 8) & 0xff)" : "Exited signal"` and then calls `onChange`.
- `let container`: a `GtkScrolledWindow` with policy `(NEVER, AUTOMATIC)` whose child is the VTE widget. This is the notebook page.
- Spawn:
```swift
var env = PersistentTerminal.environment(ProcessInfo.processInfo.environment)
env.merge(record.environment) { _, new in new }
env["STIRRO_PANE_ID"] = record.id.uuidString; env["STIRRO_WORKTREE_PATH"] = path
var args = [LinuxPlatform.interactiveShell(), "-l"]
if let command = record.command { let s = ScriptLaunch.shell; args = [s, "-l", "-c", ScriptLaunch.command(command, shell: s)] }
if persistent { args = ["/bin/sh", "-c", PersistentTerminal.wrapper(name: "stirro-" + record.id.uuidString, path: path, launch: args)] }
var argv: [UnsafeMutablePointer<CChar>?] = args.map { strdup($0) } + [nil]
var envp: [UnsafeMutablePointer<CChar>?] = env.map { strdup("\($0)=\($1)") } + [nil]
defer { argv.forEach { free($0) }; envp.forEach { free($0) } }
let box = Unmanaged.passRetained(self).toOpaque()
argv.withUnsafeMutableBufferPointer { a in envp.withUnsafeMutableBufferPointer { e in
    vte_terminal_spawn_async(terminal, VTE_PTY_DEFAULT, path, a.baseAddress!, e.baseAddress, G_SPAWN_DEFAULT,
                             nil, nil, nil, -1, nil, { _, pid, error, data in
        let pane = Unmanaged<TerminalPane>.fromOpaque(data!).takeRetainedValue()
        MainActor.assumeIsolated {
            if let error { pane.state = "Launch failed: " + String(cString: error.pointee.message) }
            else { pane.pid = pid; if pane.state == "Starting" { pane.state = "Shell" } }
            pane.onChange?()
        }
    }, box)
} }
```
- `visibleRows()`: `vte_terminal_get_text_format(t, VTE_FORMAT_TEXT)` (call `g_free` on the result), split on `"\n"`, then pad or truncate to `vte_terminal_get_row_count(t)` rows. This keeps the Mac "bottom 12 rows" semantics.
- `end()`: if `vte_terminal_get_pty` returns a pty, `tcgetpgrp(vte_pty_get_fd(pty))`; if the group is greater than 0 and not `getpgrp()`, `kill(-group, SIGTERM)`. If `pid > 0`, `kill(pid, SIGHUP)`. Then `state = "Ended"`.
- `dispose()`: `g_object_unref(raw(widget))`.
- `copy()`: `vte_terminal_copy_clipboard_format(t, VTE_FORMAT_TEXT)`. `paste()`: `vte_terminal_paste_clipboard(t)`. `focus()`: `gtk_widget_grab_focus(widget)`.

### 5.7 `Sources/StirroLinux/Dialogs.swift` (compile-validated)

`@MainActor enum Dialogs`:
- `chooseFolder(parent:completion:)`: `gtk_file_dialog_new`, `set_title "Add folder or repository"`, then `gtk_file_dialog_select_folder(dialog, cast(raw(parent)), nil, cb, data)` with `asyncReady`. In the callback, `gtk_file_dialog_select_folder_finish(OpaquePointer(source), result, &error)`, then `g_file_get_path` (`g_free` it and `g_object_unref` the file). Cancelling gives `nil`. Unref the dialog after the call.
- `choose(parent:message:detail:buttons:cancel:completion:)`: `stirro_alert_dialog_new`, `gtk_alert_dialog_set_detail`, `set_buttons` (a strdup'd NULL-terminated array, freed after the call; GTK copies it), `set_cancel_button` / `set_default_button(cancel)`, then `gtk_alert_dialog_choose` + `_choose_finish`. A dismissal returns -1.
- `showError(parent:message:onDismiss:)`: `choose(message: "Stirro needs your attention", detail: ErrorExplainer.explain(message), buttons: ["OK"])`.
- `branchEntry(parent:onSubmit:)`: a modal `gtk_window_new` (`set_transient_for`, `set_modal`, title "New worktree") containing a vertical GtkBox (use `cast(raw(box))` for `gtk_box_append`). Inside: an explanation label ("Creates a new branch from HEAD in a sibling .stirro-worktrees directory. Your current files stay in place."); a `GtkEntry` with placeholder `feature/my-next-idea`; a problem label (red markup); and Cancel and "Create worktree" buttons (CSS class `suggested-action`, insensitive while the name is empty or invalid). `changed` revalidates with `Git.branchNameProblem`, `activate` submits if valid, and Escape is handled by:
```swift
let controller = gtk_shortcut_controller_new()!
gtk_shortcut_controller_add_shortcut(controller, gtk_shortcut_new(gtk_keyval_trigger_new(UInt32(GDK_KEY_Escape), GdkModifierType(0)), gtk_named_action_new("window.close")))
gtk_widget_add_controller(dialog, controller)
```
Read the text with `String(cString: gtk_editable_get_text(OpaquePointer(entry)))`. Grab focus on the entry when presenting.

### 5.8 `Sources/StirroLinux/StatusStyle.swift`

`extension WorktreeStatus { var glyph: String; var markupColor: String }`:

| Status | Glyph | Color |
|---|---|---|
| awaitingInput | `?` | `#F5A623` |
| failed | `!` | `#E5534B` |
| completed | `✓` | `#57AB5A` |
| running | `●` | `#ADE082` |
| idle | `○` | `#8A8F8C` |
| ended | `◌` | `#8A8F8C` |
| starting | `…` | `#8A8F8C` |

Add `var name: String { String(describing: self) }` for the runtime JSON.

### 5.9 `Sources/StirroLinux/MainWindow.swift` (all API calls compile-validated)

`@MainActor final class MainWindow`, holding the window, `sidebar: OpaquePointer`, `stack`, `branchLabel`, `pathLabel`, `noticeLabel`, `notebooks: [String: NotebookState]` (`widget` + `pageTabIDs: [UUID]`), `sidebarRows: [Worktree?]`, `syncing: Bool`, `lastSidebarSignature`, and `showingError`.

- **Build:** `gtk_application_window_new`; default size 1000×640; `stirro_prefer_dark_theme(1)`. Header bar: start packs an add button (`list-add-symbolic`, action `win.add-repository`, tooltip and accessible label "Add repository") and a "New worktree" button (`win.new-worktree`). End packs a menu button (`open-menu-symbolic`) built from a `GMenu`: "Add Repository…", "New Worktree…", "Remove Worktree…", "New Tab", "Close Tab", "Next Worktree Needing Attention", "Quit". Note `gtk_menu_button_set_menu_model(OpaquePointer(button), cast(raw(menu)))`. It also packs a new-tab button (`tab-new-symbolic`). Body: a `GtkPaned` at position 245. Start child: a scrolled window around the list box with CSS `navigation-sidebar`. End child: a vertical box with the header labels, the `GtkStack` (child `"empty"`: welcome labels and an "Add your first repository…" button with `win.add-repository`), and the notice label.
- **`sync()`**, called from `model.onChange`:
  1. Compute a signature from roots, branches, paths, stable statuses and the selection. If it changed, rebuild the sidebar.
  2. For the selected path, ensure a notebook exists (`gtk_stack_add_named(stack, nb, path)`) and run `syncNotebook(path)`.
  3. `gtk_stack_set_visible_child_name` the selected path, or `"empty"`.
  4. Update the header labels and the notice.
  5. Drop notebooks for paths that no longer have tabs (`gtk_stack_remove`).
  6. If `model.error != nil` and no error is showing, call `Dialogs.showError`; on dismiss set `model.error = nil`.
  7. In verify mode, write the runtime JSON (below).
- **Sidebar rebuild** (with `syncing = true`): `gtk_list_box_remove_all`. For each root, add a heading row (`gtk_list_box_row_new`, `set_child`, a bold label, `set_selectable 0`, `set_activatable 0`, and a `nil` entry in `sidebarRows`). For each `visibleTrees(root)`, add a row whose label markup is `<span foreground="COLOR">GLYPH</span>  escaped(branch)`, with tooltip = path and `stirro_set_accessible_label(row, "Worktree \(branch), \(status.accessibilityLabel)")`. Select the row for `model.selected`.
- **Row selection:** `connectPointer(raw(sidebar), "row-selected")`: guard `!syncing`, a non-nil row and `sidebarRows[gtk_list_box_row_get_index(row)]` being a tree; then `model.select(tree)`, then focus the active terminal.
- **`syncNotebook(path)`** (with `syncing = true`): remove pages whose tab id is gone (iterate in reverse with `gtk_notebook_remove_page`). Append missing tabs in order; the page is the `TerminalPane.container` for `tab.panes[0]`, from `model.terminal(for:at:) as! TerminalPane`. The tab label is a horizontal GtkBox with a label and a flat `window-close-symbolic` button whose `clicked` calls `confirmCloseTab(id, path)`. Then select the page of `model.activeTab(at:)`. Register `connectPointer(raw(nb), "notify::page")` once per notebook: guard `!syncing`, then `model.setActiveTab(pageTabIDs[current], at: path)` and focus that terminal. After an add-tab, focus the new tab's terminal.
- **Actions** (on the window, through `addAction(raw(window), …)`):
  - `add-repository`: `Dialogs.chooseFolder`, then `Task { await model.add(path) }`.
  - `new-worktree`: requires a selection and a non-folder root, else an error; then `Dialogs.branchEntry`, then `Task { await model.create(name) }`.
  - `remove-worktree`: `Dialogs.choose(message: "Remove worktree “<dir>”?", detail: "The checkout is deleted. The branch “<b>” and its commits are kept. Uncommitted files block removal and are never deleted. Programs running in its terminals are stopped.", buttons: ["Cancel", "Remove Worktree"])`; index 1 runs `Task { await model.remove(tree) }`.
  - `new-tab`: `model.addTab()`.
  - `close-tab`: the active tab, through the confirmation "Close this tab?" / "Closing a tab ends its terminal sessions and running commands. Quitting Stirro keeps persistent sessions alive." with ["Cancel", "Close Tab"].
  - `next-attention`: `model.jumpToNextAttention()`, then focus.
  - `next-tab` / `previous-tab`: `model.cycleTab(offset: ±1)`.
  - `copy` / `paste`: on the focused (current) terminal.
- **Runtime JSON** (verify mode only), written atomically to `<verify>/stirro-runtime.json` on every sync and tick:
  `{"pid": getpid(), "title": "Stirro", "selected": path|null, "tabs": {path: count}, "statuses": {path: stableStatus.name}}`.

### 5.10 `Sources/StirroLinux/main.swift` (validated pattern)

```swift
import CGtk
import Foundation
import Glibc

@MainActor final class StirroApplication {
    let app: UnsafeMutablePointer<GtkApplication>
    var window: MainWindow?
    let model: LinuxWorkspace
    init() {
        model = LinuxWorkspace { record, path in TerminalPane(record: record, path: path, persistent: /* model.persistent */ ...) }
        let flags = model.verificationPath == nil ? G_APPLICATION_DEFAULT_FLAGS : G_APPLICATION_NON_UNIQUE
        app = gtk_application_new(LinuxPlatform.applicationID, flags)
        connect(raw(app), "activate") { [unowned self] _ in self.activate() }
    }
    func activate() {
        if let window { gtk_window_present(cast(raw(window.window))); return }   // second launch focuses
        // build MainWindow, addAction(raw(app), "quit"), setAccels(app, "app.quit", ["<Control><Shift>q"]), plus:
        // win.add-repository <Control><Shift>o, win.new-worktree <Control><Shift>n, win.new-tab <Control><Shift>t,
        // win.close-tab <Control><Shift>w, win.next-attention <Control><Shift>a, win.next-tab <Control>Page_Down,
        // win.previous-tab <Control>Page_Up, win.copy <Control><Shift>c, win.paste <Control><Shift>v
        // then: Task { await model.reload(); loop { try await Task.sleep(for: .seconds(model.pollInterval)); await model.tick(active: gtk_window_is_active(...) != 0) } }
    }
    func run() -> Int32 {
        integrateMainDispatchQueue()
        for signal in [SIGTERM, SIGINT, SIGHUP] {
            g_unix_signal_add(signal, { data in g_application_quit(data?.assumingMemoryBound(to: GApplication.self)); return 0 }, raw(app))
        }
        return g_application_run(cast(raw(app)), 0, nil)   // 0/nil: Phase 1 takes no file arguments
    }
}
let stirro = MainActor.assumeIsolated { StirroApplication() }
exit(MainActor.assumeIsolated { stirro.run() })
```
The `makeTerminal` closure needs `model.persistent`. Build the model first, then assign `model.makeTerminal` (make it a `var`), or capture a lazily-read box.

### 5.11 Tests: `Tests/StirroLinuxTests/`

- `FakeTerminal: TerminalHandle`, with settable `state` and `rows`, an `ended` flag, and no-op `dispose`.
- **`LinuxWorkspaceTests`** (`@MainActor` async; fixture: a temporary Git repo with `git -c user.name=… commit --allow-empty`; model built with `UserDefaults(suiteName: tmp + "/workspace")` and the fake factory). Port the semantics of `RegressionTests`:
  1. Adding a repository lists `main`, selects it and creates one tab.
  2. `create("task")` adds and selects the branch; `create("-bad")` sets an error and adds no tree.
  3. Removing a dirty worktree keeps the terminal (not ended) and the checkout.
  4. Removing a locked worktree keeps the terminal; the error mentions "locked".
  5. A successful removal ends only that worktree's terminal, deletes the directory and forgets its tabs.
  6. `closeTab` ends only its terminals and leaves one default tab.
  7. Triage needs two consecutive samples and honors `detectAwaitingInput = false`.
  8. `jumpToNextAttention` cycles through awaiting and failed worktrees.
  9. Persistence round trip keeps tab and pane IDs. Corrupt data sets `workspaceStorageBlocked` and an error, and the stored data is not overwritten.
  10. Verify mode writes `stirro-test-state.json`, and the restored pane has `command == nil` (no replay).
- **`PlatformTests`**:
  - `configDirectory` honors only an absolute `XDG_CONFIG_HOME`.
  - `ScriptLaunch.linuxShell`: fish gives `/bin/bash`; zsh gives zsh; no bash gives `/bin/sh` (inject `isExecutable`).
  - `ScriptLaunch.command` runs under real bash with exit code 7 (as in ScriptCheck).
  - Every `WorktreeStatus` case has a glyph.
  - `PersistentTerminal.wrapper` contains no `screen` on Linux.

Verified: `@MainActor` async XCTest, `Task.detached` and `DispatchQueue.main` all work in Linux XCTest.

### 5.12 `Checks/linux_app_check.py` (headless check of the real app)

Run it as `xvfb-run -a -s "-screen 0 1280x800x24" python3 Checks/linux_app_check.py <binary>`.

Environment: strip `STY`, `TMUX`, `TMUX_PANE` and `TMUX_TMPDIR`, and set `STIRRO_VERIFY_PATH=<root>/repo`, `SHELL=/bin/bash`, `GSK_RENDERER=cairo`, `NO_AT_BRIDGE=1` and `LIBGL_ALWAYS_SOFTWARE=1`.

Fixture: `root = mkdtemp(prefix='stirro linux check ')` (with a space, to exercise quoting). `repo = root/'repo'`, initialised as a Git repo with one commit. Write `.git/info/exclude` entries for `stirro-*`, `shell-pid` and `tmux-env`.

Steps, each with a 20 s timeout and clear assertion messages:
1. Launch the app. Wait for `shell-pid` and `stirro-runtime.json`.
2. Record the shell PID, the marker's mtime and the state. SIGTERM the app, wait up to 10 s, then `os.kill(shell, 0)`.
3. Relaunch. Wait for the runtime `pid` to equal the new process. Assert the same shell PID, unchanged mtime (no replay), equal `tabs`, exactly one `stirro-<pane>` tmux session, and a non-empty `tmux-env`. (This relaunch flow passed in the prototype.)
4. `xdotool key --clearmodifiers ctrl+shift+t`. Wait until the state has 2 tabs for the repo and the runtime `tabs` count is 2.
5. `xdotool type --delay 15 "clear; for i in \$(seq 60); do echo; done; printf 'Do you want to proceed? (y/n) '; read stirro_answer"` then `xdotool key Return`. Wait for `statuses[repo] == "awaitingInput"`.
6. `xdotool key ctrl+shift+n`, type `linux-check`, press Return. Wait until `git worktree list --porcelain` contains `branch refs/heads/linux-check` and the runtime `selected` ends with `-linux-check`.
7. In `finally`: terminate the app, kill every `stirro-<pane id>` from the final state with `tmux -L stirro kill-session`, `shutil.rmtree(root)`. Write `docs/evidence/stirro-linux-app.json` (an ignored directory) and print the JSON with explicit limits: "SIGTERM, not a menu quit; X11/Xvfb only, no Wayland; no visual/screenshot assertion."

No window manager is needed. Under Xvfb the only window has keyboard focus (verified: accelerators and typed input reached tmux/bash with no focus call). Use `xdotool search --sync --name '^Stirro$'` only as a readiness wait.

### 5.13 `scripts/check-linux.sh`

```bash
#!/bin/bash
# Linux counterpart of scripts/check.sh: shared model checks, the tmux backend, Linux unit
# tests, the GTK app build and (STIRRO_RUN_GUI_CHECKS=1) a headless Xvfb run of the real app.
set -euo pipefail
cd "$(dirname "$0")/.."
[ "$(uname -s)" = Linux ] || { echo "On macOS use scripts/check.sh" >&2; exit 2; }
pkg-config --atleast-version=4.12 gtk4 && pkg-config --atleast-version=0.76 vte-2.91-gtk4 \
  || { echo "Needs GTK >= 4.12 and VTE (GTK 4) >= 0.76: sudo apt install libgtk-4-dev libvte-2.91-gtk4-dev" >&2; exit 2; }
command -v tmux >/dev/null || { echo "Install tmux" >&2; exit 2; }
export SWIFT_BACKTRACE=enable=no
bash scripts/linux-precheck.sh
swiftc Sources/Stirro/WorkspaceState.swift Sources/Stirro/PersistentTerminal.swift Checks/TerminalBackendProbe.swift -o build/checks/terminal-backend-probe
python3 Checks/tmux_check.py
SCRATCH=.build/linux; JOBS="${STIRRO_BUILD_JOBS:-2}"
swift build --scratch-path "$SCRATCH" --jobs "$JOBS" --force-resolved-versions
swift test --scratch-path "$SCRATCH" --jobs "$JOBS" --force-resolved-versions
scripts/stirro --help >/dev/null
if [ "${STIRRO_RUN_GUI_CHECKS:-0}" = "1" ]; then
  xvfb-run -a -s "-screen 0 1280x800x24" python3 Checks/linux_app_check.py "$(swift build --scratch-path "$SCRATCH" --show-bin-path)/stirro-linux"
fi
git diff --exit-code -- Package.resolved   # Linux resolution must never rewrite the macOS lockfile
```

### 5.14 `.github/workflows/linux.yml` (passed actionlint 1.7.12 with the existing workflows)

```yaml
name: Linux checks
on:
  push:
    branches: [main]
  pull_request:
  workflow_dispatch:
permissions:
  contents: read
concurrency:
  group: linux-${{ github.workflow }}-${{ github.ref }}
  cancel-in-progress: true
jobs:
  check:
    runs-on: ubuntu-24.04
    # Swift 6.2.4 on Ubuntu 24.04 (official image, pinned by manifest-list digest).
    container:
      image: swift:6.2.4-noble@sha256:576698469fd3cf95b2abdeb91a7571d3afcd91806c87283dd01d564803554c0f
    timeout-minutes: 25
    env:
      STIRRO_RUN_GUI_CHECKS: '1'
      DEBIAN_FRONTEND: noninteractive
    steps:
      # Git must exist before checkout so the job gets a real repository.
      - name: Install GTK 4, VTE, tmux and a headless X server
        run: |
          apt-get update
          apt-get install -y --no-install-recommends git python3 tmux pkg-config libgtk-4-dev libvte-2.91-gtk4-dev xvfb xauth xdotool fonts-dejavu-core
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: Trust the checkout inside the container
        run: git config --global --add safe.directory "$GITHUB_WORKSPACE"
      - name: Record toolchain
        run: |
          swift --version
          pkg-config --modversion gtk4 vte-2.91-gtk4
          tmux -V
      - name: Restore SwiftPM build cache
        uses: actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0
        with:
          path: .build/linux
          key: swiftpm-linux-noble-${{ hashFiles('Package.swift', 'Package.resolved') }}-${{ hashFiles('Sources/**', 'Tests/**') }}
          restore-keys: |
            swiftpm-linux-noble-${{ hashFiles('Package.swift', 'Package.resolved') }}-
      - name: Check, build and exercise the Linux app
        run: bash scripts/check-linux.sh
```
`ci.yml`, `release.yml` and `security.yml` are unchanged. The macOS job's `lint-workflows.sh` lints `linux.yml` too. There is no schedule trigger, so the "No release schedule trigger" claim still holds.

---

## 6. Testing summary

- **Existing checks that must pass on Linux** (all verified in the prototype unless noted): `linux-precheck.sh` (parse all files; git/state/script/agent-prompt/attention/pr-summary checks; release_policy_check; `git diff --check`); `tmux_check.py` (legacy-screen part skipped); `scripts/stirro --help`. Not run on Linux: `screen_check.py`, `open-target-check`, `profile-check`, `StirroTests`, `build-app.sh`, `verify_app.py`, `install_check.py`, `app_relaunch_check.py`, all macOS-only.
- **New:** `StirroLinuxTests` (model with fake terminals, platform helpers); `linux_app_check.py` (real binary under Xvfb: persistence across SIGTERM and relaunch, accelerators, attention detection, worktree creation through UI keystrokes); `git diff --exit-code Package.resolved`.
- **Local commands for the implementer:**
  ```sh
  export PATH=/opt/swift/usr/bin:$PATH
  apt-get install -y libgtk-4-dev libvte-2.91-gtk4-dev xvfb xauth xdotool
  STIRRO_RUN_GUI_CHECKS=1 bash scripts/check-linux.sh
  bash scripts/lint-workflows.sh
  ```
- **macOS:** cannot be verified here. The PR's "Quality checks" job is the gate. Report it as pending until it is green. Do not claim it.

---

## 7. Documentation updates (must stay truthful)

- **README.md:** keep the macOS 14+ badge. Add `[![Linux checks](…/actions/workflows/linux.yml/badge.svg?branch=main)](…/linux.yml)` and a "Linux (preview)" section. It lists what works (the Phase 1 list), what does not yet (splits, scripts, Settings, notifications, diff, file browser, palette, packaging, CLI) and the build steps (`sudo apt install swift… libgtk-4-dev libvte-2.91-gtk4-dev tmux`, `make linux-run`). State that Linux is a source-only preview with no release artifacts. Qualify "An independent native macOS coding workspace" and the 8.6 MB claim as describing "the macOS app".
- **New docs/LINUX.md:** requirements and supported distributions; build, run and check; data location (`~/.config/stirro/workspace.plist`, 0700 directory, verify-mode isolation); tmux fallback; shell selection (fish users get bash for scripts); shortcuts; architecture (the `shared` list and its Foundation-only rule; the main-queue integration); limitations (X11 tested, Wayland manual; run from the checkout because of the tmux.conf path; `/usr/bin/git`); the Phase 2/3 roadmap.
- **docs/README.md:** add a Linux row and change the intro to "native macOS coding workspace with an early Linux (GTK 4) preview".
- **docs/TESTING.md:** add a "Reproduce Linux checks" subsection.
- **docs/VALIDATION.md:** add a new dated section listing only the commands actually executed and their results, including that macOS was not run locally.
- **CONTRIBUTING.md:** replace the "Without a Mac" paragraph with `scripts/check-linux.sh`, `make linux-check` and the new test target.
- **CHANGELOG.md, Unreleased:** a "Linux preview" line, plus "Development: Linux checks workflow".
- **docs/ARCHITECTURE.md:** a short "Linux preview" section.
- **docs/PRIVACY.md:** the Linux storage path.
- **docs/RELEASING.md:** "Tagged releases remain macOS-only; Linux is built and tested in CI but not packaged or published."
- **AGENTS.md:** unchanged.

---

## 8. Risks and mitigations

1. **libdispatch SPI** (`_dispatch_main_queue_callback_4CF`, `_dispatch_get_main_queue_handle_4CF`). CoreFoundation's own run loop uses it on Linux, and it is exported in Swift 6.2's libdispatch (checked with `nm`). It is isolated in one function. The fallback, if it ever breaks, is a GLib timeout that calls `RunLoop.main.run(until: Date())`. Every async path in the app check exercises it.
2. **Signal signature mismatch means a crash.** This happened in the prototype (GSimpleAction). The table in 5.3 is mandatory; add new signals only with a matching thunk.
3. **The Mac regression surface** is limited to `#if`-guarded or byte-identical edits in seven files, plus Package.swift's verbatim `#else` branch (inactive branches are parsed, not type-checked, on Linux). Merge only after macOS CI is green.
4. **Package.resolved drift:** keep identical dependencies; the check enforces it.
5. **GTK/VTE version spread:** versions are enforced. VTE 0.78+ deprecates the window-title API, which Phase 1 does not use.
6. **Logic drift between `Workspace` and `LinuxWorkspace`:** ported regression tests now; Phase 3 extraction validated by macOS CI.
7. **Headless flakiness:** generous polling timeouts and a single window under Xvfb. GTK prints EGL/DRI3 and "session bus" warnings under Xvfb; they are harmless (`dbus-run-session` optional).
8. **tmux.conf comes from `#filePath`:** moving the checkout after building breaks persistent terminals. Phase 1 documents "run from the checkout"; Phase 2 adds an install lookup.
9. **Two instances stealing tmux clients** (`attach -d`): mitigated by a unique GApplication outside verify mode.
10. **`/usr/bin/git` and `/usr/bin/env` assumptions** (NixOS/Guix): documented, Phase 2.
11. **Licensing:** GTK, VTE and GLib are LGPL and linked dynamically, with nothing bundled in Phase 1. Packaging (Phase 2) must ship notices (AGENTS.md: "Preserve dependency notices").
12. **Security:** Phase 1 registers no URL scheme or file associations; folders come only from the user's dialog. Phase 2 `stirro://` support must keep the Mac confirmation flow.
13. **The CI container digest goes stale:** update it on purpose, the same way action SHAs are bumped.

---

## 9. What I verified in this container (prototype, scratchpad only)

- `apt-get install libgtk-4-dev libvte-2.91-gtk4-dev` gave GTK 4.14.5 and VTE 0.76.0. Xvfb was already present; I installed xdotool.
- The SwiftPM `systemLibrary` with `pkgConfig: "vte-2.91-gtk4"` (gtk4 pulled in transitively) built. Opening the GTK window, spawning in VTE and reading the screen text all worked under `xvfb-run`.
- Without the hook, `DispatchQueue.main.async` did not run under `g_application_run`. With `integrateMainDispatchQueue()`, both it and a `@MainActor` task after `Task.sleep` ran.
- In a copy of the repo with the exact Package.swift and the shared-file edits above: `swift build` (about 22 s clean) and `swift test` (an `@testable import StirroLinux` async MainActor test) passed. `Package.resolved` stayed byte-identical; removing the dependency changed it. The dynamic `exclude` removed the unhandled-files warning.
- `linux-precheck.sh`: all checks passed, including script-check, which failed before the change. `tmux_check.py` passed on Linux (tmux 3.4, `/bin/sh` wrapper, legacy part skipped).
- Relaunch harness: the real VTE + tmux wrapper app survived SIGTERM and the relaunch reattached the same shell PID with no command replay, one tmux session and `TMUX` set. This also passed with unique (default) GApplication flags and no D-Bus.
- xdotool under Xvfb: the `<Control><Shift>t` accelerator fired while VTE had focus, and typed text plus Return ran in bash inside tmux.
- The API probe (header bar, GMenu, list box rows, accessible label shim, stack, notebook, scrolled VTE, colors, copy/paste, entry, modal window, Escape shortcut, accelerators, file and alert dialogs) compiles.
- actionlint 1.7.12 (linux_amd64, SHA-256 verified) passed the existing workflows plus the draft `linux.yml`.
- `OpenTargetCheck` fails on Linux, which is why OpenTarget is excluded from the shared list.

---

## 10. Implementation order (each step leaves the tree buildable)

1. Mac-side edits (5.1) and `linux-precheck.sh`, then run precheck.
2. `Package.swift`, `CGtk`, `GLibSupport.swift`, `LinuxPlatform.swift`, `StatusStyle.swift`, and a stub `main.swift`, then `swift build`.
3. `LinuxWorkspace.swift` and the tests, then `swift test`.
4. `TerminalPane.swift`, `Dialogs.swift`, `MainWindow.swift`, the real `main.swift`; run it manually with `xvfb-run`.
5. `linux_app_check.py`, `check-linux.sh`, Makefile, `lint-workflows.sh`, `linux.yml`; run `STIRRO_RUN_GUI_CHECKS=1 bash scripts/check-linux.sh` and `bash scripts/lint-workflows.sh`.
6. Docs (section 7), recording only actual results in VALIDATION.md.

**Acceptance:**
- `check-linux.sh` passes here with GUI checks on.
- Lint passes.
- `git diff --stat` touches only the files listed above.
- `Package.resolved` is unchanged.
- macOS CI on the PR is reported as pending or green, never assumed.

### Critical Files for Implementation
- /home/user/stirro/Package.swift
- /home/user/stirro/Sources/Stirro/Workspace.swift (the reference logic to port into Sources/StirroLinux/LinuxWorkspace.swift)
- /home/user/stirro/Sources/Stirro/PersistentTerminal.swift
- /home/user/stirro/Sources/Stirro/ScriptPreset.swift
- /home/user/stirro/Checks/tmux_check.py (and the new Checks/linux_app_check.py modelled on /home/user/stirro/Checks/app_relaunch_check.py)

import SwiftUI
import AppKit

@MainActor final class Workspace: ObservableObject {
    @Published var saved = SavedWorkspace()
    @Published var trees: [String: [Worktree]] = [:]
    @Published var selected: Worktree?
    @Published var error: String?
    @Published var busy = false
    @Published var status = ""
    @Published var diff = ""
    /// The Changes view compares with the base instead of the last commit.
    @Published var changesSinceBase = false
    @Published var pullRequest = ""
    @AppStorage("showArchived") var showArchived = false
    @Published var palette = false
    @Published var backgroundError: String?
    @Published var transientNotice: String?
    @Published var showCreateSheet = false
    @Published var diffStats: [String: DiffSummary] = [:]
    /// Transient (never persisted): pane that held terminal focus most recently,
    /// used for deterministic focus restoration after sheets/alerts dismiss.
    @Published private(set) var lastFocusedPaneID: UUID?
    @Published private(set) var focusedPaneID: UUID?
    struct CloseRequest: Equatable { var path: String; var tab: UUID; var pane: UUID? }
    @Published var pendingClose: CloseRequest?
    @Published var pendingRemove: Worktree?
    @Published var pendingRename: Worktree?
    func requestRemove(_ tree: Worktree) { snapshotFocus(); pendingRemove = tree }
    func isRemoving(_ path: String) -> Bool { removingWorktrees.contains(path) }
    func requestRename(_ tree: Worktree) { snapshotFocus(); pendingRename = tree }
    func requestRenameSelected() { guard let tree = selected else { return }; snapshotFocus(); pendingRename = tree }
    var sessions: [UUID: Session] = [:]
    @AppStorage("baseRef") var baseRef = "HEAD"
    @AppStorage("fetchBeforeCreate") var fetchBeforeCreate = false
    @AppStorage("fontSize") var fontSize = 13.0
    @AppStorage("fontName") var fontName = ""
    @AppStorage("persistentTerminals") var persistent = true
    @AppStorage("appearance") var appearance = "dark"
    @AppStorage("githubEnabled") var githubEnabled = false
    /// Opt-in: periodic `gh pr view` per worktree for the sidebar badge.
    @AppStorage("showPullRequestStatus") var showPullRequestStatus = false
    @AppStorage("triageSort") var triageSort = true
    /// Match the bottom of live terminal screens against known prompts.
    @AppStorage("detectAwaitingInput") var detectAwaitingInput = true
    /// Opt-in: macOS notification and Dock badge when a worktree needs an answer, is finished or failed.
    @AppStorage("notifyAwaitingInput") var notifyAwaitingInput = false
    @AppStorage("compactSidebar") var compactSidebar = false
    private var reattachedIDs = Set<UUID>()
    private var restoredPaneIDs = Set<UUID>()
    private let launchedAt = Date()
    private var reattachDebounce: Task<Void, Never>?
    @Published private(set) var workspaceStorageBlocked = false
    private var refreshing = false
    /// Window content views currently showing the Changes (diff) pane,
    /// keyed by view-instance id. Multiple windows share this Workspace:
    /// one window closing its pane must not silence diff updates in another.
    private var visibleChangesViews = Set<UUID>()
    var changesViewVisible: Bool { !visibleChangesViews.isEmpty }
    func setChangesViewVisible(_ visible: Bool, id: UUID) {
        if visible { visibleChangesViews.insert(id) } else { visibleChangesViews.remove(id) }
    }
    private var closingPaneTabs = Set<UUID>()
    private var removingWorktrees = Set<String>()
    private let verificationPath: String?
    init(verificationPath: String? = ProcessInfo.processInfo.environment["STIRRO_VERIFY_PATH"]) {
        self.verificationPath = verificationPath
        if let path = verificationPath {
            let stateURL = URL(fileURLWithPath: path + "/stirro-test-state.json")
            if let data = try? Data(contentsOf: stateURL), let state = try? JSONDecoder().decode(SavedWorkspace.self, from: data) {
                saved = state; restoredPaneIDs = Set(state.tabs.values.flatMap { $0 }.flatMap { $0.panes }.map(\.id))
            }
            else {
                saved.roots = [path]
                let marker = path + "/stirro-terminal-marker"
                let command = "printf 'interactive-terminal-ready' > " + Shell.quote(marker) + "; printf '%s' $PPID > " + Shell.quote(path + "/shell-pid") + "; printf '%s' \"${STY-}\" > " + Shell.quote(path + "/screen-env") + "; printf '%s' \"${TMUX-}\" > " + Shell.quote(path + "/tmux-env")
                saved.tabs[path] = [TabRecord(name: "Verification", panes: [PaneRecord(command: command)])]
            }
            return
        }
        let oldAppIsOpen = !NSRunningApplication.runningApplications(withBundleIdentifier: WorkspacePersistence.oldBundleIdentifier).isEmpty
        defer {
            if oldAppIsOpen { error = "Grove is still open. Stirro is its new name and uses the same terminals, so quit Grove. Your terminals keep running." }
        }
        do {
            if let loaded = try WorkspacePersistence.load() {
                saved = loaded.state
                restoredPaneIDs = Set(saved.tabs.values.flatMap { $0 }.flatMap { $0.panes }.map(\.id))
                if loaded.recoveredBackup { error = "Your previous workspace backup was restored. Unreadable metadata was preserved locally for recovery." }
            } else { saved.roots = UserDefaults.standard.stringArray(forKey: "repositories") ?? [] }
        } catch {
            workspaceStorageBlocked = true
            self.error = "Workspace recovery is needed: \(error.localizedDescription) Your saved metadata has not been overwritten. Use Settings to reset workspace metadata only if you want to start fresh."
        }
        // Event-driven terminal-focus tracking: window update notifications fire
        // on user interaction, and the handler is an O(panes) pointer compare
        // that publishes only when the focused pane actually changes.
        let center = NotificationCenter.default
        center.addObserver(forName: NSWindow.didUpdateNotification, object: nil, queue: .main) { [weak self] _ in Task { @MainActor [weak self] in self?.refreshFocusedPane() } }
        center.addObserver(forName: NSWindow.didBecomeKeyNotification, object: nil, queue: .main) { [weak self] _ in Task { @MainActor [weak self] in self?.refreshFocusedPane() } }
        AttentionNotifier.shared.attach(self)
    }
    var roots: [String] { saved.roots }
    var usePersistentTerminals: Bool { verificationPath != nil || persistent }
    func save() {
        if let path = verificationPath {
            do { try JSONEncoder().encode(saved).write(to: URL(fileURLWithPath: path + "/stirro-test-state.json"), options: .atomic) }
            catch { self.error = error.localizedDescription }
            return
        }
        guard !workspaceStorageBlocked else { return }
        do { try WorkspacePersistence.save(saved) }
        catch { self.error = error.localizedDescription }
    }
    func isFolder(_ root: String) -> Bool { !(FileManager.default.fileExists(atPath: root + "/.git")) }
    func root(for tree: Worktree) -> String? { roots.first { trees[$0]?.contains(where: { $0.path == tree.path }) == true } }
    func open() {
        let panel = NSOpenPanel(); panel.canChooseFiles = false; panel.canChooseDirectories = true; panel.prompt = "Add folder or repository"
        if panel.runModal() == .OK, let url = panel.url { Task { await add(url.path) } }
    }
    func add(_ path: String) async {
        var directory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: path, isDirectory: &directory), directory.boolValue else { error = "Choose an existing directory: \(path)"; return }
        let root = (try? await Task.detached { try Git.run(["rev-parse", "--show-toplevel"], at: path).trimmingCharacters(in: .whitespacesAndNewlines) }.value) ?? URL(fileURLWithPath: path).standardizedFileURL.path
        if !saved.roots.contains(root) { saved.roots.append(root); save() }
        await reload()
        if let first = trees[root]?.first { select(first) }
    }
    /// The user's own choice opens the first terminal of a worktree that never had one
    /// (`opensTerminal`). An empty tab list means every terminal there was closed; it stays empty.
    func select(_ tree: Worktree, opensTerminal: Bool = true) {
        guard !isRemoving(tree.path) else { return }
        selected = tree; saved.selected = tree.path; status = ""; diff = ""; pullRequest = ""
        if opensTerminal && saved.tabs[tree.path] == nil { saved.tabs[tree.path] = [TabRecord()] }
        save(); Task { await refreshChanges() }
    }
    func session(_ record: PaneRecord) -> Session {
        if let found = sessions[record.id] { return found }
        let session = Session(record)
        sessions[record.id] = session; return session
    }

    /// Re-derive which pane holds terminal first responder; publish only on change.
    func refreshFocusedPane() {
        var newFocused: UUID?
        for (id, session) in sessions {
            if let view = session.view, let window = view.window, window.firstResponder === view { newFocused = id; break }
        }
        guard newFocused != focusedPaneID else { return }
        focusedPaneID = newFocused
        if let newFocused {
            lastFocusedPaneID = newFocused
            if let session = sessions[newFocused] { noteReattachIfNeeded(session) }
        }
    }

    // MARK: Focus discipline

    /// Record which terminal pane currently holds first responder, if any.
    /// Called before presenting sheets/dialogs so focus can be restored on dismissal.
    func snapshotFocus() {
        for (id, session) in sessions {
            if let view = session.view, let window = view.window, window.firstResponder === view {
                lastFocusedPaneID = id
                return
            }
        }
    }

    // MARK: Keyboard actions

    func activeTab(at path: String) -> TabRecord? {
        let tabs = saved.tabs[path] ?? []
        return tabs.first(where: { $0.id == saved.activeTabs?[path] }) ?? tabs.last
    }

    func closeFocused() {
        guard let path = selected?.path else { return }
        guard let active = activeTab(at: path) else { return }
        let focused = active.panes.first { pane in
            guard let view = sessions[pane.id]?.view, let window = view.window else { return false }
            return window.firstResponder === view
        }?.id ?? active.panes.last?.id
        snapshotFocus()
        pendingClose = CloseRequest(path: path, tab: active.id, pane: active.panes.count > 1 ? focused : nil)
    }

    func cycleTab(offset: Int) {
        guard let path = selected?.path, let tabs = saved.tabs[path], tabs.count > 1 else { return }
        let currentID = saved.activeTabs?[path] ?? tabs.last?.id
        let currentIndex = tabs.firstIndex(where: { $0.id == currentID }) ?? 0
        let next = (currentIndex + offset + tabs.count) % tabs.count
        saved.activeTabs = saved.activeTabs ?? [:]; saved.activeTabs?[path] = tabs[next].id; save()
    }

    func copyWorktreePath() {
        guard let path = selected?.path else { return }
        NSPasteboard.general.clearContents(); NSPasteboard.general.setString(path, forType: .string)
        showNotice("Copied worktree path")
    }

    func copyBranchName() {
        guard let branch = selected?.branch else { return }
        NSPasteboard.general.clearContents(); NSPasteboard.general.setString(branch, forType: .string)
        showNotice("Copied branch name “\(branch)”")
    }

    private var noticeTask: Task<Void, Never>?
    /// Short confirmation in the notice banner, cleared after a few seconds.
    func showNotice(_ text: String) {
        noticeTask?.cancel()
        transientNotice = text
        noticeTask = Task { [weak self] in
            try? await Task.sleep(for: .seconds(3))
            guard !Task.isCancelled, let self, self.transientNotice == text else { return }
            self.transientNotice = nil
        }
    }

    func jumpToNextAttention() {
        let ordered = roots.flatMap { visibleTrees($0) }
        let attention = ordered.filter { status(for: $0.path).attention != nil }
        guard !attention.isEmpty else { return }
        let currentIndex = selected.flatMap { current in attention.firstIndex(where: { $0.path == current.path }) }
        let next = attention[(currentIndex.map { $0 + 1 } ?? 0) % attention.count]
        select(next)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { [weak self] in
            _ = self?.focusTerminalPane()
        }
    }

    /// Transient saved-pane notice; daemon continuity is verified separately.
    private func noteReattachIfNeeded(_ session: Session) {
        guard session.state == "Shell", recordIsRestored(session.record),
              Date().timeIntervalSince(launchedAt) < 30,
              !reattachedIDs.contains(session.id) else { return }
        reattachedIDs.insert(session.id)
        reattachDebounce?.cancel()
        reattachDebounce = Task { [weak self] in
            try? await Task.sleep(for: .seconds(1.5))
            guard !Task.isCancelled, let self else { return }
            self.transientNotice = "Restored \(self.reattachedIDs.count) saved terminal pane\(self.reattachedIDs.count == 1 ? "" : "s")"
            try? await Task.sleep(for: .seconds(4))
            guard !Task.isCancelled else { return }
            self.transientNotice = nil
        }
    }

    /// This notice reports restored metadata, not daemon continuity; a saved
    /// pane can start a new shell if its daemon no longer exists.
    private func recordIsRestored(_ record: PaneRecord) -> Bool { restoredPaneIDs.contains(record.id) }

    // MARK: Triage status

    /// Rollup status for a worktree: most attention-worthy pane state wins.
    func status(for path: String) -> WorktreeStatus {
        let panes = saved.tabs[path]?.flatMap(\.panes) ?? []
        guard !panes.isEmpty else { return .idle }
        let detect = detectAwaitingInput
        let viewed = NSApp?.isActive == true && selected?.path == path
        let statuses = panes.map { pane -> WorktreeStatus in
            guard let session = sessions[pane.id] else { return .starting }
            session.sampleAwaitingInput(enabled: detect, viewed: viewed)
            return session.status
        }
        return WorktreeStatus.rollup(statuses)
    }

    /// Commit only status samples observed twice in succession. Published:
    /// sidebar triage icons/sorting read stableStatus, so a change must
    /// invalidate views even when diffStats and trees are unchanged.
    @Published private(set) var lastStatuses: [String: WorktreeStatus] = [:]
    private var previousStatusSamples: [String: WorktreeStatus] = [:]
    func stableStatus(for path: String) -> WorktreeStatus { lastStatuses[path] ?? .idle }

    func recordStatusSnapshot() {
        let sample = Dictionary(uniqueKeysWithValues: saved.tabs.keys.map { ($0, status(for: $0)) })
        var committed = lastStatuses.filter { sample[$0.key] != nil }
        for (path, state) in sample where previousStatusSamples[path] == state { committed[path] = state }
        previousStatusSamples = sample
        // Publish exactly once, and only when the stable statuses changed.
        if lastStatuses != committed { lastStatuses = committed }
        updateAttentionAlerts(committed)
    }

    private var statusTask: Task<Void, Never>?
    /// Keeps App Nap from slowing the sampling while notifications depend on it in the background.
    private var backgroundActivity: NSObjectProtocol?
    /// Samples the terminals about every second, apart from the slower Git poll, so an alert is not
    /// held up by it. A status counts once two samples agree, so after a change the second follows
    /// quickly. In the background it runs only for notifications. One task serves every window.
    func startStatusSampling() {
        guard statusTask == nil else { return }
        statusTask = Task { [weak self] in
            var unsettled = false
            while !Task.isCancelled {
                let interval = unsettled ? 0.3 : PerformanceProfileManager.shared.screenSampleInterval
                do { try await Task.sleep(for: .seconds(interval)) } catch { return }
                guard let self else { return }
                let notifies = self.notifyAwaitingInput && self.detectAwaitingInput
                self.setBackgroundActivity(notifies && !NSApp.isActive)
                guard NSApp.isActive || notifies else { unsettled = false; continue }
                self.recordStatusSnapshot()
                unsettled = self.previousStatusSamples != self.lastStatuses
            }
        }
    }
    private func setBackgroundActivity(_ needed: Bool) {
        if needed, backgroundActivity == nil {
            backgroundActivity = ProcessInfo.processInfo.beginActivity(options: .userInitiatedAllowingIdleSystemSleep, reason: "Watching terminals for notifications")
        } else if !needed, let activity = backgroundActivity {
            ProcessInfo.processInfo.endActivity(activity); backgroundActivity = nil
        }
    }

    // MARK: Notifications

    /// Why each worktree needed the user at the last stable sample.
    private var lastAttention: [String: AttentionKind] = [:]
    private var attentionPaths: Set<String> { Set(lastAttention.keys) }
    /// Worktrees that started to need the user at the last stable sample (for tests).
    private(set) var lastAttentionArrivals: [String] = []
    private func updateAttentionAlerts(_ statuses: [String: WorktreeStatus]) {
        let current = statuses.compactMapValues(\.attention)
        let muted = saved.mutedAlerts ?? []
        let focused = NSApp?.isActive == true ? selected?.path : nil
        let arrivals = AttentionKind.allCases.flatMap { kind -> [(path: String, kind: AttentionKind)] in
            let previous = Set(lastAttention.filter { $0.value == kind }.keys), now = Set(current.filter { $0.value == kind }.keys)
            return AttentionAlerts.newlyWaiting(previous: previous, current: now, muted: muted, focused: focused).map { ($0, kind) }
        }
        let answered = lastAttention.keys.filter { current[$0] == nil }
        lastAttention = current
        lastAttentionArrivals = arrivals.map(\.path)
        guard notifyAwaitingInput else { return }
        for (path, kind) in arrivals {
            guard let tree = trees.values.flatMap({ $0 }).first(where: { $0.path == path }), let root = root(for: tree) else { continue }
            AttentionNotifier.shared.post(kind, path: path, branch: tree.branch, repository: URL(fileURLWithPath: root).lastPathComponent)
        }
        AttentionNotifier.shared.withdraw(paths: answered)
        AttentionNotifier.shared.setBadge(AttentionAlerts.badge(waiting: attentionPaths, muted: muted))
    }
    /// Called when the Settings toggle changes; turning it on asks macOS for permission.
    func notificationsToggled(_ enabled: Bool) async {
        guard enabled else { AttentionNotifier.shared.setBadge(nil); return }
        guard AttentionNotifier.available else {
            notifyAwaitingInput = false
            error = "Notifications need the packaged Stirro app (make package), not a development build."
            return
        }
        if await AttentionNotifier.shared.requestAuthorization() {
            AttentionNotifier.shared.setBadge(AttentionAlerts.badge(waiting: attentionPaths, muted: saved.mutedAlerts ?? []))
        } else {
            notifyAwaitingInput = false
            error = "Stirro isn't allowed to show notifications. Turn them on in System Settings → Notifications → Stirro, then try again."
        }
    }
    func isMuted(_ tree: Worktree) -> Bool { saved.mutedAlerts?.contains(tree.path) == true }
    func toggleMute(_ tree: Worktree) {
        var muted = saved.mutedAlerts ?? []
        if !muted.insert(tree.path).inserted { muted.remove(tree.path) }
        saved.mutedAlerts = muted.isEmpty ? nil : muted
        save()
        if notifyAwaitingInput { AttentionNotifier.shared.setBadge(AttentionAlerts.badge(waiting: attentionPaths, muted: muted)) }
    }
    /// Bring a worktree to the front, e.g. from a clicked notification.
    func reveal(path: String) {
        guard let tree = trees.values.flatMap({ $0 }).first(where: { $0.path == path }) else { return }
        NSApp.activate()
        select(tree)
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.1) { [weak self] in _ = self?.focusTerminalPane() }
    }

    /// When each worktree's Git summary is due.
    private var diffPolls = PollBackoff()
    /// Worktrees whose terminals had output since their last summary.
    private var activePaths = Set<String>()
    /// The settings the last summaries were read with; other ones read every worktree again.
    private var diffPollSettings = ""
    /// The next poll reads every worktree again.
    func resetDiffPolls() { diffPolls.reset() }

    /// What the worktree at `path` is compared with; nil for a plain folder.
    private func base(for path: String) -> Git.Base? {
        guard let root = roots.first(where: { trees[$0]?.contains { $0.path == path } == true }), !isFolder(root) else { return nil }
        return Git.Base(root: root, reference: baseRef)
    }

    /// Refreshes the Git summaries that are due: the selected worktree and those with terminal output
    /// at the tier's interval, quiet ones later each time.
    func pollDiffStats() async {
        guard !refreshing, !roots.isEmpty else { return }
        refreshing = true; defer { refreshing = false }
        let efficient = PerformanceProfileManager.shared.effectiveTier == .efficient
        let settings = "\(efficient) \(baseRef)"
        if diffPollSettings != settings { diffPollSettings = settings; resetDiffPolls() }
        let visible = roots.flatMap { visibleTrees($0) }.map(\.path)
        let now = Int(ProcessInfo.processInfo.systemUptime), interval = Int(PerformanceProfileManager.shared.statusPollInterval)
        for (path, tabs) in saved.tabs {
            let open = tabs.flatMap(\.panes).compactMap { sessions[$0.id] }
            // Without detection the screens are not read, so every open terminal counts as active.
            if !open.filter({ $0.takeOutput() || !detectAwaitingInput }).isEmpty { activePaths.insert(path) }
        }
        var active = activePaths
        if let selected { active.insert(selected.path) }
        let paths = diffPolls.due(visible, active: active, now: now, base: interval)
        // Output seen before a worktree is due still counts when it is.
        activePaths = activePaths.intersection(visible).subtracting(paths)
        let jobs = paths.map { (path: $0, base: base(for: $0)) }
        let stats = await Task.detached { () -> [String: DiffSummary] in
            var result: [String: DiffSummary] = [:]
            // Sequential: bounded process spawns, no fan-out.
            for job in jobs { result[job.path] = Git.diffSummary(at: job.path, lineCounts: !efficient, base: job.base) }
            return result
        }.value
        let listed = Set(visible)
        var updated = diffStats.filter { listed.contains($0.key) }
        for path in paths {
            diffPolls.record(path, busy: active.contains(path) || updated[path] != stats[path], now: now, base: interval)
            updated[path] = stats[path]
        }
        if diffStats != updated { diffStats = updated }
    }

    /// Restore terminal focus to the last focused pane; fall back to the first
    /// pane of the selected worktree's active tab. Guards cover panes that were
    /// removed or closed while a sheet was presented.
    func restoreFocus() {
        DispatchQueue.main.async {
            guard let id = self.lastFocusedPaneID,
                  let session = self.sessions[id],
                  let view = session.view, view.window != nil else {
                self.focusFallbackPane()
                return
            }
            view.window?.makeFirstResponder(view)
        }
    }

    private func focusFallbackPane() {
        guard let path = selected?.path else { return }
        guard let active = activeTab(at: path), let pane = active.panes.first,
              let session = sessions[pane.id], let view = session.view, view.window != nil else { return }
        view.window?.makeFirstResponder(view)
    }

    /// Focus a terminal pane if none currently holds first responder.
    /// Returns the view focused (or already focused), nil if no terminal exists.
    func focusTerminalPane() -> NSView? {
        for session in sessions.values {
            if let view = session.view, let window = view.window, window.firstResponder === view { return view }
        }
        if let id = lastFocusedPaneID, let session = sessions[id], let view = session.view, view.window != nil {
            view.window?.makeFirstResponder(view)
            return view
        }
        guard let path = selected?.path, let active = activeTab(at: path), let pane = active.panes.first,
              let session = sessions[pane.id], let view = session.view, view.window != nil else { return nil }
        view.window?.makeFirstResponder(view)
        return view
    }
    func addTab(command: String? = nil, name: String = "Terminal", scriptID: UUID? = nil) {
        guard let path = selected?.path, !removingWorktrees.contains(path) else { return }
        guard (saved.tabs[path]?.count ?? 0) < 64 else { error = "This workspace has reached its 64-tab limit."; return }
        var tab = TabRecord(name: name, panes: [PaneRecord(title: name, command: command)])
        tab.scriptID = scriptID
        tab.panes[0].environment = scriptEnvironment(scriptID: scriptID, tabID: tab.id)
        saved.tabs[path, default: []].append(tab)
        saved.activeTabs = saved.activeTabs ?? [:]; saved.activeTabs?[path] = tab.id; save()
    }
    func split(tab: UUID, vertical: Bool) {
        guard let path = selected?.path, !removingWorktrees.contains(path), let index = saved.tabs[path]?.firstIndex(where: { $0.id == tab }) else { return }
        let tab = saved.tabs[path]![index]
        guard tab.panes.count < 64 else { error = "This tab has reached its 64-pane limit."; return }
        guard let lastPane = tab.panes.last else { error = "This tab has no terminal panes."; return }
        let focused = tab.panes.first { guard let view = sessions[$0.id]?.view else { return false }; return view.window?.firstResponder === view }?.id ?? lastPane.id
        let newPane = PaneRecord()
        guard let currentLayout = tab.effectiveLayout else { error = "This tab has no terminal panes."; return }
        var candidate = saved
        candidate.tabs[path]![index].layout = currentLayout.inserting(newPane.id, after: focused, vertical: vertical)
        candidate.tabs[path]![index].panes.append(newPane)
        do { try candidate.validate(); saved = candidate; save() }
        catch { self.error = error.localizedDescription }
    }
    func closePane(_ paneID: UUID, in tabID: UUID, at path: String) async {
        guard !isRemoving(path), !closingPaneTabs.contains(tabID),
              let tab = saved.tabs[path]?.first(where: { $0.id == tabID }),
              tab.removingPane(paneID) != nil else { return }
        closingPaneTabs.insert(tabID); defer { closingPaneTabs.remove(tabID) }
        do { try await endSession(paneID) }
        catch { self.error = "Could not close this split: \(error.localizedDescription)"; return }
        // Re-read after cleanup: another action may have changed this tab while awaiting.
        guard !isRemoving(path), let index = saved.tabs[path]?.firstIndex(where: { $0.id == tabID }),
              let remaining = saved.tabs[path]![index].removingPane(paneID) else { return }
        saved.tabs[path]![index] = remaining
        sessions.removeValue(forKey: paneID)
        save()
    }
    func closeTab(_ tab: TabRecord, at origin: String? = nil) async {
        guard let path = origin ?? selected?.path, !isRemoving(path), !closingPaneTabs.contains(tab.id),
              saved.tabs[path]?.contains(where: { $0.id == tab.id }) == true else { return }
        closingPaneTabs.insert(tab.id); defer { closingPaneTabs.remove(tab.id) }
        do {
            for pane in tab.panes { try await endSession(pane.id) }
        } catch { self.error = "Could not end this tab's sessions: \(error.localizedDescription)"; return }
        guard !isRemoving(path) else { return }
        for pane in tab.panes { sessions.removeValue(forKey: pane.id) }
        saved.tabs[path]?.removeAll { $0.id == tab.id }
        saved.activeTabs?[path] = saved.tabs[path]?.last?.id
        save()
    }
    func pin(_ tree: Worktree) { if !saved.pinned.insert(tree.path).inserted { saved.pinned.remove(tree.path) }; save() }
    func archive(_ tree: Worktree) { if !saved.archived.insert(tree.path).inserted { saved.archived.remove(tree.path) }; save() }
    func visibleTrees(_ root: String) -> [Worktree] {
        orderedTrees(root).filter { showArchived || !saved.archived.contains($0.path) }
    }
    /// Pinned first. Then the user's own order when they made one, with new
    /// worktrees after it; otherwise by attention. Branch name breaks ties.
    private func orderedTrees(_ root: String) -> [Worktree] {
        let manual = saved.worktreeOrder?[root].map { Dictionary($0.enumerated().map { ($1, $0) }, uniquingKeysWith: min) }
        return (trees[root] ?? []).sorted {
            if saved.pinned.contains($0.path) != saved.pinned.contains($1.path) { return saved.pinned.contains($0.path) }
            if let manual {
                let left = manual[$0.path] ?? .max, right = manual[$1.path] ?? .max
                if left != right { return left < right }
            } else if triageSort {
                let left = stableStatus(for: $0.path).sortRank, right = stableStatus(for: $1.path).sortRank
                if left != right { return left < right }
            }
            return $0.branch.localizedStandardCompare($1.branch) == .orderedAscending
        }
    }
    func moveRoot(_ root: String, to target: String) {
        guard let order = moving(root, to: target, in: saved.roots) else { return }
        saved.roots = order; save()
    }
    /// Worktrees move only within their repository and their pinned or unpinned group.
    func canMoveTree(_ path: String, to target: String, in root: String) -> Bool {
        let paths = trees[root]?.map(\.path) ?? []
        return path != target && paths.contains(path) && paths.contains(target)
            && saved.pinned.contains(path) == saved.pinned.contains(target)
    }
    /// Switches the repository to manual order: attention no longer moves its rows.
    func moveTree(_ path: String, to target: String, in root: String) {
        guard canMoveTree(path, to: target, in: root),
              let order = moving(path, to: target, in: orderedTrees(root).map(\.path)) else { return }
        saved.worktreeOrder = saved.worktreeOrder ?? [:]
        saved.worktreeOrder?[root] = order; save()
    }
    func resetTreeOrder(_ root: String) { saved.worktreeOrder?.removeValue(forKey: root); save() }
    /// The row `offset` places away that this one can swap with, or nil at the end of its group.
    func rootNeighbor(_ root: String, offset: Int) -> String? {
        guard let index = roots.firstIndex(of: root), roots.indices.contains(index + offset) else { return nil }
        return roots[index + offset]
    }
    func treeNeighbor(_ path: String, in root: String, offset: Int) -> String? {
        let paths = visibleTrees(root).map(\.path)
        guard let index = paths.firstIndex(of: path), paths.indices.contains(index + offset),
              canMoveTree(path, to: paths[index + offset], in: root) else { return nil }
        return paths[index + offset]
    }
    func moveSelectedTree(offset: Int) {
        guard let tree = selected, let root = root(for: tree), let target = treeNeighbor(tree.path, in: root, offset: offset) else { return }
        moveTree(tree.path, to: target, in: root)
    }
    func reload() async {
        guard !refreshing else { return }; refreshing = true; defer { refreshing = false }
        for root in roots {
            do {
                // Publish only on actual change: unconditional reassignment
                // fires objectWillChange and re-renders every observing view
                // on every poll tick, even for an idle workspace.
                let listed = try await Task.detached { try Git.list(at: root) }.value
                if trees[root] != listed { trees[root] = listed }
            }
            catch {
                if isFolder(root) && FileManager.default.fileExists(atPath: root) { trees[root] = [Worktree(path: root, branch: URL(fileURLWithPath: root).lastPathComponent)] }
                else { backgroundError = "Background repository refresh failed: \(error.localizedDescription)" }
            }
        }
        if selected == nil || !trees.values.flatMap({ $0 }).contains(where: { $0.path == selected?.path }) {
            let all = roots.flatMap { trees[$0] ?? [] }
            if let first = all.first(where: { $0.path == saved.selected }) ?? all.first { select(first, opensTerminal: false) }
            else { selected = nil }
        } else if let current = selected, let refreshed = trees.values.flatMap({ $0 }).first(where: { $0.path == current.path }), refreshed != current {
            selected = refreshed
        }
    }
    func refreshChanges(background: Bool = false) async {
        guard let tree = selected, let root = root(for: tree), !isFolder(root) else { return }
        // Status is cheap and drives badges; the full `git diff` can be
        // multi-MB, so background ticks only fetch it when the Changes pane
        // is actually on screen (user-triggered refreshes always include it).
        let includeDiff = !background || changesViewVisible
        let sinceBase = changesSinceBase
        let base = sinceBase ? base(for: tree.path) : nil
        do {
            let result = try await Task.detached { try Git.changes(at: tree.path, includeDiff: includeDiff, base: base) }.value
            // After a change of scope a newer refresh is on its way.
            guard selected == tree, changesSinceBase == sinceBase else { return }
            // Publish only on change; identical status/diff strings fire
            // objectWillChange and re-render the whole changes view anyway.
            if status != result.status { status = result.status }
            if let newDiff = result.diff, diff != newDiff { diff = newDiff }
        } catch {
            if background { backgroundError = "Background changes refresh failed: " + error.localizedDescription }
            else { self.error = error.localizedDescription }
        }
    }
    func refreshPR() async {
        guard githubEnabled, let path = selected?.path else { return }
        do {
            let output = try await Task.detached { try Shell.run("gh", ["pr", "view", "--json", "number,title,state,url,mergeable,statusCheckRollup"], at: path) }.value
            guard selected?.path == path else { return }; pullRequest = output
        } catch { pullRequest = ErrorExplainer.explain(error.localizedDescription) }
    }
    /// Branch whose fetch-before-create is running, shown with a Cancel button.
    @Published private(set) var fetchInProgress: String?
    private var fetchHandle: ProcessHandle?
    func cancelFetch() { fetchHandle?.cancel() }
    /// `fetchFirst` overrides the Settings preference (used by tests).
    // MARK: Pull request badges

    /// Last known pull request per worktree path; memory only.
    @Published private(set) var pullRequests: [String: PullRequestSummary] = [:]
    private var pullRequestChecked: [String: Date] = [:]
    private var pollingPullRequests = false
    /// Look up a few worktrees whose last check is older than five minutes.
    /// Failures (offline, signed out) keep the last known value.
    func pollPullRequests() async {
        guard githubEnabled, showPullRequestStatus, !pollingPullRequests else { return }
        pollingPullRequests = true; defer { pollingPullRequests = false }
        let worktrees = roots.filter { !isFolder($0) }.flatMap { visibleTrees($0) }.map { (path: $0.path, branch: $0.branch) }
        let now = Date()
        for path in PullRequestSummary.due(worktrees, checked: pullRequestChecked, now: now, interval: 300, limit: 3) {
            guard githubEnabled, showPullRequestStatus, let branch = worktrees.first(where: { $0.path == path })?.branch else { return }
            pullRequestChecked[path] = now
            let result = await Task.detached { () -> (summary: PullRequestSummary?, noPullRequest: Bool) in
                let output = (try? Shell.run("gh", ["pr", "view", "--json", PullRequestSummary.fields, "--", branch], at: path, allowFailure: true)) ?? ""
                if let summary = PullRequestSummary.parse(Data(output.utf8)) { return (summary, false) }
                return (nil, PullRequestSummary.isNoPullRequest(output))
            }.value
            if let summary = result.summary { if pullRequests[path] != summary { pullRequests[path] = summary } }
            else if result.noPullRequest, pullRequests[path] != nil { pullRequests.removeValue(forKey: path) }
        }
    }
    func forgetPullRequests() { pullRequests = [:]; pullRequestChecked = [:] }
    func create(_ branch: String, fetchFirst: Bool? = nil) async {
        guard let tree = selected, let root = root(for: tree), !isFolder(root) else { error = "Select a Git repository first."; return }
        guard fetchInProgress == nil else { error = "A fetch is already running. Wait for it or cancel it first."; return }
        busy = true; defer { busy = false }
        do {
            let ref = baseRef
            if fetchFirst ?? fetchBeforeCreate {
                let handle = ProcessHandle()
                fetchInProgress = branch; fetchHandle = handle
                defer { fetchInProgress = nil; fetchHandle = nil }
                do {
                    // Same stall limit as clone: give up below 1 KB/s for a minute.
                    let arguments = ["-C", root, "-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=60", "fetch", "--prune"]
                    _ = try await Task.detached { try Shell.run("/usr/bin/git", arguments, at: root, handle: handle) }.value
                } catch where handle.isCancelled {
                    showNotice("Fetch cancelled. No worktree was created."); return
                }
            }
            let created = try await Task.detached {
                try Git.open(branch: branch, at: root, baseRef: ref)
            }.value
            await reload()
            if let notice = created.notice { showNotice(notice) }
            if let problem = created.includeProblem { error = "The worktree was created, but copying the files named in .worktreeinclude stopped: \(problem)" }
            if let tree = trees[root]?.first(where: { $0.path == created.path }) { select(tree); runSetupScripts(for: root) }
        } catch { self.error = error.localizedDescription }
    }
    /// `ignored` are the ignored files the user agreed to delete with the checkout.
    func remove(_ tree: Worktree, deleteBranch: Bool = false, ignored: [String] = []) async {
        guard let root = root(for: tree), !removingWorktrees.contains(tree.path) else { return }
        guard !(saved.tabs[tree.path] ?? []).contains(where: { closingPaneTabs.contains($0.id) }) else {
            error = "Wait for this worktree's terminal closure to finish before removing it."; return
        }
        removingWorktrees.insert(tree.path); defer { removingWorktrees.remove(tree.path) }
        do {
            // Eligibility must be checked before stopping any running work.
            try await Task.detached { try Git.validateRemoval(tree, at: root, confirmed: ignored) }.value
            let panes = saved.tabs[tree.path]?.flatMap(\.panes) ?? []
            for pane in panes { try await endSession(pane.id) }
            // Recheck after teardown in case files changed during the await.
            try await Task.detached { try Git.remove(tree, at: root, confirmed: ignored) }.value
            for pane in panes { sessions.removeValue(forKey: pane.id) }
            saved.tabs.removeValue(forKey: tree.path); saved.activeTabs?.removeValue(forKey: tree.path)
            saved.pinned.remove(tree.path); saved.archived.remove(tree.path); saved.mutedAlerts?.remove(tree.path)
            saved.worktreeOrder?[root]?.removeAll { $0 == tree.path }; save()
            if deleteBranch && tree.branch != "detached HEAD" {
                do {
                    try await Task.detached { try Git.deleteMergedBranch(tree.branch, at: root) }.value
                    showNotice("Removed the worktree and deleted branch “\(tree.branch)”.")
                } catch {
                    self.error = "The worktree was removed, but branch “\(tree.branch)” was kept because it has commits that are not merged. To delete it anyway, run git branch -D \(Shell.quote(tree.branch)) in a terminal.\n\nDetails: \(error.localizedDescription)"
                }
            }
            await reload()
        } catch {
            // Keep cached ended/error sessions: recreating them can replay a transient command.
            self.error = error.localizedDescription
        }
    }
    /// Repository or folder awaiting "Remove from Stirro" confirmation.
    @Published var pendingRootRemoval: String?
    func requestRemoveRoot(_ root: String) { snapshotFocus(); pendingRootRemoval = root }
    /// Forget a repository or folder: end its panes' sessions, then drop its
    /// roots, tabs, pins, archives and repository-scoped scripts. Never touches
    /// files, branches or Git worktrees on disk.
    func removeRoot(_ root: String) async {
        guard saved.roots.contains(root) else { return }
        let paths = Set([root] + (trees[root] ?? []).map(\.path))
        guard paths.allSatisfy({ !removingWorktrees.contains($0) }),
              !paths.flatMap({ saved.tabs[$0] ?? [] }).contains(where: { closingPaneTabs.contains($0.id) }) else {
            error = "Wait for this repository's current terminal or worktree operation to finish."; return
        }
        removingWorktrees.formUnion(paths); defer { removingWorktrees.subtract(paths) }
        let panes = paths.flatMap { saved.tabs[$0] ?? [] }.flatMap(\.panes)
        do { for pane in panes { try await endSession(pane.id) } }
        catch { self.error = "Could not end this repository's terminal sessions: \(error.localizedDescription)"; return }
        for pane in panes { sessions.removeValue(forKey: pane.id) }
        saved.roots.removeAll { $0 == root }
        saved.collapsedRoots?.remove(root)
        saved.worktreeOrder?.removeValue(forKey: root)
        saved.scripts.removeAll { $0.root == root }
        for path in paths {
            saved.tabs.removeValue(forKey: path); saved.activeTabs?.removeValue(forKey: path)
            saved.pinned.remove(path); saved.archived.remove(path); saved.mutedAlerts?.remove(path)
        }
        if let current = selected?.path, paths.contains(current) { selected = nil; saved.selected = nil; status = ""; diff = ""; pullRequest = "" }
        trees.removeValue(forKey: root)
        diffStats = diffStats.filter { !paths.contains($0.key) }
        save()
        await reload()
    }
    func rename(_ tree: Worktree, branch: String) async {
        do { try await Task.detached { try Git.rename(branch, at: tree.path) }.value; await reload(); if let changed = trees.values.flatMap({ $0 }).first(where: { $0.path == tree.path }) { select(changed) } }
        catch { self.error = error.localizedDescription }
    }
    /// URL of the clone currently running, shown with a Cancel button.
    @Published private(set) var cloneInProgress: String?
    private var cloneHandle: ProcessHandle?
    func cancelClone() { cloneHandle?.cancel() }
    /// Why a clone URL is not accepted, or nil when it is (or still empty).
    nonisolated static func cloneURLProblem(_ url: String) -> String? { Git.cloneURLProblem(url) }
    func clone(_ url: String, to parent: URL) async {
        if url.isEmpty || Self.cloneURLProblem(url) != nil { error = Self.cloneURLProblem(url) ?? "Enter a Git URL."; return }
        guard cloneInProgress == nil else { error = "A clone is already running. Wait for it or cancel it first."; return }
        let handle = ProcessHandle()
        busy = true; cloneInProgress = url; cloneHandle = handle
        defer { busy = false; cloneInProgress = nil; cloneHandle = nil }
        let destination = parent.appendingPathComponent("stirro-clone-" + UUID().uuidString.prefix(8))
        do {
            // Abort an HTTP transfer that stays below 1 KB/s for a minute instead of waiting forever.
            let arguments = ["-c", "http.lowSpeedLimit=1000", "-c", "http.lowSpeedTime=60", "clone", "--", url, destination.path]
            _ = try await Task.detached { try Shell.run("git", arguments, at: parent.path, handle: handle) }.value
            await add(destination.path)
        } catch {
            if handle.isCancelled {
                // The destination name is unique to this clone, so removing a partial checkout is safe.
                if FileManager.default.fileExists(atPath: destination.path) { try? FileManager.default.removeItem(at: destination) }
                showNotice("Clone cancelled.")
            } else { self.error = error.localizedDescription }
        }
    }
    /// A `stirro://` action that changes the workspace or runs repository code.
    /// Any web page, document or app can open a `stirro://` URL, so these wait
    /// for explicit confirmation instead of running directly.
    enum PendingURLAction: Equatable {
        case open(path: String)
        case newWorktree(branch: String, worktreePath: String)
    }
    @Published var pendingURLAction: PendingURLAction?

    func handle(_ url: URL) { Task { await handleURL(url) } }
    func handleURL(_ url: URL) async {
        guard ["stirro", "grove"].contains(url.scheme), let parts = URLComponents(url: url, resolvingAgainstBaseURL: false) else { return }
        let values = Dictionary((parts.queryItems ?? []).map { ($0.name, $0.value ?? "") }, uniquingKeysWith: { _, last in last })
        await reload()
        while refreshing {
            do { try await Task.sleep(for: .milliseconds(25)) } catch { return }
        }
        if url.host != "open", let path = values["path"] {
            guard let tree = trees.values.flatMap({ $0 }).first(where: { $0.path == path }) else { error = "That worktree is not in this workspace."; return }
            select(tree)
        }
        switch url.host {
        case "open":
            guard let path = values["path"] else { return }
            let standardized = URL(fileURLWithPath: path).standardizedFileURL.path
            let candidates: Set<String> = [path, standardized]
            if let known = trees.values.flatMap({ $0 }).first(where: { candidates.contains($0.path) }) { select(known) }
            else if let root = roots.first(where: { candidates.contains($0) }) { await add(root) }
            else { snapshotFocus(); pendingURLAction = .open(path: standardized) }
        case "new-tab": addTab()
        case "split": if let path = selected?.path {
            let tabs = saved.tabs[path] ?? []
            if let tab = tabs.first(where: { $0.id == saved.activeTabs?[path] }) ?? tabs.last { split(tab: tab.id, vertical: values["direction"] == "vertical") }
        }
        case "new-worktree":
            guard let branch = values["branch"], let path = selected?.path else { return }
            snapshotFocus(); pendingURLAction = .newWorktree(branch: branch, worktreePath: path)
        case "select": break
        default: error = "Unknown Stirro URL action."
        }
    }
    /// Takes the action captured when the user confirmed: dismissing the alert
    /// clears `pendingURLAction` before this async work runs.
    func confirmURLAction(_ action: PendingURLAction?) async {
        guard let action else { return }
        pendingURLAction = nil
        switch action {
        case .open(let path): await add(path)
        case .newWorktree(let branch, let path):
            // The workspace may have changed while the confirmation was shown.
            guard let tree = trees.values.flatMap({ $0 }).first(where: { $0.path == path }) else { error = "That worktree is no longer in this workspace."; return }
            select(tree)
            await create(branch)
        }
    }
    func resetWorkspaceMetadata(deleteRecoveryCopy: Bool = false) {
        for session in sessions.values { session.detach() }
        sessions.removeAll(); saved = SavedWorkspace(); selected = nil; trees = [:]
        WorkspacePersistence.reset(deleteRecoveryCopy: deleteRecoveryCopy); workspaceStorageBlocked = false; save()
    }
    func endSession(_ id: UUID) async throws {
        let name = PersistentTerminal.sessionName(for: id)
        try await Task.detached { try PersistentTerminal.end(name: name) }.value
        if sessions[id] == nil, let record = saved.tabs.values.flatMap({ $0 }).flatMap({ $0.panes }).first(where: { $0.id == id }) {
            sessions[id] = Session(record)
        }
        sessions[id]?.end()
    }
    func endSessionsAndQuit() {
        let ids = saved.tabs.values.flatMap { $0 }.flatMap { $0.panes }.map(\.id)
        Task {
            do { for id in ids { try await endSession(id) }; NSApp.terminate(nil) }
            catch { self.error = "Some terminal sessions could not be ended: \(error.localizedDescription)" }
        }
    }
    func renameTab(_ id: UUID, name: String) {
        guard let path = selected?.path, let index = saved.tabs[path]?.firstIndex(where: { $0.id == id }), !name.isEmpty else { return }
        saved.tabs[path]![index].name = name; save()
    }
    func moveTab(_ id: UUID, offset: Int) {
        guard let path = selected?.path, let index = saved.tabs[path]?.firstIndex(where: { $0.id == id }), saved.tabs[path]!.indices.contains(index + offset) else { return }
        saved.tabs[path]!.swapAt(index, index + offset); save()
    }
    func terminal() { addTab() }
}

/// Lets the main actor cancel a command running on a detached task. A cancel
/// that arrives before the process starts terminates it as soon as it does.
final class ProcessHandle: @unchecked Sendable {
    private let lock = NSLock()
    private var process: Process?
    private var cancelled = false
    var isCancelled: Bool { lock.lock(); defer { lock.unlock() }; return cancelled }
    /// Returns false when the command was already cancelled.
    func attach(_ process: Process) -> Bool {
        lock.lock(); defer { lock.unlock() }
        self.process = process
        return !cancelled
    }
    func cancel() {
        lock.lock(); cancelled = true; let running = process; lock.unlock()
        guard let running, running.isRunning else { return }
        // Stop direct children first (e.g. git-remote-https): they share the
        // output pipe and would otherwise keep the read open after Git exits.
        let children = Process()
        children.executableURL = URL(fileURLWithPath: "/usr/bin/pkill")
        children.arguments = ["-TERM", "-P", String(running.processIdentifier)]
        children.standardOutput = FileHandle.nullDevice; children.standardError = FileHandle.nullDevice
        if (try? children.run()) != nil { children.waitUntilExit() }
        running.terminate()
    }
}

enum Shell {
    static func quote(_ value: String) -> String { "'" + value.replacingOccurrences(of: "'", with: "'\\''") + "'" }
    static func run(_ executable: String, _ args: [String], at path: String, allowFailure: Bool = false, handle: ProcessHandle? = nil) throws -> String {
        let process = Process(), pipe = Pipe()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/env")
        process.arguments = [executable] + args
        var env = ProcessInfo.processInfo.environment
        env["PATH"] = "/opt/homebrew/bin:/usr/local/bin:" + (env["PATH"] ?? "/usr/bin:/bin")
        env["GH_PROMPT_DISABLED"] = "1"
        env["GIT_TERMINAL_PROMPT"] = "0"
        process.environment = env; process.currentDirectoryURL = URL(fileURLWithPath: path)
        process.standardOutput = pipe; process.standardError = pipe; process.standardInput = FileHandle.nullDevice
        try process.run()
        if let handle, !handle.attach(process) { process.terminate() }
        let data = pipe.fileHandleForReading.readDataToEndOfFile(); process.waitUntilExit()
        let output = String(decoding: data, as: UTF8.self)
        guard allowFailure || process.terminationStatus == 0 else { throw CommandError(message: output) }; return output
    }
}

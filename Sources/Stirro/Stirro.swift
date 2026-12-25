import SwiftUI
import AppKit
import Combine
import UniformTypeIdentifiers

@main struct StirroApp: App {
    @StateObject private var workspace = Workspace()
    init() {
        // Before any setting is read. Development runs and tests have another bundle identifier and copy nothing.
        guard Bundle.main.bundleIdentifier == "local.stirro.workspace" else { return }
        WorkspacePersistence.copyOldPreferences(UserDefaults.standard.persistentDomain(forName: WorkspacePersistence.oldBundleIdentifier), to: .standard)
    }
    var body: some Scene {
        WindowGroup {
            ContentView().environmentObject(workspace)
                .frame(minWidth: 1000, minHeight: 640)
                .preferredColorScheme(workspace.appearance == "system" ? nil : workspace.appearance == "light" ? .light : .dark)
                .onOpenURL { workspace.handle($0) }
        }
        .windowStyle(.hiddenTitleBar)
        .commands {
            CommandGroup(after: .newItem) {
                Button("Command Palette…") { workspace.palette = true }.keyboardShortcut("k", modifiers: .command)
                Button("Command Palette… (⇧⌘P)") { workspace.palette = true }.keyboardShortcut("p", modifiers: [.command, .shift])
                Button("Add Repository…") { workspace.open() }.keyboardShortcut("o")
                Button("New Terminal Tab") { workspace.terminal() }.keyboardShortcut("t", modifiers: [.command, .shift])
            }
            CommandMenu("Scripts") {
                Button("Run Primary Script") { if let script = workspace.primaryScript { workspace.runScript(script) } }
                    .keyboardShortcut("r").disabled(workspace.primaryScript == nil || workspace.selected == nil)
                Button("Stop Primary Script") {
                    if let path = workspace.selected?.path, let script = workspace.primaryScript,
                       let tab = workspace.saved.tabs[path]?.first(where: { $0.scriptID == script.id }) {
                        Task { await workspace.stopScript(tab) }
                    }
                }.keyboardShortcut(".").disabled(workspace.primaryScript == nil || workspace.selected == nil)
            }
            CommandMenu("Workspace") {
                Button("Find in Terminal…") {
                    // Keyboard-first fallback: if no terminal holds focus, focus
                    // the selected worktree's terminal first, then open find.
                    let view = workspace.focusTerminalPane()
                    DispatchQueue.main.async {
                        guard view != nil || workspace.focusTerminalPane() != nil else { return }
                        let item = NSMenuItem(); item.tag = Int(NSFindPanelAction.showFindPanel.rawValue)
                        NSApp.sendAction(#selector(NSTextView.performFindPanelAction(_:)), to: nil, from: item)
                    }
                }.keyboardShortcut("f")
                Button("Close Pane / Tab") { workspace.closeFocused() }
                    .keyboardShortcut("w").disabled(workspace.selected == nil)
                Button("Split Left / Right") {
                    if let path = workspace.selected?.path, let active = workspace.activeTab(at: path) { workspace.split(tab: active.id, vertical: true) }
                }.keyboardShortcut("d").disabled(workspace.selected == nil)
                Button("Split Top / Bottom") {
                    if let path = workspace.selected?.path, let active = workspace.activeTab(at: path) { workspace.split(tab: active.id, vertical: false) }
                }.keyboardShortcut("d", modifiers: [.command, .shift]).disabled(workspace.selected == nil)
                Button("Next Tab") { workspace.cycleTab(offset: 1) }.keyboardShortcut("]", modifiers: [.command, .shift]).disabled(workspace.selected == nil)
                Button("Previous Tab") { workspace.cycleTab(offset: -1) }.keyboardShortcut("[", modifiers: [.command, .shift]).disabled(workspace.selected == nil)
                Divider()
                Button("Next Worktree Needing Attention") { workspace.jumpToNextAttention() }
                    .keyboardShortcut("a", modifiers: [.command, .shift])
                Divider()
                Button("New Worktree…") { workspace.snapshotFocus(); workspace.showCreateSheet = true }
                    .keyboardShortcut("n").disabled(workspace.selected == nil || workspace.busy)
                Button("Pin / Unpin Worktree") { if let tree = workspace.selected { workspace.pin(tree) } }
                    .disabled(workspace.selected == nil)
                Button("Move Worktree Up") { workspace.moveSelectedTree(offset: -1) }.disabled(workspace.selected == nil)
                Button("Move Worktree Down") { workspace.moveSelectedTree(offset: 1) }.disabled(workspace.selected == nil)
                Button("Archive / Unarchive Worktree") { if let tree = workspace.selected { workspace.archive(tree) } }
                    .keyboardShortcut(.delete, modifiers: [.command, .shift]).disabled(workspace.selected == nil)
                Button("Rename Branch…") { workspace.requestRenameSelected() }
                    .disabled(workspace.selected == nil)
                Button("Remove Worktree…", role: .destructive) {
                    if let tree = workspace.selected { workspace.requestRemove(tree) }
                }.keyboardShortcut(.delete, modifiers: [.command]).disabled(workspace.selected == nil)
                Button("Copy Worktree Path") { workspace.copyWorktreePath() }
                    .keyboardShortcut("c", modifiers: [.command, .control]).disabled(workspace.selected == nil)
                Button("Copy Branch Name") { workspace.copyBranchName() }
                    .keyboardShortcut("b", modifiers: [.command, .shift]).disabled(workspace.selected == nil)
                ForEach(1..<10, id: \.self) { index in
                    Button("Go to worktree \(index)") {
                        let trees = workspace.roots.flatMap { workspace.visibleTrees($0) }
                        if trees.indices.contains(index - 1) { workspace.select(trees[index - 1]) }
                    }.keyboardShortcut(KeyEquivalent(Character(String(index))), modifiers: .control)
                }
                Divider()
                Button("Quit and End Stirro Sessions…") {
                    let alert = NSAlert(); alert.messageText = "End all saved Stirro terminal sessions?"; alert.informativeText = "This stops processes running in those sessions. Regular Quit keeps persistent sessions alive."; alert.addButton(withTitle: "Cancel"); alert.addButton(withTitle: "End Sessions and Quit")
                    if alert.runModal() == .alertSecondButtonReturn { workspace.endSessionsAndQuit() }
                }
            }
        }
        Settings { SettingsView().environmentObject(workspace) }
            .windowResizability(.contentMinSize)
    }
}

/// Sidebar owns its search state: keeping the search field here means every
/// keystroke only re-evaluates the sidebar, not the whole content view with
/// every terminal pane's NSViewRepresentable update pass.
struct SidebarView: View {
    @EnvironmentObject var model: Workspace
    @ObservedObject private var profile = PerformanceProfileManager.shared
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Binding var renamedBranch: String
    @State private var search = ""
    @State private var searchCollapsedRoots = Set<String>()
    @State private var dragged: SidebarItem?
    @State private var dropTarget: SidebarItem?
    private var theme: AppTheme {
        AppTheme.resolved(tier: profile.effectiveTier, animationsEnabled: profile.animationsEnabled,
                          scheme: colorScheme, reduceTransparency: reduceTransparency, reduceMotion: reduceMotion)
    }
    private func visibleMatches(_ root: String) -> [Worktree] {
        model.visibleTrees(root).filter { search.isEmpty || $0.branch.localizedCaseInsensitiveContains(search) }
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack {
                Text("Stirro").font(.stirroTitleSm)
                Spacer()
            }.padding(.leading, 78).padding(.trailing, 16).frame(height: StirroMetrics.headerHeight)
            StirroDivider()
            VStack(alignment: .leading, spacing: 8) {
                TextField("Find a worktree…", text: $search).textFieldStyle(.roundedBorder).font(.stirroBodySm).accessibilityLabel("Search worktrees")
                    .overlay(alignment: .trailing) {
                        if !search.isEmpty {
                            Button { search = "" } label: {
                                Image(systemName: "xmark.circle.fill").frame(width: 24, height: 24).contentShape(Rectangle())
                            }.buttonStyle(.plain).foregroundStyle(StirroColor.onSurfaceVariant).help("Clear search").accessibilityLabel("Clear search")
                        }
                    }
                ScrollView {
                    VStack(alignment: .leading, spacing: 12) {
                        ForEach(model.roots, id: \.self) { root in
                            DisclosureGroup(isExpanded: Binding(
                                get: { search.isEmpty ? model.saved.collapsedRoots?.contains(root) != true : !searchCollapsedRoots.contains(root) },
                                set: { expanded in
                                    if search.isEmpty {
                                        var collapsed = model.saved.collapsedRoots ?? []
                                        if expanded { collapsed.remove(root) } else { collapsed.insert(root) }
                                        model.saved.collapsedRoots = collapsed; model.save()
                                    } else {
                                        if expanded { searchCollapsedRoots.remove(root) } else { searchCollapsedRoots.insert(root) }
                                    }
                                }
                            )) {
                                ForEach(visibleMatches(root)) { tree in
                                    WorktreeRow(tree: tree, isSelected: model.selected == tree)
                                        .contentShape(Rectangle())
                                        .onTapGesture { model.select(tree) }
                                        .focusable(interactions: .activate)
                                        .onKeyPress(keys: [.return, .space]) { _ in model.select(tree); return .handled }
                                        .accessibilityAddTraits(model.selected == tree ? [.isButton, .isSelected] : .isButton)
                                        .accessibilityAction { model.select(tree) }
                                        .sidebarDrag(.worktree(tree.path), enabled: search.isEmpty, dragged: $dragged)
                                        .sidebarDrop(SidebarDrop(model: model, root: root, tree: tree.path, dragged: $dragged, target: $dropTarget), enabled: search.isEmpty)
                                        .contextMenu {
                                            Button(model.saved.pinned.contains(tree.path) ? "Unpin" : "Pin") { model.pin(tree) }
                                            Button(model.saved.archived.contains(tree.path) ? "Unarchive" : "Archive") { model.archive(tree) }
                                            if model.notifyAwaitingInput {
                                                Button(model.isMuted(tree) ? "Unmute Notifications" : "Mute Notifications") { model.toggleMute(tree) }
                                            }
                                            if let link = model.pullRequests[tree.path]?.url, link.hasPrefix("https://"), let url = URL(string: link) {
                                                Button("Open Pull Request") { NSWorkspace.shared.open(url) }
                                            }
                                            moveButtons(previous: model.treeNeighbor(tree.path, in: root, offset: -1), next: model.treeNeighbor(tree.path, in: root, offset: 1)) { model.moveTree(tree.path, to: $0, in: root) }
                                            if model.saved.worktreeOrder?[root] != nil {
                                                Button("Reset Order") { withProfileAnimation { model.resetTreeOrder(root) } }
                                            }
                                            Button("Rename branch…") { renamedBranch = tree.branch; model.requestRename(tree) }
                                            Button("Remove worktree…", role: .destructive) { model.requestRemove(tree) }.disabled(tree.path == root || model.isFolder(root))
                                            Button("Reveal in Finder") { NSWorkspace.shared.selectFile(nil, inFileViewerRootedAtPath: tree.path) }
                                        }
                                }
                            } label: {
                                HStack(spacing: 8) {
                                    Text(URL(fileURLWithPath: root).lastPathComponent).font(.stirroTitleSm).lineLimit(1)
                                    Spacer(minLength: 0)
                                    Text("\(model.visibleTrees(root).count)").font(.stirroMonoSm).foregroundStyle(StirroColor.onSurfaceVariant)
                                }
                                .contentShape(Rectangle())
                                .contextMenu {
                                    moveButtons(previous: model.rootNeighbor(root, offset: -1), next: model.rootNeighbor(root, offset: 1)) { model.moveRoot(root, to: $0) }
                                    Button("Reveal in Finder") { NSWorkspace.shared.selectFile(nil, inFileViewerRootedAtPath: root) }
                                    Button("Remove from Stirro…", role: .destructive) { model.requestRemoveRoot(root) }
                                }
                                .sidebarDrag(.repository(root), enabled: search.isEmpty, dragged: $dragged)
                            }
                            .sidebarDrop(SidebarDrop(model: model, root: root, tree: nil, dragged: $dragged, target: $dropTarget), enabled: search.isEmpty)
                        }
                        if !search.isEmpty && !model.roots.contains(where: { !visibleMatches($0).isEmpty }) {
                            VStack(alignment: .leading, spacing: 8) {
                                Text("No worktrees match “\(search)”.").font(.caption).foregroundStyle(StirroColor.onSurfaceVariant)
                                Button("Clear search") { search = "" }.controlSize(.small)
                            }
                        }
                    }
                }
            }.padding(8).frame(maxHeight: .infinity)
            StirroDivider()
            VStack(alignment: .leading, spacing: 4) {
                SidebarFooterRow(title: "New worktree", symbol: "plus.circle", key: "⌘N") { model.snapshotFocus(); model.showCreateSheet = true }
                    .disabled(model.selected == nil || model.busy)
                SidebarFooterRow(title: "Add repository", symbol: "folder.badge.plus", key: "⌘O") { model.open() }
            }.padding(8)
        }.frame(width: StirroMetrics.sidebarWidth)
            .background(theme.material.map { AnyShapeStyle($0) } ?? AnyShapeStyle(theme.sidebarBackground))
            .environment(\.appTheme, theme)
            .onChange(of: search) { _, _ in searchCollapsedRoots.removeAll() }
    }
    /// The menu alternative to dragging.
    @ViewBuilder private func moveButtons(previous: String?, next: String?, move: @escaping (String) -> Void) -> some View {
        Button("Move Up") { if let previous { withProfileAnimation { move(previous) } } }.disabled(previous == nil || !search.isEmpty)
        Button("Move Down") { if let next { withProfileAnimation { move(next) } } }.disabled(next == nil || !search.isEmpty)
    }
}

// MARK: - Sidebar drag to reorder

private enum SidebarItem: Equatable { case repository(String), worktree(String) }

private extension UTType {
    /// Stirro's own type, so a row cannot be dropped on a terminal and nothing
    /// from another app lands here. Declared in package_app.py.
    static let stirroSidebarRow = UTType(exportedAs: "local.stirro.sidebar-row")
}

/// Drop handling for a repository section (`tree` nil) or one of its worktree
/// rows. A repository dragged over a row counts as over that row's section.
private struct SidebarDrop: DropDelegate {
    let model: Workspace
    let root: String
    let tree: String?
    @Binding var dragged: SidebarItem?
    @Binding var target: SidebarItem?
    var item: SidebarItem { tree.map { .worktree($0) } ?? .repository(root) }
    private var destination: SidebarItem? {
        switch dragged {
        case .repository(let path): return path == root ? nil : .repository(root)
        case .worktree(let path): return tree.flatMap { model.canMoveTree(path, to: $0, in: root) ? .worktree($0) : nil }
        case nil: return nil
        }
    }
    /// The dragged row lands below this one when it comes from above.
    var landsBelow: Bool {
        let order: [String], from: String
        switch dragged {
        case .repository(let path): order = model.roots; from = path
        case .worktree(let path): order = model.visibleTrees(root).map(\.path); from = path
        case nil: return false
        }
        guard let start = order.firstIndex(of: from), let end = order.firstIndex(of: tree ?? root) else { return false }
        return start < end
    }
    func validateDrop(info: DropInfo) -> Bool { destination != nil }
    func dropUpdated(info: DropInfo) -> DropProposal? {
        if target != destination { target = destination }
        return DropProposal(operation: destination == nil ? .forbidden : .move)
    }
    func dropExited(info: DropInfo) { target = nil }
    func performDrop(info: DropInfo) -> Bool {
        defer { dragged = nil; target = nil }
        guard let dragged, destination != nil else { return false }
        withProfileAnimation {
            switch dragged {
            case .repository(let path): model.moveRoot(path, to: root)
            case .worktree(let path): if let tree { model.moveTree(path, to: tree, in: root) }
            }
        }
        return true
    }
}

private extension View {
    @ViewBuilder func sidebarDrag(_ item: SidebarItem, enabled: Bool, dragged: Binding<SidebarItem?>) -> some View {
        if enabled {
            onDrag {
                dragged.wrappedValue = item
                let provider = NSItemProvider()
                provider.registerDataRepresentation(forTypeIdentifier: UTType.stirroSidebarRow.identifier, visibility: .ownProcess) { $0(Data(), nil); return nil }
                return provider
            }
        } else { self }
    }
    /// Accepts drops and shows a line on the edge where the dragged row would land.
    @ViewBuilder func sidebarDrop(_ drop: SidebarDrop, enabled: Bool) -> some View {
        if enabled {
            overlay(alignment: drop.target == drop.item && drop.landsBelow ? .bottom : .top) {
                if drop.target == drop.item { Capsule().fill(StirroColor.primary).frame(height: 2).allowsHitTesting(false) }
            }.onDrop(of: [.stirroSidebarRow], delegate: drop)
        } else { self }
    }
}

/// One-pixel separator in the design's outline colour.
struct StirroDivider: View {
    var vertical = false
    var body: some View {
        Rectangle().fill(StirroColor.outlineVariant)
            .frame(width: vertical ? 1 : nil, height: vertical ? nil : 1)
    }
}

/// Keyboard-shortcut chip. Set `onSurface` where it sits on a surface fill.
struct KeyChip: View {
    let text: String
    var onSurface = false
    var body: some View {
        Text(text).font(.stirroMonoSm).foregroundStyle(StirroColor.onSurfaceVariant)
            .padding(.horizontal, 6).padding(.vertical, 2)
            .background(onSurface ? StirroColor.surface : StirroColor.surfaceHigh, in: RoundedRectangle(cornerRadius: StirroRadius.xs))
    }
}

struct SidebarFooterRow: View {
    let title: String
    let symbol: String
    let key: String
    let action: () -> Void
    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Image(systemName: symbol).frame(width: 16)
                Text(title).font(.stirroLabelMd)
                Spacer()
                KeyChip(text: key)
            }.padding(.horizontal, 8).frame(height: 28).contentShape(Rectangle())
        }.buttonStyle(.plain)
    }
}

// MARK: - Shared dialog shape

/// Header, body and footer (on a raised surface) shared by Stirro's sheets.
struct StirroDialog<Content: View, Footer: View>: View {
    let title: String
    var subtitle: String?
    var icon: String?
    var iconColor: Color
    let width: CGFloat
    let content: Content
    let footer: Footer
    init(title: String, subtitle: String? = nil, icon: String? = nil, iconColor: Color = StirroColor.primary, width: CGFloat,
         @ViewBuilder content: () -> Content, @ViewBuilder footer: () -> Footer) {
        self.title = title; self.subtitle = subtitle; self.icon = icon; self.iconColor = iconColor; self.width = width
        self.content = content(); self.footer = footer()
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 12) {
                if let icon { Image(systemName: icon).font(.system(size: 18)).foregroundStyle(iconColor) }
                VStack(alignment: .leading, spacing: 2) {
                    Text(title).font(.stirroHeadlineMd)
                    if let subtitle { Text(subtitle).font(.stirroBodySm).foregroundStyle(StirroColor.onSurfaceVariant) }
                }
                Spacer(minLength: 0)
            }.padding(16)
            StirroDivider()
            VStack(alignment: .leading, spacing: 16) { content }
                .padding(16).frame(maxWidth: .infinity, alignment: .leading)
            StirroDivider()
            HStack { Spacer(); footer }.padding(.horizontal, 16).padding(.vertical, 12).background(StirroColor.surfaceHigh)
        }
        .frame(width: width).background(StirroColor.surfaceContainer)
        .presentationBackground(StirroColor.surfaceContainer)
    }
}

// MARK: - Main header

struct WorktreeHeader: View {
    @EnvironmentObject var model: Workspace
    @ObservedObject private var profile = PerformanceProfileManager.shared
    @Binding var reviewing: Bool
    @Binding var browsing: Bool
    private var attentionCount: Int {
        model.roots.flatMap { model.visibleTrees($0) }
            .filter { model.stableStatus(for: $0.path).attention != nil }.count
    }
    private var attentionTitle: String { attentionCount == 1 ? "1 worktree needs attention" : "\(attentionCount) worktrees need attention" }
    private var changeCount: Int { model.status.split(whereSeparator: \.isNewline).count }
    var body: some View {
        let attention = attentionCount
        HStack(spacing: 8) {
            if let tree = model.selected {
                HStack(spacing: 8) {
                    if let root = model.root(for: tree) {
                        Text(URL(fileURLWithPath: root).lastPathComponent).font(.stirroLabelMd).foregroundStyle(StirroColor.onSurfaceVariant).lineLimit(1)
                        Text("›").font(.stirroLabelMd).foregroundStyle(StirroColor.onSurfaceVariant)
                    }
                    Text(tree.branch).font(.stirroMonoMd.weight(.medium)).foregroundStyle(StirroColor.onSurface).lineLimit(1).truncationMode(.middle)
                }.contentShape(Rectangle()).help(tree.path)
            }
            Spacer(minLength: 8)
            if attention > 0 {
                Button { model.jumpToNextAttention() } label: {
                    HStack(spacing: 4) {
                        Image(systemName: "exclamationmark.triangle.fill").font(.stirroLabelSm)
                        Text("\(attention)").font(.stirroMonoSm)
                    }
                    .foregroundStyle(StirroColor.onAttentionContainer)
                    .padding(.horizontal, 10).padding(.vertical, 4)
                    .background(StirroColor.attentionContainer, in: Capsule())
                    .overlay(Capsule().strokeBorder(StirroColor.attention.opacity(0.3), lineWidth: 1))
                }.buttonStyle(.plain).fixedSize()
                    .help(attentionTitle + ": go to the next (⌘⇧A)").accessibilityLabel(attentionTitle + ", go to the next")
            }
            Button { model.snapshotFocus(); model.palette = true } label: {
                Image(systemName: "magnifyingglass").frame(width: 28, height: 28).contentShape(Rectangle())
            }.buttonStyle(.plain).foregroundStyle(StirroColor.onSurfaceVariant).help("Command palette (⌘K)").accessibilityLabel("Command palette")
            PerformanceButton(profile: profile, arrowEdge: .bottom).fixedSize()
            if let tree = model.selected {
                HStack(spacing: 0) {
                    segment("Terminal", icon: "terminal", help: "Terminal: show the terminals", count: 0, selected: !reviewing) { reviewing = false }
                    segment("Changes", icon: "pencil", help: "Changes: review the working tree's changes", count: changeCount, selected: reviewing) {
                        reviewing = true
                        Task { await model.reload(); await model.refreshChanges() }
                    }
                }
                .padding(2).background(StirroColor.surfaceHigh, in: Capsule()).fixedSize()
                Button { browsing.toggle() } label: {
                    Image(systemName: "sidebar.right").frame(width: 28, height: 28).contentShape(Rectangle())
                        .foregroundStyle(browsing ? StirroColor.onPrimaryContainer : StirroColor.onSurfaceVariant)
                        .background(browsing ? StirroColor.primaryContainer : Color.clear, in: RoundedRectangle(cornerRadius: StirroRadius.sm))
                }.buttonStyle(.plain).help("Browse files").accessibilityLabel("Browse files")
                Button { NSWorkspace.shared.selectFile(nil, inFileViewerRootedAtPath: tree.path) } label: {
                    Image(systemName: "folder").frame(width: 28, height: 28).contentShape(Rectangle())
                }.buttonStyle(.plain).foregroundStyle(StirroColor.onSurfaceVariant).help("Reveal in Finder").accessibilityLabel("Reveal in Finder")
                OpenMenu(path: tree.path).fixedSize()
            }
        }
        .padding(.horizontal, 16).frame(height: StirroMetrics.headerHeight)
        .background(StirroColor.surfaceContainer)
    }
    private func segment(_ title: String, icon: String, help: String, count: Int, selected: Bool, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 4) {
                Image(systemName: icon).frame(width: 18, height: 16)
                if count > 0 { Text("\(count)").font(.stirroMonoSm) }
            }
            .font(.stirroLabelMd)
            .foregroundStyle(selected ? StirroColor.onPrimaryContainer : StirroColor.onSurfaceVariant)
            .padding(.horizontal, 10).padding(.vertical, 4)
            .background(selected ? StirroColor.primaryContainer : Color.clear, in: Capsule())
            .contentShape(Capsule())
        }.buttonStyle(.plain).help(help)
            .accessibilityLabel(count > 0 ? "\(title), \(count)" : title).accessibilityAddTraits(selected ? .isSelected : [])
    }
}

struct ContentView: View {
    @EnvironmentObject var model: Workspace
    @Environment(\.colorScheme) private var colorScheme
    @State private var renamedBranch = ""
    @State private var branch = ""
    @State private var reviewing = false
    @State private var browsing = false
    /// Stable per-window identity so Workspace tracks each content view's
    /// Changes-pane visibility independently across windows.
    @State private var changesViewID = UUID()
    @Environment(\.accessibilityReduceTransparency) private var reduceTransparency
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @ObservedObject private var profile = PerformanceProfileManager.shared
    private var theme: AppTheme {
        AppTheme.resolved(tier: profile.effectiveTier, animationsEnabled: profile.animationsEnabled,
                          scheme: colorScheme, reduceTransparency: reduceTransparency, reduceMotion: reduceMotion)
    }
    /// "HEAD" alone does not say which branch a new worktree starts from; name the main checkout's.
    private var baseBranchSuffix: String {
        guard model.baseRef == "HEAD", let tree = model.selected, let root = model.root(for: tree),
              let branch = model.trees[root]?.first(where: { $0.path == root })?.branch, !branch.isEmpty else { return "" }
        return " (\(branch))"
    }
    private var urlActionTitle: String {
        switch model.pendingURLAction {
        case .open(let path): return "Add “\(URL(fileURLWithPath: path).lastPathComponent)” to Stirro?"
        case .newWorktree(let branch, _): return "Create worktree “\(branch)”?"
        case nil: return ""
        }
    }
    private var urlActionConfirm: String {
        if case .newWorktree = model.pendingURLAction { return "Create Worktree" }
        return "Add Folder"
    }
    private var urlActionMessage: String {
        switch model.pendingURLAction {
        case .open(let path):
            return "A link or the stirro command asked to add \(path). Stirro runs Git in added folders, and a repository can configure programs that Git runs. Only continue if you trust this folder."
        case .newWorktree(_, let path):
            return "A link or the stirro command asked to create a worktree from \(path). Creating a worktree runs the repository's Git hooks and your Setup scripts. Only continue if you expected this."
        case nil: return ""
        }
    }
    var body: some View {
        HStack(spacing: 0) {
            SidebarView(renamedBranch: $renamedBranch)
            StirroDivider(vertical: true)
            VStack(spacing: 0) {
                WorktreeHeader(reviewing: $reviewing, browsing: $browsing)
                StirroDivider()
                if let tree = model.selected {
                    if reviewing {
                        ChangesDiffView(statusText: model.status, diffText: model.diff, sinceBase: $model.changesSinceBase,
                                        onRefresh: { Task { model.resetDiffPolls(); await model.reload(); await model.refreshChanges() } })
                            .onChange(of: model.changesSinceBase) { Task { await model.refreshChanges() } }
                    } else { HSplitView { SessionTabs(path: tree.path).id(tree.path); if browsing { FileBrowser(root: tree.path).id(tree.path) } } }
                } else {
                    Spacer()
                    Image(systemName: "arrow.triangle.branch").font(.system(size: 56, weight: .ultraLight)).foregroundStyle(StirroColor.primary)
                    Text("Room to branch out.").font(.system(size: 20, weight: .semibold)).padding(.top, 12)
                    Text("One repository. Independent worktrees.\nA focused space for every coding task.").multilineTextAlignment(.center).foregroundStyle(StirroColor.onSurfaceVariant).padding(10)
                    Button("Add your first repository…") { model.open() }.buttonStyle(.borderedProminent).tint(StirroColor.primary).foregroundStyle(StirroColor.onPrimary).padding()
                    Spacer()
                    Text("STIRRO  /  A LOCAL CODING WORKSPACE").font(.stirroLabelSm).tracking(2).foregroundStyle(StirroColor.onSurfaceVariant).padding(30)
                }
            }.frame(maxWidth: .infinity, maxHeight: .infinity)
            .background(theme.material.map { AnyShapeStyle($0) } ?? AnyShapeStyle(theme.mainBackground))
        }
        .overlay(alignment: .bottom) {
            VStack(spacing: 0) {
                if let url = model.cloneInProgress {
                    CloneProgressBanner(title: "Cloning \(url)…") { model.cancelClone() }
                }
                if let branch = model.fetchInProgress {
                    CloneProgressBanner(title: "Fetching before creating “\(branch)”…") { model.cancelFetch() }
                }
                if let notice = model.transientNotice {
                    NoticeBanner(text: notice, style: .info) { model.transientNotice = nil }
                }
                if let background = model.backgroundError {
                    NoticeBanner(text: background, style: .warning) { model.backgroundError = nil }
                }
            }.padding(.bottom, 6)
        }
        .animation(theme.animationsEnabled ? .easeInOut(duration: 0.15) : nil, value: profile.effectiveTier)
        .environment(\.appTheme, theme)
        .tint(StirroColor.primary)
        .onReceive(NotificationCenter.default.publisher(for: NSWorkspace.didWakeNotification)) { _ in
            Task { await model.reload() }
        }
        .task {
            if let path = ProcessInfo.processInfo.environment["STIRRO_VERIFY_PATH"] {
                Task { @MainActor in
                    try? await Task.sleep(for: .seconds(3))
                    let info: [String: Any] = ["pid": ProcessInfo.processInfo.processIdentifier, "windows": NSApp.windows.map { ["id": $0.windowNumber, "title": $0.title] }]
                    if let data = try? JSONSerialization.data(withJSONObject: info, options: .prettyPrinted) { try? data.write(to: URL(fileURLWithPath: path + "/stirro-runtime.json")) }
                }
            }
            model.startStatusSampling()
            await model.reload()
            while !Task.isCancelled {
                do { try await Task.sleep(for: .seconds(PerformanceProfileManager.shared.statusPollInterval)) } catch { break }
                // In the background only the status sampling runs (no Git, no network).
                guard NSApp.isActive else { continue }
                await model.reload(); await model.refreshChanges(background: true); await model.pollDiffStats()
                // Network lookups run beside the local poll so they never delay it.
                Task { await model.pollPullRequests() }
            }
        }
        .sheet(isPresented: Binding(get: { model.pendingRename != nil }, set: { if !$0 { model.pendingRename = nil } }), onDismiss: { model.restoreFocus() }) {
            StirroDialog(title: "Rename branch", width: 360) {
                TextField("Branch name", text: $renamedBranch).textFieldStyle(.roundedBorder).font(.stirroMonoMd).accessibilityLabel("Branch name")
            } footer: {
                Button("Cancel") { model.pendingRename = nil }.keyboardShortcut(.cancelAction)
                Button("Rename") { if let tree = model.pendingRename { Task { await model.rename(tree, branch: renamedBranch) } }; model.pendingRename = nil }.keyboardShortcut(.defaultAction)
            }
            .onAppear { renamedBranch = model.pendingRename?.branch ?? "" }
        }
        .sheet(isPresented: Binding(get: { model.pendingRemove != nil }, set: { if !$0 { model.pendingRemove = nil } }), onDismiss: { model.restoreFocus() }) {
            RemoveWorktreeDialog(tree: model.pendingRemove) { model.pendingRemove = nil }
        }
        .sheet(isPresented: $model.palette, onDismiss: { model.restoreFocus() }) { PaletteView() }
        .sheet(isPresented: $model.showCreateSheet, onDismiss: { model.restoreFocus() }) {
            StirroDialog(title: "New worktree",
                        subtitle: "Repository: \(model.selected.flatMap { model.root(for: $0) }.map { URL(fileURLWithPath: $0).lastPathComponent } ?? "")",
                        width: 448) {
                VStack(alignment: .leading, spacing: 4) {
                    Text("Branch name").font(.stirroLabelMd)
                    TextField("feature/my-next-idea", text: $branch).textFieldStyle(.roundedBorder).font(.stirroMonoMd).accessibilityLabel("New branch name").onSubmit { create() }
                }
                Text("Creates a new branch from the configured base reference in a sibling .stirro-worktrees folder. A branch that already exists, here or on a remote, is opened instead. Your current files stay in place.").font(.stirroBodySm).foregroundStyle(StirroColor.onSurfaceVariant)
                Text("Base: \(model.baseRef)\(baseBranchSuffix)").font(.stirroMonoSm).foregroundStyle(StirroColor.onSurfaceVariant)
                if let problem = Git.branchNameProblem(branch) { Text(problem).font(.caption).foregroundStyle(StirroColor.error) }
                if model.busy { HStack(spacing: 8) { ProgressView().controlSize(.small); Text("Creating worktree…").font(.caption).foregroundStyle(StirroColor.onSurfaceVariant) } }
            } footer: {
                Button("Cancel") { model.showCreateSheet = false }.keyboardShortcut(.cancelAction)
                Button("Create worktree") { create() }.buttonStyle(.borderedProminent).tint(StirroColor.primary).foregroundStyle(StirroColor.onPrimary)
                    .disabled(branch.isEmpty || Git.branchNameProblem(branch) != nil || model.busy)
            }
        }
        .alert("Stirro needs your attention", isPresented: Binding(get: { model.error != nil }, set: { if !$0 { model.error = nil } })) { Button("OK") { model.error = nil } } message: { Text(ErrorExplainer.explain(model.error ?? "")) }
        .alert(urlActionTitle, isPresented: Binding(get: { model.pendingURLAction != nil }, set: { if !$0 { model.pendingURLAction = nil; model.restoreFocus() } })) {
            Button("Cancel", role: .cancel) { model.pendingURLAction = nil }
            Button(urlActionConfirm) { let action = model.pendingURLAction; Task { await model.confirmURLAction(action) } }
        } message: { Text(urlActionMessage) }
        .alert("Remove “\(model.pendingRootRemoval.map { URL(fileURLWithPath: $0).lastPathComponent } ?? "")” from Stirro?", isPresented: Binding(get: { model.pendingRootRemoval != nil }, set: { if !$0 { model.pendingRootRemoval = nil; model.restoreFocus() } })) {
            Button("Cancel", role: .cancel) { model.pendingRootRemoval = nil }
            Button("Remove from Stirro", role: .destructive) { let root = model.pendingRootRemoval; Task { if let root { await model.removeRoot(root) } } }
        } message: {
            Text("Its worktrees leave the sidebar, their terminal sessions end (stopping any running programs), and scripts saved only for it are removed. Files, branches and Git worktrees on disk are not touched.")
        }
        .onChange(of: model.error) { _, newValue in
            if newValue == nil { model.restoreFocus() }
        }
        .onChange(of: reviewing) { _, visible in
            // Let background poll ticks skip the full `git diff` while the
            // Changes pane is closed; refresh immediately when it opens.
            model.setChangesViewVisible(visible, id: changesViewID)
            if visible { Task { await model.refreshChanges() } }
        }
        .onDisappear {
            // A closed window's pane must stop counting as visible.
            model.setChangesViewVisible(false, id: changesViewID)
        }
        .task {
            // Verification only (scripts/perf.py): `show-changes` or `hide-changes` lines in
            // <STIRRO_VERIFY_PATH>/stirro-control switch the Changes view, as its header button does.
            // Once it shows a diff, stirro-changes-ready gets the diff's size in bytes.
            guard let path = ProcessInfo.processInfo.environment["STIRRO_VERIFY_PATH"] else { return }
            let control = URL(fileURLWithPath: path + "/stirro-control")
            var awaitingDiff = false
            while !Task.isCancelled {
                do { try await Task.sleep(for: .milliseconds(100)) } catch { return }
                if let text = try? String(contentsOf: control, encoding: .utf8) {
                    try? FileManager.default.removeItem(at: control)
                    for line in text.split(whereSeparator: \.isNewline) {
                        if line == "show-changes" { reviewing = true; awaitingDiff = true }
                        else if line == "hide-changes" { reviewing = false; awaitingDiff = false }
                    }
                }
                if awaitingDiff, reviewing, !model.diff.isEmpty {
                    awaitingDiff = false
                    try? String(model.diff.utf8.count).write(toFile: path + "/stirro-changes-ready", atomically: true, encoding: .utf8)
                }
            }
        }
    }
    private func create() {
        guard !branch.isEmpty, Git.branchNameProblem(branch) == nil, !model.busy else { return }
        let name = branch; model.showCreateSheet = false; branch = ""; Task { await model.create(name) }
    }
}


struct SessionTabs: View {
    @EnvironmentObject var model: Workspace
    let path: String
    @Environment(\.openSettings) private var openSettings
    @State private var renaming: TabRecord?
    @State private var tabName = ""
    var tabs: [TabRecord] { model.saved.tabs[path] ?? [] }
    var active: TabRecord? { tabs.first(where: { $0.id == model.saved.activeTabs?[path] }) ?? tabs.last }
    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                ScrollView(.horizontal, showsIndicators: false) {
                    HStack(spacing: 4) {
                        ForEach(tabs) { tab in
                            TabChip(tab: tab, isActive: active?.id == tab.id,
                                    select: { model.saved.activeTabs = model.saved.activeTabs ?? [:]; model.saved.activeTabs?[path] = tab.id; model.save() },
                                    close: { model.snapshotFocus(); model.pendingClose = Workspace.CloseRequest(path: path, tab: tab.id, pane: nil) })
                            .contextMenu {
                                Button("Rename…") { tabName = tab.name; renaming = tab }
                                Button("Move left") { model.moveTab(tab.id, offset: -1) }
                                Button("Move right") { model.moveTab(tab.id, offset: 1) }
                            }
                        }
                    }
                }
                Button { model.addTab() } label: {
                    HStack(spacing: 4) { Image(systemName: "plus"); KeyChip(text: "⇧⌘T") }
                        .foregroundStyle(StirroColor.onSurfaceVariant).contentShape(Rectangle())
                }.buttonStyle(.plain).help("New tab").accessibilityLabel("New tab")
                splitButton("rectangle.split.2x1", "Split left / right", vertical: true)
                splitButton("rectangle.split.1x2", "Split top / bottom", vertical: false)
                if let active, active.scriptID != nil {
                    Button("Stop") { Task { await model.stopScript(active) } }.help("End this script tab's processes")
                    Button("Restart") { Task { await model.restartScript(active) } }.help("Run the saved command again")
                }
                Menu("Scripts") {
                    ForEach(model.availableScripts) { script in
                        Button { model.runScript(script) } label: { Label(script.name, systemImage: script.icon).foregroundStyle(script.color) }
                    }
                    Button("Manage scripts…") { openSettings() }
                }
            }.font(.system(size: 11)).padding(.horizontal, 12).frame(height: StirroMetrics.tabBarHeight)
            .background(StirroColor.surfaceContainer)
            StirroDivider()
            if let active {
                if let layout = active.layout { splitView(layout, panes: active.panes) }
                else if active.vertical { HSplitView { ForEach(active.panes) { pane in paneView(pane).frame(minWidth: 180) } } }
                else { VSplitView { ForEach(active.panes) { pane in paneView(pane).frame(minHeight: 100) } } }
            } else {
                VStack(spacing: 12) {
                    Image(systemName: "terminal").font(.system(size: 32)).foregroundStyle(StirroColor.onSurfaceVariant).accessibilityHidden(true)
                    Text("No open terminals").font(.stirroTitleSm)
                    Button { model.addTab() } label: { HStack(spacing: 8) { Text("New terminal"); Text("⇧⌘T").font(.stirroMonoSm) } }
                        .buttonStyle(.borderedProminent).tint(StirroColor.primary).foregroundStyle(StirroColor.onPrimary)
                        .accessibilityLabel("New terminal")
                }.frame(maxWidth: .infinity, maxHeight: .infinity)
            }
        }
        .sheet(isPresented: Binding(get: { renaming != nil }, set: { if !$0 { renaming = nil } })) {
            StirroDialog(title: "Rename terminal tab", width: 360) {
                TextField("Tab name", text: $tabName).textFieldStyle(.roundedBorder).accessibilityLabel("Tab name")
            } footer: {
                Button("Cancel") { renaming = nil }.keyboardShortcut(.cancelAction)
                Button("Save") { if let renaming { model.renameTab(renaming.id, name: tabName) }; renaming = nil }.keyboardShortcut(.defaultAction)
            }
        }
        .alert(closingPane == nil ? "Close this tab?" : "Close this split?", isPresented: Binding(get: { model.pendingClose != nil }, set: { if !$0 { model.pendingClose = nil } })) {
            Button("Cancel", role: .cancel) { model.pendingClose = nil }
            Button(closingPane == nil ? "Close Tab" : "Close Split", role: .destructive) {
                if let request = model.pendingClose {
                    if let pane = request.pane { Task { await model.closePane(pane, in: request.tab, at: request.path) } }
                    else if let tab = tabs.first(where: { $0.id == request.tab }) { Task { await model.closeTab(tab, at: request.path) } }
                }
                model.pendingClose = nil
                model.restoreFocus()
            }
        } message: {
            Text(closingPane == nil ? "Closing a tab ends its terminal sessions and running commands. Regular Quit keeps persistent sessions alive." : "This ends the terminal session and running commands in this pane. Other panes stay open.")
        }
    }
    private var closingPane: UUID? { model.pendingClose?.pane }
    private func splitButton(_ symbol: String, _ label: String, vertical: Bool) -> some View {
        Button { if let active { model.split(tab: active.id, vertical: vertical) } } label: {
            Image(systemName: symbol).frame(width: 24, height: 24).contentShape(Rectangle())
        }.buttonStyle(.plain).foregroundStyle(StirroColor.onSurfaceVariant).help(label).accessibilityLabel(label)
    }
    func splitView(_ node: SplitNode, panes: [PaneRecord]) -> AnyView {
        switch node {
        case .pane(let id):
            // Key the leaf on the pane id: positional identity let SwiftUI
            // reuse the previous pane's NSViewRepresentable after a close or
            // split, driving the old pane's PTY view with the new session.
            // (AnyView stays: a recursive @ViewBuilder cannot return `some View`.)
            return AnyView(Group {
                if let record = panes.first(where: { $0.id == id }) {
                    paneView(record).frame(minWidth: 160, minHeight: 100).id(record.id)
                }
            })
        case .split(let vertical, let first, let second):
            if vertical { return AnyView(HSplitView { splitView(first, panes: panes); splitView(second, panes: panes) }) }
            return AnyView(VSplitView { splitView(first, panes: panes); splitView(second, panes: panes) })
        }
    }
    func paneView(_ record: PaneRecord) -> some View {
        TerminalPane(session: model.session(record), path: path, onClose: (active?.panes.count ?? 0) > 1 ? {
            if let active { model.snapshotFocus(); model.pendingClose = Workspace.CloseRequest(path: path, tab: active.id, pane: record.id) }
        } : nil, onRetry: active?.scriptID != nil ? {
            if let active { Task { await model.restartScript(active) } }
        } : nil)
    }
}

/// One tab in the tab bar: status dot, name and close button.
struct TabChip: View {
    @EnvironmentObject var model: Workspace
    let tab: TabRecord
    let isActive: Bool
    let select: () -> Void
    let close: () -> Void
    @State private var status = WorktreeStatus.starting
    var body: some View {
        HStack(spacing: 8) {
            Button(action: select) {
                HStack(spacing: 6) {
                    TabStatusDot(panes: tab.panes, status: $status)
                    Text(tab.name).font(.stirroLabelMd).lineLimit(1)
                }
            }.buttonStyle(.plain)
            Button(action: close) { Image(systemName: "xmark").font(.system(size: 9)) }
                .buttonStyle(.plain).frame(width: 18, height: 18).contentShape(Rectangle()).help("Close tab").accessibilityLabel("Close tab")
        }
        .foregroundStyle(isActive ? StirroColor.onSurface : StirroColor.onSurfaceVariant)
        .padding(.horizontal, 12).padding(.vertical, 4)
        .background(isActive ? StirroColor.surface : Color.clear, in: RoundedRectangle(cornerRadius: StirroRadius.sm))
        .overlay(RoundedRectangle(cornerRadius: StirroRadius.sm)
            .strokeBorder(isActive ? (status == .failed ? StirroColor.error.opacity(0.4) : StirroColor.outlineVariant) : Color.clear, lineWidth: 1))
    }
}

/// Rollup status of a tab's panes as a dot. Reads only sessions that already
/// exist (never `model.session(_:)`, which would create and launch one), so a
/// tab that was never opened shows Starting.
struct TabStatusDot: View {
    @EnvironmentObject var model: Workspace
    let panes: [PaneRecord]
    @Binding var status: WorktreeStatus
    private var existing: [Session] { panes.compactMap { model.sessions[$0.id] } }
    private func current() -> WorktreeStatus {
        WorktreeStatus.rollup(panes.map { pane in
            guard let session = model.sessions[pane.id] else { return .starting }
            return session.status
        })
    }
    var body: some View {
        Circle().fill(status.color).frame(width: 8, height: 8)
            .id(existing.count)  // resubscribe once a pane's session appears
            .accessibilityLabel(status.accessibilityLabel)
            .onAppear { status = current() }
            .onReceive(Publishers.MergeMany(existing.map(\.objectWillChange) + [model.objectWillChange]).receive(on: DispatchQueue.main)) { _ in
                let next = current()
                if next != status { status = next }
            }
    }
}

struct TerminalPane: View {
    @EnvironmentObject var model: Workspace
    @Environment(\.appTheme) private var theme
    @ObservedObject var session: Session
    let path: String
    var onClose: (() -> Void)? = nil
    /// Set for script tabs: reruns the saved command from the failure banner.
    var onRetry: (() -> Void)? = nil
    private var isFocused: Bool { model.focusedPaneID == session.id }
    private var barColor: Color { status == .failed ? StirroColor.error : isFocused ? StirroColor.primary : .clear }
    private var stateColor: Color {
        switch status {
        case .running: return StirroColor.success
        case .failed: return StirroColor.error
        default: return StirroColor.onSurfaceVariant
        }
    }
    var body: some View {
        VStack(spacing: 0) {
            HStack(spacing: 8) {
                Image(systemName: status.symbol)
                    .foregroundStyle(status.color)
                    .accessibilityLabel(status.accessibilityLabel)
                Text(session.title).font(.stirroMonoSm).lineLimit(1)
                    .foregroundStyle(isFocused ? StirroColor.onPrimaryContainer : StirroColor.onSurface)
                    .padding(.horizontal, 8).padding(.vertical, 2)
                    .background(isFocused ? StirroColor.primaryContainer : StirroColor.surfaceHigh, in: RoundedRectangle(cornerRadius: StirroRadius.xs))
                Spacer()
                Text(session.state).font(.stirroMonoSm).foregroundStyle(stateColor)
                Button("⌃C") { session.interrupt() }.buttonStyle(.plain).help("Send interrupt")
                if let onClose {
                    Button(action: onClose) { Image(systemName: "xmark") }
                        .buttonStyle(.plain).help("Close split").accessibilityLabel("Close split")
                }
            }.font(.system(size: 10)).padding(.horizontal, 8).padding(.vertical, 4).frame(height: 28)
            StirroDivider()
            if let title = WorktreeStatus.failureTitle(session.state) { failureBanner(title) }
            EmbeddedTerminal(session: session, path: path, fontName: model.fontName, fontSize: model.fontSize, persistent: model.usePersistentTerminals, background: theme.terminalBackground, steadyCursor: theme.steadyCursor)
        }
        .overlay(alignment: .top) { Rectangle().fill(barColor).frame(height: 2) }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(isFocused ? "Focused terminal: \(session.title)" : "Terminal: \(session.title)")
    }
    private func failureBanner(_ title: String) -> some View {
        let detail = session.state.hasPrefix("Launch failed")
            ? ErrorExplainer.explain(String(session.state.dropFirst("Launch failed: ".count)))
            : "The terminal process exited. Its output stays below."
        return HStack(alignment: .top, spacing: 12) {
            Image(systemName: "xmark.octagon.fill").font(.system(size: 18)).foregroundStyle(StirroColor.error)
            VStack(alignment: .leading, spacing: 8) {
                Text(title).font(.stirroTitleSm).foregroundStyle(StirroColor.onErrorContainer)
                Text(detail).font(.stirroBodySm).foregroundStyle(StirroColor.onErrorContainer)
                HStack(spacing: 8) {
                    if let onRetry { Button("Restart script", action: onRetry).buttonStyle(.borderedProminent).tint(StirroColor.primary).foregroundStyle(StirroColor.onPrimary) }
                    Button("New terminal tab") { model.addTab() }.buttonStyle(.bordered)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(16)
        .background(StirroColor.errorContainer, in: RoundedRectangle(cornerRadius: StirroRadius.lg))
        .overlay(RoundedRectangle(cornerRadius: StirroRadius.lg).strokeBorder(StirroColor.error.opacity(0.4), lineWidth: 1))
        .padding(12)
        .accessibilityElement(children: .contain)
        .onAppear { AccessibilityNotification.Announcement(title).post() }
    }
    private var status: WorktreeStatus { session.status }
}

// MARK: - Sidebar triage row

struct WorktreeRow: View {
    @EnvironmentObject var model: Workspace
    let tree: Worktree
    let isSelected: Bool
    var body: some View {
        let status = model.stableStatus(for: tree.path)
        let summary = model.diffStats[tree.path]
        let compact = model.compactSidebar
        let quiet = status == .idle || status == .ended
        HStack(spacing: 6) {
            Image(systemName: status.symbol)
                .foregroundStyle(status.color)
                .font(.system(size: 11))
                .accessibilityLabel(status.accessibilityLabel)
            Text(tree.branch)
                .font(.stirroMonoSm)
                .foregroundStyle(isSelected ? StirroColor.onPrimaryContainer : quiet ? StirroColor.onSurfaceVariant : StirroColor.onSurface)
                .lineLimit(1).truncationMode(.middle)
            if let summary, summary.dirty {
                Text(compact || !summary.hasLineCounts ? "•" : "+\(summary.additions) −\(summary.deletions)")
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(StirroColor.onSurfaceVariant)
            }
            if let summary, summary.ahead > 0 {
                Text("↑\(summary.ahead)")
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(StirroColor.onSurfaceVariant)
                    .help("Commits since the base")
                    .accessibilityLabel("\(summary.ahead) commit\(summary.ahead == 1 ? "" : "s") ahead of its base")
            }
            Spacer(minLength: 0)
            if status == .awaitingInput { chip("?", StirroColor.attentionContainer, StirroColor.onAttentionContainer) }
            if status == .finished { chip("done", StirroColor.success.opacity(0.18), StirroColor.success) }
            if status == .failed { chip("err", StirroColor.errorContainer, StirroColor.onErrorContainer) }
            if let pr = pullRequest { PullRequestBadge(summary: pr) }
            if model.saved.pinned.contains(tree.path) { Image(systemName: "pin.fill").font(.system(size: 11)).foregroundStyle(StirroColor.primary) }
        }
        .padding(.horizontal, 8).padding(.vertical, compact ? 4 : 8)
        .background(isSelected ? StirroColor.primaryContainer : Color.clear, in: RoundedRectangle(cornerRadius: StirroRadius.sm))
        .overlay(RoundedRectangle(cornerRadius: StirroRadius.sm).strokeBorder(isSelected ? StirroColor.primary.opacity(0.4) : Color.clear, lineWidth: 1))
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Worktree \(tree.branch), \(status.accessibilityLabel)\(summary?.dirty == true ? ", uncommitted changes" : "")\(pullRequest.map { ", " + $0.summary } ?? "")")
    }
    private func chip(_ text: String, _ fill: Color, _ ink: Color) -> some View {
        Text(text).font(.system(size: 11, weight: .semibold, design: .monospaced)).foregroundStyle(ink)
            .padding(.horizontal, 5).padding(.vertical, 1)
            .background(fill, in: RoundedRectangle(cornerRadius: StirroRadius.xs))
    }
    private var pullRequest: PullRequestSummary? {
        model.githubEnabled && model.showPullRequestStatus ? model.pullRequests[tree.path] : nil
    }
}

// MARK: - Performance button (an SF Symbol with a tooltip; trigger text lives in the popover only)

struct PerformanceButton: View {
    @ObservedObject var profile: PerformanceProfileManager
    var arrowEdge: Edge = .trailing
    @State private var showPopover = false
    private var title: String { "Performance profile: \(profile.effectiveTier == .efficient ? "Efficient" : "High Performance")" }
    var body: some View {
        Button {
            showPopover = true
        } label: {
            Image(systemName: profile.effectiveTier == .efficient ? "leaf.fill" : "bolt.fill")
                .frame(width: 28, height: 28).contentShape(Rectangle())
        }
        .buttonStyle(.plain).foregroundStyle(StirroColor.onSurfaceVariant)
        .help(title)
        .popover(isPresented: $showPopover, arrowEdge: arrowEdge) {
            PerformancePopover(profile: profile).frame(width: 300)
        }
        .accessibilityLabel(title)
    }
}

struct PerformancePopover: View {
    @ObservedObject var profile: PerformanceProfileManager
    @EnvironmentObject var model: Workspace
    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Performance").font(.headline)
            Picker("Mode", selection: $profile.profile) {
                ForEach(PerformanceProfile.allCases) { mode in Text(mode.label).tag(mode) }
            }.pickerStyle(.inline)
            .labelsHidden()
            Text("Efficient uses opaque surfaces and fewer visual effects. Auto adapts to Low Power Mode and sustained thermal pressure.").font(.caption).foregroundStyle(.secondary)
            if !profile.activeTriggers.isEmpty {
                Label(profile.activeTriggers.joined(separator: ", "), systemImage: "bolt.badge.clock")
                    .font(.caption).foregroundStyle(StirroColor.onSurfaceVariant)
            }
            Divider()
            // Metrics computed on open; never a continuously published loop.
            HStack {
                Text("Terminal panes").font(.caption).foregroundStyle(.secondary)
                Spacer()
                Text("\(model.saved.tabs.values.flatMap { $0 }.reduce(0) { $0 + $1.panes.count })").font(.caption.monospacedDigit())
            }
            HStack {
                Text("Visual tier").font(.caption).foregroundStyle(.secondary)
                Spacer()
                Text(profile.effectiveTier == .efficient ? "Efficient" : "High Performance").font(.caption)
            }
        }.padding(16)
    }
}

// MARK: - Shared banner strip (background errors + reattach notices; replaces, never stacks per-source)

struct NoticeBanner: View {
    enum Style { case info, warning }
    let text: String
    let style: Style
    let dismiss: () -> Void
    var body: some View {
        HStack(spacing: 8) {
            Image(systemName: style == .warning ? "exclamationmark.triangle.fill" : "checkmark.circle.fill")
                .foregroundStyle(style == .warning ? StirroColor.error : StirroColor.success)
            Text(text).font(.caption).lineLimit(2)
            Spacer()
            Button { dismiss() } label: { Image(systemName: "xmark").font(.system(size: 8)) }
                .buttonStyle(.plain).accessibilityLabel("Dismiss notice")
        }
        .padding(10)
        .background(StirroColor.surfaceHigh, in: RoundedRectangle(cornerRadius: StirroRadius.md))
        .overlay(RoundedRectangle(cornerRadius: StirroRadius.md).strokeBorder(StirroColor.outlineVariant, lineWidth: 1))
        .shadow(color: .black.opacity(0.15), radius: 4, y: 1)
        .padding(.horizontal, 16)
        .accessibilityElement(children: .combine)
    }
}

/// Visible while `git clone` runs, so a slow or stalled remote is never a
/// silent background task. Cancel terminates the clone process.
/// A long-running Git operation (clone, fetch) with a Cancel button.
struct CloneProgressBanner: View {
    let title: String
    let cancel: () -> Void
    var body: some View {
        HStack(spacing: 8) {
            ProgressView().controlSize(.small)
            Text(title).font(.caption).lineLimit(1).truncationMode(.middle)
            Spacer()
            Button("Cancel", action: cancel).controlSize(.small)
        }
        .padding(10)
        .background(StirroColor.surfaceHigh, in: RoundedRectangle(cornerRadius: StirroRadius.md))
        .overlay(RoundedRectangle(cornerRadius: StirroRadius.md).strokeBorder(StirroColor.outlineVariant, lineWidth: 1))
        .shadow(color: .black.opacity(0.15), radius: 4, y: 1)
        .padding(.horizontal, 16)
        .accessibilityElement(children: .contain)
        .accessibilityLabel(title)
    }
}

// MARK: - Risk-displayed remove dialog (sheet-hosted: ⌘Return confirm / Esc cancel work reliably here)

struct RemoveWorktreeDialog: View {
    @EnvironmentObject var model: Workspace
    let tree: Worktree?
    let dismiss: () -> Void
    @State private var unpushedCount: Int?
    @State private var deleteBranch = false
    /// Ignored files that go with the checkout; nil until they are read.
    @State private var ignored: [String]?
    /// "node_modules/, .env and 3 more", at most four names.
    private var ignoredNames: String {
        let names = ignored ?? []
        return names.prefix(4).joined(separator: ", ") + (names.count > 4 ? " and \(names.count - 4) more" : "")
    }
    private var hasBranch: Bool { tree.map { $0.branch != "detached HEAD" } ?? false }
    var body: some View {
        StirroDialog(title: "Remove worktree?", icon: "exclamationmark.triangle.fill", iconColor: StirroColor.error, width: 448) {
            Text(tree.map { "Remove worktree \"\(URL(fileURLWithPath: $0.path).lastPathComponent)\" (\($0.branch))?" } ?? "").font(.callout)
            if deleteBranch && hasBranch {
                Text("The checkout and the branch \(tree.map { "\"\($0.branch)\"" } ?? "") are deleted. If the branch has commits that are not merged, Git keeps it and Stirro tells you.").font(.caption).foregroundStyle(StirroColor.onSurfaceVariant)
            } else {
                Text("The checkout is deleted. The branch \(tree.map { "\"\($0.branch)\"" } ?? "and its commits") and its commits are kept.").font(.caption).foregroundStyle(StirroColor.onSurfaceVariant)
            }
            if (unpushedCount ?? 0) > 0 || runningPanes > 0 || ignored?.isEmpty == false {
                VStack(alignment: .leading, spacing: 6) {
                    if let unpushedCount, unpushedCount > 0 {
                        Label(deleteBranch ? "\(unpushedCount) unpushed commit\(unpushedCount == 1 ? "" : "s") — the branch will be kept because it is not merged." : "\(unpushedCount) unpushed commit\(unpushedCount == 1 ? "" : "s") — branch is kept, but not backed up remotely.", systemImage: "arrow.up.circle")
                            .font(.caption)
                    }
                    if runningPanes > 0 {
                        Label("\(runningPanes) pane\(runningPanes == 1 ? " has" : "s have") a running program — its session will be terminated.", systemImage: "bolt.fill")
                            .font(.caption)
                    }
                    if let ignored, !ignored.isEmpty {
                        Label("Files that Git ignores are deleted too: \(ignoredNames).", systemImage: "trash")
                            .font(.caption)
                            .help(ignored.prefix(40).joined(separator: "\n"))
                    }
                }
                .foregroundStyle(StirroColor.onErrorContainer)
                .padding(12).frame(maxWidth: .infinity, alignment: .leading)
                .background(StirroColor.errorContainer, in: RoundedRectangle(cornerRadius: StirroRadius.sm))
            }
            if hasBranch {
                Toggle("Also delete the branch if it is merged", isOn: $deleteBranch)
                    .font(.callout)
                    .help("Runs git branch -d after removing the worktree. A branch with unmerged commits is always kept.")
            }
            Text("Changed and new files block removal and are never deleted.").font(.caption2).foregroundStyle(StirroColor.onSurfaceVariant)
        } footer: {
            Button("Cancel", role: .cancel) { dismiss() }.keyboardShortcut(.cancelAction)
            Button("Remove Worktree", role: .destructive) {
                if let tree { let delete = deleteBranch && hasBranch; let shown = ignored ?? []; Task { await model.remove(tree, deleteBranch: delete, ignored: shown) } }
                dismiss()
            }.keyboardShortcut(.return, modifiers: .command).buttonStyle(.borderedProminent).tint(StirroColor.error).foregroundStyle(StirroColor.onError)
                .disabled(ignored == nil)
        }
        .task { await gatherRisks() }
    }
    private var runningPanes: Int {
        guard let tree else { return 0 }
        let panes = model.saved.tabs[tree.path]?.flatMap(\.panes) ?? []
        return panes.filter { WorktreeStatus.parse(model.session($0).state) == .running }.count
    }
    private func gatherRisks() async {
        guard let tree else { return }
        let path = tree.path
        ignored = await Task.detached { (try? Git.ignoredEntries(at: path)) ?? [] }.value
        unpushedCount = await Task.detached { () -> Int? in
            // Probe upstream first: rev-list @{u} fails on branches without an upstream.
            guard (try? Git.run(["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"], at: path)) != nil,
                  let log = try? Git.run(["rev-list", "--count", "@{u}..HEAD"], at: path) else { return nil }
            return Int(log.trimmingCharacters(in: .whitespacesAndNewlines))
        }.value
    }
}

// MARK: - PR badge (opt-in; colour and symbol say what needs the author)

struct PullRequestBadge: View {
    let summary: PullRequestSummary
    var body: some View {
        HStack(spacing: 2) {
            Image(systemName: symbol).font(.system(size: 8, weight: .bold))
            Text("#\(summary.number)")
        }
        .font(.system(size: 11, design: .monospaced))
        .padding(.horizontal, 5).padding(.vertical, 2)
        .background(color.opacity(0.15), in: Capsule())
        .foregroundStyle(color)
        .help(summary.summary)
        .accessibilityLabel(summary.summary)
    }
    private var symbol: String {
        switch summary.state {
        case .merged: return "arrow.triangle.merge"
        case .closed: return "xmark"
        case .open:
            if summary.checks == .failing { return "xmark" }
            if summary.needsAttention { return "exclamationmark" }
            if summary.checks == .pending { return "clock" }
            return summary.isDraft ? "pencil" : "checkmark"
        }
    }
    private var color: Color {
        switch summary.state {
        case .merged: return .purple
        case .closed: return StirroColor.onSurfaceVariant
        case .open:
            if summary.checks == .failing { return StirroColor.error }
            if summary.needsAttention { return StirroColor.attention }
            return summary.checks == .pending || summary.isDraft ? StirroColor.onSurfaceVariant : StirroColor.success
        }
    }
}

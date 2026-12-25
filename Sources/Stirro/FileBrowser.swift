import SwiftUI
import AppKit

struct FileBrowser: View {
    let root: String
    @State private var directory: String?
    @State private var files: [URL] = []
    @State private var error: String?
    /// File awaiting confirmation because opening it can run code.
    @State private var confirming: URL?
    /// Git status of changed files and the folders that contain them, by
    /// absolute path; empty outside a repository.
    @State private var status = StatusIndex()
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 4) {
                headerButton("arrow.up", "Parent folder") { directory = URL(fileURLWithPath: directory ?? root).deletingLastPathComponent().path; load() }
                    .disabled((directory ?? root) == root)
                Text(location).font(.stirroLabelMd).lineLimit(1).truncationMode(.head).help(directory ?? root)
                Spacer(minLength: 0)
                headerButton("arrow.clockwise", "Reload files") { load() }
            }.padding(.horizontal, 8).frame(height: StirroMetrics.tabBarHeight)
            StirroDivider()
            List(files, id: \.path) { file in
                Button {
                    if (try? file.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true { directory = file.path; load() }
                    else { open(file) }
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: (try? file.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) == true ? "folder" : "doc.text")
                            .foregroundStyle(StirroColor.onSurfaceVariant).frame(width: 16).accessibilityHidden(true)
                        Text(file.lastPathComponent).foregroundStyle(StirroColor.onSurface).lineLimit(1).truncationMode(.middle)
                        Spacer(minLength: 0)
                        if let marker = marker(for: file) {
                            Text(marker.symbol).font(.stirroMonoSm.weight(.semibold)).foregroundStyle(marker.color)
                                .help(marker.description).accessibilityLabel(marker.description)
                        }
                    }.font(.stirroBodySm).frame(height: 24).contentShape(Rectangle())
                }.buttonStyle(.plain).contextMenu { Button("Reveal in Finder") { NSWorkspace.shared.activateFileViewerSelecting([file]) } }
                .listRowSeparator(.hidden).listRowBackground(Color.clear)
                .listRowInsets(EdgeInsets(top: 0, leading: 8, bottom: 0, trailing: 8))
            }
            .listStyle(.plain).scrollContentBackground(.hidden).environment(\.defaultMinListRowHeight, 24)
            .overlay {
                if let error { Text(ErrorExplainer.explain(error)).font(.stirroBodySm).foregroundStyle(StirroColor.error).multilineTextAlignment(.center).padding().textSelection(.enabled) }
                else if files.isEmpty { Text("No visible files in this folder.").font(.stirroBodySm).foregroundStyle(StirroColor.onSurfaceVariant).multilineTextAlignment(.center).padding() }
            }
        }.background(StirroColor.surfaceContainer)
        .frame(minWidth: 180, idealWidth: 220, maxWidth: 300).task { load() }
        .confirmationDialog("Open “\(confirming?.lastPathComponent ?? "")”?", isPresented: Binding(get: { confirming != nil }, set: { if !$0 { confirming = nil } })) {
            Button("Open") { if let file = confirming { NSWorkspace.shared.open(file) }; confirming = nil }
            Button("Reveal in Finder") { if let file = confirming { NSWorkspace.shared.activateFileViewerSelecting([file]) }; confirming = nil }
            Button("Cancel", role: .cancel) { confirming = nil }
        } message: {
            Text("This file can run code on your Mac. Files checked out with Git are not checked by Gatekeeper. Only open it if you trust this repository.")
        }
    }
    /// The current folder from the worktree's own folder down, e.g. "stirro/Sources".
    private var location: String {
        let current = directory ?? root
        let name = URL(fileURLWithPath: root).lastPathComponent
        return current.hasPrefix(root + "/") ? name + current.dropFirst(root.count) : URL(fileURLWithPath: current).lastPathComponent
    }
    private func headerButton(_ symbol: String, _ label: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Image(systemName: symbol).font(.system(size: 11)).frame(width: 28, height: 28).contentShape(Rectangle())
        }.buttonStyle(.plain).foregroundStyle(StirroColor.onSurfaceVariant).help(label).accessibilityLabel(label)
    }
    /// Ordinary documents open directly; anything that can run code asks first.
    private func open(_ file: URL) {
        if Self.mayRunCode(file) { confirming = file } else { NSWorkspace.shared.open(file) }
    }
    /// Launchers, scripts, installers and executables. Git checkouts carry no
    /// quarantine attribute, so macOS would open these without a warning.
    static let codeExtensions: Set<String> = [
        "app", "command", "tool", "terminal", "sh", "bash", "zsh", "fish", "csh", "ksh",
        "py", "rb", "pl", "scpt", "scptd", "applescript", "workflow", "action",
        "shortcut", "pkg", "mpkg", "dmg", "jar", "webloc", "inetloc", "fileloc", "url",
        "prefpane", "saver", "plugin", "bundle", "kext", "osax", "qlgenerator", "mdimporter"
    ]
    static func mayRunCode(_ file: URL) -> Bool {
        if codeExtensions.contains(file.pathExtension.lowercased()) { return true }
        if (try? file.resourceValues(forKeys: [.isPackageKey]).isPackage) == true { return true }
        var isDirectory: ObjCBool = false
        guard FileManager.default.fileExists(atPath: file.path, isDirectory: &isDirectory), !isDirectory.boolValue else { return false }
        return FileManager.default.isExecutableFile(atPath: file.path)
    }
    struct Marker: Equatable { let symbol: String; let description: String; let color: Color }
    struct StatusIndex: Equatable {
        var files: [String: String] = [:]
        var folders: Set<String> = []
        /// `paths` are relative to `top`, the repository's top-level folder.
        init(top: String = "", paths: [String: String] = [:]) {
            for (relative, code) in paths {
                files[top + "/" + relative] = code
                var folder = URL(fileURLWithPath: top + "/" + relative).deletingLastPathComponent().path
                while folder.count > top.count, folders.insert(folder).inserted {
                    folder = URL(fileURLWithPath: folder).deletingLastPathComponent().path
                }
            }
        }
        /// Keys use Git's spelling (realpath, e.g. /private/var/…); the listing
        /// may use another (/var/…), so also try the listed path under the
        /// real path of `root`. Foundation's resolvingSymlinksInPath strips
        /// /private instead, so it cannot be used here.
        func lookup(_ file: URL, root: String) -> (code: String?, folder: Bool) {
            var candidates = [file.path]
            if file.path.hasPrefix(root + "/") {
                let real = Self.realPath(root)
                if real != root { candidates.append(real + file.path.dropFirst(root.count)) }
            }
            if let code = candidates.lazy.compactMap({ files[$0] }).first { return (code, false) }
            return (nil, candidates.contains { folders.contains($0) })
        }
        static func realPath(_ path: String) -> String {
            guard let resolved = realpath(path, nil) else { return path }
            defer { free(resolved) }
            return String(cString: resolved)
        }
    }
    /// Porcelain v1 `-z` output to relative path → two-letter status code.
    /// Renames and copies carry the original path as an extra field.
    nonisolated static func parseStatus(_ output: String) -> [String: String] { GitStatus.parse(output) }
    nonisolated static func marker(code: String) -> Marker {
        let (symbol, description) = GitStatus.marker(code: code)
        let color: Color
        switch symbol {
        case "!", "D": color = StirroColor.error
        case "U", "A": color = StirroColor.success
        case "R": color = StirroColor.primary
        default: color = StirroColor.attention
        }
        return Marker(symbol: symbol, description: description, color: color)
    }
    /// A file shows its own status; a folder shows a dot when anything inside it changed.
    func marker(for file: URL) -> Marker? {
        guard !status.files.isEmpty else { return nil }
        let found = status.lookup(file, root: root)
        if let code = found.code { return Self.marker(code: code) }
        return found.folder ? Marker(symbol: "•", description: "Contains changes", color: StirroColor.attention) : nil
    }
    func load() {
        let root = root
        Task {
            let index = await Task.detached { () -> StatusIndex in
                guard let top = try? Git.run(["rev-parse", "--show-toplevel"], at: root).trimmingCharacters(in: .whitespacesAndNewlines),
                      let output = try? Git.run(["status", "--porcelain=v1", "-z", "--untracked-files=all"], at: root) else { return StatusIndex() }
                return StatusIndex(top: top, paths: FileBrowser.parseStatus(output))
            }.value
            if index != status { status = index }
        }
        do {
            files = try FileManager.default.contentsOfDirectory(at: URL(fileURLWithPath: directory ?? root), includingPropertiesForKeys: [.isDirectoryKey], options: [.skipsHiddenFiles]).sorted { $0.lastPathComponent.localizedStandardCompare($1.lastPathComponent) == .orderedAscending }
            error = nil
        } catch { self.error = error.localizedDescription; files = [] }
    }
}

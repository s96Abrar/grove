import SwiftUI

// MARK: - GitHub-style changes view (unified / split, colored)

/// File-list sections of the Changes view.
enum ChangeGroup: Int, CaseIterable {
    case modified, added, deleted, renamed
    static func of(_ f: DiffFile) -> ChangeGroup { f.newFile ? .added : f.deletedFile ? .deleted : f.renamed ? .renamed : .modified }
    var title: String {
        switch self {
        case .modified: return "Modified"
        case .added: return "Added"
        case .deleted: return "Deleted"
        case .renamed: return "Renamed"
        }
    }
    var color: Color {
        switch self {
        case .modified: return StirroColor.attention
        case .added: return StirroColor.success
        case .deleted: return StirroColor.error
        case .renamed: return StirroColor.onSurfaceVariant
        }
    }
}

extension DiffFile {
    /// Large files start collapsed: lazy rows have estimated heights, so a
    /// long expanded file throws off scrolling to the files after it.
    var large: Bool { additions + deletions > 1_000 }
}

struct ChangesDiffView: View {
    let statusText: String
    let diffText: String
    /// Everything since the branch left its base, instead of since the last commit.
    @Binding var sinceBase: Bool
    let onRefresh: () -> Void
    @State private var split = false
    /// Files whose collapsed state differs from their default (`DiffFile.large`).
    @State private var toggled: Set<String> = []
    @State private var selectedFile: String?
    /// Bumped on each file-list click so re-clicking the selected file scrolls again.
    @State private var scrollRequest = 0
    /// Memoized parse: body evaluations (poll ticks, pane updates) must not
    /// re-parse the full diff text on the main thread; only a changed
    /// diffText triggers a re-parse. A heap cache avoids mutating @State
    /// during view update.
    private final class ParseCache {
        var key: String?
        var files: [DiffFile] = []
        var groups: [(group: ChangeGroup, files: [DiffFile])] = []
    }
    @State private var cache = ParseCache()
    private var files: [DiffFile] {
        if cache.key != diffText {
            cache.key = diffText
            cache.files = GitDiffParser.parse(diffText)
            cache.groups = ChangeGroup.allCases.compactMap { group in
                let members = cache.files.filter { ChangeGroup.of($0) == group }
                return members.isEmpty ? nil : (group, members)
            }
        }
        return cache.files
    }
    /// New files that the diff does not show (too large, or special files), from the status text.
    private func untracked(_ files: [DiffFile]) -> [String] {
        let shown = files.filter(\.newFile).map(\.path)
        return statusText.split(whereSeparator: \.isNewline).filter { $0.hasPrefix("??") }
            .map { GitDiffParser.decodedPath(String($0.dropFirst(3))) }
            .filter { entry in !shown.contains { $0 == entry || (entry.hasSuffix("/") && $0.hasPrefix(entry)) } }
    }
    private var summary: String {
        let total = statusText.split(whereSeparator: \.isNewline).count
        return total == 1 ? "1 uncommitted change" : "\(total) uncommitted changes"
    }
    var body: some View {
        let files = files
        let untracked = untracked(files)
        // Top, not the default center: the right side is short when there is no diff to scroll.
        HStack(alignment: .top, spacing: 0) {
            if !files.isEmpty || !untracked.isEmpty {
                fileList(files, untracked: untracked)
                StirroDivider(vertical: true)
            }
            VStack(spacing: 0) {
                HStack(spacing: 8) {
                    Text(statusText.isEmpty ? "Working tree is clean." : summary)
                        .font(.stirroMonoSm)
                        .foregroundStyle(StirroColor.onSurfaceVariant)
                        .lineLimit(1)
                    Spacer()
                    Picker("Changes to show", selection: $sinceBase) {
                        Text("Uncommitted").tag(false)
                        Text("Since base").tag(true)
                    }.pickerStyle(.segmented).labelsHidden().frame(width: 200)
                        .accessibilityLabel("Changes to show")
                        .help("Uncommitted: since the last commit. Since base: everything on this branch since it left its base. New files are included in both.")
                    Picker("Diff layout", selection: $split) {
                        Text("Unified").tag(false)
                        Text("Split").tag(true)
                    }.pickerStyle(.segmented).labelsHidden().frame(width: 170)
                        .accessibilityLabel("Diff layout")
                    Button("Refresh", action: onRefresh)
                }.padding(.horizontal, 16).padding(.vertical, 8)
                StirroDivider()
                if files.isEmpty {
                    VStack(alignment: .leading, spacing: 8) {
                        Text(diffText.isEmpty ? (untracked.isEmpty ? "No changes." : "The new files on the left are too large to show here. Open them in an editor instead.") : diffText)
                            .font(.stirroMonoMd)
                            .textSelection(.enabled)
                    }.frame(maxWidth: .infinity, alignment: .leading).padding(16)
                } else {
                    // Reader wraps only the diff pane: wrapping the file list too made scrollTo miss.
                    ScrollViewReader { proxy in
                        ScrollView {
                            LazyVStack(alignment: .leading, spacing: 16) {
                                ForEach(files) { file in
                                    DiffFileView(file: file, split: split,
                                                 collapsed: Binding(get: { toggled.contains(file.id) != file.large },
                                                                    set: { if $0 != file.large { toggled.insert(file.id) } else { toggled.remove(file.id) } }))
                                    .id(file.id)
                                }
                            }.padding(16)
                        }
                        .task(id: scrollRequest) {
                            guard scrollRequest > 0, let selectedFile else { return }
                            // shortcut: lazy rows above the target have estimated heights, so a jump
                            // can land short; repeating refines it but is not exact after long scrolls.
                            for _ in 0..<6 {
                                proxy.scrollTo(selectedFile, anchor: .top)
                                try? await Task.sleep(for: .milliseconds(40))
                            }
                        }
                    }
                }
            }.frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
        }.frame(maxHeight: .infinity, alignment: .top)
    }
    private func fileList(_ files: [DiffFile], untracked: [String]) -> some View {
        VStack(spacing: 0) {
            HStack {
                Text("\(files.count) changed files").font(.stirroTitleSm)
                Spacer()
                Text("+\(files.reduce(0) { $0 + $1.additions })").font(.stirroMonoSm).foregroundStyle(StirroColor.success)
                Text("−\(files.reduce(0) { $0 + $1.deletions })").font(.stirroMonoSm).foregroundStyle(StirroColor.error)
            }.padding(.horizontal, 16).padding(.vertical, 12)
            StirroDivider()
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    ForEach(cache.groups, id: \.group) { section in
                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Text(section.group.title.uppercased()).font(.stirroLabelSm).tracking(0.6).foregroundStyle(section.group.color)
                                Text("\(section.files.count)").font(.stirroMonoSm).foregroundStyle(StirroColor.onSurfaceVariant)
                            }.padding(.horizontal, 8)
                            ForEach(section.files) { file in
                                Button {
                                    selectedFile = file.id
                                    // Expand on jump, but leave large files as they are.
                                    if !file.large { toggled.remove(file.id) }
                                    scrollRequest += 1
                                } label: {
                                    HStack(spacing: 8) {
                                        Text(file.path).font(.stirroMonoSm).lineLimit(1).truncationMode(.middle)
                                            .foregroundStyle(selectedFile == file.id ? StirroColor.onPrimaryContainer : StirroColor.onSurface)
                                        Spacer(minLength: 0)
                                        Text("+\(file.additions) −\(file.deletions)").font(.stirroMonoSm).foregroundStyle(StirroColor.onSurfaceVariant)
                                    }
                                    .padding(.horizontal, 8).padding(.vertical, 4).contentShape(Rectangle())
                                    .background(selectedFile == file.id ? StirroColor.primaryContainer : Color.clear, in: RoundedRectangle(cornerRadius: StirroRadius.xs))
                                }.buttonStyle(.plain)
                                .accessibilityLabel("File \(file.path), \(file.additions) additions, \(file.deletions) deletions")
                            }
                        }
                    }
                    if !untracked.isEmpty {
                        VStack(alignment: .leading, spacing: 4) {
                            HStack {
                                Text("UNTRACKED").font(.stirroLabelSm).tracking(0.6).foregroundStyle(StirroColor.onSurfaceVariant)
                                Text("\(untracked.count)").font(.stirroMonoSm).foregroundStyle(StirroColor.onSurfaceVariant)
                            }.padding(.horizontal, 8)
                            ForEach(untracked, id: \.self) { path in
                                Text(path).font(.stirroMonoSm).lineLimit(1).truncationMode(.middle)
                                    .foregroundStyle(StirroColor.onSurfaceVariant)
                                    .padding(.horizontal, 8).padding(.vertical, 4)
                                    .accessibilityLabel("Untracked file \(path)")
                            }
                        }
                    }
                }.padding(8)
            }
        }.frame(width: 288).background(StirroColor.surfaceContainer)
    }
}

struct DiffFileView: View {
    let file: DiffFile
    let split: Bool
    @Binding var collapsed: Bool
    private var title: String {
        if file.renamed, let old = file.oldPath { return "\(old) → \(file.path)" }
        if file.deletedFile { return file.oldPath ?? file.path }
        return file.path
    }
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button { collapsed.toggle() } label: {
                HStack(spacing: 8) {
                    Image(systemName: collapsed ? "chevron.right" : "chevron.down").font(.system(size: 9, weight: .semibold)).foregroundStyle(StirroColor.onSurfaceVariant)
                    if file.newFile { Text("NEW").font(.system(size: 8, weight: .bold)).foregroundStyle(StirroColor.success) }
                    if file.deletedFile { Text("DELETED").font(.system(size: 8, weight: .bold)).foregroundStyle(StirroColor.error) }
                    if file.renamed { Text("RENAMED").font(.system(size: 8, weight: .bold)).foregroundStyle(StirroColor.onSurfaceVariant) }
                    if file.large { Text("LARGE").font(.system(size: 8, weight: .bold)).foregroundStyle(StirroColor.attention) }
                    if file.binary { Text("BINARY").font(.system(size: 8, weight: .bold)).foregroundStyle(StirroColor.onSurfaceVariant) }
                    Text(title)
                        .font(.stirroMonoMd)
                        .lineLimit(1).truncationMode(.middle)
                    Spacer()
                    Text("+\(file.additions)").font(.system(size: 11).monospacedDigit()).foregroundStyle(StirroColor.success)
                    Text("−\(file.deletions)").font(.system(size: 11).monospacedDigit()).foregroundStyle(StirroColor.error)
                }.padding(.horizontal, 12).padding(.vertical, 8).frame(maxWidth: .infinity).contentShape(Rectangle())
            }.buttonStyle(.plain)
            .background(StirroColor.surfaceHigh)
            .help(collapsed ? "Show changes" : "Hide changes")
            .accessibilityLabel("File \(title), \(file.additions) additions, \(file.deletions) deletions\(collapsed ? ", collapsed" : "")")
            .accessibilityHint(collapsed ? "Shows this file's changes" : "Hides this file's changes")
            if !collapsed {
                if file.binary {
                    Text("Binary file not shown.").font(.caption).foregroundStyle(StirroColor.onSurfaceVariant).padding(12)
                } else if file.hunks.isEmpty {
                    Text(file.metadata.isEmpty ? "No text changes." : file.metadata.joined(separator: "\n"))
                        .font(.stirroMonoSm).foregroundStyle(StirroColor.onSurfaceVariant).padding(12)
                } else {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        ForEach(file.hunks) { hunk in
                            if split { SplitHunkView(hunk: hunk) } else { UnifiedHunkView(hunk: hunk) }
                        }
                    }
                }
            }
        }
        .background(StirroColor.surfaceContainer)
        .clipShape(RoundedRectangle(cornerRadius: StirroRadius.lg))
        .overlay(RoundedRectangle(cornerRadius: StirroRadius.lg).strokeBorder(StirroColor.outlineVariant, lineWidth: 1))
        .textSelection(.enabled)
    }
}

// MARK: - Unified (merge) view

struct UnifiedHunkView: View {
    let hunk: DiffHunk
    var body: some View {
        LazyVStack(alignment: .leading, spacing: 0) {
            DiffRowBar(text: hunk.header, color: StirroColor.surfaceHigh)
            ForEach(hunk.lines) { line in
                UnifiedLineRow(line: line)
            }
        }
    }
}

struct UnifiedLineRow: View {
    let line: DiffLine
    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            Text(line.oldNumber.map(String.init) ?? "")
                .font(.stirroMonoSm).foregroundStyle(StirroColor.onSurfaceVariant)
                .frame(width: 48, alignment: .trailing).padding(.horizontal, 4)
            Text(line.newNumber.map(String.init) ?? "")
                .font(.stirroMonoSm).foregroundStyle(StirroColor.onSurfaceVariant)
                .frame(width: 48, alignment: .trailing).padding(.horizontal, 4)
            Text(prefix + line.text)
                .font(.stirroMonoMd)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.trailing, 8)
        }
        .foregroundStyle(textColor)
        .background(background)
        .overlay(alignment: .leading) {
            if line.kind == .addition || line.kind == .deletion {
                Rectangle().fill(line.kind == .addition ? StirroColor.success : StirroColor.error).frame(width: 2)
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityLabel(accessibilityText)
    }
    private var prefix: String {
        switch line.kind {
        case .addition: return "+ "
        case .deletion: return "- "
        case .hunkHeader, .meta: return ""
        case .context: return "  "
        }
    }
    private var textColor: Color {
        switch line.kind {
        case .hunkHeader: return StirroColor.onSurfaceVariant
        case .meta: return .secondary
        case .addition: return StirroColor.onDiffAdd
        case .deletion: return StirroColor.onDiffDel
        default: return .primary
        }
    }
    private var background: Color {
        switch line.kind {
        case .addition: return StirroColor.diffAdd
        case .deletion: return StirroColor.diffDel
        case .hunkHeader: return StirroColor.surfaceHigh
        default: return .clear
        }
    }
    private var accessibilityText: String {
        switch line.kind {
        case .addition: return "Added line \(line.newNumber ?? 0): \(line.text)"
        case .deletion: return "Removed line \(line.oldNumber ?? 0): \(line.text)"
        case .context: return "Line \(line.oldNumber ?? 0): \(line.text)"
        case .hunkHeader: return "Hunk: \(line.text)"
        case .meta: return line.text
        }
    }
}

func DiffRowBar(text: String, color: Color) -> some View {
    Text(text)
        .font(.stirroMonoSm)
        .foregroundStyle(StirroColor.onSurfaceVariant)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(4)
        .background(color)
}

// MARK: - Split (side-by-side) view

struct SplitHunkView: View {
    let hunk: DiffHunk
    private var rows: [SplitRow] { GitDiffParser.splitRows(hunk.lines) }
    var body: some View {
        LazyVStack(alignment: .leading, spacing: 0) {
            DiffRowBar(text: hunk.header, color: StirroColor.surfaceHigh)
            ForEach(rows) { row in
                if row.left?.kind == .hunkHeader || row.left?.kind == .meta {
                    DiffRowBar(text: row.left?.text ?? "", color: .clear)
                } else {
                    HStack(alignment: .top, spacing: 0) {
                        SplitCell(line: row.left, oldSide: true)
                        Rectangle().fill(StirroColor.outlineVariant).frame(width: 1)
                        SplitCell(line: row.right, oldSide: false)
                    }
                }
            }
        }
    }
}

struct SplitCell: View {
    let line: DiffLine?
    var oldSide = true
    var lineNumber: Int? { oldSide ? line?.oldNumber : line?.newNumber }
    var body: some View {
        HStack(alignment: .top, spacing: 0) {
            Text(lineNumber.map(String.init) ?? "")
                .font(.stirroMonoSm).foregroundStyle(StirroColor.onSurfaceVariant)
                .frame(width: 48, alignment: .trailing).padding(.horizontal, 4)
            Text(prefix + (line?.text ?? ""))
                .font(.stirroMonoMd)
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.trailing, 6)
        }
        .foregroundStyle(textColor)
        .background(background)
        .overlay(alignment: .leading) {
            if line?.kind == .addition || line?.kind == .deletion {
                Rectangle().fill(line?.kind == .addition ? StirroColor.success : StirroColor.error).frame(width: 2)
            }
        }
        .frame(minHeight: 20)
        .accessibilityElement(children: .combine)
        .accessibilityLabel(accessibilityText)
    }
    private var prefix: String {
        guard let line else { return "" }
        switch line.kind {
        case .addition: return "+ "
        case .deletion: return "- "
        default: return line.text.isEmpty ? "" : "  "
        }
    }
    private var textColor: Color {
        guard let line else { return .secondary }
        switch line.kind {
        case .hunkHeader: return StirroColor.onSurfaceVariant
        case .addition: return StirroColor.onDiffAdd
        case .deletion: return StirroColor.onDiffDel
        default: return .primary
        }
    }
    private var background: Color {
        guard let line else { return Color.primary.opacity(0.03) }
        switch line.kind {
        case .addition: return StirroColor.diffAdd
        case .deletion: return StirroColor.diffDel
        case .hunkHeader: return StirroColor.surfaceHigh
        default: return .clear
        }
    }
    private var accessibilityText: String {
        guard let line else { return "Empty" }
        switch line.kind {
        case .addition: return "Added line \(line.newNumber ?? 0): \(line.text)"
        case .deletion: return "Removed line \(line.oldNumber ?? 0): \(line.text)"
        default: return line.text
        }
    }
}

import SwiftUI

// MARK: - GitHub-style changes view (unified / split, colored)

struct ChangesDiffView: View {
    let statusText: String
    let diffText: String
    @State private var split = false
    @State private var collapsed: Set<String> = []
    /// Memoized parse: body evaluations (poll ticks, pane updates) must not
    /// re-parse the full diff text on the main thread; only a changed
    /// diffText triggers a re-parse. A heap cache avoids mutating @State
    /// during view update.
    private final class ParseCache {
        var key: String?
        var files: [DiffFile] = []
    }
    @State private var cache = ParseCache()
    private var files: [DiffFile] {
        if cache.key != diffText {
            cache.key = diffText
            cache.files = GitDiffParser.parse(diffText)
        }
        return cache.files
    }
    var body: some View {
        VStack(spacing: 0) {
            HStack {
                Text(statusText.isEmpty ? "Working tree is clean." : statusText)
                    .font(.system(size: 11, design: .monospaced))
                    .foregroundStyle(.secondary)
                    .lineLimit(2)
                Spacer()
                Picker("Diff layout", selection: $split) {
                    Text("Unified").tag(false)
                    Text("Split").tag(true)
                }.pickerStyle(.segmented).labelsHidden().frame(width: 170)
                    .accessibilityLabel("Diff layout")
            }.padding(.horizontal, 22).padding(.vertical, 10)
            Divider()
            if files.isEmpty {
                VStack(alignment: .leading, spacing: 8) {
                    Text(diffText.isEmpty ? "No tracked changes. Untracked files appear above; add them with Git to include them in the diff." : diffText)
                        .font(.system(size: 12, design: .monospaced))
                        .textSelection(.enabled)
                }.frame(maxWidth: .infinity, alignment: .leading).padding(22)
            } else {
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 18) {
                        ForEach(files) { file in
                            DiffFileView(file: file, split: split,
                                         collapsed: Binding(get: { collapsed.contains(file.id) },
                                                            set: { if $0 { collapsed.insert(file.id) } else { collapsed.remove(file.id) } }))
                        }
                    }.padding(22)
                }
            }
        }.frame(maxHeight: .infinity, alignment: .top)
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
                    Image(systemName: collapsed ? "chevron.right" : "chevron.down").font(.system(size: 9, weight: .semibold)).foregroundStyle(.secondary)
                    if file.newFile { Text("NEW").font(.system(size: 8, weight: .bold)).foregroundStyle(GroveColor.success) }
                    if file.deletedFile { Text("DELETED").font(.system(size: 8, weight: .bold)).foregroundStyle(GroveColor.error) }
                    if file.renamed { Text("RENAMED").font(.system(size: 8, weight: .bold)).foregroundStyle(GroveColor.onSurfaceVariant) }
                    if file.binary { Text("BINARY").font(.system(size: 8, weight: .bold)).foregroundStyle(.secondary) }
                    Text(title)
                        .font(.system(size: 12, design: .monospaced))
                        .lineLimit(1).truncationMode(.middle)
                    Spacer()
                    Text("+\(file.additions)").font(.system(size: 11).monospacedDigit()).foregroundStyle(GroveColor.success)
                    Text("−\(file.deletions)").font(.system(size: 11).monospacedDigit()).foregroundStyle(GroveColor.error)
                }
            }.buttonStyle(.plain)
            .padding(.horizontal, 10).padding(.vertical, 8)
            .background(Color.primary.opacity(0.05), in: RoundedRectangle(cornerRadius: 6))
            .help(collapsed ? "Show changes" : "Hide changes")
            .accessibilityLabel("File \(title), \(file.additions) additions, \(file.deletions) deletions\(collapsed ? ", collapsed" : "")")
            .accessibilityHint(collapsed ? "Shows this file's changes" : "Hides this file's changes")
            if !collapsed {
                if file.binary {
                    Text("Binary file not shown.").font(.caption).foregroundStyle(.secondary).padding(10)
                } else if file.hunks.isEmpty {
                    Text(file.metadata.isEmpty ? "No text changes." : file.metadata.joined(separator: "\n"))
                        .font(.system(.caption, design: .monospaced)).foregroundStyle(.secondary).padding(10)
                } else {
                    VStack(alignment: .leading, spacing: 0) {
                        ForEach(file.hunks) { hunk in
                            if split { SplitHunkView(hunk: hunk) } else { UnifiedHunkView(hunk: hunk) }
                        }
                    }
                    .overlay(RoundedRectangle(cornerRadius: 6).strokeBorder(GroveColor.outlineVariant))
                    .clipShape(RoundedRectangle(cornerRadius: 6))
                }
            }
        }.textSelection(.enabled)
    }
}

// MARK: - Unified (merge) view

struct UnifiedHunkView: View {
    let hunk: DiffHunk
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            DiffRowBar(text: hunk.header, color: GroveColor.surfaceHigh)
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
                .font(.system(size: 10, design: .monospaced)).foregroundStyle(.secondary)
                .frame(width: 42, alignment: .trailing).padding(.horizontal, 4)
            Text(line.newNumber.map(String.init) ?? "")
                .font(.system(size: 10, design: .monospaced)).foregroundStyle(.secondary)
                .frame(width: 42, alignment: .trailing).padding(.horizontal, 4)
            Text(prefix + line.text)
                .font(.system(size: 11, design: .monospaced))
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.trailing, 8)
        }
        .foregroundStyle(textColor)
        .background(background)
        .overlay(alignment: .leading) {
            if line.kind == .addition || line.kind == .deletion {
                Rectangle().fill(line.kind == .addition ? GroveColor.success : GroveColor.error).frame(width: 2)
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
        case .hunkHeader: return GroveColor.onSurfaceVariant
        case .meta: return .secondary
        case .addition: return GroveColor.onDiffAdd
        case .deletion: return GroveColor.onDiffDel
        default: return .primary
        }
    }
    private var background: Color {
        switch line.kind {
        case .addition: return GroveColor.diffAdd
        case .deletion: return GroveColor.diffDel
        case .hunkHeader: return GroveColor.surfaceHigh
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
        .font(.system(size: 11, design: .monospaced))
        .foregroundStyle(GroveColor.onSurfaceVariant)
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(4)
        .background(color)
}

// MARK: - Split (side-by-side) view

struct SplitHunkView: View {
    let hunk: DiffHunk
    private var rows: [SplitRow] { GitDiffParser.splitRows(hunk.lines) }
    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            DiffRowBar(text: hunk.header, color: GroveColor.surfaceHigh)
            ForEach(rows) { row in
                if row.left?.kind == .hunkHeader || row.left?.kind == .meta {
                    DiffRowBar(text: row.left?.text ?? "", color: .clear)
                } else {
                    HStack(alignment: .top, spacing: 0) {
                        SplitCell(line: row.left, oldSide: true)
                        Rectangle().fill(GroveColor.outlineVariant).frame(width: 1)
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
                .font(.system(size: 10, design: .monospaced)).foregroundStyle(.secondary)
                .frame(width: 40, alignment: .trailing).padding(.horizontal, 4)
            Text(prefix + (line?.text ?? ""))
                .font(.system(size: 11, design: .monospaced))
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.trailing, 6)
        }
        .foregroundStyle(textColor)
        .background(background)
        .overlay(alignment: .leading) {
            if line?.kind == .addition || line?.kind == .deletion {
                Rectangle().fill(line?.kind == .addition ? GroveColor.success : GroveColor.error).frame(width: 2)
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
        case .hunkHeader: return GroveColor.onSurfaceVariant
        case .addition: return GroveColor.onDiffAdd
        case .deletion: return GroveColor.onDiffDel
        default: return .primary
        }
    }
    private var background: Color {
        guard let line else { return Color.primary.opacity(0.03) }
        switch line.kind {
        case .addition: return GroveColor.diffAdd
        case .deletion: return GroveColor.diffDel
        case .hunkHeader: return GroveColor.surfaceHigh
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

import Foundation

// Parsing of `git diff` output for the Changes view. Foundation-only so the
// Linux app's port is checked against Checks/fixtures/diff.json.

enum DiffLineKind { case context, addition, deletion, hunkHeader, meta }

struct DiffLine: Identifiable {
    let id: Int
    let kind: DiffLineKind
    let text: String
    let oldNumber: Int?
    let newNumber: Int?
}

struct DiffHunk: Identifiable {
    let id: Int
    let header: String
    let lines: [DiffLine]
}

struct DiffFile: Identifiable {
    let id: String
    let path: String
    let oldPath: String?
    let binary: Bool
    let newFile: Bool
    let deletedFile: Bool
    let renamed: Bool
    let hunks: [DiffHunk]
    var metadata: [String] = []
    /// Precomputed at parse time so views never rescan every line during
    /// body evaluation.
    let additions: Int
    let deletions: Int
}

struct SplitRow: Identifiable {
    let id: Int
    let left: DiffLine?
    let right: DiffLine?
}

enum GitDiffParser {
    /// Git quotes control/non-ASCII UTF-8 bytes using C escapes.
    static func decodedPath(_ raw: String, stripPrefix: Bool = false) -> String {
        var path = raw
        if stripPrefix, let delimiter = path.firstIndex(of: "\t") { path = String(path[..<delimiter]) }
        if path.first == "\"", path.last == "\"" {
            let bytes = Array(path.dropFirst().dropLast().utf8)
            var output: [UInt8] = [], index = 0
            let escapes: [UInt8: UInt8] = [97: 7, 98: 8, 116: 9, 110: 10, 118: 11, 102: 12, 114: 13, 92: 92, 34: 34]
            while index < bytes.count {
                let byte = bytes[index]; index += 1
                guard byte == 92, index < bytes.count else { output.append(byte); continue }
                let next = bytes[index]
                if (48...55).contains(next) {
                    var value = 0, count = 0
                    while index < bytes.count, count < 3, (48...55).contains(bytes[index]) {
                        value = value * 8 + Int(bytes[index] - 48); index += 1; count += 1
                    }
                    output.append(UInt8(truncatingIfNeeded: value))
                } else { output.append(escapes[next] ?? next); index += 1 }
            }
            path = String(decoding: output, as: UTF8.self)
        }
        if stripPrefix && (path.hasPrefix("a/") || path.hasPrefix("b/")) { return String(path.dropFirst(2)) }
        return path
    }

    /// Quotes a path as Git does when it has control or non-ASCII bytes, quotes or backslashes (the inverse of `decodedPath`).
    private static func quotedPath(_ path: String) -> String {
        guard path.utf8.contains(where: { $0 < 0x20 || $0 >= 0x7f || $0 == 34 || $0 == 92 }) else { return path }
        var body = ""
        for byte in path.utf8 {
            switch byte {
            case 34, 92: body += "\\" + String(UnicodeScalar(byte))
            case 0x20...0x7e: body += String(UnicodeScalar(byte))
            default:
                let octal = String(byte, radix: 8)
                body += "\\" + String(repeating: "0", count: 3 - octal.count) + octal
            }
        }
        return "\"" + body + "\""
    }

    /// The `git diff` section of a file that is not in the index yet, and its number of lines.
    static func newFileSection(path: String, mode: String, content: Data) -> (text: String, lines: Int) {
        let old = quotedPath("a/" + path), new = quotedPath("b/" + path)
        let header = "diff --git \(old) \(new)\nnew file mode \(mode)\n"
        // Git's own rule: a NUL byte near the start means binary.
        if content.prefix(8_000).contains(0) { return (header + "Binary files /dev/null and \(new) differ\n", 0) }
        if content.isEmpty { return (header, 0) }
        // Split bytes, not characters: "\r\n" is one character in Swift.
        let ended = content.last == 10
        let lines = (ended ? content.dropLast() : content).split(separator: 10, omittingEmptySubsequences: false)
        let body = lines.map { "+" + String(decoding: $0, as: UTF8.self) }.joined(separator: "\n")
        return (header + "--- /dev/null\n+++ \(new)\n@@ -0,0 +1,\(lines.count) @@\n" + body + "\n" + (ended ? "" : "\\ No newline at end of file\n"), lines.count)
    }

    private static func headerPaths(_ header: String) -> (String, String) {
        let text = String(header.dropFirst("diff --git ".count))
        if text.first == "\"" {
            var escaped = false
            for index in text.indices.dropFirst() {
                let character = text[index]
                if character == "\"" && !escaped {
                    let after = text.index(after: index)
                    return (decodedPath(String(text[..<after]), stripPrefix: true),
                            decodedPath(text[after...].trimmingCharacters(in: .whitespaces), stripPrefix: true))
                }
                if character == "\\" { escaped.toggle() } else { escaped = false }
            }
        }
        // Spaces alone are not quoted by Git. Same-path headers can be resolved
        // by matching both halves; rename headers subsequently supply exact names.
        var search = text.startIndex
        var fallback: (String, String)?
        while search < text.endIndex, let boundary = text.range(of: " b/", range: search..<text.endIndex) {
            let pair = (decodedPath(String(text[..<boundary.lowerBound]), stripPrefix: true),
                        decodedPath(String(text[text.index(after: boundary.lowerBound)...]), stripPrefix: true))
            if pair.0 == pair.1 { return pair }
            if fallback == nil { fallback = pair }
            search = boundary.upperBound
        }
        if let boundary = text.range(of: " \"b/") {
            return (decodedPath(String(text[..<boundary.lowerBound]), stripPrefix: true),
                    decodedPath(String(text[text.index(after: boundary.lowerBound)...]), stripPrefix: true))
        }
        return fallback ?? ("", "")
    }

    static func parse(_ raw: String) -> [DiffFile] {
        guard raw.hasPrefix("diff --git") else { return [] }
        // Split bytes, not characters: "\r\n" is one character in Swift.
        let lines = raw.utf8.split(separator: 10, omittingEmptySubsequences: false).map { String(decoding: $0, as: UTF8.self) }
        var files: [DiffFile] = []
        var index = 0
        while index < lines.count {
            guard lines[index].hasPrefix("diff --git ") else { index += 1; continue }
            var (oldPath, path) = headerPaths(lines[index])
            var (binary, newFile, deletedFile, renamed) = (false, false, false, false)
            var hunks: [DiffHunk] = []
            var metadata: [String] = []
            var hunkHeader = ""
            var hunkLines: [DiffLine] = []
            var oldCounter = 0, newCounter = 0, lineID = 0
            var additions = 0, deletions = 0
            func flushHunk() {
                if !hunkLines.isEmpty || !hunkHeader.isEmpty {
                    hunks.append(DiffHunk(id: hunks.count, header: hunkHeader, lines: hunkLines))
                    hunkHeader = ""; hunkLines = []
                }
            }
            index += 1
            while index < lines.count {
                let l = lines[index]
                if l.hasPrefix("diff --git ") { break }
                if !hunkLines.isEmpty || !hunkHeader.isEmpty, l.hasPrefix(" ") || l.hasPrefix("+") || l.hasPrefix("-") || l.hasPrefix("\\") {
                    // Content line inside a hunk (checked first: '+', '-' can
                    // legitimately begin content, e.g. "+   +++ b/foo").
                    var oldNo: Int?; var newNo: Int?
                    let body = l.hasPrefix("\\") ? l : String(l.dropFirst())
                    switch l.first {
                    case " ": oldNo = oldCounter; newNo = newCounter; oldCounter += 1; newCounter += 1
                    case "+": newNo = newCounter; newCounter += 1
                    case "-": oldNo = oldCounter; oldCounter += 1
                    default: break
                    }
                    let kind: DiffLineKind = l.hasPrefix(" ") ? .context : (l.hasPrefix("+") ? .addition : (l.hasPrefix("-") ? .deletion : .meta))
                    if kind == .addition { additions += 1 } else if kind == .deletion { deletions += 1 }
                    hunkLines.append(DiffLine(id: lineID, kind: kind, text: body, oldNumber: oldNo, newNumber: newNo))
                    lineID += 1
                } else if l.hasPrefix("@@") {
                    flushHunk()
                    hunkHeader = l
                    let parts = l.split(separator: " ", maxSplits: 3)
                    if parts.count >= 3 {
                        let oldSpec = parts[1].dropFirst().split(separator: ",")
                        let newSpec = parts[2].dropFirst().split(separator: ",")
                        oldCounter = oldSpec.first.flatMap { Int($0) } ?? 0
                        newCounter = newSpec.first.flatMap { Int($0) } ?? 0
                    }
                } else if l.hasPrefix("old mode ") || l.hasPrefix("new mode ") { metadata.append(l) }
                else if l.hasPrefix("new file mode") { newFile = true }
                else if l.hasPrefix("deleted file mode") { deletedFile = true }
                else if l.hasPrefix("rename from ") { renamed = true; oldPath = decodedPath(String(l.dropFirst(12))) }
                else if l.hasPrefix("rename to ") { renamed = true; path = decodedPath(String(l.dropFirst(10))) }
                else if l.hasPrefix("Binary files") || l == "Git binary patch" { binary = true }
                else if l.hasPrefix("--- ") {
                    let p = String(l.dropFirst(4))
                    if p != "/dev/null" { oldPath = decodedPath(p, stripPrefix: true) }
                } else if l.hasPrefix("+++ ") {
                    let p = String(l.dropFirst(4))
                    if p != "/dev/null" { path = decodedPath(p, stripPrefix: true) }
                }
                index += 1
            }
            flushHunk()
            if path.isEmpty { path = oldPath.isEmpty ? "file-\(files.count)" : oldPath }
            files.append(DiffFile(id: path, path: path, oldPath: oldPath.isEmpty ? nil : oldPath,
                                  binary: binary, newFile: newFile, deletedFile: deletedFile,
                                  renamed: renamed, hunks: hunks, metadata: metadata,
                                  additions: additions, deletions: deletions))
        }
        return files
    }

    /// Pair deletions with the additions that follow them for the split view.
    static func splitRows(_ lines: [DiffLine]) -> [SplitRow] {
        var rows: [SplitRow] = []
        var pending: [DiffLine] = []
        var id = 0
        func push(_ left: DiffLine?, _ right: DiffLine?) { rows.append(SplitRow(id: id, left: left, right: right)); id += 1 }
        func drainPending() { for d in pending { push(d, nil) }; pending.removeAll() }
        for line in lines {
            switch line.kind {
            case .context:
                drainPending()
                push(line, line)
            case .deletion:
                pending.append(line)
            case .addition:
                if !pending.isEmpty { push(pending.removeFirst(), line) }
                else { push(nil, line) }
            case .hunkHeader, .meta:
                drainPending()
                push(line, line)
            }
        }
        drainPending()
        return rows
    }
}

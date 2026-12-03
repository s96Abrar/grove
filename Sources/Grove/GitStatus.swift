import Foundation

/// Git status codes for the file browser. Foundation-only so the Linux app's
/// port is checked against the same fixture (Checks/fixtures/file-status.json).
enum GitStatus {
    /// Porcelain v1 `-z` output to relative path → two-letter status code.
    /// Renames and copies carry the original path as an extra field.
    static func parse(_ output: String) -> [String: String] {
        var result: [String: String] = [:]
        var fields = output.split(separator: "\0", omittingEmptySubsequences: true).makeIterator()
        while let field = fields.next() {
            guard field.count > 3 else { continue }
            let code = String(field.prefix(2)), path = String(field.dropFirst(3))
            result[path] = code
            if code.contains("R") || code.contains("C") { _ = fields.next() }
        }
        return result
    }

    /// The marker symbol and its description for a two-letter code.
    static func marker(code: String) -> (symbol: String, description: String) {
        let conflicts: Set<String> = ["DD", "AU", "UD", "UA", "DU", "AA", "UU"]
        if conflicts.contains(code) { return ("!", "Merge conflict") }
        if code == "??" { return ("U", "Untracked") }
        if code.contains("R") { return ("R", "Renamed") }
        if code.contains("A") || code.contains("C") { return ("A", "Added") }
        if code.contains("D") { return ("D", "Deleted") }
        return ("M", "Modified")
    }
}

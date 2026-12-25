import Foundation

/// The command palette's fuzzy match. Shared with the Linux app through
/// Checks/fixtures/palette.json, so it stays Foundation-only.
enum PaletteSearch {
    /// Whether every character of `needle` appears in `haystack` in order, ignoring case.
    static func matches(_ needle: String, in haystack: String) -> Bool {
        var remaining = haystack.lowercased()[...]
        for character in needle.lowercased() {
            guard let index = remaining.firstIndex(of: character) else { return false }
            remaining = remaining[remaining.index(after: index)...]
        }
        return true
    }
}

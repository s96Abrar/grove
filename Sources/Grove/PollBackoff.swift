import Foundation

/// When to ask Git about each worktree again. A worktree with activity is checked at the base
/// interval; a quiet one twice as late each time, up to a limit. Times are in seconds.
struct PollBackoff {
    /// The longest time between two checks of a quiet worktree.
    static let maximumInterval = 60
    private var entries: [String: (checked: Int, interval: Int)] = [:]

    /// The paths to check at `now`, in order. `active` ones are due at the `base` interval. Paths that are gone are forgotten.
    mutating func due(_ paths: [String], active: Set<String>, now: Int, base: Int) -> [String] {
        let known = Set(paths)
        entries = entries.filter { known.contains($0.key) }
        return paths.filter { path in
            guard let entry = entries[path] else { return true }
            return now - entry.checked >= (active.contains(path) ? base : max(entry.interval, base))
        }
    }

    /// Records a check at `now`: a change, or activity, starts again at the base interval.
    mutating func record(_ path: String, busy: Bool, now: Int, base: Int) {
        var next = base
        if !busy, let entry = entries[path] { next = min(max(entry.interval, base) * 2, max(Self.maximumInterval, base)) }
        entries[path] = (now, next)
    }

    /// Checks everything the next time.
    mutating func reset() { entries = [:] }
}

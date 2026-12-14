import SwiftUI

/// Semantic agent/worktree status. Derived at runtime from `Session.state`
/// strings — never persisted (no workspace.v2 schema migration).
enum WorktreeStatus: Int {
    case awaitingInput = 0, failed = 1, completed = 2, running = 3, idle = 4, ended = 5, starting = 6

    /// Triage precedence per council review: failed first (needs action),
    /// then awaiting input, then completed (ready for review), then running.
    var sortRank: Int {
        switch self {
        case .failed: return 0
        case .awaitingInput: return 1
        case .completed: return 2
        case .running: return 3
        case .idle, .ended, .starting: return 4
        }
    }

    /// The most attention-worthy status of a set (by `sortRank`); `.idle` when empty.
    static func rollup(_ statuses: [WorktreeStatus]) -> WorktreeStatus {
        statuses.min { $0.sortRank < $1.sortRank } ?? .idle
    }

    var symbol: String {
        switch self {
        case .awaitingInput: return "questionmark.circle.fill"
        case .failed: return "exclamationmark.triangle.fill"
        case .completed: return "checkmark.circle.fill"
        case .running: return "bolt.fill"
        case .idle: return "circle"
        case .ended: return "moon.fill"
        case .starting: return "circle.dotted"
        }
    }

    var color: Color {
        switch self {
        case .awaitingInput: return GroveColor.attention
        case .failed: return GroveColor.error
        case .completed: return GroveColor.success
        case .running: return GroveColor.primary
        case .idle: return GroveColor.onSurfaceVariant
        case .ended: return GroveColor.onSurfaceVariant
        case .starting: return GroveColor.onSurfaceVariant
        }
    }

    var accessibilityLabel: String {
        switch self {
        case .awaitingInput: return "Awaiting input"
        case .failed: return "Failed"
        case .completed: return "Completed, ready for review"
        case .running: return "Running"
        case .idle: return "Idle"
        case .ended: return "Ended"
        case .starting: return "Starting"
        }
    }

    /// Headline for the inline error banner; nil unless `state` is a failure.
    static func failureTitle(_ state: String) -> String? {
        guard parse(state) == .failed else { return nil }
        if state.hasPrefix("Launch failed") { return "Terminal failed to start" }
        if state == "Exited signal" { return "Session ended by a signal" }
        return "Session ended with exit code \(state.dropFirst("Exited ".count))"
    }

    /// Exhaustive mapping of every `Session.state` string value.
    /// Inventory: "Starting", "Shell", bare "Exited", "Ended",
    /// "Exited N", "Exited signal", "Launch failed: …", "Program active",
    /// "Awaiting input" (a program reported OSC 7501 `blocked`).
    static func parse(_ state: String) -> WorktreeStatus {
        if state == "Starting" { return .starting }
        if state == "Shell" { return .idle }
        if state == "Ended" { return .ended }
        if state == "Program active" { return .running }
        if state == "Awaiting input" { return .awaitingInput }
        if state.hasPrefix("Launch failed") { return .failed }
        if state == "Exited" { return .idle }
        if state.hasPrefix("Exited ") {
            let code = state.dropFirst("Exited ".count)
            if code == "signal" { return .failed }
            if let value = Int(code) { return value == 0 ? .completed : .failed }
            return .failed
        }
        return .idle
    }
}

struct DiffSummary: Equatable {
    var dirty: Bool
    var additions: Int
    var deletions: Int
    var hasLineCounts = true
}

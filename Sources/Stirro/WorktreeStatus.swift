import SwiftUI

/// Semantic agent/worktree status. Derived at runtime from `Session.state`
/// strings — never persisted (no workspace.v2 schema migration).
enum WorktreeStatus: Int {
    case awaitingInput = 0, failed = 1, completed = 2, running = 3, idle = 4, ended = 5, starting = 6, finished = 7

    /// Triage precedence per council review: failed first (needs action),
    /// then awaiting input, then finished or completed (ready for review), then running.
    var sortRank: Int {
        switch self {
        case .failed: return 0
        case .awaitingInput: return 1
        case .completed, .finished: return 2
        case .running: return 3
        case .idle, .ended, .starting: return 4
        }
    }

    /// Why a worktree with this status needs the user, or nil when it does not.
    var attention: AttentionKind? {
        switch self {
        case .awaitingInput: return .answer
        case .finished: return .finished
        case .failed: return .failed
        default: return nil
        }
    }

    /// The status of one terminal: its state, and what its screen shows while it is live.
    static func of(state: String, prompt: Bool, working: Bool, finished: Bool) -> WorktreeStatus {
        let parsed = parse(state)
        guard state == "Shell" || state == "Program active" else { return parsed }
        return prompt ? .awaitingInput : working ? .running : finished ? .finished : parsed
    }

    /// The most attention-worthy status of a set (by `sortRank`); `.idle` when empty.
    static func rollup(_ statuses: [WorktreeStatus]) -> WorktreeStatus {
        statuses.min { $0.sortRank < $1.sortRank } ?? .idle
    }

    var symbol: String {
        switch self {
        case .awaitingInput: return "questionmark.circle.fill"
        case .failed: return "exclamationmark.triangle.fill"
        case .completed, .finished: return "checkmark.circle.fill"
        case .running: return "bolt.fill"
        case .idle: return "circle"
        case .ended: return "moon.fill"
        case .starting: return "circle.dotted"
        }
    }

    var color: Color {
        switch self {
        case .awaitingInput: return StirroColor.attention
        case .failed: return StirroColor.error
        case .completed, .finished: return StirroColor.success
        case .running: return StirroColor.primary
        case .idle: return StirroColor.onSurfaceVariant
        case .ended: return StirroColor.onSurfaceVariant
        case .starting: return StirroColor.onSurfaceVariant
        }
    }

    var accessibilityLabel: String {
        switch self {
        case .awaitingInput: return "Awaiting input"
        case .failed: return "Failed"
        case .completed: return "Completed, ready for review"
        case .finished: return "Finished, your turn"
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

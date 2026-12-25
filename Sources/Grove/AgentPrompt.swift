import Foundation

/// Recognises a terminal program that is waiting for the user, from the text
/// at the bottom of its screen: permission questions from coding agents,
/// yes/no confirmations and "press Enter" pauses. Pure text matching on rows
/// the caller copies from the visible screen; nothing is stored or sent.
enum AgentPrompt {
    /// How many bottom rows of the screen callers should pass in.
    static let rowsToScan = 12

    /// The rows a prompt scan reads: up to `count` rows ending at the last row
    /// that has text, so blank rows below the cursor (a fresh tab with a
    /// prompt at its top) do not push the prompt out of the window.
    static func scanWindow(_ rows: [String], count: Int = rowsToScan) -> [String] {
        guard let last = rows.lastIndex(where: { !$0.trimmingCharacters(in: .whitespaces).isEmpty }) else { return [] }
        return Array(rows[max(0, last + 1 - count)...last])
    }

    /// `rows` are visible screen rows, top to bottom.
    static func awaitsInput(_ rows: [String]) -> Bool {
        let lines = rows.map(normalize).filter { !$0.isEmpty }
        guard let last = lines.last else { return false }
        let tail = lines.suffix(8)
        // Agents show an interrupt hint while they are still working.
        if tail.contains(where: isBusy) { return false }
        if isSecretPrompt(last) || agentAsks(rows) { return true }
        // A shell prompt below the text means the program already finished.
        if !isPrompt(last) && looksLikeShellPrompt(last) { return false }
        return tail.contains(where: isPrompt)
    }

    /// Trim whitespace and the box-drawing borders agents draw around dialogs.
    static func normalize(_ row: String) -> String {
        row.trimmingCharacters(in: CharacterSet.whitespaces.union(CharacterSet(charactersIn: "│┃║|╭╮╰╯┌┐└┘─━═▌▐\u{00A0}")))
    }

    /// Whether an agent on these rows says it is working (it offers a key to interrupt it).
    static func isWorking(_ rows: [String]) -> Bool { rows.contains(where: isBusy) }

    static func isBusy(_ line: String) -> Bool {
        let lower = line.lowercased()
        // "(esc to cancel, 12s)" is Gemini working; "Esc to cancel" alone is how a dialog is closed.
        return ["esc to interrupt", "ctrl+c to interrupt", "ctrl-c to interrupt", "esc interrupt", "ctrl+c to stop", "(esc to cancel, "].contains { lower.contains($0) }
    }

    /// The last line asks for a password, a passphrase, a login name or a host key confirmation.
    static func isSecretPrompt(_ line: String) -> Bool {
        line.lowercased().range(of: #"^(\[sudo\] )?(password|passphrase|enter passphrase|enter password|username|verification code)\b[^:]*(:|: )$|^(username|password) for '.+':$|^\S+'s password:$|^\[sudo\] password for [^:]+:$|\(yes/no/\[fingerprint\]\)\?$|^please type 'yes', 'no' or the fingerprint:$"#, options: .regularExpression) != nil
    }

    /// Where an agent's empty or half-written input field is: a "❯", "›" or ">" row under a drawn border,
    /// or one above a footer that agents show. A shell prompt has neither.
    private static func inputField(_ rows: [String]) -> Int? {
        guard let index = rows.lastIndex(where: { row in
            let line = normalize(row), scalars = Array(line.unicodeScalars.prefix(2))
            guard let mark = scalars.first, "❯›>".unicodeScalars.contains(mark) else { return false }
            return (scalars.count == 1 || CharacterSet.whitespaces.contains(scalars[1])) && !isChoice(line)
        }) else { return nil }
        let above = rows[..<index].last { !$0.trimmingCharacters(in: .whitespaces).isEmpty }
        let border = above.map { row in row.unicodeScalars.filter { "─━═".unicodeScalars.contains($0) }.count >= 10 && normalize(row).isEmpty } ?? false
        let footer = rows[(index + 1)...].contains { row in
            let lower = row.lowercased()
            return lower.contains("? for shortcuts") || lower.contains("context left")
        }
        return border || footer ? index : nil
    }

    /// An agent stopped with a question in plain text above its input field, or at a usage limit.
    private static func agentAsks(_ rows: [String]) -> Bool {
        guard let index = inputField(rows) else { return false }
        if let last = rows[..<index].map(normalize).last(where: { !$0.isEmpty }),
           last.hasSuffix("?") || last.hasSuffix("？"), last.contains(where: \.isLetter) { return true }
        return rows.contains {
            $0.lowercased().range(of: #"(usage|session|weekly|5-hour|rate) limit (reached|exceeded|hit)|(hit|reached) your ([a-z0-9-]+ )?limit"#, options: .regularExpression) != nil
        }
    }

    static func isPrompt(_ line: String) -> Bool {
        let lower = line.lowercased()
        // (y/n), [Y/n], (yes/no) at the end of the line, optionally followed by ? or :
        if lower.range(of: #"[\[(]\s*y(es)?\s*/\s*n(o)?\s*[\])]\s*[?:]?$"#, options: .regularExpression) != nil { return true }
        if lower.hasSuffix("?") {
            for opening in ["do you want to", "would you like to", "allow ", "approve ", "proceed", "continue"] where lower.hasPrefix(opening) { return true }
        }
        if lower.contains("press enter to") || lower.contains("press return to") || lower.contains("waiting for your approval") || lower.contains("waiting for your input") { return true }
        // A highlighted numbered choice, e.g. "❯ 1. Yes" or "› 2) No".
        return isChoice(line)
    }

    private static func isChoice(_ line: String) -> Bool {
        line.range(of: #"^[❯›▶●➤]\s*\d+[.)]\s+\S"#, options: .regularExpression) != nil
    }

    /// zsh/bash/fish/starship prompts end with one of these marks.
    static func looksLikeShellPrompt(_ line: String) -> Bool {
        guard line.count <= 200, let mark = line.last else { return false }
        return "$%#❯➜λ".contains(mark)
    }
}

/// Follows one terminal: an agent that was working and has now been quiet for a moment is finished,
/// until the user looks at it or it works again.
struct AgentActivity: Equatable {
    /// How long an agent must be quiet before it counts as finished: it also pauses between steps.
    static let quietMilliseconds = 2_000
    private var worked = false
    private var quietSince: Int?
    private var finished = false

    /// One sample at `now` (milliseconds). `viewed`: the user has this worktree in front of them. Returns whether it is finished.
    mutating func update(now: Int, working: Bool, awaiting: Bool, viewed: Bool) -> Bool {
        if working || awaiting {
            worked = worked || working; quietSince = nil; finished = false
        } else if worked {
            let since = quietSince ?? now
            quietSince = since
            if now - since >= Self.quietMilliseconds { worked = false; quietSince = nil; finished = true }
        }
        if viewed { finished = false }
        return finished
    }
}

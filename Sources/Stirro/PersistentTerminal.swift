import Foundation
#if canImport(Darwin)
import Darwin
#else
import Glibc // only the checks in scripts/linux-precheck.sh build this file on Linux
#endif

enum PersistentTerminal {
    static let server = "stirro"
    /// The tmux server and session prefix of Grove, Stirro's name up to 0.5.0.
    static let oldServer = "grove"
    /// The panes whose sessions Grove started and that were still running at launch. They keep their names.
    static let oldPanes: Set<String> = {
        var output = (try? run("/usr/bin/screen", ["-list", "grove-"]))?.output ?? ""
        if let tmux, let listing = try? run(tmux, ["-L", oldServer, "list-sessions", "-F", "#{session_name}"]), listing.status == 0 {
            output += "\n" + listing.output
        }
        return paneIDs(in: output)
    }()
    /// The pane ids of the `grove-…` sessions named in what tmux and screen list.
    static func paneIDs(in listing: String) -> Set<String> {
        Set(listing.components(separatedBy: "grove-").dropFirst().map { String($0.prefix(36)) }.filter { UUID(uuidString: $0) != nil })
    }
    static func sessionName(for pane: UUID) -> String {
        (oldPanes.contains(pane.uuidString) ? "grove-" : "stirro-") + pane.uuidString
    }
    static func server(of session: String) -> String { session.hasPrefix("grove-") ? oldServer : server }
    /// The variables a pane gets, without their `STIRRO_` or `GROVE_` prefix. Scripts may use either.
    static let paneVariables = ["PANE_ID", "WORKTREE_PATH", "ROOT_PATH", "BRANCH", "TAB_ID", "SCRIPT_ID"]
    static func addingOldVariables(_ source: [String: String]) -> [String: String] {
        var result = source
        for name in paneVariables { result["GROVE_" + name] = source["STIRRO_" + name] }
        return result
    }
    static var tmux: String? {
        let directories = ["/opt/homebrew/bin", "/usr/local/bin"] + (ProcessInfo.processInfo.environment["PATH"] ?? "").split(separator: ":").map(String.init)
        return directories.filter { $0.hasPrefix("/") }.map { $0 + "/tmux" }.first { FileManager.default.isExecutableFile(atPath: $0) }
    }
    static var configuration: String {
        if let url = Bundle.main.url(forResource: "tmux", withExtension: "conf") { return url.path }
        // SwiftPM development runs do not have an app bundle.
        return URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().appendingPathComponent("Resources/tmux.conf").path
    }
    static func environment(_ source: [String: String]) -> [String: String] {
        var result = source
        // A fresh PTY does not inherit the enclosing terminal's multiplexer context.
        // screen/tmux set their real context again inside their own new session.
        for key in ["STY", "TMUX", "TMUX_PANE", "TMUX_TMPDIR"] { result.removeValue(forKey: key) }
        result["TERM"] = "xterm-256color"
        return result
    }
    private static func quote(_ value: String) -> String { "'" + value.replacingOccurrences(of: "'", with: "'\\''") + "'" }
    static func wrapper(name: String, path: String, launch: [String]) -> String {
        let session = quote(name), target = quote("=" + name)
        // Retain live legacy shells. Never replace or replay a user's running work. Only Grove used screen.
        let legacy = !name.hasPrefix("grove-") ? "" : "if /usr/bin/screen -list " + session + " 2>/dev/null | /usr/bin/grep -Fq " + quote("." + name) + "; then exec /usr/bin/screen -U -D -r " + session + "; fi; "
        guard let tmux else { return legacy + "printf '\\r\\nStirro persistent terminals require tmux. Install it with: brew install tmux\\r\\n'; exit 127" }
        // -u: apps launched from Finder have no UTF-8 LANG/LC_*, so tmux would draw "_" for every non-ASCII cell.
        let client = quote(tmux) + " -u -L " + quote(server(of: name)) + " -f " + quote(configuration)
        // Set per-session environment explicitly: the shared server may predate this pane.
        let variables: [String] = paneVariables.map { "STIRRO_" + $0 } + paneVariables.map { "GROVE_" + $0 }
        let context: String = variables
            .map { " -e " + quote($0) + "=\"${" + $0 + "-}\"" }.joined()
        let command = launch.map(quote).joined(separator: " ")
        return legacy + "if ! " + client + " has-session -t " + target + " 2>/dev/null; then " + client + " new-session -d -s " + session + " -c " + quote(path) + context + " -e COLORTERM=truecolor " + quote(command) + " || exit $?; fi; "
            // The server may have been started by an older Stirro: read the configuration again.
            + client + " source-file " + quote(configuration) + " 2>/dev/null; exec " + client + " attach-session -d -t " + target
    }
    /// Arguments that scroll a pane by `lines` (positive: back into the history). A full-screen program
    /// without mouse support gets arrow keys instead, as in any terminal. Scrolling down past the end
    /// returns to the prompt.
    static func scrollArguments(name: String, lines: Int) -> [String] {
        let target = "=" + name + ":", count = abs(lines)
        let choice = lines > 0
            ? ["#{&&:#{alternate_on},#{==:#{pane_in_mode},0}}", "send-keys -t \(target) -N \(count) Up",
               "copy-mode -e -t \(target) ; send-keys -t \(target) -X -N \(count) scroll-up"]
            : ["#{pane_in_mode}", "send-keys -t \(target) -X -N \(count) scroll-down",
               "if-shell -F -t \(target) '#{alternate_on}' 'send-keys -t \(target) -N \(count) Down'"]
        return ["-L", server(of: name), "if-shell", "-F", "-t", target] + choice
    }
    static func scroll(name: String, lines: Int) {
        guard lines != 0, let tmux else { return }
        _ = try? run(tmux, scrollArguments(name: name, lines: lines))
    }
    /// Arguments that return a scrolled pane to its prompt (tmux drops pasted text while scrolled back).
    static func unscrollArguments(name: String) -> [String] {
        let target = "=" + name + ":"
        return ["-L", server(of: name), "if-shell", "-F", "-t", target, "#{pane_in_mode}", "send-keys -t \(target) -X cancel"]
    }
    static func unscroll(name: String) {
        guard let tmux else { return }
        _ = try? run(tmux, unscrollArguments(name: name))
    }
    /// The socket file outlives the server, which exits with its last session: no server, so no sessions.
    static func saysNoServer(_ output: String) -> Bool { output.hasPrefix("no server running on ") }
    static func end(name: String) throws {
        let server = server(of: name)
        if server == oldServer, try run("/usr/bin/screen", ["-list", name]).output.contains("." + name) {
            let stopped = try run("/usr/bin/screen", ["-S", name, "-X", "quit"])
            guard stopped.status == 0 else { throw WorkspaceStateError(message: stopped.output) }
        }
        if let tmux {
            let existing = try run(tmux, ["-L", server, "has-session", "-t", "=" + name])
            if existing.status == 0 {
                let stopped = try run(tmux, ["-L", server, "kill-session", "-t", "=" + name])
                guard stopped.status == 0 else { throw WorkspaceStateError(message: stopped.output) }
            } else if FileManager.default.fileExists(atPath: "/tmp/tmux-\(getuid())/" + server) {
                // A missing target is normal; server/protocol failures must not masquerade as absence.
                let listing = try run(tmux, ["-L", server, "list-sessions", "-F", "#{session_name}"])
                guard listing.status == 0 || saysNoServer(listing.output) else { throw WorkspaceStateError(message: listing.output) }
            }
        } else if FileManager.default.fileExists(atPath: "/tmp/tmux-\(getuid())/" + server) {
            throw WorkspaceStateError(message: "tmux is unavailable; restore it before ending persistent sessions.")
        }
    }
    private static func run(_ executable: String, _ arguments: [String]) throws -> (status: Int32, output: String) {
        let process = Process(), pipe = Pipe()
        process.executableURL = URL(fileURLWithPath: executable); process.arguments = arguments
        process.environment = environment(ProcessInfo.processInfo.environment)
        process.standardInput = FileHandle.nullDevice; process.standardOutput = pipe; process.standardError = pipe
        try process.run()
        let output = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        process.waitUntilExit()
        return (process.terminationStatus, output)
    }
}

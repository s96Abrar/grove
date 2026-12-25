import Foundation

/// Stirro-owned starting points. No command is installed or executed by choosing one.
struct ScriptPreset {
    let name: String
    let command: String
    let icon: String
    let tint: String
    var script: ScriptRecord { ScriptRecord(name: name, command: command, icon: icon, tint: tint, kind: Self.kinds.contains(name.lowercased()) ? name.lowercased() : "custom") }
    static let kinds = ["run", "setup", "test", "deploy", "lint", "format", "custom"]
    static let all: [ScriptPreset] = [
        .init(name: "Run", command: "", icon: "play.fill", tint: "green"),
        .init(name: "Setup", command: "", icon: "hammer", tint: "orange"),
        .init(name: "Test", command: "", icon: "checkmark.circle", tint: "blue"),
        .init(name: "Deploy", command: "", icon: "paperplane", tint: "purple"),
        .init(name: "Lint", command: "", icon: "checkmark.shield", tint: "orange"),
        .init(name: "Format", command: "", icon: "text.alignleft", tint: "blue"),
        .init(name: "Custom", command: "", icon: "terminal", tint: "gray"),
        .init(name: "Example: Swift build", command: "swift build", icon: "hammer", tint: "orange"),
        .init(name: "Example: Swift tests", command: "swift test", icon: "checkmark.circle", tint: "blue"),
        .init(name: "Example: npm development server", command: "npm run dev", icon: "bolt", tint: "green"),
        .init(name: "Example: npm tests", command: "npm test", icon: "checkmark.circle", tint: "blue"),
        .init(name: "Example: Stirro checks", command: "bash scripts/check.sh", icon: "checkmark.shield", tint: "orange")
    ]
}

extension ScriptRecord {
    /// Scripts offered for a worktree of `root`: its repository's scripts first, then the global ones.
    static func available(_ scripts: [ScriptRecord], root: String?) -> [ScriptRecord] {
        scripts.filter { $0.root != nil && $0.applies(to: root) } + scripts.filter { $0.root == nil }
    }
    /// Setup scripts that apply to `root`, in Settings order. These run on
    /// their own when Stirro creates a worktree, so empty commands are skipped.
    static func setup(_ scripts: [ScriptRecord], root: String) -> [ScriptRecord] {
        let scoped = scripts.filter { $0.root == root }, global = scripts.filter { $0.root == nil }
        return (scoped + global).filter { $0.kind == "setup" && !$0.command.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    }
}

/// A repository file is imported by explicit review; merely opening a repo never runs it.
struct ScriptConfiguration: Codable {
    var version: Int = 1
    var scripts: [ScriptRecord]
    static func load(at root: String) throws -> [ScriptRecord] {
        // The file had the app's old name before 0.6.
        let folder = URL(fileURLWithPath: root)
        let url = ["stirro.json", "grove.json"].map(folder.appendingPathComponent)
            .first { (try? FileManager.default.attributesOfItem(atPath: $0.path)) != nil } ?? folder.appendingPathComponent("stirro.json")
        let attributes = try FileManager.default.attributesOfItem(atPath: url.path)
        guard attributes[.type] as? FileAttributeType == .typeRegular else {
            throw WorkspaceStateError(message: "stirro.json must be a regular file, not a symlink or special file.")
        }
        guard ((attributes[.size] as? NSNumber)?.intValue ?? Int.max) <= 1_048_576 else {
            throw WorkspaceStateError(message: "stirro.json must be smaller than 1 MB.")
        }
        let handle = try FileHandle(forReadingFrom: url)
        defer { try? handle.close() }
        let data = try handle.read(upToCount: 1_048_577) ?? Data()
        guard data.count <= 1_048_576 else { throw WorkspaceStateError(message: "stirro.json must be smaller than 1 MB.") }
        let configuration = try JSONDecoder().decode(Self.self, from: data)
        guard configuration.version == 1, configuration.scripts.count <= 64 else {
            throw WorkspaceStateError(message: "Unsupported stirro.json version or more than 64 scripts.")
        }
        guard Set(configuration.scripts.map(\.id)).count == configuration.scripts.count,
              configuration.scripts.allSatisfy({ !$0.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && !$0.command.contains("\0") }) else {
            throw WorkspaceStateError(message: "stirro.json contains duplicate identities or invalid scripts.")
        }
        return configuration.scripts.map { source in
            var script = source
            script.root = root
            return script
        }
    }
}

/// Shell-quote the complete user command, so quotes/newlines and `exit` stay inside it.
enum ScriptLaunch {
    static func command(_ command: String) -> String {
        let quoted = "'" + command.replacingOccurrences(of: "'", with: "'\\''") + "'"
        return "/bin/zsh -l -c " + quoted + "; stirro_status=$?; printf '\\n[Stirro script exited: %s]\\n' \"$stirro_status\"; exec /bin/zsh -l"
    }
}

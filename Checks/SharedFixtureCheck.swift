import Foundation

/// Runs the Foundation-only pure logic against the shared JSON fixtures in
/// Checks/fixtures. The Rust core (linux/crates/grove-core/tests/fixtures.rs)
/// and the macOS XCTest (Tests/GroveTests/SharedFixtureTests.swift) read the
/// same files, so behaviour cannot drift between the platforms.
///
/// Run from the repository root. `PersistentTerminal.swift` imports Darwin, so
/// the tmux fixture is checked only where that file compiles (macOS).
@main struct SharedFixtureCheck {
    static var failures = 0
    static var passes = 0

    static func expect(_ condition: @autoclosure () -> Bool, _ message: @autoclosure () -> String) {
        if condition() {
            passes += 1
        } else {
            failures += 1
            print("FAIL \(message())")
        }
    }

    static func load(_ name: String) -> [String: Any] {
        let path = "Checks/fixtures/\(name).json"
        guard let data = FileManager.default.contents(atPath: path),
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            print("FAIL cannot read \(path); run from the repository root")
            exit(1)
        }
        return object
    }

    static func cases(_ fixture: [String: Any], _ key: String = "cases") -> [[String: Any]] {
        (fixture[key] as? [[String: Any]]) ?? []
    }

    static func agentPrompt() {
        let fixture = load("agent-prompt")
        for item in cases(fixture) {
            let name = item["name"] as? String ?? "?"
            let rows = item["rows"] as? [String] ?? []
            let expected = item["expect"] as? Bool ?? false
            expect(AgentPrompt.awaitsInput(rows) == expected, "agent-prompt \(name): expected \(expected)")
        }
        for item in cases(fixture, "normalize") {
            let input = item["input"] as? String ?? ""
            let output = item["output"] as? String ?? ""
            expect(AgentPrompt.normalize(input) == output, "agent-prompt normalize \(input.debugDescription): expected \(output.debugDescription)")
        }
    }

    static func branchNames() {
        for item in cases(load("branch-names")) {
            let name = item["name"] as? String ?? "?"
            let branch = item["branch"] as? String ?? ""
            let expected = item["problem"] as? String
            expect(Git.branchNameProblem(branch) == expected, "branch-names \(name): expected \(expected ?? "nil"), got \(Git.branchNameProblem(branch) ?? "nil")")
        }
    }

    static func attentionAlerts() {
        let fixture = load("attention-alerts")
        for item in cases(fixture, "newlyWaiting") {
            let name = item["name"] as? String ?? "?"
            let previous = Set(item["previous"] as? [String] ?? [])
            let current = Set(item["current"] as? [String] ?? [])
            let muted = Set(item["muted"] as? [String] ?? [])
            let focused = item["focused"] as? String
            let expected = item["expect"] as? [String] ?? []
            let actual = AttentionAlerts.newlyWaiting(previous: previous, current: current, muted: muted, focused: focused)
            expect(actual == expected, "attention-alerts \(name): expected \(expected), got \(actual)")
        }
        for item in cases(fixture, "badge") {
            let name = item["name"] as? String ?? "?"
            let waiting = Set(item["waiting"] as? [String] ?? [])
            let muted = Set(item["muted"] as? [String] ?? [])
            let expected = item["expect"] as? String
            let actual = AttentionAlerts.badge(waiting: waiting, muted: muted)
            expect(actual == expected, "attention-alerts badge \(name): expected \(expected ?? "nil"), got \(actual ?? "nil")")
        }
    }

    static func workspaceState() {
        for item in cases(load("workspace-state")) {
            let name = item["name"] as? String ?? "?"
            let expectation = item["expect"] as? String ?? ""
            let data: Data
            if let raw = item["raw"] as? String {
                data = Data(raw.utf8)
            } else {
                data = (try? JSONSerialization.data(withJSONObject: item["input"] ?? [:])) ?? Data()
            }
            do {
                let state = try WorkspacePersistence.decode(data)
                expect(expectation == "ok", "workspace-state \(name): decoded but expected \(expectation)")
                guard expectation == "ok" else { continue }
                let panes = state.tabs.values.flatMap { $0.flatMap { $0.panes } }.count
                expect(panes == item["panes"] as? Int, "workspace-state \(name): expected \(item["panes"] ?? "?") panes, got \(panes)")
                // Round trip: what Grove writes must decode again, and never contain startup commands or environment.
                let encoded = try JSONEncoder().encode(state)
                _ = try WorkspacePersistence.decode(encoded)
                if let object = try JSONSerialization.jsonObject(with: encoded) as? [String: Any],
                   let tabs = object["tabs"] as? [String: [[String: Any]]] {
                    for tab in tabs.values.flatMap({ $0 }) {
                        for pane in tab["panes"] as? [[String: Any]] ?? [] {
                            expect(Set(pane.keys) == ["id", "title"], "workspace-state \(name): saved pane has keys \(Set(pane.keys).sorted())")
                        }
                    }
                }
            } catch let error as WorkspaceStateError {
                expect(expectation == "error", "workspace-state \(name): unexpected validation error \(error.message)")
                expect(error.message == item["message"] as? String, "workspace-state \(name): expected message \(item["message"] ?? "?"), got \(error.message)")
            } catch {
                expect(expectation == "decodeError", "workspace-state \(name): unexpected decode error \(error)")
            }
        }
    }

    #if os(macOS)
    static func tmux() {
        let fixture = load("tmux")
        for item in cases(fixture, "environment") {
            let name = item["name"] as? String ?? "?"
            let input = (item["input"] as? [String: String]) ?? [:]
            let expected = (item["expect"] as? [String: String]) ?? [:]
            expect(PersistentTerminal.environment(input) == expected, "tmux environment \(name)")
        }
        guard let wrapper = fixture["wrapper"] as? [String: Any] else { return }
        guard let tmux = PersistentTerminal.tmux else {
            print("skip tmux wrapper: no tmux executable found on this machine")
            return
        }
        let name = wrapper["name"] as? String ?? ""
        let launch = wrapper["launch"] as? [String] ?? []
        let output = PersistentTerminal.wrapper(name: name, path: wrapper["path"] as? String ?? "", launch: launch)
        // The macOS legacy screen prefix is Mac-only and must stay exactly as written.
        let legacy = "if /usr/bin/screen -list '" + name + "' 2>/dev/null | /usr/bin/grep -Fq '." + name + "'; then exec /usr/bin/screen -U -D -r '" + name + "'; fi; "
        expect(output.hasPrefix(legacy), "tmux wrapper: legacy screen prefix changed")
        let body = String(output.dropFirst(legacy.count))
            .replacingOccurrences(of: "'" + tmux.replacingOccurrences(of: "'", with: "'\\''") + "'", with: "'{TMUX}'")
            .replacingOccurrences(of: "'" + PersistentTerminal.configuration.replacingOccurrences(of: "'", with: "'\\''") + "'", with: "'{CONFIG}'")
        expect(body == wrapper["expect"] as? String, "tmux wrapper body differs from fixture")
    }
    #endif

    static func main() {
        agentPrompt()
        branchNames()
        attentionAlerts()
        workspaceState()
        #if os(macOS)
        tmux()
        #else
        print("skip tmux fixture on this platform (PersistentTerminal.swift is macOS-only)")
        #endif
        if failures > 0 {
            print("FAIL: \(failures) shared fixture expectation(s) failed, \(passes) passed")
            exit(1)
        }
        print("PASS: shared fixtures (\(passes) expectations)")
    }
}

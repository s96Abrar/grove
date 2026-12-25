import Foundation

/// Runs the Foundation-only pure logic against the shared JSON fixtures in
/// Checks/fixtures. The Rust core (linux/crates/stirro-core/tests/fixtures.rs)
/// and the macOS XCTest (Tests/StirroTests/SharedFixtureTests.swift) read the
/// same files, so behaviour cannot drift between the platforms.
///
/// Run from the repository root.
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
        for item in cases(fixture, "working") {
            expect(AgentPrompt.isWorking(item["rows"] as? [String] ?? []) == item["expect"] as? Bool, "agent-prompt working \(text(item["name"]))")
        }
        for item in cases(fixture, "activity") {
            var activity = AgentActivity()
            for sample in cases(item, "samples") {
                func flag(_ key: String) -> Bool { sample[key] as? Bool ?? false }
                let at = sample["at"] as? Int ?? 0
                let finished = activity.update(now: at, working: flag("working"), awaiting: flag("awaiting"), viewed: flag("viewed"))
                expect(finished == flag("expect"), "agent-prompt activity \(text(item["name"])) at \(at)")
            }
        }
    }

    static func pollBackoff() {
        let fixture = load("poll-backoff")
        let base = fixture["base"] as? Int ?? 0
        for item in cases(fixture) {
            var backoff = PollBackoff()
            for step in cases(item, "steps") {
                let now = step["at"] as? Int ?? 0, active = Set(step["active"] as? [String] ?? [])
                let due = backoff.due(item["paths"] as? [String] ?? [], active: active, now: now, base: base)
                expect(due == step["due"] as? [String], "poll-backoff \(text(item["name"])) at \(now): got \(due)")
                for path in due { backoff.record(path, busy: active.contains(path), now: now, base: base) }
            }
        }
    }

    static func newFileSections() {
        for item in cases(load("diff"), "newFiles") {
            let path = text(item["path"]), name = text(item["name"])
            let section = GitDiffParser.newFileSection(path: path, mode: text(item["mode"]), content: Data(text(item["content"]).utf8))
            expect(section.text == item["expect"] as? String && section.lines == item["lines"] as? Int, "diff new file \(name): got \(section.text.debugDescription)")
            let parsed = GitDiffParser.parse(section.text)
            expect(parsed.count == 1 && parsed[0].path == path && parsed[0].newFile && parsed[0].additions == section.lines, "diff new file \(name): parsed back")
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
        expect(cases(fixture, "messages").count == AttentionKind.allCases.count, "attention-alerts: one message per kind")
        for item in cases(fixture, "messages") {
            let message = AttentionKind(rawValue: text(item["kind"]))?.message(branch: text(item["branch"]), repository: text(item["repository"]))
            expect(message?.title == item["title"] as? String && message?.body == item["body"] as? String, "attention-alerts message \(text(item["kind"]))")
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
                // Round trip: what Stirro writes must decode again, and never contain startup commands or environment.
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

    static func text(_ value: Any?) -> String { value as? String ?? "?" }

    static func scanWindow() {
        for item in cases(load("agent-prompt"), "scanWindow") {
            let rows = item["rows"] as? [String] ?? []
            let expected = item["expect"] as? [String] ?? []
            expect(AgentPrompt.scanWindow(rows) == expected, "agent-prompt scanWindow \(text(item["name"]))")
        }
    }

    // MARK: Split layouts

    static func describe(_ node: SplitNode, _ ids: [String: UUID]) -> String {
        switch node {
        case .pane(let id): return ids.first { $0.value == id }?.key ?? id.uuidString
        case .split(let vertical, let first, let second): return (vertical ? "lr(" : "tb(") + describe(first, ids) + "," + describe(second, ids) + ")"
        }
    }

    /// Parses the fixture notation: `lr(a,b)`, `tb(a,b)` or a pane name.
    static func layout(_ notation: String, _ ids: [String: UUID]) -> SplitNode {
        var characters = Array(notation)[...]
        func node() -> SplitNode {
            let prefix = String(characters.prefix(3))
            if prefix == "lr(" || prefix == "tb(" {
                characters = characters.dropFirst(3)
                let first = node()
                characters = characters.dropFirst()
                let second = node()
                characters = characters.dropFirst()
                return .split(vertical: prefix == "lr(", first: first, second: second)
            }
            var name = ""
            while let next = characters.first, next != ",", next != ")" {
                name.append(next)
                characters = characters.dropFirst()
            }
            return .pane(ids[name] ?? UUID())
        }
        return node()
    }

    static func splits() {
        let fixture = load("splits")
        var ids: [String: UUID] = [:]
        for (name, value) in fixture["ids"] as? [String: String] ?? [:] { ids[name] = UUID(uuidString: value) }
        func tab(_ item: [String: Any]) -> TabRecord {
            var tab = TabRecord()
            tab.vertical = item["vertical"] as? Bool ?? true
            tab.panes = (item["panes"] as? [String] ?? []).map { PaneRecord(id: ids[$0] ?? UUID()) }
            tab.layout = (item["layout"] as? String).map { layout($0, ids) }
            return tab
        }
        for item in cases(fixture, "effective") {
            let actual = tab(item).effectiveLayout.map { describe($0, ids) }
            expect(actual == item["expect"] as? String, "splits effective \(text(item["name"])): got \(actual ?? "nil")")
        }
        for item in cases(fixture, "insert") {
            let node = layout(text(item["layout"]), ids)
            let inserted = node.inserting(ids[text(item["new"])] ?? UUID(), after: ids[text(item["target"])] ?? UUID(), vertical: item["vertical"] as? Bool ?? true)
            expect(describe(inserted, ids) == item["expect"] as? String, "splits insert \(text(item["name"])): got \(describe(inserted, ids))")
        }
        for item in cases(fixture, "remove") {
            let removed = layout(text(item["layout"]), ids).removing(ids[text(item["target"])] ?? UUID()).map { describe($0, ids) }
            expect(removed == item["expect"] as? String, "splits remove \(text(item["name"])): got \(removed ?? "nil")")
        }
        for item in cases(fixture, "removingPane") {
            let result = tab(item).removingPane(ids[text(item["target"])] ?? UUID())
            guard let wanted = item["expect"] as? [String: Any] else {
                expect(result == nil, "splits removingPane \(text(item["name"])): expected nil")
                continue
            }
            let panes = result?.panes.map { describe(.pane($0.id), ids) } ?? []
            expect(panes == (wanted["panes"] as? [String] ?? []), "splits removingPane \(text(item["name"])): panes \(panes)")
            expect(result?.layout.map { describe($0, ids) } == wanted["layout"] as? String, "splits removingPane \(text(item["name"])): layout")
        }
    }

    // MARK: Scripts

    static func scripts() {
        let fixture = load("scripts")
        for item in cases(fixture, "launch") {
            let command = item["command"] as? String ?? ""
            expect(ScriptLaunch.command(command) == item["expect"] as? String, "scripts launch \(command.debugDescription)")
        }
        let data = (try? JSONSerialization.data(withJSONObject: fixture["scripts"] ?? [])) ?? Data()
        let saved = (try? JSONDecoder().decode([ScriptRecord].self, from: data)) ?? []
        expect(saved.count == 7, "scripts: the saved scripts decode (got \(saved.count))")
        for item in cases(fixture, "selection") {
            let name = text(item["name"])
            let root = item["root"] as? String
            let available = ScriptRecord.available(saved, root: root)
            expect(available.map(\.name) == (item["available"] as? [String] ?? []), "scripts available \(name): got \(available.map(\.name))")
            expect(available.first { $0.kind == "run" }?.name == item["primary"] as? String, "scripts primary \(name)")
            if let root, let setup = item["setup"] as? [String] {
                expect(ScriptRecord.setup(saved, root: root).map(\.name) == setup, "scripts setup \(name)")
            }
        }
        let base = URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("stirro-shared-scripts-\(ProcessInfo.processInfo.processIdentifier)")
        for (index, item) in cases(fixture, "configuration").enumerated() {
            let name = text(item["name"])
            let root = base.appendingPathComponent(String(index))
            try? FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
            let file = root.appendingPathComponent("stirro.json")
            if item["symlink"] as? Bool == true {
                let target = root.appendingPathComponent("real.json")
                try? Data("{\"version\":1,\"scripts\":[]}".utf8).write(to: target)
                try? FileManager.default.createSymbolicLink(at: file, withDestinationURL: target)
            } else if item["oversize"] as? Bool == true {
                try? Data(repeating: 32, count: 1_048_577).write(to: file)
            } else {
                try? Data(text(item["content"]).utf8).write(to: file)
            }
            let expectation = text(item["expect"])
            do {
                let loaded = try ScriptConfiguration.load(at: root.path)
                expect(expectation == "ok", "scripts configuration \(name): loaded but expected \(expectation)")
                let wanted = item["scripts"] as? [[String: Any]] ?? []
                expect(loaded.count == wanted.count, "scripts configuration \(name): \(loaded.count) scripts")
                for (script, want) in zip(loaded, wanted) {
                    let same = script.root == root.path && script.name == want["name"] as? String && script.kind == want["kind"] as? String
                        && script.icon == want["icon"] as? String && script.tint == want["tint"] as? String
                    expect(same, "scripts configuration \(name): \(script.name)")
                }
            } catch let error as WorkspaceStateError {
                expect(expectation == "error" && error.message == item["message"] as? String, "scripts configuration \(name): \(error.message)")
            } catch {
                expect(expectation == "decodeError", "scripts configuration \(name): unexpected \(error)")
            }
        }
        try? FileManager.default.removeItem(at: base)
    }

    // MARK: Diff, file status, pull requests, palette, clone URLs

    static func kindName(_ kind: DiffLineKind) -> String {
        switch kind {
        case .context: return "context"
        case .addition: return "addition"
        case .deletion: return "deletion"
        case .hunkHeader: return "hunkHeader"
        case .meta: return "meta"
        }
    }

    static func kind(named name: String) -> DiffLineKind {
        switch name {
        case "context": return .context
        case "addition": return .addition
        case "deletion": return .deletion
        case "hunkHeader": return .hunkHeader
        default: return .meta
        }
    }

    static func describe(_ line: DiffLine) -> String {
        "\(kindName(line.kind))|\(line.oldNumber.map(String.init) ?? "-")|\(line.newNumber.map(String.init) ?? "-")|\(line.text)"
    }

    static func describeFixture(_ line: [Any]) -> String {
        guard line.count == 4 else { return "malformed" }
        return "\(text(line[0]))|\((line[1] as? Int).map(String.init) ?? "-")|\((line[2] as? Int).map(String.init) ?? "-")|\(text(line[3]))"
    }

    static func diff() {
        let fixture = load("diff")
        for item in cases(fixture) {
            let name = text(item["name"])
            let files = GitDiffParser.parse(item["raw"] as? String ?? "")
            let wanted = item["files"] as? [[String: Any]] ?? []
            expect(files.count == wanted.count, "diff \(name): \(files.count) files, expected \(wanted.count)")
            for (file, want) in zip(files, wanted) {
                let label = "diff \(name) \(file.path)"
                expect(file.path == want["path"] as? String && file.oldPath == want["oldPath"] as? String, "\(label): paths \(file.oldPath ?? "nil") → \(file.path)")
                expect(file.binary == want["binary"] as? Bool && file.newFile == want["newFile"] as? Bool, "\(label): binary/new flags")
                expect(file.deletedFile == want["deletedFile"] as? Bool && file.renamed == want["renamed"] as? Bool, "\(label): deleted/renamed flags")
                expect(file.additions == want["additions"] as? Int && file.deletions == want["deletions"] as? Int, "\(label): +\(file.additions) -\(file.deletions)")
                expect(file.metadata == (want["metadata"] as? [String] ?? []), "\(label): metadata \(file.metadata)")
                let hunks = want["hunks"] as? [[String: Any]] ?? []
                expect(file.hunks.count == hunks.count, "\(label): \(file.hunks.count) hunks")
                for (hunk, wantHunk) in zip(file.hunks, hunks) {
                    expect(hunk.header == wantHunk["header"] as? String, "\(label): header \(hunk.header)")
                    let lines = wantHunk["lines"] as? [[Any]] ?? []
                    expect(hunk.lines.count == lines.count, "\(label): \(hunk.lines.count) lines in \(hunk.header)")
                    for (line, wantLine) in zip(hunk.lines, lines) {
                        expect(describe(line) == describeFixture(wantLine), "\(label): \(describe(line)) but expected \(describeFixture(wantLine))")
                    }
                }
            }
        }
        for item in cases(fixture, "splitRows") {
            let lines = (item["lines"] as? [[Any]] ?? []).enumerated().map { index, line in
                DiffLine(id: index, kind: kind(named: text(line[0])), text: text(line[3]), oldNumber: line[1] as? Int, newNumber: line[2] as? Int)
            }
            let rows = GitDiffParser.splitRows(lines).map { "\($0.left?.text ?? "∅")|\($0.right?.text ?? "∅")" }
            let wanted = (item["rows"] as? [[Any]] ?? []).map { "\($0[0] as? String ?? "∅")|\($0[1] as? String ?? "∅")" }
            expect(rows == wanted, "diff splitRows \(text(item["name"])): got \(rows)")
        }
    }

    static func fileStatus() {
        let fixture = load("file-status")
        for item in cases(fixture, "parse") {
            let parsed = GitStatus.parse(item["output"] as? String ?? "")
            expect(parsed == (item["expect"] as? [String: String] ?? [:]), "file-status parse \(text(item["name"])): got \(parsed)")
        }
        for item in cases(fixture, "markers") {
            let marker = GitStatus.marker(code: text(item["code"]))
            expect(marker.symbol == item["symbol"] as? String && marker.description == item["description"] as? String, "file-status marker \(text(item["code"]).debugDescription)")
        }
    }

    static func pullRequests() {
        let fixture = load("pull-requests")
        for item in cases(fixture, "parse") {
            let name = text(item["name"])
            let parsed = PullRequestSummary.parse(Data(text(item["json"]).utf8))
            guard let want = item["expect"] as? [String: Any] else {
                expect(parsed == nil, "pull-requests \(name): expected no summary")
                continue
            }
            guard let summary = parsed else {
                expect(false, "pull-requests \(name): expected a summary")
                continue
            }
            let checks: String
            switch summary.checks {
            case .none: checks = "none"
            case .pending: checks = "pending"
            case .passing: checks = "passing"
            case .failing: checks = "failing"
            }
            expect(summary.number == want["number"] as? Int && summary.state.rawValue == want["state"] as? String, "pull-requests \(name): number/state")
            expect(summary.isDraft == want["isDraft"] as? Bool && checks == want["checks"] as? String, "pull-requests \(name): draft/checks \(checks)")
            expect(summary.reviewDecision == want["reviewDecision"] as? String && summary.mergeable == want["mergeable"] as? String, "pull-requests \(name): review/mergeable")
            expect(summary.url == want["url"] as? String && summary.needsAttention == want["needsAttention"] as? Bool, "pull-requests \(name): url/attention")
            expect(summary.summary == want["summary"] as? String, "pull-requests \(name): summary \(summary.summary)")
        }
        for item in cases(fixture, "noPullRequest") {
            expect(PullRequestSummary.isNoPullRequest(text(item["output"])) == item["expect"] as? Bool, "pull-requests noPullRequest \(text(item["output"]))")
        }
        let now = Date()
        for item in cases(fixture, "due") {
            let worktrees = (item["worktrees"] as? [[String]] ?? []).map { (path: $0[0], branch: $0[1]) }
            var checked: [String: Date] = [:]
            for (path, seconds) in item["checkedSecondsAgo"] as? [String: Int] ?? [:] { checked[path] = now.addingTimeInterval(-Double(seconds)) }
            let actual = PullRequestSummary.due(worktrees, checked: checked, now: now, interval: TimeInterval(item["interval"] as? Int ?? 0), limit: item["limit"] as? Int ?? 0)
            expect(actual == (item["expect"] as? [String] ?? []), "pull-requests due \(text(item["name"])): got \(actual)")
        }
    }

    static func paletteAndCloneURLs() {
        for item in cases(load("palette")) {
            let query = text(item["query"]), name = text(item["name"])
            expect(PaletteSearch.matches(query, in: name) == item["expect"] as? Bool, "palette \(query.debugDescription) in \(name.debugDescription)")
        }
        for item in cases(load("clone-urls")) {
            let url = text(item["url"])
            expect(Git.cloneURLProblem(url) == item["problem"] as? String, "clone-urls \(url.debugDescription): got \(Git.cloneURLProblem(url) ?? "nil")")
        }
    }

    static func tmux() {
        let fixture = load("tmux")
        for item in cases(fixture, "environment") {
            let name = item["name"] as? String ?? "?"
            let input = (item["input"] as? [String: String]) ?? [:]
            let expected = (item["expect"] as? [String: String]) ?? [:]
            expect(PersistentTerminal.environment(input) == expected, "tmux environment \(name)")
        }
        for item in cases(fixture, "scroll") {
            let arguments = PersistentTerminal.scrollArguments(name: text(item["session"]), lines: item["lines"] as? Int ?? 0)
            expect(arguments == item["expect"] as? [String], "tmux scroll \(text(item["name"])): got \(arguments)")
        }
        for item in cases(fixture, "noServer") {
            expect(PersistentTerminal.saysNoServer(text(item["output"])) == item["expect"] as? Bool, "tmux no server: \(text(item["output"]))")
        }
        let unscroll = fixture["unscroll"] as? [String: Any] ?? [:]
        expect(PersistentTerminal.unscrollArguments(name: text(unscroll["session"])) == unscroll["expect"] as? [String], "tmux unscroll")
        guard let wrapper = fixture["wrapper"] as? [String: Any] else { return }
        guard let tmux = PersistentTerminal.tmux else {
            print("skip tmux wrapper: no tmux executable found on this machine")
            return
        }
        let name = wrapper["name"] as? String ?? ""
        let launch = wrapper["launch"] as? [String] ?? []
        let output = PersistentTerminal.wrapper(name: name, path: wrapper["path"] as? String ?? "", launch: launch)
        // A session that Grove started may still run in screen. That prefix is Mac-only and must stay exactly as written.
        let old = "grove-7B3E0C2A-5F1D-4C8E-9A11-2D6F0B9E4A10"
        let legacy = "if /usr/bin/screen -list '" + old + "' 2>/dev/null | /usr/bin/grep -Fq '." + old + "'; then exec /usr/bin/screen -U -D -r '" + old + "'; fi; if ! '" + tmux + "' -u -L 'grove' -f "
        expect(PersistentTerminal.wrapper(name: old, path: "/work", launch: launch).hasPrefix(legacy), "tmux wrapper: a session of the old app changed")
        expect(PersistentTerminal.paneIDs(in: "\t12.grove-7B3E0C2A-5F1D-4C8E-9A11-2D6F0B9E4A10\t(Detached)\ngrove-check-1\nstirro-9A3E0C2A-5F1D-4C8E-9A11-2D6F0B9E4A10\n")
            == ["7B3E0C2A-5F1D-4C8E-9A11-2D6F0B9E4A10"], "pane ids of old sessions")
        let variables = PersistentTerminal.addingOldVariables(["STIRRO_BRANCH": "main", "GROVE_TAB_ID": "stale"])
        expect(variables == ["STIRRO_BRANCH": "main", "GROVE_BRANCH": "main"], "old variable names: \(variables)")
        let body = output
            .replacingOccurrences(of: "'" + tmux.replacingOccurrences(of: "'", with: "'\\''") + "'", with: "'{TMUX}'")
            .replacingOccurrences(of: "'" + PersistentTerminal.configuration.replacingOccurrences(of: "'", with: "'\\''") + "'", with: "'{CONFIG}'")
        expect(body == wrapper["expect"] as? String, "tmux wrapper body differs from fixture: \(body)")
    }

    static func main() {
        agentPrompt()
        branchNames()
        attentionAlerts()
        workspaceState()
        scanWindow()
        splits()
        scripts()
        diff()
        fileStatus()
        pullRequests()
        paletteAndCloneURLs()
        tmux()
        pollBackoff()
        newFileSections()
        if failures > 0 {
            print("FAIL: \(failures) shared fixture expectation(s) failed, \(passes) passed")
            exit(1)
        }
        print("PASS: shared fixtures (\(passes) expectations)")
    }
}

import XCTest
import Foundation
@testable import Stirro

/// Runs the shared fixtures in Checks/fixtures against the real `Workspace`
/// (the same JSON the Rust core and SharedFixtureCheck read). Test-only: no
/// production code changes. Prompt-on-screen cases are skipped here because
/// they need a live terminal view; the Rust tests cover them.
final class SharedFixtureTests: XCTestCase {
    private static func fixture(_ name: String) throws -> [String: Any] {
        let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        let data = try Data(contentsOf: root.appendingPathComponent("Checks/fixtures/\(name).json"))
        return try XCTUnwrap(try JSONSerialization.jsonObject(with: data) as? [String: Any])
    }

    private static func cases(_ object: Any?) -> [[String: Any]] {
        (object as? [String: Any])?["cases"] as? [[String: Any]] ?? (object as? [[String: Any]]) ?? []
    }

    private static func status(named name: String) -> WorktreeStatus? {
        let table: [String: WorktreeStatus] = [
            "starting": .starting, "idle": .idle, "ended": .ended, "running": .running,
            "awaitingInput": .awaitingInput, "failed": .failed, "completed": .completed, "finished": .finished,
        ]
        return table[name]
    }

    /// A workspace whose saved state and worktrees come from the fixture, with one pane per worktree.
    @MainActor private func makeModel(roots: [String], trees: [String: [Worktree]], panes: [String: PaneRecord], pinned: Set<String> = []) throws -> Workspace {
        let directory = FileManager.default.temporaryDirectory.appendingPathComponent("stirro-shared-fixture-" + UUID().uuidString)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: directory) }
        let model = Workspace(verificationPath: directory.path)
        var tabs: [String: [TabRecord]] = [:]
        for (path, record) in panes { tabs[path] = [TabRecord(panes: [record])] }
        model.saved = SavedWorkspace(roots: roots, tabs: tabs, pinned: pinned)
        model.trees = trees
        return model
    }

    func testStatusParseAndRank() throws {
        for item in Self.cases(try Self.fixture("status")["parse"]) {
            let state = item["state"] as? String ?? ""
            let expected = Self.status(named: item["status"] as? String ?? "")
            XCTAssertEqual(WorktreeStatus.parse(state), expected, "parse \(state)")
            XCTAssertEqual(WorktreeStatus.parse(state).sortRank, item["rank"] as? Int, "rank \(state)")
            XCTAssertEqual(WorktreeStatus.failureTitle(state), item["failureTitle"] as? String, "failure title \(state)")
        }
    }

    func testSampleStatus() throws {
        for item in Self.cases(try Self.fixture("status")["samples"]) {
            func flag(_ key: String) -> Bool { item[key] as? Bool ?? false }
            let status = WorktreeStatus.of(state: item["state"] as? String ?? "", prompt: flag("prompt"), working: flag("working"), finished: flag("finished"))
            XCTAssertEqual(status, Self.status(named: item["expect"] as? String ?? ""), item["name"] as? String ?? "?")
        }
        XCTAssertEqual(WorktreeStatus.finished.sortRank, WorktreeStatus.completed.sortRank)
        XCTAssertEqual([WorktreeStatus.awaitingInput, .finished, .failed, .completed, .running].map(\.attention), [.answer, .finished, .failed, nil, nil])
    }

    @MainActor func testRollup() throws {
        for item in Self.cases(try Self.fixture("status")["rollup"]) {
            if item["prompt"] as? Bool == true { continue }
            let name = item["name"] as? String ?? "?"
            let path = "/repo/tree"
            let model = try makeModel(roots: ["/repo"], trees: [:], panes: [:])
            var records: [PaneRecord] = []
            for entry in item["panes"] as? [Any] ?? [] {
                let record = PaneRecord()
                records.append(record)
                // A null entry is a pane without a session yet, which reads as starting.
                if let pane = entry as? [String: Any], let state = pane["state"] as? String {
                    model.session(record).state = state
                }
            }
            model.saved.tabs = records.isEmpty ? [:] : [path: [TabRecord(panes: records)]]
            let expected = Self.status(named: item["expect"] as? String ?? "")
            XCTAssertEqual(model.status(for: path), expected, name)
        }
    }

    @MainActor func testTwoSampleRuleAndTriageOrder() throws {
        let oldPreference = UserDefaults.standard.object(forKey: "triageSort")
        defer {
            if let oldPreference { UserDefaults.standard.set(oldPreference, forKey: "triageSort") }
            else { UserDefaults.standard.removeObject(forKey: "triageSort") }
        }
        let root = "/repo"
        for item in Self.cases(try Self.fixture("status")["triage"]) {
            let name = item["name"] as? String ?? "?"
            let trees = (item["trees"] as? [[String: String]] ?? []).map { Worktree(path: $0["path"] ?? "", branch: $0["branch"] ?? "") }
            var panes: [String: PaneRecord] = [:]
            for tree in trees { panes[tree.path] = PaneRecord() }
            let pinned = Set(item["pinned"] as? [String] ?? [])
            let model = try makeModel(roots: [root], trees: [root: trees], panes: panes, pinned: pinned)
            model.triageSort = item["triageSort"] as? Bool ?? true
            if let manual = item["manual"] as? [String] { model.saved.worktreeOrder = [root: manual] }
            for snapshot in item["snapshots"] as? [[String: String]] ?? [] {
                for (path, state) in snapshot {
                    if let record = panes[path] { model.session(record).state = state }
                }
                model.recordStatusSnapshot()
            }
            for (path, expected) in (item["stable"] as? [String: String] ?? [:]) {
                XCTAssertEqual(model.stableStatus(for: path), Self.status(named: expected), "\(name): stable \(path)")
            }
            XCTAssertEqual(model.visibleTrees(root).map(\.path), item["order"] as? [String] ?? [], name)
            model.triageSort = true
        }
    }

    @MainActor func testJumpToNextAttention() throws {
        for item in Self.cases(try Self.fixture("status")["jump"]) {
            let name = item["name"] as? String ?? "?"
            let root = "/repo"
            let trees = (item["trees"] as? [[String: String]] ?? []).map { Worktree(path: $0["path"] ?? "", branch: $0["branch"] ?? "") }
            var panes: [String: PaneRecord] = [:]
            for tree in trees { panes[tree.path] = PaneRecord() }
            let model = try makeModel(roots: [root], trees: [root: trees], panes: panes)
            model.triageSort = item["triageSort"] as? Bool ?? false
            for entry in item["trees"] as? [[String: String]] ?? [] {
                if let path = entry["path"], let state = entry["state"], let record = panes[path] {
                    model.session(record).state = state
                }
            }
            let selectedPath = item["selected"] as? String
            model.selected = selectedPath.flatMap { path in trees.first { $0.path == path } }
            model.jumpToNextAttention()
            let expected = item["expect"] as? String ?? selectedPath
            XCTAssertEqual(model.selected?.path, expected, name)
        }
    }
}

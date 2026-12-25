import XCTest
@testable import Stirro

/// A closed terminal stays closed (the cases of linux/crates/stirro-core/tests/workspace.rs).
final class TerminalRestoreTests: XCTestCase {
    @MainActor private func fixture() throws -> (Workspace, Worktree) {
        let path = FileManager.default.temporaryDirectory.appendingPathComponent("stirro-restore-" + UUID().uuidString).path
        try FileManager.default.createDirectory(atPath: path, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(atPath: path) }
        let model = Workspace(verificationPath: path)
        model.saved = SavedWorkspace()
        model.saved.roots = [path]
        let tree = Worktree(path: path, branch: "main")
        model.trees = [path: [tree]]
        return (model, tree)
    }

    @MainActor func testClosingTheLastTabOpensNoOther() async throws {
        let (model, tree) = try fixture()
        model.select(tree)
        let tab = try XCTUnwrap(model.saved.tabs[tree.path]?.first)
        await model.closeTab(tab, at: tree.path)
        XCTAssertNil(model.error)
        XCTAssertEqual(model.saved.tabs[tree.path]?.count, 0)
        XCTAssertNil(model.activeTab(at: tree.path))
        model.select(tree)
        XCTAssertEqual(model.saved.tabs[tree.path]?.count, 0)
        model.addTab()
        XCTAssertEqual(model.saved.tabs[tree.path]?.count, 1)
    }

    @MainActor func testOnlyTheUsersSelectionOpensAFirstTerminal() throws {
        let (model, tree) = try fixture()
        model.select(tree, opensTerminal: false)
        XCTAssertNil(model.saved.tabs[tree.path])
        model.select(tree)
        XCTAssertEqual(model.saved.tabs[tree.path]?.count, 1)
    }
}

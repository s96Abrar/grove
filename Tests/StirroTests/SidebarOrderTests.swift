import XCTest
@testable import Stirro

final class SidebarOrderTests: XCTestCase {
    @MainActor func testReorderRepositoriesAndWorktrees() async throws {
        let base = FileManager.default.temporaryDirectory.appendingPathComponent("stirro-order-" + UUID().uuidString)
        let repo = base.appendingPathComponent("repo")
        try FileManager.default.createDirectory(at: repo, withIntermediateDirectories: true)
        addTeardownBlock { try? FileManager.default.removeItem(at: base) }
        _ = try Git.run(["init", "-b", "main"], at: repo.path)
        _ = try Git.run(["-c", "user.name=Check", "-c", "user.email=check@example.test", "commit", "--allow-empty", "-m", "initial"], at: repo.path)
        let root = try Git.run(["rev-parse", "--show-toplevel"], at: repo.path).trimmingCharacters(in: .whitespacesAndNewlines)
        let tree = Worktree(path: try Git.create(branch: "task", at: root), branch: "task")
        let model = Workspace(verificationPath: base.path)
        // Repositories: down lands after the target, up lands before it.
        model.saved.roots = [root, "/b", "/c"]
        model.moveRoot(root, to: "/c"); XCTAssertEqual(model.roots, ["/b", "/c", root])
        model.moveRoot(root, to: "/b"); XCTAssertEqual(model.roots, [root, "/b", "/c"])
        model.moveRoot("/unknown", to: "/b"); XCTAssertEqual(model.roots, [root, "/b", "/c"])
        model.saved.roots = [root]

        let a = Worktree(path: root + "/a", branch: "aaa"), hidden = Worktree(path: root + "/h", branch: "hhh")
        model.trees[root] = [a, hidden, tree]
        model.saved.archived = [hidden.path]
        func order() -> [String] { model.visibleTrees(root).map(\.branch) }
        XCTAssertEqual(order(), ["aaa", "task"])
        XCTAssertNil(model.treeNeighbor(a.path, in: root, offset: -1))
        model.selected = tree
        model.moveSelectedTree(offset: -1)
        XCTAssertEqual(order(), ["task", "aaa"])
        // A new worktree goes last, and the order is saved.
        model.trees[root]?.append(Worktree(path: root + "/0", branch: "000"))
        XCTAssertEqual(order(), ["task", "aaa", "000"])
        let state = try JSONDecoder().decode(SavedWorkspace.self, from: Data(contentsOf: base.appendingPathComponent("stirro-test-state.json")))
        XCTAssertEqual(state.worktreeOrder?[root], [tree.path, a.path, hidden.path])
        // Pinned rows stay on top and do not mix with the others.
        model.saved.pinned = [a.path]
        XCTAssertEqual(order(), ["aaa", "task", "000"])
        XCTAssertFalse(model.canMoveTree(tree.path, to: a.path, in: root))
        model.moveTree(tree.path, to: a.path, in: root)
        XCTAssertEqual(order(), ["aaa", "task", "000"])
        XCTAssertFalse(model.canMoveTree(tree.path, to: "/other/x", in: root))
        // Removing a worktree drops it from the order; reset sorts automatically again.
        await model.remove(tree)
        XCTAssertNil(model.error)
        XCTAssertEqual(model.saved.worktreeOrder?[root], [a.path, hidden.path])
        model.resetTreeOrder(root)
        XCTAssertNil(model.saved.worktreeOrder?[root])
    }
}
